// マップを描く。行ごとに「どの面が見えるか」の区間を求めてから塗るので、隠れる画素は塗らない
use crate::light::pack;
use crate::math::{Camera, Vec3, small};
use crate::model::{Batch, Bone, Glow, Mesh};
use crate::objects::{Held, Panel, Sums, Tint};
use crate::scene::{Face, Scene};
use crate::simd::{Cpu, Walk, mix};
use crate::surface::{DENSITY, LEVELS, Level, Mark, PAGE, PAGE_BITS, Painter, Place};
use crate::work::{BAND, Workers};
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

pub const HALF_WIDTH: f32 = 1.2572; // 横の視野の半分の tan。横は画面の比に関係なく 103 度

// 縦の視野の半分の tan
pub fn half_height(width: usize, height: usize) -> f32 {
    HALF_WIDTH * height as f32 / width.max(1) as f32
}
pub(crate) const NEAR: f32 = 0.05;
pub(crate) const DEPTH: f32 = (1u32 << 26) as f32; // 奥行きの表は、1/z をこの倍にした整数
const STEP: usize = 16; // 奥行きの割り算をする間隔（画素）

#[derive(Clone, Copy)]
pub(crate) struct Span {
    pub from: u16,
    pub to: u16,
    pub face: u16,
}

// 画面の上で直線的に変わる値: x * x + y * y + at
#[derive(Clone, Copy, Default)]
pub(crate) struct Linear {
    x: f32,
    y: f32,
    at: f32,
}

impl Linear {
    pub fn row(self, y: usize) -> (f32, f32) { (self.at + self.y * (small(y) + 0.5) + self.x * 0.5, self.x) }
}

// 面の、画面の上での 1/z と s/z と t/z
#[derive(Clone, Copy, Default)]
pub(crate) struct Setup {
    pub w: Linear,
    s: Linear,
    t: Linear,
}

// 面のふち（画面の座標）
struct Edge {
    from: (f32, f32),
    to: (f32, f32),
    face: u16,
}

pub(crate) const SKY: u16 = 0x7FFF;
const KEPT: usize = 4; // この段から上のページは、最初に全部作って手放さない
const MARKS: usize = 256; // 覚えておく弾痕の数
const ONE: i32 = 1 << 16; // 固定小数の 1 画素
pub(crate) const DONE: u16 = 0x8000; // smooth で混ぜ終えた画素の印

// 面の絵の 1 ページ。見えたときに作り、しばらく見えなければ手放す
struct Page {
    face: u16,
    place: Place,
    used: AtomicU32, // 最後に見えたときの Renderer::frame
    image: Level,    // まだ作っていなければ空
}

// 面 1 つのページの並び
struct Sheet {
    size: (i32, i32), // 一番細かい段での大きさ（固定小数）の、1 つ手前
    levels: [(u32, u32); LEVELS], // 段ごとの、最初のページの番号と、横に並ぶ数
    missing: AtomicBool, // 見えているのに、まだ作っていないページがある
}

// ゲームとオープニングが共用する描画命令。OS 版では従来の Renderer に静的に解決する。
pub trait Draw {
    fn layered_cloth(&self) -> bool { false }
    fn begin(&mut self, scene: &Scene, camera: &Camera, zoom: f32, workers: &impl Workers);
    fn settled(&self) -> bool { true }
    fn quality(&mut self, _filter: bool, _fine: bool, _glow: bool) {}
    fn grade(&mut self, _grade: crate::post::Grade) {}
    fn mark(&mut self, face: usize, mark: Mark);
    fn size_at(&self, camera: &Camera, p: Vec3, size: f32) -> Option<f32>;
    fn mesh(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow);
    fn bent(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow, shape: Option<(&dyn Fn(Vec3) -> Vec3, f32)>);
    fn meshes(&mut self, workers: &impl Workers);
    fn hidden(&self, camera: &Camera, min: Vec3, max: Vec3) -> bool;
    fn panel(&mut self, camera: &Camera, panel: &Panel);
    fn disc(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, light: bool);
    fn smoke(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, age: f32, workers: &impl Workers);
    fn streak(&mut self, camera: &Camera, from: Vec3, to: Vec3, width: f32, color: Vec3);
    fn flash(&mut self, at: (f32, f32), size: f32, turn: f32, power: f32);
    fn held(&mut self, gun: &Held, shift: (f32, f32), zoom: f32, tint: Tint, turn: u8);
}

