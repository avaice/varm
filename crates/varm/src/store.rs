// 面の絵のページ置き場。見えたページを、作れる分だけ作っていく
use crate::dome::{Dome, SIDE, tall};
use crate::scene::Scene;
use crate::simd::Cpu;
use crate::surface::{DENSITY, LEVELS, Level, Mark, PAGE, Painter, Place};
use crate::work::Workers;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

const KEPT: usize = 5; // この段から上のページは、最初に全部作って手放さない
pub(crate) const SUB: u32 = 15; // 面の絵の上の位置を整数で持つときの、小数のビット数
const MARKS: usize = 256; // 覚えておく弾痕の数
const SLOT: u32 = 12;
const WANTED: usize = 1 << SLOT; // 1 枚の間に覚えておく、足りないページの数
// 模様が、本当の細かさより何段か粗く見えている所を、本当の細かさにする値打ち。ひどくぼやけた所を、少しずつでも先に直す
const WORTH: [f32; LEVELS] = [0.0, 1.0, 1.6, 2.0, 2.3, 2.5, 2.6, 2.7];

// 面の絵の 1 ページ。見えたときに作り、しばらく見えなければ手放す。大きいマップでは 10 万を超えるので、詰めて持つ
pub(crate) struct Page {
    pub pixels: Vec<u32>, // まだ作っていなければ空。1 行は width + 2 画素
    used: AtomicU32,      // 最後に見えたときの Store::frame。まだ作っていなければ、frame << SLOT | Store::wanted の番号
    face: u16,
    column: u16,
    row: u16,
    level: u8,
    pub width: u8, // 余分を除いた大きさ
    pub height: u8,
}

impl Page {
    fn place(&self) -> Place {
        Place { level: self.level as usize, column: self.column as usize, row: self.row as usize, width: self.width as usize, height: self.height as usize }
    }
}

// 見えているのに、まだ作っていないページ
#[derive(Default)]
struct Want {
    page: AtomicU32, // 番号
    area: AtomicU32, // それを使うはずだった画素の数
}

// 足りないページの、作る値打ち
struct Lack {
    page: usize,
    area: u32,  // もっと細かい段が足りない所も含めた、画素の数
    lack: usize, // 代わりに使っているページとの、段の差
    ease: f32,  // 画素の数の逆数
}

// 面 1 つのページの並び
pub(crate) struct Sheet {
    pub size: (i32, i32), // 一番細かい段での大きさ（小数は SUB ビット）の、1 つ手前
    pub last: (f32, f32), // size を超えない、一番大きい f32
    levels: [(u32, u32); LEVELS], // 段ごとの、最初のページの番号と、横に並ぶ数
}

impl Sheet {
    // width と height は、面の大きさ（m）
    fn new(index: usize, (width, height): (f32, f32), pages: &mut Vec<Page>) -> Sheet {
        let size = |length: f32| ((length * DENSITY * (1 << SUB) as f32) as i32 - 1).max(0);
        let size = (size(width), size(height));
        let levels = core::array::from_fn(|level| {
            let first = pages.len() as u32;
            let count = |size: i32| (size >> level >> SUB) as usize + 1; // 画素の数
            let (width, height) = (count(size.0), count(size.1));
            for row in 0..height.div_ceil(PAGE) {
                for column in 0..width.div_ceil(PAGE) {
                    let left = |size: usize, at: usize| (size - at * PAGE).min(PAGE) as u8;
                    pages.push(Page { pixels: Vec::new(), used: AtomicU32::new(0), face: index as u16, column: column as u16, row: row as u16, level: level as u8, width: left(width, column), height: left(height, row) });
                }
            }
            (first, width.div_ceil(PAGE) as u32)
        });
        // f32 にすると切り上がって、無いページを指すことがある
        let last = |size: i32| if (size as f32) as i64 > size as i64 { (size as f32).next_down() } else { size as f32 };
        Sheet { size, last: (last(size.0), last(size.1)), levels }
    }

    // 段 level の (column, row) のページの番号
    #[inline(always)]
    fn page(&self, level: usize, column: usize, row: usize) -> usize {
        let (first, columns) = self.levels[level];
        first as usize + row * columns as usize + column
    }
}

