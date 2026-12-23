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
const WANTED: usize = 4096; // 1 枚の間に覚えておく、足りないページの数

// 面の絵の 1 ページ。見えたときに作り、しばらく見えなければ手放す。大きいマップでは 10 万を超えるので、詰めて持つ
pub(crate) struct Page {
    pub pixels: Vec<u32>, // まだ作っていなければ空。1 行は width + 2 画素
    used: AtomicU32,      // 最後に見えたときの Store::frame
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
}

pub(crate) struct Store {
    pub sheets: Vec<Sheet>, // 面の順。空の絵があれば、その後に dome::FACES の順
    pub faces: usize,       // 空の絵を除いた、面の数
    pages: Vec<Page>,       // sheets の順
    marks: Vec<(usize, Mark)>, // 弾痕と、付いている面の番号
    painter: Painter,
    frame: u32,
    wanted: Vec<AtomicU32>, // 見えているのに、まだ作っていないページの番号
    count: AtomicUsize,     // その数。wanted より多ければ、残りは次に回す
    memory: usize,          // ページの大きさの合計
    limit: usize,           // memory がこれを超えたら、古いページを手放す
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
        let wanted = (0..WANTED).map(|_| AtomicU32::new(0)).collect();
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

    // 段 level の (column, row) のページ。まだ作っていなければ、代わりに使う粗い段のページと、その段の差
    #[inline]
    pub fn find(&self, sheet: &Sheet, level: usize, column: i32, row: i32) -> (&Page, u32) {
        let mut up = 0;
        loop {
            let (first, columns) = sheet.levels[level + up as usize];
            let index = first as usize + (row >> up) as usize * columns as usize + (column >> up) as usize;
            let page = &self.pages[index];
            if !page.pixels.is_empty() {
                page.used.store(self.frame, Relaxed);
                return (page, up);
            }
            if page.used.swap(self.frame, Relaxed) != self.frame && let Some(slot) = self.wanted.get(self.count.fetch_add(1, Relaxed)) {
                slot.store(index as u32, Relaxed);
            }
            up += 1;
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

    // 見えたのに無かったページを、粗いものから作る。1 枚が遅くならないよう、texels 画素を超えたら残りは次に回す
    pub fn fill(&mut self, scene: &Scene, texels: usize, cpu: Cpu, workers: &impl Workers) {
        let count = (*self.count.get_mut()).min(self.wanted.len());
        if count == 0 {
            return;
        }
        let mut wanted: Vec<usize> = self.wanted[..count].iter().map(|index| index.load(Relaxed) as usize).collect();
        wanted.sort_unstable_by_key(|i| (LEVELS - self.pages[*i].level as usize, *i));
        let mut left = texels;
        let count = wanted.iter().take_while(|i| {
            let more = left > 0;
            left = left.saturating_sub(self.pages[**i].width as usize * self.pages[**i].height as usize);
            more
        }).count();
        let mut made: Vec<(usize, Level)> = wanted[..count].iter().map(|i| (*i, Level::default())).collect();
        workers.each(made.iter_mut().collect(), |(i, image)| {
            let page = &self.pages[*i];
            *image = self.painter.page(scene, &scene.faces[page.face as usize], page.place(), cpu);
            self.marks.iter().filter(|(face, _)| *face == page.face as usize).for_each(|(_, mark)| mark.stamp(image, page.place()));
        });
        made.into_iter().for_each(|(i, image)| self.put(i, image.pixels));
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