impl Draw for Renderer {
    fn begin(&mut self, scene: &Scene, camera: &Camera, zoom: f32, workers: &impl Workers) {
        self.half = half_height(self.width, self.height) / zoom;
        self.draw(scene, camera, workers);
    }
    fn settled(&self) -> bool { Renderer::settled(self) }
    fn mark(&mut self, face: usize, mark: Mark) { Renderer::mark(self, face, mark) }
    fn size_at(&self, camera: &Camera, p: Vec3, size: f32) -> Option<f32> { Renderer::size_at(self, camera, p, size) }
    fn mesh(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow) { Renderer::mesh(self, camera, mesh, bone, colors, glow) }
    fn bent(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow, shape: Option<(&dyn Fn(Vec3) -> Vec3, f32)>) { Renderer::bent(self, camera, mesh, bone, colors, glow, shape) }
    fn meshes(&mut self, workers: &impl Workers) { Renderer::meshes(self, workers) }
    fn hidden(&self, camera: &Camera, min: Vec3, max: Vec3) -> bool { Renderer::hidden(self, camera, min, max) }
    fn panel(&mut self, camera: &Camera, panel: &Panel) { Renderer::panel(self, camera, panel) }
    fn disc(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, light: bool) { Renderer::disc(self, camera, at, radius, color, cover, light) }
    fn smoke(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, age: f32, workers: &impl Workers) { Renderer::smoke(self, camera, at, radius, color, cover, age, workers) }
    fn streak(&mut self, camera: &Camera, from: Vec3, to: Vec3, width: f32, color: Vec3) { Renderer::streak(self, camera, from, to, width, color) }
    fn flash(&mut self, at: (f32, f32), size: f32, turn: f32, power: f32) { Renderer::flash(self, at, size, turn, power) }
    fn held(&mut self, gun: &Held, shift: (f32, f32), zoom: f32, tint: Tint, turn: u8) { Renderer::held(self, gun, shift, zoom, tint, turn) }
}

pub struct Renderer {
    pub width: usize,
    pub height: usize,
    pub cpu: Cpu,
    pub filter: bool, // 模様を、周りの 4 点を混ぜて塗る。外すと一番近い 1 点で塗る
    pub sharp: bool,  // 近くの人物がある帯を、縦横 2 倍で塗る
    pub all: bool, // 見える面の一覧を使わずに、全部の面を調べる
    pub half: f32, // 縦の視野の半分の tan
    edges: Vec<Edge>,
    pub(crate) owners: Vec<u16>, // 画素ごとの、見えている面の番号
    pub(crate) depth: Vec<u32>, // 画素ごとの 1/z の DEPTH 倍。deep の立っている行だけ正しい
    pub(crate) deep: Vec<bool>,
    pub(crate) sums: Sums,
    pub(crate) batch: Batch,
    marks: Vec<(usize, Mark)>, // 弾痕と、付いている面の番号
    painter: Painter,
    pages: Vec<Page>,
    sheets: Vec<Sheet>,
    frame: u32,
    missing: AtomicBool, // 見えているのに、まだ作っていないページがある
    memory: usize,       // ページの大きさの合計
    limit: usize,        // memory がこれを超えたら、古いページを手放す
    pub(crate) setups: Vec<Setup>,
    pub(crate) rows: Vec<Vec<Span>>,
    spare: Vec<Span>,
    left: Vec<i64>, // 足している面の、行ごとの左右の端（65536 倍）
    right: Vec<i64>,
    pub pixels: Vec<u32>, // 0x00RRGGBB（light::encode した値）
    balls: Vec<(Vec3, f32)>, // 面を包む球
    groups: Vec<Group>,
    grouped: Vec<u16>,       // 面の番号を、まとまりごとに並べたもの
    seen: Vec<u32>,          // 前の絵で見えていた面（面 1 つが 1 ビット）
    tiles: Vec<u32>,         // TILE 画素四方ごとの、一番奥の 1/z（ビットのまま）。空が見えていれば 0
    lens: Lens,
    points: (Vec<Vec3>, Vec<Vec3>), // add で使い回す
}

const TILE: usize = 16;
const ROOM: f32 = 4.0; // 面をまとめる升の一辺（m）

// 近くの面のまとまりと、それを包む球
struct Group {
    middle: Vec3,
    reach: f32,
    from: usize, // Renderer::grouped の中の範囲
    to: usize,
}

// 画面の端の向き
#[derive(Clone, Copy, Default)]
struct Lens {
    wide: f32, // 横の視野の半分の tan
    tall: f32,
    wide_length: f32, // (1, wide) の長さ
    tall_length: f32,
    scale: f32, // 1 / pitch
}