pub(crate) struct Store {
    pub sheets: Vec<Sheet>, // 面の順。空の絵があれば、その後に dome::FACES の順
    pub faces: usize,       // 空の絵を除いた、面の数
    pages: Vec<Page>,       // sheets の順
    marks: Vec<(usize, Mark)>, // 弾痕と、付いている面の番号
    painter: Painter,
    frame: u32,
    wanted: Vec<Want>,
    count: AtomicUsize,     // wanted の数。WANTED より多ければ、残りは次に回す
    memory: usize,          // ページの大きさの合計
    limit: usize,           // memory がこれを超えたら、古いページを手放す
}

// 今の絵で足りなかったページから、作るものを texels 画素分だけ選ぶ。手間の割に、画面をよく細かくするものから
fn choose(pages: &[Page], sheets: &[Sheet], wanted: &[Want], texels: usize) -> Vec<usize> {
    let mut lacks: Vec<Lack> = wanted.iter().map(|want| {
        let page = want.page.load(Relaxed) as usize;
        Lack { page, area: 1, lack: 0, ease: 1.0 / (pages[page].width as f32 * pages[page].height as f32) }
    }).collect();
    // そのページを使う所は、作る前なら、もっと粗い段でも細かくなる
    for i in 0..lacks.len() {
        let (page, area) = (&pages[lacks[i].page], wanted[i].area.load(Relaxed));
        let (sheet, level) = (&sheets[page.face as usize], page.level as usize);
        loop {
            let up = lacks[i].lack;
            let coarse = &pages[sheet.page(level + up, page.column as usize >> up, page.row as usize >> up)];
            if !coarse.pixels.is_empty() {
                break;
            }
            // 頼まれた数が多すぎて、番号のないページもある
            let slot = coarse.used.load(Relaxed) as usize % WANTED;
            if slot < lacks.len() && core::ptr::eq(&pages[lacks[slot].page], coarse) {
                lacks[slot].area += area;
            }
            lacks[i].lack += 1;
        }
    }
    let (mut picked, mut left) = (Vec::new(), texels);
    while left > 0 {
        let worth = |lack: &Lack| WORTH[lack.lack] * lack.area as f32 * lack.ease;
        let Some(best) = lacks.iter().enumerate().filter(|(_, lack)| lack.lack > 0).max_by(|(_, a), (_, b)| worth(a).total_cmp(&worth(b))).map(|(i, _)| i) else { break };
        let (page, area) = (&pages[lacks[best].page], lacks[best].area);
        picked.push(lacks[best].page);
        left = left.saturating_sub(page.width as usize * page.height as usize);
        // 選んだページで細かくなる所では、その上と下の段のページの値打ちが減る
        for other in &mut lacks {
            let another = &pages[other.page];
            if another.face == page.face {
                let up = another.level as i32 - page.level as i32;
                let (fine, coarse) = if up > 0 { (page, another) } else { (another, page) };
                if up != 0 && fine.column >> up.abs() == coarse.column && fine.row >> up.abs() == coarse.row {
                    if up > 0 {
                        other.area = other.area.saturating_sub(area);
                    } else {
                        other.lack = other.lack.min(-up as usize);
                    }
                }
            }
        }
        lacks[best].lack = 0;
    }
    picked
}

