// ある視点から、行ごとに「どの面が見えるか」の区間を求める。隠れる画素を塗らずに済ませるため、塗る前に済ませておく
use crate::lanes::{Aligned, Job, Lanes};
use crate::math::{Camera, Vec3, small, v3};
use crate::puff::Screen;
use crate::scene::{Face, Scene};
use crate::simd::{Cpu, mix, soon};
use alloc::vec;
use alloc::vec::Vec;

pub(crate) const NEAR: f32 = 0.05;
pub(crate) const DEPTH: f32 = (1u32 << 26) as f32; // 奥行きの表は、1/z をこの倍にした整数
pub(crate) const SKY: u16 = 0x7FFF; // どの面も見えない所
pub(crate) const WALL: u16 = 0x7FFE; // 描かない所（Sight::open）。どの面よりも手前にあることにする
pub(crate) const FOG: u16 = 0x7FF6; // ここから FOGS 個は、向こうの見えない煙（Sight::screens）。番号は scene::MAX_FACES と同じ
pub(crate) const FOGS: usize = (WALL - FOG) as usize;
pub(crate) const TILE: usize = 16;
const ROOM: f32 = 4.0; // 面をまとめる升の一辺（m）
const TINY: f32 = 32.0; // 物の裏に隠れているまとまりは、これより小さく見えるなら（半径、画素）、WAIT 枚に 1 回だけ調べる
const WAIT: usize = 4;

// 行の中で、from から次の区間の手前まで見えている面。行の最後には、from が画面の幅の区切りを置く。
// 1 枚で何万回も書き換えるので、1 つの整数に詰めて、一度に読み書きする（下から 16 ビットずつ from、face、part）
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(crate) struct Span(u64);

impl Span {
    #[inline(always)]
    pub fn new(from: u16, face: u16, part: i16) -> Span { Span(from as u64 | (face as u64) << 16 | (part as u16 as u64) << 32) }
    #[inline(always)]
    pub fn from(self) -> u16 { self.0 as u16 }
    // SKY なら空
    #[inline(always)]
    pub fn face(self) -> u16 { (self.0 >> 16) as u16 }
    // 左の境目の本当の位置と、画素の境目とのずれ（1/256 画素。右が正）。0 なら混ぜない
    #[inline(always)]
    pub fn part(self) -> i16 { (self.0 >> 32) as i16 }
}

// 行の区間を、(左端, 右端, 面) にして順に返す
#[inline(always)]
pub(crate) fn stretches(row: &[Span]) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    row.windows(2).map(|two| (two[0].from() as usize, two[1].from() as usize, two[0].face() as usize))
}

// 画面の上で直線的に変わる値: x * x + y * y + at
#[derive(Clone, Copy, Default)]
pub(crate) struct Linear {
    pub x: f32,
    pub y: f32,
    pub at: f32,
}

impl Linear {
    #[inline(always)]
    pub fn row(self, y: usize) -> (f32, f32) { (self.at + self.y * (small(y) + 0.5) + self.x * 0.5, self.x) }
}

// 面の、画面の上での 1/z と s/z と t/z
#[derive(Clone, Copy, Default)]
pub(crate) struct Setup {
    pub w: Linear,
    pub s: Linear,
    pub t: Linear,
}

// 面のふちのうち、横に近いもの。画面の横の位置 x での高さは at + x * slope
struct Edge {
    from: f32,
    to: f32,
    at: f32,
    slope: f32,
}

// 近くの面のまとまりと、それを包む球
struct Group {
    middle: Vec3,
    reach: f32,
    from: usize, // Shapes::grouped の中の範囲
    to: usize,
}

// 面を包む球と、近くの面のまとまり。マップごとに 1 度だけ作る
pub(crate) struct Shapes {
    slabs: Vec<Slab>,
    groups: Vec<Group>,
    grouped: Vec<Brief>, // まとまりごとに並べたもの
}

// 面の形のうち、描くときに読む値だけを詰めたもの。Face は場所が散らばっていて、読むのが遅い
#[repr(C, align(64))]
struct Slab {
    normal: Vec3,
    distance: f32,
    middle: Vec3, // 面を包む球
    reach: f32,
    origin: Vec3,
    count: u32, // 角の数。4 より多ければ、Face から読む
    s: Vec3,
    t: Vec3,
    points: [Vec3; 4],
}

// 面を調べるかどうかを決めるのに要る値だけを、詰めて並べたもの（Face は大きくて、読むのが遅い）
struct Brief {
    normal: Vec3,
    distance: f32,
    middle: Vec3,
    reach: f32,
    index: usize,
}