// 点を包む球
fn ball(points: impl Iterator<Item = Vec3> + Clone) -> (Vec3, f32) {
    let (mut low, mut high) = (crate::math::v3(f32::MAX, f32::MAX, f32::MAX), crate::math::v3(f32::MIN, f32::MIN, f32::MIN));
    for p in points.clone() {
        low = crate::math::v3(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
        high = crate::math::v3(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
    }
    let middle = (low + high) * 0.5;
    (middle, points.map(|p| (p - middle).length()).fold(0.0, f32::max))
}

// 面を、球の中心がある升ごとにまとめる。大きい面は 1 つずつ
fn group(scene: &Scene, balls: &[(Vec3, f32)]) -> (Vec<Group>, Vec<u16>) {
    let room = |i: usize| {
        let (middle, reach) = balls[i];
        let cell = |v: f32| crate::math::floor(v / ROOM) as i32;
        if reach > ROOM { (1, i as i32, 0, 0) } else { (0, cell(middle.x), cell(middle.y), cell(middle.z)) }
    };
    let mut order: Vec<usize> = (0..scene.faces.len()).collect();
    order.sort_by_key(|i| room(*i));
    let mut groups = Vec::new();
    for part in order.chunk_by(|a, b| room(*a) == room(*b)) {
        let (middle, reach) = ball(part.iter().flat_map(|i| scene.faces[*i].points.iter().copied()));
        let from = groups.last().map_or(0, |group: &Group| group.to);
        groups.push(Group { middle, reach, from, to: from + part.len() });
    }
    (groups, order.into_iter().map(|i| i as u16).collect())
}

impl Renderer {
    // limit は、面の絵に使うメモリの目安（byte）
    pub fn new(scene: &Scene, width: usize, height: usize, limit: usize) -> Renderer {
        let mut pages = Vec::new();
        let sheets = scene.faces.iter().enumerate().map(|(i, face)| Sheet::new(i, face, &mut pages)).collect();
        pages.shrink_to_fit(); // 伸ばした余りを返す
        let balls: Vec<(Vec3, f32)> = scene.faces.iter().map(|face| ball(face.points.iter().copied())).collect();
        let (groups, grouped) = group(scene, &balls);
        let mut renderer = Renderer {
            width: 0,
            height: 0,
            cpu: Cpu::detect(),
            filter: true,
            sharp: true,
            all: false,
            half: 0.0,
            edges: Vec::with_capacity(1024),
            owners: Vec::new(),
            depth: Vec::new(),
            deep: Vec::new(),
            sums: Sums::new(),
            batch: Batch::default(),
            marks: Vec::new(),
            painter: Painter::new(scene),
            pages,
            sheets,
            frame: 1,
            missing: AtomicBool::new(false),
            memory: 0,
            limit,
            setups: vec![Setup::default(); scene.faces.len()],
            rows: Vec::new(),
            spare: Vec::with_capacity(64),
            left: Vec::new(),
            right: Vec::new(),
            pixels: Vec::new(),
            balls,
            groups,
            grouped,
            seen: vec![0; scene.faces.len().div_ceil(32)],
            tiles: Vec::new(),
            lens: Lens::default(),
            points: (Vec::with_capacity(32), Vec::with_capacity(32)),
        };
        for i in 0..renderer.pages.len() {
            let page = &renderer.pages[i];
            if page.place.level >= KEPT {
                let image = renderer.painter.page(scene, &scene.faces[page.face as usize], page.place);
                renderer.put(i, image);
            }
        }
        renderer.resize(width, height);
        renderer
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        (self.width, self.height) = (width, height);
        self.half = half_height(width, height);
        self.owners.resize(width * height, SKY);
        self.depth.resize(width * height, 0);
        self.deep.resize(height, false);
        self.pixels.resize(width * height, 0);
        self.left.resize(height, 0);
        self.right.resize(height, 0);
        self.rows.resize_with(height, || Vec::with_capacity(64));
        self.tiles.resize(width.div_ceil(TILE) * height.div_ceil(TILE), 0);
        self.seen.fill(0);
    }

    // 画面の中心から見た 1 画素あたりの傾き
    pub(crate) fn pitch(&self) -> f32 {
        self.half * 2.0 / self.height as f32
    }

    // 画素ごとの、見えている面の番号
    pub fn owners(&self) -> &[u16] {
        &self.owners
    }

    pub fn memory(&self) -> usize {
        self.memory
    }

    // 見えている所が、全部できあがっているか
    pub fn settled(&self) -> bool {
        !self.missing.load(Relaxed)
    }

    fn put(&mut self, index: usize, image: Level) {
        self.memory += image.pixels.len() * 4;
        self.memory -= core::mem::replace(&mut self.pages[index].image, image).pixels.len() * 4;
    }

    // 面に弾痕を付ける。古いものは、ページを作り直すときに消える
    pub fn mark(&mut self, face: usize, mark: Mark) {
        if self.marks.len() == MARKS {
            self.marks.remove(0);
        }
        self.marks.push((face, mark));
        let first = self.sheets[face].levels[0].0 as usize;
        for page in self.pages[first..].iter_mut().take_while(|page| page.face as usize == face) {
            if !page.image.pixels.is_empty() {
                mark.stamp(&mut page.image, page.place);
            }
        }
    }

    // 見えたのに無かったページを、粗いものから作る。1 枚が遅くならないよう、残りは次に回す
    fn fill(&mut self, scene: &Scene, workers: &impl Workers) {
        // ページは面の順に並んでいる。足りない面のページだけ調べる
        let ends = self.sheets.iter().skip(1).map(|sheet| sheet.levels[0].0 as usize).chain([self.pages.len()]);
        let lacking = self.sheets.iter().zip(ends).filter(|(sheet, _)| sheet.missing.swap(false, Relaxed));
        let mut wanted: Vec<usize> = lacking.flat_map(|(sheet, end)| sheet.levels[0].0 as usize..end).filter(|i| {
            let page = &self.pages[*i];
            page.image.pixels.is_empty() && page.used.load(Relaxed) == self.frame
        }).collect();
        wanted.sort_by_key(|i| LEVELS - self.pages[*i].place.level);
        let mut left = self.width * self.height / 2;
        let count = wanted.iter().take_while(|i| {
            let more = left > 0;
            left = left.saturating_sub(self.pages[**i].place.width * self.pages[**i].place.height);
            more
        }).count();
        let mut made: Vec<(usize, Level)> = wanted[..count].iter().map(|i| (*i, Level::default())).collect();
        workers.each(made.iter_mut().collect(), |(i, image)| {
            let page = &self.pages[*i];
            *image = self.painter.page(scene, &scene.faces[page.face as usize], page.place);
            self.marks.iter().filter(|(face, _)| *face == page.face as usize).for_each(|(_, mark)| mark.stamp(image, page.place));
        });
        made.into_iter().for_each(|(i, image)| self.put(i, image));
        if self.memory > self.limit {
            self.drop_old();
        }
    }

    fn drop_old(&mut self) {
        let age = |page: &Page| self.frame.wrapping_sub(page.used.load(Relaxed));
        let mut old: Vec<(u32, usize)> = self.pages.iter().enumerate()
            .filter(|(_, page)| !page.image.pixels.is_empty() && page.place.level < KEPT && age(page) > 0)
            .map(|(i, page)| (age(page), i)).collect();
        old.sort_unstable();
        while self.memory > self.limit / 8 * 7 {
            let Some((_, i)) = old.pop() else { break };
            self.put(i, Level::default());
        }
    }

    pub fn draw(&mut self, scene: &Scene, camera: &Camera, workers: &impl Workers) {
        self.deep.fill(false);
        self.frame = self.frame.wrapping_add(1);
        self.missing.store(false, Relaxed);
        self.spans(scene, camera);
        let mut pixels = core::mem::take(&mut self.pixels);
        let mut owners = core::mem::take(&mut self.owners);
        let size = self.width * BAND;
        workers.each(pixels.chunks_mut(size).zip(owners.chunks_mut(size)).enumerate().collect(), |(band, (pixels, owners))| {
            for (i, (line, owners)) in pixels.chunks_mut(self.width).zip(owners.chunks_mut(self.width)).enumerate() {
                self.paint(band * BAND + i, line, owners, scene, camera);
            }
        });
        (self.pixels, self.owners) = (pixels, owners);
        if !self.settled() {
            self.fill(scene, workers);
        }
    }

    // camera から見えている面の印を、bits（面 1 つが 1 ビット）に足す。絵は描かない
    pub fn seen(&mut self, scene: &Scene, camera: &Camera, bits: &mut [u32]) {
        self.spans(scene, camera);
        for span in self.rows.iter().flatten() {
            bits[span.face as usize / 32] |= 1 << (span.face % 32);
        }
    }

    // 行ごとの、見えている面の区間を求める。
    // 前の絵で見えていた面を先に足し、その奥に隠れる面は、形を調べずに捨てる
    fn spans(&mut self, scene: &Scene, camera: &Camera) {
        self.rows.iter_mut().for_each(Vec::clear);
        self.edges.clear();
        let (pitch, wide, tall) = (self.pitch(), self.pitch() * self.width as f32 * 0.5, self.pitch() * self.height as f32 * 0.5);
        self.lens = Lens { wide, tall, wide_length: libm::sqrtf(1.0 + wide * wide), tall_length: libm::sqrtf(1.0 + tall * tall), scale: 1.0 / pitch };
        // 見える面の一覧があれば、その中の面だけ調べる
        let listed = scene.visible(camera.eye).filter(|_| !self.all);
        let mut seen = core::mem::take(&mut self.seen);
        for (i, word) in seen.iter().enumerate() {
            let mut bits = *word & listed.map_or(!0, |words| words[i]);
            while bits != 0 {
                let index = i * 32 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                self.add(index, &scene.faces[index], camera);
            }
        }
        self.cover();
        let (groups, grouped) = (core::mem::take(&mut self.groups), core::mem::take(&mut self.grouped));
        for group in &groups {
            if self.gone(camera, group.middle, group.reach) {
                continue;
            }
            for index in grouped[group.from..group.to].iter().map(|index| *index as usize) {
                let face = &scene.faces[index];
                let bit = |words: &[u32]| words[index / 32] >> (index % 32) & 1 != 0;
                if bit(&seen) || listed.is_some_and(|words| !bit(words)) || face.normal.dot(camera.eye) - face.distance <= 1e-4 {
                    continue;
                }
                let (middle, reach) = self.balls[index];
                if !self.gone(camera, middle, reach) {
                    self.add(index, face, camera);
                }
            }
        }
        (self.groups, self.grouped) = (groups, grouped);
        seen.fill(0);
        for span in self.rows.iter().flatten() {
            seen[span.face as usize / 32] |= 1 << (span.face % 32);
        }
        self.seen = seen;
    }

    // 今ある区間から、升ごとの一番奥の 1/z を求める
    fn cover(&mut self) {
        let across = self.width.div_ceil(TILE);
        self.tiles.fill(u32::MAX);
        for (y, row) in self.rows.iter().enumerate() {
            let tiles = &mut self.tiles[y / TILE * across..][..across];
            let mut x = 0;
            let gap = |tiles: &mut [u32], from: usize, to: usize| {
                if from < to {
                    tiles[from / TILE..=(to - 1) / TILE].fill(0);
                }
            };
            for span in row {
                let (from, to) = (span.from as usize, span.to as usize);
                gap(tiles, x, from);
                x = to;
                let (at, step) = self.setups[span.face as usize].w.row(y);
                // 奥行きは区間の中で直線的に変わるので、端のどちらかが一番奥。長い区間は分けて調べる
                let mut a = from;
                let mut wa = at + step * small(a);
                while a < to {
                    let b = ((a / (TILE * 4) + 1) * (TILE * 4)).min(to);
                    let wb = at + step * small(b - 1);
                    // 0 以上の小数の大小は、ビットのままで比べられる
                    let far = if (wa.to_bits() | wb.to_bits()) >> 31 != 0 { 0 } else { wa.to_bits().min(wb.to_bits()) };
                    tiles[a / TILE..=(b - 1) / TILE].iter_mut().for_each(|tile| *tile = (*tile).min(far));
                    (a, wa) = (b, wb + step);
                }
            }
            gap(tiles, x, self.width);
        }
    }

    // middle を中心とする半径 reach の球が、画面の外にあるか、今ある区間に全部隠れているか
    fn gone(&self, camera: &Camera, middle: Vec3, reach: f32) -> bool {
        let Lens { wide, tall, wide_length, tall_length, scale } = self.lens;
        let p = middle - camera.eye;
        let (x, y, z) = (p.dot(camera.right), p.dot(camera.up), p.dot(camera.forward));
        if z + reach < NEAR || z * wide - libm::fabsf(x) < -reach * wide_length || z * tall - libm::fabsf(y) < -reach * tall_length {
            return true;
        }
        let near = z - reach;
        if near < NEAR {
            return false;
        }
        // 球の中の点は、奥行きが near から z + reach、横が x ± reach の中にある
        let (close, far) = (scale / near, scale / (z + reach));
        let range = |at: f32, half: f32, size: usize| {
            let (low, high) = (at - reach, at + reach);
            let (low, high) = ((low * close).min(low * far) + half, (high * close).max(high * far) + half);
            ((low.max(0.0) as usize).min(size - 1) / TILE, (high.max(0.0) as usize).min(size - 1) / TILE)
        };
        let (left, right) = range(x, self.width as f32 * 0.5, self.width);
        let (top, bottom) = range(-y, self.height as f32 * 0.5, self.height);
        let depth = (1.001 / near).to_bits();
        let across = self.width.div_ceil(TILE);
        (top..=bottom).all(|row| self.tiles[row * across + left..=row * across + right].iter().all(|tile| depth < *tile))
    }

    // 面の見える範囲を、行ごとの区間に足す
    fn add(&mut self, index: usize, face: &Face, camera: &Camera) {
        let height = face.normal.dot(camera.eye) - face.distance;
        if height <= 1e-4 {
            return;
        }
        // 面を包む球から、画面の端までの距離（内側が正）。外にあれば捨て、端に掛からなければ切らない
        let Lens { wide, tall, wide_length, tall_length, .. } = self.lens;
        let (middle, reach) = self.balls[index];
        let p = middle - camera.eye;
        let (x, y, z) = (p.dot(camera.right), p.dot(camera.up), p.dot(camera.forward));
        let inside = [z - NEAR, (z * wide - x) / wide_length, (z * wide + x) / wide_length, (z * tall - y) / tall_length, (z * tall + y) / tall_length];
        if inside.iter().any(|far| *far < -reach) {
            return;
        }
        let (mut points, mut clipped) = core::mem::take(&mut self.points);
        points.clear();
        points.extend(face.points.iter().map(|p| {
            let p = *p - camera.eye;
            crate::math::v3(p.dot(camera.right), p.dot(camera.up), p.dot(camera.forward))
        }));
        for (side, _) in inside.iter().enumerate().filter(|(_, far)| **far < reach * 1.01 + 1e-3) {
            clip(&points, &mut clipped, |p| match side {
                0 => p.z - NEAR,
                1 => p.z * wide - p.x,
                2 => p.z * wide + p.x,
                3 => p.z * tall - p.y,
                _ => p.z * tall + p.y,
            });
            core::mem::swap(&mut points, &mut clipped);
            if points.len() < 3 {
                break;
            }
        }
        if points.len() >= 3 {
            self.outline(index, face, camera, height, &mut points);
        }
        self.points = (points, clipped);
    }

    // 画面の中に切った面の形から、区間を足す
    fn outline(&mut self, index: usize, face: &Face, camera: &Camera, height: f32, points: &mut [Vec3]) {
        let scale = 1.0 / self.pitch();
        let on_screen = |p: Vec3| (self.width as f32 * 0.5 + p.x / p.z * scale, self.height as f32 * 0.5 - p.y / p.z * scale);
        let (mut high, mut low) = (f32::MAX, f32::MIN);
        points.iter_mut().for_each(|p| {
            (p.x, p.y) = on_screen(*p);
            (high, low) = (high.min(p.y), low.max(p.y));
        });
        let (top, bottom) = (first(high, self.height), first(low, self.height));
        self.left[top..bottom.max(top)].fill(i64::MAX);
        self.right[top..bottom.max(top)].fill(i64::MIN);
        let mut from = points[points.len() - 1];
        for &to in points.iter() {
            let (a, b) = if from.y <= to.y { (from, to) } else { (to, from) };
            from = to;
            self.edges.push(Edge { from: (a.x, a.y), to: (b.x, b.y), face: index as u16 });
            let (above, below) = (first(a.y, self.height), first(b.y, self.height));
            if above < below {
                // 行ごとの端は、整数で足していく
                let slope = (b.x - a.x) / (b.y - a.y);
                let mut x = ((a.x + (small(above) + 0.5 - a.y) * slope) * 65536.0) as i64;
                let step = (slope * 65536.0) as i64;
                for (left, right) in self.left[above..below].iter_mut().zip(&mut self.right[above..below]) {
                    (*left, *right) = ((*left).min(x), (*right).max(x));
                    x += step;
                }
            }
        }
        if top >= bottom {
            return;
        }

        // 画素 (x, y) の先の点は eye + ray / w。ray は x, y の一次式
        let along = |axis: Vec3| {
            let (x, y) = (axis.dot(camera.right) * self.pitch(), -axis.dot(camera.up) * self.pitch());
            Linear { x, y, at: axis.dot(camera.forward) - x * self.width as f32 * 0.5 - y * self.height as f32 * 0.5 }
        };
        let n = along(face.normal);
        let w = Linear { x: -n.x / height, y: -n.y / height, at: -n.at / height };
        let offset = camera.eye - face.origin;
        let mapped = |axis: Vec3| {
            let (l, k) = (along(axis), axis.dot(offset));
            Linear { x: l.x + w.x * k, y: l.y + w.y * k, at: l.at + w.at * k }
        };
        self.setups[index] = Setup { w, s: mapped(face.s), t: mapped(face.t) };

        for y in top..bottom {
            let first = |v: i64| ((v + 32767) >> 16).clamp(0, self.width as i64) as usize;
            let (from, to) = (first(self.left[y]), first(self.right[y]));
            if from < to {
                self.insert(y, Span { from: from as u16, to: to as u16, face: index as u16 });
            }
        }
    }

    // 区間を足す。重なる所は、手前（1/z が大きい）の面を残す
    fn insert(&mut self, y: usize, mut new: Span) {
        let old = core::mem::take(&mut self.rows[y]);
        let mut out = core::mem::take(&mut self.spare);
        out.clear();
        let (at, step) = self.setups[new.face as usize].w.row(y);
        for o in &old {
            if new.from >= new.to || o.to <= new.from {
                push(&mut out, *o);
                continue;
            }
            if o.from >= new.to {
                push(&mut out, new);
                new.from = new.to;
                push(&mut out, *o);
                continue;
            }
            if new.from < o.from {
                push(&mut out, Span { to: o.from, ..new });
                new.from = o.from;
            } else if o.from < new.from {
                push(&mut out, Span { to: new.from, ..*o });
            }
            let (from, to) = (new.from, new.to.min(o.to));
            let (other, other_step) = self.setups[o.face as usize].w.row(y);
            let (gap, slope) = (at - other, step - other_step);
            let (a, b) = (gap + slope * small(from as usize), gap + slope * small(to as usize - 1));
            // 符号はビットで見る（小数の比較は遅い）
            let (a, b) = (a.to_bits(), b.to_bits());
            let (none, minus) = (|v: u32| v << 1 == 0, |v: u32| v >> 31 != 0);
            if none(a) && none(b) {
                // 同じ平面に重なる面は、足した順によらず、番号の小さい方を残す
                push(&mut out, Span { from, to, face: new.face.min(o.face) });
            } else if (none(a) || minus(a)) && (none(b) || minus(b)) {
                push(&mut out, Span { from, to, face: o.face });
            } else if (none(a) || !minus(a)) && (none(b) || !minus(b)) {
                push(&mut out, Span { from, to, face: new.face });
            } else {
                let middle = ((-gap / slope) as u16 + 1).clamp(from, to);
                let (near, far) = if !minus(a) { (new.face, o.face) } else { (o.face, new.face) };
                push(&mut out, Span { from, to: middle, face: near });
                push(&mut out, Span { from: middle, to, face: far });
            }
            if o.to > to {
                push(&mut out, Span { from: to, ..*o });
            }
            new.from = to;
        }
        push(&mut out, new);
        self.rows[y] = out;
        self.spare = old;
    }

    // 見えている面のふちだけ、隣の面の色を混ぜてギザギザを消す。pixels は仕上げた後の色
    pub fn smooth(&mut self, pixels: &mut [u32]) {
        // 面を足した順によらず、同じ絵にする
        self.edges.sort_by_key(|edge| edge.face);
        for edge in self.edges.iter().filter(|edge| self.seen[edge.face as usize / 32] >> (edge.face % 32) & 1 != 0) {
            let (dx, dy) = (edge.to.0 - edge.from.0, edge.to.1 - edge.from.1);
            let flat = dx.abs() > dy.abs(); // 横に近い線は上下の画素と、縦に近い線は左右の画素と混ぜる
            let (a, b) = if flat { ((edge.from.0, edge.from.1), (edge.to.0, edge.to.1)) } else { ((edge.from.1, edge.from.0), (edge.to.1, edge.to.0)) };
            let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) };
            let (length, width, along, across) = if flat { (self.width, self.height, 1, self.width) } else { (self.height, self.width, self.width, 1) };
            let (from, to) = (first(a.0, length), first(b.0, length));
            if from >= to {
                continue;
            }
            // 線の位置は、65536 倍の整数で進める
            let slope = (b.1 - a.1) / (b.0 - a.0);
            let mut next = ((a.1 + (small(from) + 0.5 - a.0) * slope) * 65536.0) as i64;
            let step = (slope * 65536.0) as i64;
            for i in from..to {
                let at = next;
                next += step;
                if at < 0 || at >= (width as i64) << 16 {
                    continue;
                }
                let (j, part) = ((at >> 16) as usize, (at & 0xFFFF) as u32);
                // 線が画素の中心より手前なら 1 つ前の画素が、奥なら次の画素がはみ出している
                let back = part < 0x8000;
                if if back { j == 0 } else { j + 1 == width } {
                    continue;
                }
                let here = i * along + j * across;
                let other = if back { here - across } else { here + across };
                let (mine, theirs) = (self.owners[here], self.owners[other] & !DONE);
                if mine & DONE != 0 || mine == theirs || (mine != edge.face && theirs != edge.face) {
                    continue;
                }
                let amount = if back { part } else { 0x10000 - part };
                pixels[here] = mix(pixels[here], pixels[other], amount >> 8);
                self.owners[here] |= DONE;
            }
        }
    }

    fn paint(&self, y: usize, line: &mut [u32], owners: &mut [u16], scene: &Scene, camera: &Camera) {
        let (pitch, width) = (self.pitch(), self.width as f32);
        let across = camera.up * ((self.height as f32 * 0.5 - y as f32) * pitch) + camera.forward;
        let ray = |x: usize| camera.right * ((x as f32 - width * 0.5) * pitch) + across;
        owners.fill(SKY);
        let mut x = 0;
        for span in &self.rows[y] {
            owners[span.from as usize..span.to as usize].fill(span.face);
            background(line, x, span.from as usize, scene, ray);
            self.texture(&mut line[span.from as usize..span.to as usize], span.from as usize, y, span.face as usize);
            x = span.to as usize;
        }
        background(line, x, self.width, scene, ray);
    }

    // 1 区間を塗る。奥行きの割り算は STEP 画素ごとで、間は直線でつなぐ
    fn texture(&self, line: &mut [u32], x: usize, y: usize, face: usize) {
        let (setup, sheet) = (&self.setups[face], &self.sheets[face]);
        let [(w, dw), (s, ds), (t, dt)] = [setup.w, setup.s, setup.t].map(|l| {
            let (at, step) = l.row(y);
            (at + step * small(x), step)
        });
        // 模様の上の位置を、一番細かい段の 16.16 にする。小数から整数への変換と比較は遅いので、数を抑える
        let whole = |v: f32| (v * (DENSITY * 65536.0)) as i64;
        let z = 1.0 / w;
        let mut start = (whole(s * z), whole(t * z));
        let (mut done, mut passed) = (0, 0.0f32);
        while done < line.len() {
            let left = line.len() - done;
            // 最後の 1 つは区間の中で終える（はみ出すと、奥行きが壊れることがある）
            let (count, span) = if left > STEP { (STEP, STEP) } else { (left, (left - 1).max(1)) };
            let far = if left > STEP { passed + STEP as f32 } else { passed + small(left - 1) };
            let z = 1.0 / (w + dw * far);
            let (ps, pt) = ((s + ds * far) * z, (t + dt * far) * z);

            // 1 画素で模様がどれだけ進むかで、段を選ぶ。どれも 0 以上なので、大小はビットで比べる
            let (sx, tx) = ((ds - ps * dw) * z, (dt - pt * dw) * z);
            let (sy, ty) = ((setup.s.y - ps * setup.w.y) * z, (setup.t.y - pt * setup.w.y) * z);
            let (across, down) = (sx * sx + tx * tx, sy * sy + ty * ty);
            let (long, short) = if across.to_bits() > down.to_bits() { (across, down) } else { (down, across) };
            let floor = long * 0.04;
            let short = if short.to_bits() > floor.to_bits() { short } else { floor };
            let area = (short * long) * (DENSITY * DENSITY * DENSITY * DENSITY); // 画素の面積の 2 乗
            let level = ((area.to_bits() >> 23) as i32 - 127 + 2) >> 2; // log2(area) / 4 を四捨五入
            let level = level.clamp(0, LEVELS as i32 - 1) as usize;

            let end = (whole(ps), whole(pt));
            let fixed = |v: i64, size: i32| (v >> level).clamp(0, (size >> level) as i64) as i32;
            let (u, v) = (fixed(start.0, sheet.size.0), fixed(start.1, sheet.size.1));
            let (u1, v1) = (fixed(end.0, sheet.size.0), fixed(end.1, sheet.size.1));
            // 両端とも面の中で、割り算は 0 の側に丸めるので、間も外に出ない
            let walk = Walk { u, v, du: (u1 - u) / span as i32, dv: (v1 - v) / span as i32 };
            self.stretch(&mut line[done..done + count], sheet, level, walk);
            start = end;
            done += count;
            passed += STEP as f32;
        }
    }

    // ページの境目で区切りながら塗る
    fn stretch(&self, mut line: &mut [u32], sheet: &Sheet, level: usize, mut walk: Walk) {
        const SHIFT: u32 = PAGE_BITS + 16;
        // 今のページの中にいる画素の数
        let steps = |at: i32, step: i32, left: usize| {
            let page = at >> SHIFT;
            if (at + step * (left as i32 - 1)) >> SHIFT == page {
                return left;
            }
            let room = if step > 0 { (page << SHIFT) + (ONE << PAGE_BITS) - 1 - at } else { at - (page << SHIFT) };
            (room / step.abs()) as usize + 1
        };
        while !line.is_empty() {
            let count = steps(walk.u, walk.du, line.len()).min(steps(walk.v, walk.dv, line.len()));
            let (column, row) = (walk.u >> SHIFT, walk.v >> SHIFT);
            // まだ作っていなければ、粗い段で代わりをする
            let mut up = 0;
            let page = loop {
                let (first, columns) = sheet.levels[level + up];
                let page = &self.pages[first as usize + (row >> up) as usize * columns as usize + (column >> up) as usize];
                page.used.store(self.frame, Relaxed);
                if !page.image.pixels.is_empty() {
                    break page;
                }
                self.missing.store(true, Relaxed);
                sheet.missing.store(true, Relaxed);
                up += 1;
            };
            // ページの画素 0 は、余分の 1 画素
            let local = |at: i32, page: i32| (at >> up) - (page >> up << SHIFT) + ONE / 2;
            let inside = Walk { u: local(walk.u, column), v: local(walk.v, row), du: walk.du >> up, dv: walk.dv >> up };
            let (now, rest) = line.split_at_mut(count);
            // 位置はページの中にあり、まわりに 1 画素ずつ余分があるので、隣の画素も必ずある
            unsafe {
                if self.filter { self.cpu.sample(now, &page.image, inside) } else { self.cpu.nearest(now, &page.image, inside) }
            }
            line = rest;
            walk.u = walk.u.wrapping_add(walk.du * count as i32);
            walk.v = walk.v.wrapping_add(walk.dv * count as i32);
        }
    }
}