impl Store {
    pub fn new(scene: &Scene, limit: usize, cpu: Cpu) -> Store {
        let mut pages = Vec::new();
        let faces = scene.faces.len();
        let mut sheets: Vec<Sheet> = scene.faces.iter().enumerate().map(|(i, face)| Sheet::new(i, (face.width, face.height), &mut pages)).collect();
        let dome = Dome::open(&scene.dome, LEVELS);
        if dome.is_some() {
            sheets.extend((0..5).map(|side| Sheet::new(faces + side, (SIDE as f32 / DENSITY, tall(side) as f32 / DENSITY), &mut pages)));
        }
        pages.shrink_to_fit(); // 伸ばした余りを返す
        let wanted = (0..WANTED).map(|_| Want::default()).collect();
        let mut store = Store { sheets, faces, pages, marks: Vec::new(), painter: Painter::new(scene), frame: 1, wanted, count: AtomicUsize::new(0), memory: 0, limit };
        for i in 0..store.pages.len() {
            let page = &store.pages[i];
            match (page.face as usize).checked_sub(faces).zip(dome.as_ref()) {
                // 空は、どこを向いても見えるので、最初に全部作って手放さない
                Some((side, dome)) => {
                    let Place { level, column, row, width, height } = page.place();
                    let at = |i: usize, start: usize| (start * PAGE + i) as i32 - 1;
                    let pixels: Vec<u32> = (0..(width + 2) * (height + 2)).map(|i| dome.texel(side, level, at(i % (width + 2), column), at(i / (width + 2), row))).collect();
                    store.limit += pixels.capacity() * 4;
                    store.put(i, pixels);
                }
                None if page.level as usize >= KEPT => {
                    let image = store.painter.page(scene, &scene.faces[page.face as usize], page.place(), cpu);
                    store.put(i, image.pixels);
                }
                None => {}
            }
        }
        store
    }

    // 空の絵があるか
    pub fn dome(&self) -> bool {
        self.sheets.len() > self.faces
    }

    // 新しい絵を描き始める
    pub fn begin(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        *self.count.get_mut() = 0;
    }

    pub fn memory(&self) -> usize {
        self.memory
    }

    // 見えている所が、全部できあがっているか
    pub fn settled(&self) -> bool {
        self.count.load(Relaxed) == 0
    }

    // 段 level の (column, row) のページ。まだ作っていなければ、代わりに使う粗い段のページ、その段の差、足りないページの wanted の番号
    #[inline]
    pub fn find(&self, sheet: &Sheet, level: usize, column: usize, row: usize) -> (&Page, u32, usize) {
        let (mut up, mut lacking) = (0, WANTED);
        loop {
            let index = sheet.page(level + up, column >> up, row >> up);
            let page = &self.pages[index];
            if !page.pixels.is_empty() {
                page.used.store(self.frame, Relaxed);
                return (page, up as u32, lacking);
            }
            let slot = self.want(index);
            if up == 0 {
                lacking = slot;
            }
            up += 1;
        }
    }

    // 足りないページを、作るように頼む
    fn want(&self, index: usize) -> usize {
        let (used, mark) = (&self.pages[index].used, self.frame << SLOT);
        let old = used.load(Relaxed);
        if old & !(WANTED as u32 - 1) == mark {
            return old as usize % WANTED;
        }
        let slot = self.count.fetch_add(1, Relaxed).min(WANTED);
        if let Some(want) = self.wanted.get(slot) {
            used.store(mark | slot as u32, Relaxed);
            want.page.store(index as u32, Relaxed);
            want.area.store(0, Relaxed);
        }
        slot
    }

    // wanted の lacking 番のページを使うはずの所を、area 画素だけ、粗い段で塗った
    #[inline(always)]
    pub fn lacked(&self, lacking: usize, area: usize) {
        if let Some(want) = self.wanted.get(lacking) {
            // 足し算が重なって少し減っても、作る順が変わるだけ
            want.area.store(want.area.load(Relaxed) + area as u32, Relaxed);
        }
    }

    fn put(&mut self, index: usize, pixels: Vec<u32>) {
        self.memory += pixels.capacity() * 4;
        self.memory -= core::mem::replace(&mut self.pages[index].pixels, pixels).capacity() * 4;
    }

    // 面に弾痕を付ける。古いものは、ページを作り直すときに消える
    pub fn mark(&mut self, face: usize, mark: Mark) {
        if self.marks.len() == MARKS {
            self.marks.remove(0);
        }
        self.marks.push((face, mark));
        let first = self.sheets[face].levels[0].0 as usize;
        for page in self.pages[first..].iter_mut().take_while(|page| page.face as usize == face) {
            if !page.pixels.is_empty() {
                let place = page.place();
                let mut image = Level { width: place.width + 2, height: place.height + 2, pixels: core::mem::take(&mut page.pixels) };
                mark.stamp(&mut image, place);
                page.pixels = image.pixels;
            }
        }
    }