// 点を包む球
fn ball(points: impl Iterator<Item = Vec3> + Clone) -> (Vec3, f32) {
    let (mut low, mut high) = (v3(f32::MAX, f32::MAX, f32::MAX), v3(f32::MIN, f32::MIN, f32::MIN));
    for p in points.clone() {
        low = v3(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
        high = v3(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
    }
    let middle = (low + high) * 0.5;
    (middle, points.map(|p| (p - middle).length()).fold(0.0, f32::max))
}

impl Shapes {
    // 面を、球の中心がある升ごとにまとめる。大きい面は 1 つずつ
    pub fn new(scene: &Scene) -> Shapes {
        let balls: Vec<(Vec3, f32)> = scene.faces.iter().map(|face| ball(face.points.iter().copied())).collect();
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
        let brief = |index: usize| {
            let (face, (middle, reach)) = (&scene.faces[index], balls[index]);
            Brief { normal: face.normal, distance: face.distance, middle, reach, index }
        };
        let grouped = order.into_iter().map(brief).collect();
        let slab = |(face, (middle, reach)): (&Face, &(Vec3, f32))| {
            let points = core::array::from_fn(|i| face.points.get(i).copied().unwrap_or_default());
            Slab { normal: face.normal, distance: face.distance, middle: *middle, reach: *reach, origin: face.origin, count: face.points.len() as u32, s: face.s, t: face.t, points }
        };
        Shapes { slabs: scene.faces.iter().zip(&balls).map(slab).collect(), groups, grouped }
    }

    // 面の向きと、向き · 点
    pub fn plane(&self, face: usize) -> Option<(Vec3, f32)> {
        self.slabs.get(face).map(|slab| (slab.normal, slab.distance))
    }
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

#[derive(Default)]
pub(crate) struct Sight {
    pub width: usize,
    pub height: usize,
    pub half: f32, // 縦の視野の半分の tan
    pub floor: Option<f32>, // 床に映った景色を求めるときの、床の高さ。これより下は見ない
    pub open: Vec<bool>, // 空でなければ、TILE 画素四方ごとの、景色を求める所
    pub shut: Vec<(u16, u16)>, // 空でなければ、行ごとの、景色を求めない範囲。後から何かを上に描く所
    pub screens: Vec<Screen>, // 煙の幕。FOGS 枚まで
    pub setups: Vec<Setup>,
    pub rows: Vec<Vec<Span>>,
    pub depth: Aligned, // 画素ごとの 1/z の DEPTH 倍。1 行は across() 個。deep の立っている行だけ正しい
    pub deep: Vec<bool>,
    edges: Vec<Edge>,
    flats: Vec<(u32, u32)>, // 面ごとの、edges の中の範囲。今の絵で足した面だけ正しい
    spare: Vec<Span>,
    left: Vec<i32>, // 足している面の、行ごとの左右の端（65536 倍を 1 つ左へずらし、横に近いふちなら 1 を足したもの）
    right: Vec<i32>,
    seen: Vec<u32>,  // 前の絵で見えていた面（面 1 つが 1 ビット）
    order: Vec<(i32, u32)>, // その面を、近い順に並べたもの。整数は、面を包む球までの距離（1/1024 m）
    pub hurry: bool, // 小さく見えるまとまりを、何枚かに分けて調べる
    pub skipped: bool, // まだ調べていないまとまりがある
    turn: usize,
    tiles: Vec<u32>, // TILE 画素四方ごとの、一番奥の 1/z（ビットのまま）。空が見えていれば 0
    lens: Lens,
    points: (Vec<Vec3>, Vec<Vec3>), // add で使い回す
}

impl Sight {
    pub fn new(faces: usize) -> Sight {
        let mut setups = vec![Setup::default(); SKY as usize + 1]; // 最後の 1 つは空（1/z が 0）
        setups[WALL as usize].w.at = 30.0;
        Sight { setups, flats: vec![(0, 0); faces], seen: vec![0; faces.div_ceil(32)], ..Sight::default() }
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        (self.width, self.height) = (width, height);
        self.depth.resize(self.across() * height);
        self.deep.clear();
        self.deep.resize(height, false);
        self.left.resize(height, 0);
        self.right.resize(height, 0);
        self.rows.resize_with(height, || Vec::with_capacity(64));
        self.tiles.resize(width.div_ceil(TILE) * height.div_ceil(TILE), 0);
    }

    // depth の 1 行の長さ。幅ちょうどだと、1024 画素では 4096 byte になり、上下にとなり合う行が、キャッシュの同じ組を取り合う
    #[inline(always)]
    pub fn across(&self) -> usize { self.width + 16 }

    // 画面の中心から見た 1 画素あたりの傾き
    pub fn pitch(&self) -> f32 {
        self.half * 2.0 / self.height as f32
    }

    // 見えている面の印を、bits（面 1 つが 1 ビット）に足す
    pub fn spot(&self, bits: &mut [u32]) {
        for span in self.rows.iter().flatten().filter(|span| span.face() < FOG) {
            bits[span.face() as usize / 32] |= 1 << (span.face() % 32);
        }
    }

    // 面が、今の絵のどこかに見えているか
    pub fn shows(&self, face: usize) -> bool {
        self.seen.get(face / 32).is_some_and(|word| word >> (face % 32) & 1 != 0)
    }

    // 奥行きの表の行を、まだなら作る
    #[inline]
    pub fn sound(&mut self, cpu: Cpu, y: usize) {
        if !core::mem::replace(&mut self.deep[y], true) {
            let start = y * self.across();
            cpu.run(Deepen { line: &mut self.depth[start..][..self.width], spans: &self.rows[y], setups: &self.setups, y });
        }
    }

    // 画素の 1/z。空なら 0
    pub fn nearest(&self, x: usize, y: usize) -> f32 {
        if self.deep[y] {
            return self.depth[y * self.across() + x] as f32 * (1.0 / DEPTH);
        }
        let row = &self.rows[y];
        let (at, by) = self.setups[row[row.partition_point(|span| span.from() as usize <= x) - 1].face() as usize].w.row(y);
        at + by * small(x)
    }

    // 行ごとの、見えている面の区間を求める。listed があれば、その中の面だけ調べる。
    // 前の絵で見えていた面を、近い順に先に足し、その奥に隠れる面は、形を調べずに捨てる
    pub fn look(&mut self, scene: &Scene, shapes: &Shapes, camera: &Camera, listed: Option<&[u32]>) {
        let listed = |i: usize| listed.map_or(!0, |words| words[i]);
        self.deep.fill(false);
        let width = self.width as u16;
        let across = self.width.div_ceil(TILE);
        for (y, row) in self.rows.iter_mut().enumerate() {
            row.clear();
            if self.open.is_empty() {
                let (from, to) = self.shut.get(y).copied().unwrap_or((0, 0));
                if from > 0 || from >= to {
                    row.push(Span::new(0, SKY, 0));
                }
                if from < to {
                    row.push(Span::new(from, WALL, 0));
                    if to < width {
                        row.push(Span::new(to, SKY, 0));
                    }
                }
            }
            for (i, open) in self.open.iter().skip(y / TILE * across).take(across).enumerate() {
                let face = if *open { SKY } else { WALL };
                if row.last().is_none_or(|last| last.face() != face) {
                    row.push(Span::new((i * TILE) as u16, face, 0));
                }
            }
            row.push(Span::new(width, SKY, 0));
        }
        for (screen, face) in self.screens.iter().zip(FOG..WALL) {
            self.setups[face as usize].w = Linear { x: 0.0, y: 0.0, at: 1.0 / screen.far };
            for (i, (from, to)) in screen.bands.iter().enumerate().filter(|(_, (from, to))| from < to) {
                for y in i * TILE..(i + 1) * TILE {
                    insert(&mut self.rows[y], &mut self.spare, &self.setups, y, Span::new(*from, face, 0), *to, 0, &mut 0);
                }
            }
        }
        self.edges.clear();
        let (pitch, wide, tall) = (self.pitch(), self.pitch() * self.width as f32 * 0.5, self.pitch() * self.height as f32 * 0.5);
        self.lens = Lens { wide, tall, wide_length: libm::sqrtf(1.0 + wide * wide), tall_length: libm::sqrtf(1.0 + tall * tall), scale: 1.0 / pitch };
        let (mut seen, mut order) = (core::mem::take(&mut self.seen), core::mem::take(&mut self.order));
        order.clear();
        for (i, word) in seen.iter().enumerate() {
            let mut bits = *word & listed(i);
            while bits != 0 {
                let index = i * 32 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let Slab { middle, reach, .. } = &shapes.slabs[index];
                order.push((((*middle - camera.eye).dot(camera.forward) * 1024.0 - reach * 1024.0) as i32, index as u32));
            }
        }
        order.sort_unstable();
        for (i, index) in order.iter().map(|(_, index)| *index as usize).enumerate() {
            if let Some((_, next)) = order.get(i + 6) {
                let next = &raw const shapes.slabs[*next as usize];
                soon(next);
                soon(next.cast::<u8>().wrapping_add(64));
            }
            self.add(index, scene, &shapes.slabs[index], camera, false);
        }
        self.order = order;
        self.cover();
        self.turn += 1;
        self.skipped = false;
        for (i, group) in shapes.groups.iter().enumerate() {
            if self.hurry && (i + self.turn) % WAIT != 0 && self.small(camera, group.middle, group.reach) {
                self.skipped = true;
                continue;
            }
            if self.gone(camera, group.middle, group.reach) {
                continue;
            }
            for &Brief { normal, distance, middle, reach, index } in &shapes.grouped[group.from..group.to] {
                let bit = |word: u32| word >> (index % 32) & 1 != 0;
                if normal.dot(camera.eye) - distance <= 1e-4 || bit(seen[index / 32]) || !bit(listed(index / 32)) {
                    continue;
                }
                if !self.gone(camera, middle, reach) {
                    self.add(index, scene, &shapes.slabs[index], camera, true);
                }
            }
        }
        seen.fill(0);
        self.spot(&mut seen);
        self.seen = seen;
    }

    // 今ある区間から、升ごとの一番奥の 1/z を求める
    fn cover(&mut self) {
        let across = self.width.div_ceil(TILE);
        self.tiles.fill(u32::MAX);
        for (y, row) in self.rows.iter().enumerate() {
            let tiles = &mut self.tiles[y / TILE * across..][..across];
            for (from, to, face) in stretches(row) {
                let (at, step) = self.setups[face].w.row(y);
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
        }
    }

    // middle を中心とする半径 reach の球が、画面の中に全部入っていて、小さく見えるか。
    // 画面の端に掛かる物は、向きを変えたときに現れるのが遅れないように、小さくても毎回調べる
    fn small(&self, camera: &Camera, middle: Vec3, reach: f32) -> bool {
        let Lens { wide, tall, wide_length, tall_length, scale } = self.lens;
        let p = middle - camera.eye;
        let z = p.dot(camera.forward);
        reach * scale < z * TINY && z * wide - libm::fabsf(p.dot(camera.right)) > reach * wide_length && z * tall - libm::fabsf(p.dot(camera.up)) > reach * tall_length
    }

    // middle を中心とする半径 reach の球が、画面の外にあるか、今ある区間に全部隠れているか
    fn gone(&self, camera: &Camera, middle: Vec3, reach: f32) -> bool {
        let Lens { wide, tall, wide_length, tall_length, scale } = self.lens;
        let p = middle - camera.eye;
        let (x, y, z) = (p.dot(camera.right), p.dot(camera.up), p.dot(camera.forward));
        if z + reach < NEAR || z * wide - libm::fabsf(x) < -reach * wide_length || z * tall - libm::fabsf(y) < -reach * tall_length {
            return true;
        }
        if let Some(floor) = self.floor {
            // 床に映った景色では、床の下と、小さすぎて分からない物を省く
            if middle.y + reach <= floor || reach * scale < z * 0.6 {
                return true;
            }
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

    // 画面の上の範囲（左、右、上、下の画素。空ではない）にある、一番手前が 1/z の near の物が、全部隠れているか。look の後に呼ぶ
    #[inline]
    pub fn masked(&self, [left, right, top, bottom]: [usize; 4], near: f32) -> bool {
        let (across, depth) = (self.width.div_ceil(TILE), (near * 1.001).to_bits());
        (top / TILE..=(bottom - 1) / TILE).all(|row| self.tiles[row * across + left / TILE..=row * across + (right - 1) / TILE].iter().all(|tile| depth < *tile))
    }

    // 面の見える範囲を、行ごとの区間に足す
    fn add(&mut self, index: usize, scene: &Scene, face: &Slab, camera: &Camera, covered: bool) {
        let (middle, reach) = (face.middle, face.reach);
        let height = face.normal.dot(camera.eye) - face.distance;
        if height <= 1e-4 {
            return;
        }
        // 面を包む球から、画面の端までの距離（内側が正）。外にあれば捨て、端に掛からなければ切らない
        let Lens { wide, tall, wide_length, tall_length, .. } = self.lens;
        let p = middle - camera.eye;
        let (x, y, z) = (p.dot(camera.right), p.dot(camera.up), p.dot(camera.forward));
        let above = self.floor.map_or(f32::MAX, |floor| middle.y - floor);
        let inside = [z - NEAR, (z * wide - x) / wide_length, (z * wide + x) / wide_length, (z * tall - y) / tall_length, (z * tall + y) / tall_length, above];
        if inside.iter().any(|far| *far < -reach) {
            return;
        }
        let (mut points, mut clipped) = core::mem::take(&mut self.points);
        points.clear();
        let corners = if face.count <= 4 { &face.points[..face.count as usize] } else { &scene.faces[index].points[..] };
        points.extend(corners.iter().map(|p| {
            let p = *p - camera.eye;
            v3(p.dot(camera.right), p.dot(camera.up), p.dot(camera.forward))
        }));
        for (side, _) in inside.iter().enumerate().filter(|(_, far)| **far < reach * 1.01 + 1e-3) {
            let up = v3(camera.right.y, camera.up.y, camera.forward.y);
            let base = camera.eye.y - self.floor.unwrap_or(0.0);
            clip(&points, &mut clipped, |p| match side {
                0 => p.z - NEAR,
                1 => p.z * wide - p.x,
                2 => p.z * wide + p.x,
                3 => p.z * tall - p.y,
                4 => p.z * tall + p.y,
                _ => p.dot(up) + base,
            });
            core::mem::swap(&mut points, &mut clipped);
            if points.len() < 3 {
                break;
            }
        }
        if points.len() >= 3 {
            self.outline(index, face, camera, height, &mut points, covered);
        }
        self.points = (points, clipped);
    }

    // 画面の中に切った面の形から、区間を足す。covered なら、升の奥行き（cover）に全部隠れる面を先に捨てる
    fn outline(&mut self, index: usize, face: &Slab, camera: &Camera, height: f32, points: &mut [Vec3], covered: bool) {
        let scale = self.lens.scale;
        let (middle, center) = (self.width as f32 * 0.5, self.height as f32 * 0.5);
        let (mut high, mut low, mut left, mut right, mut near) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN, 0.0f32);
        points.iter_mut().for_each(|p| {
            let w = 1.0 / p.z;
            (p.x, p.y) = (middle + p.x * w * scale, center - p.y * w * scale);
            (high, low, left, right, near) = (high.min(p.y), low.max(p.y), left.min(p.x), right.max(p.x), near.max(w));
        });
        let (top, bottom) = (first(high, self.height), first(low, self.height));
        if top >= bottom {
            return;
        }
        // 画素 (x, y) の先の点は eye + ray / w。ray は x, y の一次式
        let pitch = self.pitch();
        let along = |axis: Vec3| {
            let (x, y) = (axis.dot(camera.right) * pitch, -axis.dot(camera.up) * pitch);
            Linear { x, y, at: axis.dot(camera.forward) - x * middle - y * center }
        };
        let n = along(face.normal);
        let back = -1.0 / height;
        let w = Linear { x: n.x * back, y: n.y * back, at: n.at * back };
        if covered && self.buried(w, near, (left, right, top, bottom)) {
            return;
        }
        let offset = camera.eye - face.origin;
        let mapped = |axis: Vec3| {
            let (l, k) = (along(axis), axis.dot(offset));
            Linear { x: l.x + w.x * k, y: l.y + w.y * k, at: l.at + w.at * k }
        };
        self.setups[index] = Setup { w, s: mapped(face.s), t: mapped(face.t) };

        self.left[top..bottom].fill(i32::MAX);
        self.right[top..bottom].fill(i32::MIN);
        let start = self.edges.len();
        let mut from = points[points.len() - 1];
        for &to in points.iter() {
            let (a, b) = if from.y <= to.y { (from, to) } else { (to, from) };
            from = to;
            let (wide, tall) = (b.x - a.x, b.y - a.y);
            // 横に近いふちは、上下の画素と混ぜる（level）
            let flat = wide.abs() > tall;
            if flat {
                let slope = tall / wide;
                self.edges.push(Edge { from: a.x.min(b.x), to: a.x.max(b.x), at: a.y - a.x * slope, slope });
            }
            let (above, below) = (first(a.y, self.height), first(b.y, self.height));
            if above < below {
                // 行ごとの端は、整数で足していく。値の下の 1 ビットが、横に近いふちの印
                let slope = wide / tall;
                let whole = |v: f32| (v * 65536.0) as i32 * 2 + flat as i32;
                let mut x = whole(a.x + (small(above) + 0.5 - a.y) * slope);
                let step = if below - above > 1 { (slope * 65536.0) as i32 * 2 } else { 0 };
                for (left, right) in self.left[above..below].iter_mut().zip(&mut self.right[above..below]) {
                    (*left, *right) = ((*left).min(x), (*right).max(x));
                    x = x.wrapping_add(step);
                }
            }
        }
        self.flats[index] = (start as u32, self.edges.len() as u32);
        let width = self.width as i32;
        // 中心が端より右にある最初の画素と、端とのずれ
        let first = |v: i32| {
            let (flat, v) = (v & 1 != 0, v >> 1);
            let at = ((v + 0x7FFF) >> 16).clamp(0, width);
            (at as u16, if flat { 0 } else { ((v - (at << 16)) >> 8).clamp(-128, 128) as i16 })
        };
        let mut hint = 0; // 前の行で足した所。次の行でも、たいてい近くになる
        for y in top..bottom {
            let ((from, part), (to, last)) = (first(self.left[y]), first(self.right[y]));
            if from < to {
                insert(&mut self.rows[y], &mut self.spare, &self.setups, y, Span::new(from, index as u16, part), to, last, &mut hint);
            }
        }
    }

    // 左右と上下（画素、終わりを含む）が升 1 つ分より小さく、1/z がどこでも near より小さい物が、マップの裏に隠れるか
    #[inline(always)]
    pub fn behind(&self, (left, right): (usize, usize), (top, bottom): (usize, usize), near: f32) -> bool {
        let across = self.width.div_ceil(TILE);
        let (up, down) = (top / TILE * across, bottom / TILE * across);
        let (left, right) = (left / TILE, right / TILE);
        // 0 以上の小数の大小は、ビットのままで比べられる
        let near = near.to_bits();
        near < self.tiles[up + left] && near < self.tiles[up + right] && near < self.tiles[down + left] && near < self.tiles[down + right]
    }

    // 面が、升の奥行きに全部隠れるか。w は面の 1/z、near はその中で一番手前の値
    fn buried(&self, w: Linear, near: f32, (left, right, top, bottom): (f32, f32, usize, usize)) -> bool {
        let across = self.width.div_ceil(TILE);
        let (left, right) = (first(left, self.width), first(right, self.width));
        if left >= right {
            return true;
        }
        let tile = TILE as f32;
        // 升の中で一番手前になる角の値。面の外まで伸ばして見積もるので、面の中の一番手前で止める
        let (step_x, step_y) = (w.x * tile, w.y * tile);
        let corner = w.at + step_x.max(0.0) + step_y.max(0.0);
        (top / TILE..=(bottom - 1) / TILE).all(|row| {
            let start = corner + step_y * small(row);
            (left / TILE..=(right - 1) / TILE).all(|column| {
                let nearest = (start + step_x * small(column)).min(near) * 1.001;
                nearest <= 0.0 || nearest.to_bits() < self.tiles[row * across + column]
            })
        })
    }

    // top 行から始まる帯の、i 行目と、その 1 つ上の行の間のふちをなめらかにする。late は、後でなめらかにする行
    #[inline(always)]
    pub fn soften(&self, top: usize, i: usize, stride: usize, pixels: &mut [u32], late: &[bool]) {
        if late[i] {
            return;
        }
        let (above, below) = pixels.split_at_mut(i * stride);
        self.upright(top + i, below);
        if i > 0 && !late[i - 1] {
            self.level(top + i, &mut above[(i - 1) * stride..], below);
        }
    }

    // 縦に近いふちのギザギザを消す。行 y の区間の境目で、左か右の画素に、となりの画素を混ぜる
    #[inline(always)]
    pub fn upright(&self, y: usize, line: &mut [u32]) {
        let row = &self.rows[y][..];
        for span in &row[1..row.len() - 1] {
            let (at, part) = (span.from() as usize, span.part() as i32);
            if part > 0 {
                line[at] = mix(line[at], line[at - 1], part as u32);
            } else if part < 0 {
                line[at - 1] = mix(line[at - 1], line[at], -part as u32);
            }
        }
    }

    // 横に近いふちのギザギザを消す。行 y - 1（above）と行 y（below）で違う面が見えている所を、境目の本当の高さに合わせて混ぜる
    pub fn level(&self, y: usize, above: &mut [u32], below: &mut [u32]) {
        let (ups, lows) = (&self.rows[y - 1][..], &self.rows[y][..]);
        let (mut i, mut k, mut x) = (0, 0, 0);
        while x < self.width {
            let (up, low, next_up, next_low) = (ups[i].face(), lows[k].face(), ups[i + 1].from() as usize, lows[k + 1].from() as usize);
            let stop = next_up.min(next_low);
            if up != low && let Some((mut at, slope)) = self.border(up, low, x, stop, small(y)) {
                for (above, below) in above[x..stop].iter_mut().zip(&mut below[x..stop]) {
                    // 境目が下の行へはみ出していれば（正）、下の画素に上の色を、逆なら上の画素に下の色を混ぜる
                    let part = (at >> 8).clamp(-128, 128);
                    if part > 0 {
                        *below = mix(*below, *above, part as u32);
                    } else {
                        *above = mix(*above, *below, -part as u32);
                    }
                    at += slope;
                }
            }
            i += (next_up == stop) as usize;
            k += (next_low == stop) as usize;
            x = stop;
        }
    }

    // x から stop までで、上の面 up と下の面 low の境目が、行の境目 y からどれだけ下にあるか（65536 倍）と、1 画素ごとの変わり方。
    // 近い方の面のふちか、2 つの面が交わる線を使う。近くになければ None
    #[inline]
    fn border(&self, up: u16, low: u16, x: usize, stop: usize, y: f32) -> Option<(i32, i32)> {
        if (FOG..=WALL).contains(&up) || (FOG..=WALL).contains(&low) {
            return None;
        }
        let middle = small(x + stop) * 0.5;
        let mut best = (0.75, 0.0, 0.0);
        for face in [up, low].into_iter().filter(|face| *face != SKY) {
            let (from, to) = self.flats[face as usize];
            for edge in &self.edges[from as usize..to as usize] {
                let far = libm::fabsf(edge.at + edge.slope * middle - y);
                if far < best.0 && edge.from - 1.0 <= middle && middle <= edge.to + 1.0 {
                    best = (far, edge.at, edge.slope);
                }
            }
        }
        if best.0 == 0.75 {
            let (a, b) = (self.setups[up as usize].w, self.setups[low as usize].w);
            let tilt = a.y - b.y;
            if up == SKY || low == SKY || libm::fabsf(tilt) <= libm::fabsf(a.x - b.x) {
                return None;
            }
            let (at, slope) = ((b.at - a.at) / tilt, (b.x - a.x) / tilt);
            if libm::fabsf(at + slope * middle - y) > 0.75 {
                return None;
            }
            best = (0.0, at, slope);
        }
        Some((((best.1 + best.2 * (small(x) + 0.5) - y) * 65536.0) as i32, (best.2 * 65536.0) as i32))
    }
}

// 区間を足す。new は左端と面、to は右端、last は右端のずれ。重なる所は、手前（1/z が大きい）の面を残す
#[inline]
#[allow(clippy::too_many_arguments)]
fn insert(row: &mut Vec<Span>, spare: &mut Vec<Span>, setups: &[Setup], y: usize, new: Span, to: u16, last: i16, hint: &mut usize) {
    let (start, own) = (new.from(), new.face());
    let (at, step) = setups[own as usize].w.row(y);
    // 今ある面と比べる。from から end の手前までで、new が 0: 全部奥、1: 全部手前、2: 左だけ手前、3: 右だけ手前。
    // 2 と 3 では、交わる所の右の画素と、そのずれも返す
    let compare = |old: u16, from: u16, end: u16| -> (u32, u16, i16) {
        let (other, other_step) = setups[old as usize].w.row(y);
        let (gap, slope) = (at - other, step - other_step);
        let (a, b) = (gap + slope * small(from as usize), gap + slope * small(end as usize - 1));
        // 符号はビットで見る（小数の比較は遅い）
        let (none, minus) = (|v: f32| v.to_bits() << 1 == 0, |v: f32| v.to_bits() >> 31 != 0);
        if none(a) && none(b) {
            // 同じ平面に重なる面は、足した順によらず、番号の小さい方を残す
            ((own < old) as u32, 0, 0)
        } else if (none(a) || minus(a)) && (none(b) || minus(b)) {
            (0, 0, 0)
        } else if (none(a) || !minus(a)) && (none(b) || !minus(b)) {
            (1, 0, 0)
        } else {
            let cross = -gap / slope;
            let middle = (cross as u16).saturating_add(1).clamp(from, end);
            // 画素 x の値は、画素の中心での値
            let part = ((cross + 0.5 - small(middle as usize)) * 256.0).clamp(-128.0, 128.0) as i16;
            (if minus(a) { 3 } else { 2 }, middle, part)
        }
    };

    // 左端を含む区間。最初の区間は 0 から始まり、最後の区切りは画面の右端なので、必ず見つかる
    let mut i = (*hint).min(row.len() - 2);
    while row[i].from() > start {
        i -= 1;
    }
    while row[i + 1].from() <= start {
        i += 1;
    }
    *hint = i;
    let mut x = start;
    // 隠れている間は、何も変えない
    let mut found = loop {
        let end = row[i + 1].from().min(to);
        let found = compare(row[i].face(), x, end);
        if found.0 != 0 {
            break found;
        }
        if end == to {
            return;
        }
        x = end;
        i += 1;
    };
    // ここから右を作り直す。new の左端では、左端のずれを使う。ほかは、奥にあった面の境目
    let edge = |x: u16, old: Span| if x == start { new.part() } else { old.part() };
    let (old, next) = (row[i], row[i + 1].from());
    if to <= next {
        // よくあるのは、1 つの区間の中に収まる場合。見える範囲 a〜b の左右に、奥の面が残る
        let (kind, middle, part) = found;
        let (a, left) = if kind == 3 { (middle, part) } else { (x, edge(x, old)) };
        let (b, right) = if kind == 2 && middle < to { (middle, part) } else { (to, last) };
        if a < b {
            let (before, after) = ((old.from() < a) as usize, (b < next) as usize);
            if before + after > 0 {
                widen(row, i + 1, before + after);
            }
            row[i + before] = Span::new(a, own, left);
            // 右どなりの区間の左端が new の右端なら、境目のずれは手前の方のもの
            let rest = if after > 0 { old.face() } else { row[i + before + 1].face() };
            row[i + before + 1] = Span::new(b, rest, right);
        }
        return;
    }
    // いくつもの区間にまたがるときは、作り直した分を spare にためる。open は、new を書き始めているか
    spare.clear();
    let (start_at, mut open) = (i, false);
    loop {
        let (old, next) = (row[i], row[i + 1].from());
        let end = next.min(to);
        let mut put = |span: Span| spare.push(span);
        match found {
            (0, ..) => {
                put(if x == old.from() { old } else { Span::new(x, old.face(), last) });
                open = false;
            }
            (kind, middle, part) => {
                if old.from() < x {
                    put(old);
                }
                if kind == 3 {
                    if x == old.from() {
                        put(old);
                    }
                    open = middle < end;
                    if open {
                        put(Span::new(middle, own, part));
                    }
                } else {
                    if !open {
                        put(Span::new(x, own, edge(x, old)));
                    }
                    open = kind == 1 || middle >= end;
                    if !open {
                        put(Span::new(middle, old.face(), part));
                    }
                }
                if open && end < next {
                    put(Span::new(end, old.face(), last));
                }
            }
        }
        x = end;
        i += 1;
        if x == to {
            break;
        }
        found = compare(row[i].face(), x, row[i + 1].from().min(to));
    }
    if open && row[i].from() == to {
        row[i] = Span::new(to, row[i].face(), last);
    }
    let (old, now) = (i - start_at, spare.len());
    if now > old {
        widen(row, i, now - old);
    } else if now < old {
        let len = row.len();
        for k in i..len {
            move_one(row, k, k + now - old);
        }
        row.truncate(len + now - old);
    }
    for (k, span) in spare.iter().enumerate() {
        // Safety: 上で、spare の分の場所を空けた
        unsafe { row.as_mut_ptr().add(start_at + k).write_volatile(*span) };
    }
}

// row の at から先を、count だけ右へずらす
#[inline(always)]
fn widen(row: &mut Vec<Span>, at: usize, count: usize) {
    let len = row.len();
    row.extend(core::iter::repeat_n(Span(0), count));
    for k in (at..len).rev() {
        move_one(row, k, k + count);
    }
}

// 1 つずつ写す。まとめて写す命令に置き換わると、数個だけのときに遅いので、置き換えさせない
#[inline(always)]
fn move_one(row: &mut [Span], from: usize, to: usize) {
    assert!(from < row.len() && to < row.len());
    unsafe {
        let base = row.as_mut_ptr();
        base.add(to).write_volatile(base.add(from).read_volatile());
    }
}

// 奥行き（1/z）を、区間から 1 行分書き出す。line は 16 の倍数の場所から始まり、長さは 4 の倍数
pub(crate) struct Deepen<'a> {
    pub line: &'a mut [u32],
    pub spans: &'a [Span],
    pub setups: &'a [Setup],
    pub y: usize,
}

impl Job for Deepen<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Deepen { line, spans, setups, y } = self;
        debug_assert!(line.len() % 4 == 0 && line.as_ptr() as usize % 16 == 0);
        let (zero, ramp) = (L::zero(), L::setf([0.0, 1.0, 2.0, 3.0]));
        for (from, to, face) in stretches(spans) {
            // 右端の先は次の区間が書き直すので、4 の倍数の所まではみ出してよい。左端の手前は元のまま残す
            let first = from & !3;
            let (at, step) = setups[face].w.row(y);
            let mut w = L::mulf(L::addf(L::allf(at + step * small(first)), L::mulf(L::allf(step), ramp)), L::allf(DEPTH));
            let more = L::allf(step * 4.0 * DEPTH);
            unsafe {
                let base = line.as_mut_ptr();
                let kept = L::load_a(base.add(first).cast());
                let mut x = first;
                while x < to {
                    L::store_a(base.add(x).cast(), L::whole(L::maxf(w, zero)));
                    w = L::addf(w, more);
                    x += 4;
                }
                let mask = L::load_a(KEEP[from - first].0.as_ptr().cast());
                L::store_a(base.add(first).cast(), L::pick(mask, kept, L::load_a(base.add(first).cast())));
            }
        }
    }
}

// 4 画素のうち、左から番号の数だけ元に戻す
#[repr(align(16))]
pub(crate) struct Keep(pub [u32; 4]);
pub(crate) static KEEP: [Keep; 4] = [Keep([0; 4]), Keep([!0, 0, 0, 0]), Keep([!0, !0, 0, 0]), Keep([!0, !0, !0, 0])];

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