impl Sheet {
    fn new(index: usize, face: &Face, pages: &mut Vec<Page>) -> Sheet {
        let size = |length: f32| ((length * DENSITY * ONE as f32) as i32 - 1).max(0);
        let size = (size(face.width), size(face.height));
        let levels = core::array::from_fn(|level| {
            let first = pages.len() as u32;
            let count = |size: i32| (size >> level >> 16) as usize + 1; // 画素の数
            let (width, height) = (count(size.0), count(size.1));
            for row in 0..height.div_ceil(PAGE) {
                for column in 0..width.div_ceil(PAGE) {
                    let place = Place { level, column, row, width: (width - column * PAGE).min(PAGE), height: (height - row * PAGE).min(PAGE) };
                    pages.push(Page { face: index as u16, place, used: AtomicU32::new(0), image: Level::default() });
                }
            }
            (first, width.div_ceil(PAGE) as u32)
        });
        Sheet { size, levels, missing: AtomicBool::new(false) }
    }
}

fn push(spans: &mut Vec<Span>, span: Span) {
    if span.from >= span.to {
        return;
    }
    match spans.last_mut() {
        Some(last) if last.face == span.face && last.to == span.from => last.to = span.to,
        _ => spans.push(span),
    }
}

// 奥行き（1/z）を、区間から 1 行分書き出す
pub(crate) fn deepen(line: &mut [u32], spans: &[Span], setups: &[Setup], y: usize) {
    line.fill(0);
    for span in spans {
        let (at, step) = setups[span.face as usize].w.row(y);
        let (mut w, step) = (((at + step * small(span.from as usize)) * (DEPTH * 256.0)) as i64, (step * (DEPTH * 256.0)) as i64);
        for near in &mut line[span.from as usize..span.to as usize] {
            *near = (w >> 8).max(0) as u32;
            w += step;
        }
    }
}

// 中心が v 以降にある最初の画素
pub(crate) fn first(v: f32, limit: usize) -> usize {
    (crate::math::ceil(v - 0.5).max(0.0) as usize).min(limit)
}

fn clip(from: &[Vec3], to: &mut Vec<Vec3>, side: impl Fn(Vec3) -> f32) {
    to.clear();
    let Some(mut a) = from.last().copied() else { return };
    let mut da = side(a);
    for &b in from {
        let db = side(b);
        if (da >= 0.0) != (db >= 0.0) {
            to.push(a + (b - a) * (da / (da - db)));
        }
        if db >= 0.0 {
            to.push(b);
        }
        (a, da) = (b, db);
    }
}

// 何もない所は空。ray は、行の中の x から向きを求める
fn background(line: &mut [u32], from: usize, to: usize, scene: &Scene, ray: impl Fn(usize) -> Vec3) {
    let mut x = from;
    while x < to {
        let end = (x / 8 * 8 + 8).min(to);
        line[x..end].fill(pack(scene.sky.color(ray(x / 8 * 8 + 4).unit(), scene.sun)));
        x = end;
    }
}