    // 見えたのに無かったページを作る。1 枚が遅くならないよう、texels 画素を超えたら残りは次に回す
    pub fn fill(&mut self, scene: &Scene, texels: usize, cpu: Cpu, workers: &impl Workers) {
        let count = (*self.count.get_mut()).min(WANTED);
        let picked = choose(&self.pages, &self.sheets, &self.wanted[..count], texels);
        if picked.is_empty() {
            return;
        }
        let mut made: Vec<(usize, Level)> = picked.into_iter().map(|i| (i, Level::default())).collect();
        workers.each(made.iter_mut().collect(), |(i, image)| {
            let page = &self.pages[*i];
            *image = self.painter.page(scene, &scene.faces[page.face as usize], page.place(), cpu);
            self.marks.iter().filter(|(face, _)| *face == page.face as usize).for_each(|(_, mark)| mark.stamp(image, page.place()));
        });
        for (i, image) in made {
            self.put(i, image.pixels);
            *self.pages[i].used.get_mut() = self.frame;
        }
        if self.memory > self.limit {
            self.drop_old();
        }
    }

    fn drop_old(&mut self) {
        let age = |page: &Page| self.frame.wrapping_sub(page.used.load(Relaxed));
        let mut old: Vec<(u32, usize)> = self.pages.iter().enumerate()
            .filter(|(_, page)| !page.pixels.is_empty() && (page.level as usize) < KEPT && (page.face as usize) < self.faces && age(page) > 0)
            .map(|(i, page)| (age(page), i)).collect();
        old.sort_unstable();
        while self.memory > self.limit / 8 * 7 {
            let Some((_, i)) = old.pop() else { break };
            self.put(i, Vec::new());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    // 4m 四方の面の、段 2 のページ 4 枚を、areas の広さで使いたいときに、作る順（段、横、縦）。段 5 から上はできている
    fn order(areas: [usize; 4], texels: usize) -> Vec<(u8, u16, u16)> {
        let mut pages = Vec::new();
        let sheets = [Sheet::new(0, (4.0, 4.0), &mut pages)];
        pages.iter_mut().filter(|page| page.level as usize >= KEPT).for_each(|page| page.pixels = vec![0]);
        let wants = [(2, 0, 0, areas[0]), (3, 0, 0, 0), (4, 0, 0, 0), (2, 1, 0, areas[1]), (2, 0, 1, areas[2]), (2, 1, 1, areas[3])];
        let wanted: Vec<Want> = wants.iter().enumerate().map(|(slot, &(level, column, row, area))| {
            let page = sheets[0].page(level, column, row);
            pages[page].used = AtomicU32::new(1 << SLOT | slot as u32);
            Want { page: AtomicU32::new(page as u32), area: AtomicU32::new(area as u32) }
        }).collect();
        choose(&pages, &sheets, &wanted, texels).into_iter().map(|i| (pages[i].level, pages[i].column, pages[i].row)).collect()
    }

    #[test]
    fn pages_that_sharpen_much_come_first() {
        // 粗い段の 1 枚で、4 枚分の所がまとめて細かくなる。その後は、広く見えている順
        assert_eq!(order([300, 900, 200, 600], usize::MAX), [(4, 0, 0), (3, 0, 0), (2, 1, 0), (2, 1, 1), (2, 0, 0), (2, 0, 1)]);
        // ほとんど 1 枚の中だけなら、間の段を飛ばして、その 1 枚を細かくする
        assert_eq!(order([300, 5000, 20, 100], usize::MAX)[..2], [(4, 0, 0), (2, 1, 0)]);
    }

    #[test]
    fn budget_limits_the_pages() {
        assert_eq!(order([300, 900, 200, 600], 5000), [(4, 0, 0), (3, 0, 0)]);
        assert_eq!(order([300, 900, 200, 600], 1), [(4, 0, 0)]);
        assert!(order([300, 900, 200, 600], 0).is_empty());
    }
}
