// 面の絵のページ置き場。見えたページを、作れる分だけ作っていく
use crate::dome::{Dome, SIDE, tall};
use crate::scene::Scene;
use crate::simd::Cpu;
use crate::surface::{DENSITY, LEVELS, Level, Mark, PAGE, Painter, Place};
use crate::work::Workers;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ptr::{NonNull, slice_from_raw_parts_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

const KEPT: usize = 5; // この段から上のページは、最初に全部作って手放さない
pub(crate) const SUB: u32 = 15; // 面の絵の上の位置を整数で持つときの、小数のビット数
const MARKS: usize = 256; // 覚えておく弾痕の数
const SLOT: u32 = 12;
const WANTED: usize = 1 << SLOT; // 1 枚の間に覚えておく、足りないページの数
// 模様が、本当の細かさより何段か粗く見えている所を、本当の細かさにする値打ち。ひどくぼやけた所を、少しずつでも先に直す
const WORTH: [f32; LEVELS] = [0.0, 1.0, 1.6, 2.0, 2.3, 2.5, 2.6, 2.7];

// 面の絵の 1 ページ。見えたときに作り、しばらく見えなければ手放す。大きいマップでは数十万になるので、16 byte に詰めて持つ
pub(crate) struct Page {
    pixels: Option<NonNull<u32>>, // len 画素の Box。まだ作っていなければ None
    used: AtomicU32, // 最後に見えたときの Store::frame。まだ作っていなければ、frame << SLOT | Store::wanted の番号
    face: u16,
    pub width: u8, // 余分を除いた大きさ
    pub height: u8,
}

// pixels は、このページだけの持ち物
unsafe impl Send for Page {}
unsafe impl Sync for Page {}

impl Page {
    fn len(&self) -> usize {
        (self.width as usize + 2) * (self.height as usize + 2)
    }

    // 1 行は width + 2 画素。まだ作っていなければ空
    #[inline(always)]
    pub fn pixels(&self) -> &[u32] {
        self.pixels.map_or(&[], |first| unsafe { core::slice::from_raw_parts(first.as_ptr(), self.len()) })
    }

    // 絵を入れて、前の絵を返す。なければ、どちらも空
    fn swap(&mut self, pixels: Vec<u32>) -> Vec<u32> {
        assert!(pixels.is_empty() || pixels.len() == self.len());
        let new = (!pixels.is_empty()).then(|| NonNull::from(Box::leak(pixels.into_boxed_slice())).cast());
        core::mem::replace(&mut self.pixels, new).map_or(Vec::new(), |first| unsafe { Box::from_raw(slice_from_raw_parts_mut(first.as_ptr(), self.len())) }.into_vec())
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.swap(Vec::new());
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
    place: Place,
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
    // 面の大きさ（m）から、一番細かい段の端の位置
    fn size((width, height): (f32, f32)) -> (i32, i32) {
        let size = |length: f32| ((length * DENSITY * (1 << SUB) as f32) as i32 - 1).max(0);
        (size(width), size(height))
    }

    // 段 level の、横と縦の画素の数
    fn texels(size: (i32, i32), level: usize) -> (usize, usize) {
        let count = |size: i32| (size >> level >> SUB) as usize + 1;
        (count(size.0), count(size.1))
    }

    // face は、面の大きさ（m）
    fn new(index: usize, face: (f32, f32), pages: &mut Vec<Page>) -> Sheet {
        let size = Sheet::size(face);
        let levels = core::array::from_fn(|level| {
            let first = pages.len() as u32;
            let (width, height) = Sheet::texels(size, level);
            for row in 0..height.div_ceil(PAGE) {
                for column in 0..width.div_ceil(PAGE) {
                    let left = |size: usize, at: usize| (size - at * PAGE).min(PAGE) as u8;
                    pages.push(Page { pixels: None, used: AtomicU32::new(0), face: index as u16, width: left(width, column), height: left(height, row) });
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

    // この面の index 番のページの、段と場所
    fn place(&self, index: usize, page: &Page) -> Place {
        let level = self.levels.iter().rposition(|(first, _)| *first as usize <= index).unwrap_or(0);
        let (first, columns) = self.levels[level];
        let at = index - first as usize;
        Place { level, column: at % columns as usize, row: at / columns as usize, width: page.width as usize, height: page.height as usize }
    }
}

fn place(pages: &[Page], sheets: &[Sheet], index: usize) -> Place {
    sheets[pages[index].face as usize].place(index, &pages[index])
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
        Lack { page, place: place(pages, sheets, page), area: 1, lack: 0, ease: 1.0 / (pages[page].width as f32 * pages[page].height as f32) }
    }).collect();
    // そのページを使う所は、作る前なら、もっと粗い段でも細かくなる
    for i in 0..lacks.len() {
        let (page, area) = (lacks[i].place, wanted[i].area.load(Relaxed));
        let sheet = &sheets[pages[lacks[i].page].face as usize];
        loop {
            let up = lacks[i].lack;
            let coarse = &pages[sheet.page(page.level + up, page.column >> up, page.row >> up)];
            if coarse.pixels.is_some() {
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
        let (page, face, area) = (lacks[best].place, pages[lacks[best].page].face, lacks[best].area);
        picked.push(lacks[best].page);
        left = left.saturating_sub(page.width * page.height);
        // 選んだページで細かくなる所では、その上と下の段のページの値打ちが減る
        for other in &mut lacks {
            let another = other.place;
            if pages[other.page].face == face {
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
        let dome = Dome::open(&scene.dome, LEVELS);
        let faces = scene.faces.len();
        let mut sizes: Vec<(f32, f32)> = scene.faces.iter().map(|face| (face.width, face.height)).collect();
        if dome.is_some() {
            sizes.extend((0..5).map(|side| (SIDE as f32 / DENSITY, tall(side) as f32 / DENSITY)));
        }
        // 数えてから置き場を取る。足りなくなるたびに広げると、広げる間は倍のメモリを使う
        let total = sizes.iter().flat_map(|size| (0..LEVELS).map(|level| Sheet::texels(Sheet::size(*size), level))).map(|(width, height)| width.div_ceil(PAGE) * height.div_ceil(PAGE)).sum();
        let mut pages = Vec::with_capacity(total);
        let sheets: Vec<Sheet> = sizes.iter().enumerate().map(|(i, size)| Sheet::new(i, *size, &mut pages)).collect();
        let wanted = (0..WANTED).map(|_| Want::default()).collect();
        let mut store = Store { sheets, faces, pages, marks: Vec::new(), painter: Painter::new(scene), frame: 1, wanted, count: AtomicUsize::new(0), memory: 0, limit };
        for i in 0..store.pages.len() {
            let (face, place) = (store.pages[i].face as usize, place(&store.pages, &store.sheets, i));
            match face.checked_sub(faces).zip(dome.as_ref()) {
                // 空は、どこを向いても見えるので、最初に全部作って手放さない
                Some((side, dome)) => {
                    let Place { level, column, row, width, height } = place;
                    let at = |i: usize, start: usize| (start * PAGE + i) as i32 - 1;
                    let pixels: Vec<u32> = (0..(width + 2) * (height + 2)).map(|i| dome.texel(side, level, at(i % (width + 2), column), at(i / (width + 2), row))).collect();
                    store.limit += pixels.len() * 4;
                    store.put(i, pixels);
                }
                None if place.level >= KEPT => {
                    let image = store.painter.page(scene, &scene.faces[face], place, cpu);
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
            if page.pixels.is_some() {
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
        self.memory += pixels.len() * 4;
        self.memory -= self.pages[index].swap(pixels).len() * 4;
    }

    // 面に弾痕を付ける。古いものは、ページを作り直すときに消える
    pub fn mark(&mut self, face: usize, mark: Mark) {
        if self.marks.len() == MARKS {
            self.marks.remove(0);
        }
        self.marks.push((face, mark));
        let sheet = &self.sheets[face];
        let first = sheet.levels[0].0 as usize;
        for (i, page) in self.pages[first..].iter_mut().enumerate().take_while(|(_, page)| page.face as usize == face).filter(|(_, page)| page.pixels.is_some()) {
            let place = sheet.place(first + i, page);
            let mut image = Level { width: place.width + 2, height: place.height + 2, pixels: page.swap(Vec::new()) };
            mark.stamp(&mut image, place);
            page.swap(image.pixels);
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
            let (face, place) = (self.pages[*i].face as usize, place(&self.pages, &self.sheets, *i));
            *image = self.painter.page(scene, &scene.faces[face], place, cpu);
            self.marks.iter().filter(|(marked, _)| *marked == face).for_each(|(_, mark)| mark.stamp(image, place));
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
            .filter(|(i, page)| page.pixels.is_some() && (page.face as usize) < self.faces && (self.sheets[page.face as usize].levels[KEPT].0 as usize) > *i && age(page) > 0)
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
        let kept = sheets[0].levels[KEPT].0 as usize;
        pages[kept..].iter_mut().for_each(|page| drop(page.swap(vec![0; page.len()])));
        let wants = [(2, 0, 0, areas[0]), (3, 0, 0, 0), (4, 0, 0, 0), (2, 1, 0, areas[1]), (2, 0, 1, areas[2]), (2, 1, 1, areas[3])];
        let wanted: Vec<Want> = wants.iter().enumerate().map(|(slot, &(level, column, row, area))| {
            let page = sheets[0].page(level, column, row);
            pages[page].used = AtomicU32::new(1 << SLOT | slot as u32);
            Want { page: AtomicU32::new(page as u32), area: AtomicU32::new(area as u32) }
        }).collect();
        choose(&pages, &sheets, &wanted, texels).into_iter().map(|i| place(&pages, &sheets, i)).map(|p| (p.level as u8, p.column as u16, p.row as u16)).collect()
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
