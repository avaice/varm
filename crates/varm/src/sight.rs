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

// 面のふちのうち、横に近いもの 4 つ。画面の横の位置 x での高さは at + x * slope で、from から to まである。
// 余った所の at は、どの行からも遠い所にしておく
#[repr(C, align(64))]
struct Edges {
    from: [f32; 4],
    to: [f32; 4],
    at: [f32; 4],
    slope: [f32; 4],
}

const EDGES: Edges = Edges { from: [0.0; 4], to: [0.0; 4], at: [1e9; 4], slope: [0.0; 4] };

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

// 面どうしの前後のうち、新しく足す面から見たもの
const BEHIND: u16 = 1; // 相手と重なる所は、全部隠れる
const FRONT: u16 = 2;  // 重なる所は、全部見える
const CROSSED: u16 = 3; // 場所によって違う（交わっているか、同じ平面にある）。画素の位置で比べる
const THIN: f32 = 1e-4; // 平面からこれ（m）より近い角は、平面の上にあるとみなす

// 面が、前に比べた相手と、その答え。どちらの面も目の方を向いていれば、答えは目の場所によらないので、次の絵でも使える。
// 相手の番号の下 5 ビットの所に、番号の残り << 3 | 答え を入れる
#[derive(Clone)]
#[repr(C, align(64))]
struct Known([u16; 32]);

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

    // 面 new が、面 old の手前にあるか。片方の角が全部、もう片方の平面の、目のある側か、その裏側にあれば分かる
    fn side(&self, scene: &Scene, new: u16, old: u16) -> u16 {
        if old >= FOG || new >= FOG {
            return if old == SKY { FRONT } else if old == WALL { BEHIND } else { CROSSED };
        }
        let (new, old) = (new as usize, old as usize);
        // 平面の表と裏にある角の、一番遠い所までの距離
        let far = |plane: usize, face: usize| {
            let (plane, slab) = (&self.slabs[plane], &self.slabs[face]);
            let points = if slab.count <= 4 { &slab.points[..slab.count as usize] } else { &scene.faces[face].points[..] };
            points.iter().map(|p| plane.normal.dot(*p) - plane.distance).fold((0.0f32, 0.0f32), |(low, high), far| (low.min(far), high.max(far)))
        };
        for (plane, face, above, below) in [(old, new, FRONT, BEHIND), (new, old, BEHIND, FRONT)] {
            let (low, high) = far(plane, face);
            if low >= -THIN && high > THIN {
                return above;
            }
            if high <= THIN && low < -THIN {
                return below;
            }
        }
        CROSSED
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
    pub depth: Aligned, // 画素ごとの 1/z の DEPTH 倍。1 行は across() 個。deep の範囲だけ正しい
    deep: Vec<(u16, u16)>, // 行ごとの、depth を作った範囲。4 の倍数
    edges: Vec<Edges>,
    flats: Vec<(u32, u32)>, // 面ごとの、edges の中の範囲。今の絵で足した面だけ正しい
    known: Vec<Known>,      // 面ごとの、前に比べた相手
    left: Vec<i32>, // 足している面の、行ごとの左右の端（outline の whole の形）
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
        Sight { setups, flats: vec![(0, 0); faces], known: vec![Known([0; 32]); faces], seen: vec![0; faces.div_ceil(32)], ..Sight::default() }
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        (self.width, self.height) = (width, height);
        self.depth.resize(self.across() * height);
        self.deep.clear();
        self.deep.resize(height, (0, 0));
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

    // 奥行きの表の、横 left から right、行 top から bottom を使えるようにする。使わない所まで作ると、メモリの行き来が増えて遅い
    pub fn sound(&mut self, cpu: Cpu, (left, right): (usize, usize), (top, bottom): (usize, usize)) {
        let (left, right, across) = (left & !3, right.next_multiple_of(4).min(self.width), self.across());
        if left < right && top < bottom {
            cpu.run(Deepen { depth: &mut self.depth[top * across..bottom * across], across, deep: &mut self.deep[top..bottom], rows: &self.rows[top..bottom], setups: &self.setups, top, left, right });
        }
    }

    // 画素の 1/z。空なら 0
    pub fn nearest(&self, x: usize, y: usize) -> f32 {
        if (self.deep[y].0 as usize..self.deep[y].1 as usize).contains(&x) {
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
        self.deep.fill((0, 0));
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
            let mut thread = Thread { own: face, known: &mut [0; 32], setups: &self.setups, shapes, scene };
            for (i, (from, to)) in screen.bands.iter().enumerate().filter(|(_, (from, to))| from < to) {
                for y in i * TILE..(i + 1) * TILE {
                    let i = self.rows[y].partition_point(|span| span.from() <= *from) - 1;
                    thread.insert(&mut self.rows[y], y, i, Span::new(*from, face, 0), *to, 0);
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
                soon(&raw const self.known[order[i + 6].1 as usize]);
            }
            self.add(index, scene, shapes, camera, false);
        }
        self.order = order;
        self.cover();
        self.turn += 1;
        self.skipped = false;
        for (i, group) in shapes.groups.iter().enumerate() {
            let Some(place) = self.place(camera, group.middle, group.reach) else { continue };
            if self.hurry && (i + self.turn) % WAIT != 0 && self.small(place, group.reach) {
                self.skipped = true;
                continue;
            }
            if self.gone(place, group.middle, group.reach) {
                continue;
            }
            for &Brief { normal, distance, middle, reach, index } in &shapes.grouped[group.from..group.to] {
                let bit = |word: u32| word >> (index % 32) & 1 != 0;
                if normal.dot(camera.eye) - distance <= 1e-4 || bit(seen[index / 32]) || !bit(listed(index / 32)) {
                    continue;
                }
                if self.place(camera, middle, reach).is_some_and(|place| !self.gone(place, middle, reach)) {
                    self.add(index, scene, shapes, camera, true);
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
                // 奥行きは区間の中で直線的に変わるので、端のどちらかが一番奥。0 以上の小数の大小は、ビットのままで比べられる
                let far = |a: f32, b: f32| (if a < b { a } else { b }).max(0.0).to_bits();
                let (first, last) = (from / TILE, (to - 1) / TILE);
                let (wa, wb) = (at + step * small(from), at + step * small(to - 1));
                if last - first <= 3 {
                    // 短い区間は、全体で一番奥の値を使う。たいていは、升 1 つか 2 つに収まる
                    let far = far(wa, wb);
                    tiles[first] = tiles[first].min(far);
                    tiles[last] = tiles[last].min(far);
                    if last - first > 1 {
                        tiles[first + 1] = tiles[first + 1].min(far);
                        tiles[last - 1] = tiles[last - 1].min(far);
                    }
                    continue;
                }
                // 長い区間は、升ごとに調べる
                let more = step * TILE as f32;
                let mut left = at + step * small(first * TILE);
                tiles[first] = tiles[first].min(far(wa, left + more));
                for tile in &mut tiles[first + 1..last] {
                    left += more;
                    *tile = (*tile).min(far(left, left + more));
                }
                tiles[last] = tiles[last].min(far(left + more, wb));
            }
        }
    }

    // 球の中心の、目から見た右、上、奥の位置。球が画面の外にあれば None
    #[inline(always)]
    fn place(&self, camera: &Camera, middle: Vec3, reach: f32) -> Option<Vec3> {
        let Lens { wide, tall, wide_length, tall_length, .. } = self.lens;
        let p = middle - camera.eye;
        let z = p.dot(camera.forward);
        if z + reach < NEAR {
            return None;
        }
        let x = p.dot(camera.right);
        if z * wide - libm::fabsf(x) < -reach * wide_length {
            return None;
        }
        let y = p.dot(camera.up);
        (z * tall - libm::fabsf(y) >= -reach * tall_length).then(|| v3(x, y, z))
    }

    // place にある半径 reach の球が、画面の中に全部入っていて、小さく見えるか。
    // 画面の端に掛かる物は、向きを変えたときに現れるのが遅れないように、小さくても毎回調べる
    fn small(&self, place: Vec3, reach: f32) -> bool {
        let Lens { wide, tall, wide_length, tall_length, scale } = self.lens;
        let Vec3 { x, y, z } = place;
        reach * scale < z * TINY && z * wide - libm::fabsf(x) > reach * wide_length && z * tall - libm::fabsf(y) > reach * tall_length
    }

    // place にある半径 reach の球が、今ある区間に全部隠れているか。middle は、マップの上での球の中心
    fn gone(&self, place: Vec3, middle: Vec3, reach: f32) -> bool {
        let (Vec3 { x, y, z }, scale) = (place, self.lens.scale);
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
    fn add(&mut self, index: usize, scene: &Scene, shapes: &Shapes, camera: &Camera, covered: bool) {
        let face = &shapes.slabs[index];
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
            self.outline(index, scene, shapes, camera, height, &mut points, covered);
        }
        self.points = (points, clipped);
    }

    // 画面の中に切った面の形から、区間を足す。covered なら、升の奥行き（cover）に全部隠れる面を先に捨てる
    #[allow(clippy::too_many_arguments)]
    fn outline(&mut self, index: usize, scene: &Scene, shapes: &Shapes, camera: &Camera, height: f32, points: &mut [Vec3], covered: bool) {
        let (face, scale) = (&shapes.slabs[index], self.lens.scale);
        let (middle, center) = (self.width as f32 * 0.5, self.height as f32 * 0.5);
        let (mut high, mut low, mut left, mut right, mut near) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN, 0.0f32);
        points.iter_mut().for_each(|p| {
            let w = 1.0 / p.z;
            // 画面の端で切った所が、丸めた分だけ外に出ることがある
            (p.x, p.y) = ((middle + p.x * w * scale).clamp(0.0, middle * 2.0), center - p.y * w * scale);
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
        let (start, mut flats) = (self.edges.len(), 0);
        let mut from = points[points.len() - 1];
        for &to in points.iter() {
            let (a, b) = if from.y <= to.y { (from, to) } else { (to, from) };
            from = to;
            let (wide, tall) = (b.x - a.x, b.y - a.y);
            // 横に近いふちは、上下の画素と混ぜる（level）
            let flat = wide.abs() > tall;
            if flat {
                let slope = tall / wide;
                if flats % 4 == 0 {
                    self.edges.push(EDGES);
                }
                let edges = &mut self.edges[start + flats / 4];
                (edges.from[flats % 4], edges.to[flats % 4], edges.at[flats % 4], edges.slope[flats % 4]) = (a.x.min(b.x), a.x.max(b.x), a.y - a.x * slope, slope);
                flats += 1;
            }
            let (above, below) = (first(a.y, self.height), first(b.y, self.height));
            if above < below {
                // 行ごとの端は、整数で足していく。値の下の 1 ビットは、横に近いふちの印。
                // 上の 15 ビットが、中心が端より右にある最初の画素になるように、半画素をずらしておく
                let slope = wide / tall;
                let whole = |v: f32| ((v * 65536.0) as i32 + 0x7FFF) * 2 + flat as i32;
                let mut x = whole(a.x + (small(above) + 0.5 - a.y) * slope);
                let step = if below - above > 1 { (slope * 65536.0) as i32 * 2 } else { 0 };
                for (left, right) in self.left[above..below].iter_mut().zip(&mut self.right[above..below]) {
                    (*left, *right) = ((*left).min(x), (*right).max(x));
                    x = x.wrapping_add(step);
                }
            }
        }
        self.flats[index] = (start as u32, self.edges.len() as u32);
        let mut thread = Thread { own: index as u16, known: &mut self.known[index].0, setups: &self.setups, shapes, scene };
        thread.weave(&mut self.rows[top..bottom], top, &self.left[top..bottom], &self.right[top..bottom]);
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
    pub fn soften<L: Lanes>(&self, top: usize, i: usize, stride: usize, pixels: &mut [u32], late: &[bool]) {
        if late[i] {
            return;
        }
        let (above, below) = pixels.split_at_mut(i * stride);
        self.upright(top + i, below);
        if i > 0 && !late[i - 1] {
            self.level::<L>(top + i, &mut above[(i - 1) * stride..], below);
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
    #[inline(always)]
    pub fn level<L: Lanes>(&self, y: usize, above: &mut [u32], below: &mut [u32]) {
        let (above, below) = (&mut above[..self.width], &mut below[..self.width]);
        let (mut ups, mut lows, mut x) = (self.rows[y - 1].as_ptr(), self.rows[y].as_ptr(), 0);
        while x < self.width {
            // Safety: どちらの行も、最後の区間の次に、画面の右端の区切りがある
            let ((up, next_up), (low, next_low)) = unsafe { ((*ups, *ups.add(1)), (*lows, *lows.add(1))) };
            let stop = next_up.from().min(next_low.from()) as usize;
            if up.face() != low.face() && let Some((mut at, slope)) = self.border::<L>(up.face(), low.face(), x, stop, small(y)) {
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
            ups = ups.wrapping_add((next_up.from() as usize == stop) as usize);
            lows = lows.wrapping_add((next_low.from() as usize == stop) as usize);
            x = stop;
        }
    }

    // x から stop までで、上の面 up と下の面 low の境目が、行の境目 y からどれだけ下にあるか（65536 倍）と、1 画素ごとの変わり方。
    // 近い方の面のふちか、2 つの面が交わる線を使う。近くになければ None
    #[inline(always)]
    fn border<L: Lanes>(&self, up: u16, low: u16, x: usize, stop: usize, y: f32) -> Option<(i32, i32)> {
        if (FOG..=WALL).contains(&up) || (FOG..=WALL).contains(&low) {
            return None;
        }
        // 一番近いふちを選ぶ。どのふちになるかは当てにくいので、分岐せずに比べる。距離の下の 6 ビットに、ふちの番号を入れておく
        const NUMBER: u32 = 63;
        let middle = small(x + stop) * 0.5;
        let list = |face: u16| self.flats.get(face as usize).map_or(0..0, |(from, to)| *from as usize..*to as usize); // 空にはない
        let (above, below) = (list(up), list(low));
        let all = L::allf;
        let (at, one, line) = (all(middle), all(1.0), all(y));
        let (mut best, mut number) = (one, L::set32([0, 1, 2, 3]));
        for edges in self.edges[above.clone()].iter().chain(&self.edges[below.clone()]).take(NUMBER as usize / 4 + 1) {
            let read = |v: &[f32; 4]| unsafe { L::load_a(v.as_ptr().cast()) };
            let gap = L::subf(L::addf(read(&edges.at), L::mulf(read(&edges.slope), at)), line);
            let far = L::or(L::and(gap, L::all32((i32::MAX as u32 & !NUMBER) as i32)), number);
            let off = L::or(L::moref(read(&edges.from), L::addf(at, one)), L::moref(L::subf(at, one), read(&edges.to)));
            best = L::minf(best, L::maxf(far, L::and(off, one)));
            number = L::add32(number, L::all32(4));
        }
        let best = L::minf(best, L::up64(best, best));
        let best = L::low32(L::minf(best, L::lane::<1>(best)));
        let (at, slope) = if best < 0.75f32.to_bits() {
            let (i, k) = ((best & NUMBER) as usize / 4, (best & NUMBER) as usize % 4);
            let edges = &self.edges[if i < above.len() { above.start + i } else { below.start + i - above.len() }];
            (edges.at[k], edges.slope[k])
        } else {
            let (a, b) = (self.setups[up as usize].w, self.setups[low as usize].w);
            let tilt = a.y - b.y;
            if up == SKY || low == SKY || libm::fabsf(tilt) <= libm::fabsf(a.x - b.x) {
                return None;
            }
            let (at, slope) = ((b.at - a.at) / tilt, (b.x - a.x) / tilt);
            if libm::fabsf(at + slope * middle - y) > 0.75 {
                return None;
            }
            (at, slope)
        };
        Some((((at + slope * (small(x) + 0.5) - y) * 65536.0) as i32, (slope * 65536.0) as i32))
    }
}

// 帯の中のふちを、全部なめらかにする（Sight::soften）
pub(crate) struct Soften<'a> {
    pub sight: &'a Sight,
    pub top: usize,
    pub stride: usize,
    pub pixels: &'a mut [u32],
    pub late: &'a [bool],
}

impl Job for Soften<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) { (0..self.late.len()).for_each(|i| self.sight.soften::<L>(self.top, i, self.stride, self.pixels, self.late)); }
}

// 行 y とその上の行の間のふちを、なめらかにする（Sight::level）
pub(crate) struct Border<'a> {
    pub sight: &'a Sight,
    pub y: usize,
    pub above: &'a mut [u32],
    pub below: &'a mut [u32],
}

impl Job for Border<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) { self.sight.level::<L>(self.y, self.above, self.below); }
}

// 足す面が、今ある区間の中で見えるか
enum Seen {
    Not,
    All,
    Left(u16, i16), // 交わる所より左だけ。交わる所の右の画素と、そのずれ
    Right(u16, i16),
}

// 面 own を、行ごとの区間に足す
struct Thread<'a> {
    own: u16,
    known: &'a mut [u16; 32], // own の Known
    setups: &'a [Setup],
    shapes: &'a Shapes,
    scene: &'a Scene,
}

impl Thread<'_> {
    // 面 old と重なる所で、own が見えるか（BEHIND、FRONT、CROSSED）
    #[inline(always)]
    fn side(&mut self, old: u16) -> u16 {
        match self.known[old as usize % 32] ^ old >> 5 << 3 {
            side @ BEHIND..=CROSSED => side,
            _ => self.learn(old),
        }
    }

    #[cold]
    #[inline(never)]
    fn learn(&mut self, old: u16) -> u16 {
        let side = self.shapes.side(self.scene, self.own, old);
        self.known[old as usize % 32] = old >> 5 << 3 | side;
        side
    }

    // rows は top 行からの区間、left と right は、行ごとの端（outline の whole の形）
    #[inline(never)]
    fn weave(&mut self, rows: &mut [Vec<Span>], top: usize, left: &[i32], right: &[i32]) {
        // 端と、その最初の画素とのずれ（1/256 画素）
        let part = |v: i32| if v & 1 != 0 { 0 } else { (((v >> 1) & 0xFFFF) - 0x7FFF >> 8) as i16 };
        let mut hint = 0; // 前の行で足した所。次の行でも、たいてい近くになる
        for (i, ((row, &left), &right)) in rows.iter_mut().zip(left).zip(right).enumerate() {
            if left >> 17 >= right >> 17 {
                continue;
            }
            let (from, to, len) = ((left >> 17) as u16, (right >> 17) as u16, row.len());
            // Safety: 最初の区間は 0 から始まり、最後の区切りは画面の右端にある。from はその間なので、at は row の中だけを読む
            let spans = row.as_mut_ptr();
            let at = |i: usize| unsafe { *spans.add(i) };
            debug_assert!(len >= 2 && at(0).from() == 0 && from < at(len - 1).from());
            hint = hint.min(len - 2);
            while at(hint).from() > from {
                hint -= 1;
            }
            while at(hint + 1).from() <= from {
                hint += 1;
            }
            let (old, next) = (at(hint), at(hint + 1).from());
            // よくあるのは、1 つの区間の中に収まる場合
            if to <= next {
                let side = self.side(old.face());
                if side == BEHIND {
                    continue;
                }
                let (before, after) = ((old.from() < from) as usize, (to < next) as usize);
                if side == FRONT && row.capacity() - len >= 2 {
                    // Safety: 増える分の場所があることは、上で確かめた
                    unsafe {
                        if before + after > 0 {
                            for k in (hint + 1..len).rev() {
                                spans.add(k + before + after).write_volatile(spans.add(k).read_volatile());
                            }
                            row.set_len(len + before + after);
                        }
                        let new = spans.add(hint + before);
                        let rest = if after > 0 { old } else { *new.add(1) };
                        new.write(Span::new(from, self.own, part(left)));
                        // 右どなりの区間の左端が new の右端なら、境目のずれは手前の方のもの
                        new.add(1).write(Span::new(to, rest.face(), part(right)));
                    }
                    continue;
                }
            }
            self.insert(row, top + i, hint, Span::new(from, self.own, part(left)), to, part(right));
        }
    }

    // 画素 from から end の手前までで、面 old の区間の中で見えるか
    #[inline(always)]
    fn seen(&mut self, y: usize, old: u16, from: u16, end: u16) -> Seen {
        match self.side(old) {
            BEHIND => Seen::Not,
            FRONT => Seen::All,
            _ => cross(self.setups, y, self.own, old, from, end),
        }
    }

    // 行 y に、区間を 1 つ足す。new は左端と面、to は右端、last は右端のずれ。i は、左端を含む区間
    #[inline(never)]
    fn insert(&mut self, row: &mut Vec<Span>, y: usize, mut i: usize, new: Span, to: u16, last: i16) {
        let start = new.from();
        let mut x = start;
        loop {
            // 見える範囲の左端 a を探す。左の境目のずれは、new の左端か、交わる所か、奥にあった面の境目のもの
            let (first, mut next) = (row[i], row[i + 1].from());
            let mut found = self.seen(y, first.face(), x, next.min(to));
            let (a, left) = match found {
                Seen::Not => {
                    if next >= to {
                        return;
                    }
                    (x, i) = (next, i + 1);
                    continue;
                }
                Seen::Right(middle, part) => (middle, part),
                _ => (x, if x == start { new.part() } else { first.part() }),
            };
            // 右へ、見える間は伸ばす
            let from = i;
            let (b, right) = loop {
                if let Seen::Left(middle, part) = found {
                    break (middle, part);
                }
                if next >= to {
                    break (to, last);
                }
                let (old, end) = (row[i + 1], row[i + 2].from());
                found = self.seen(y, old.face(), next, end.min(to));
                if matches!(found, Seen::Not | Seen::Right(..)) {
                    break (next, old.part());
                }
                (i, next) = (i + 1, end);
            };
            // 区間 from から i までを、奥の面の左の残り、new、奥の面の右の残りに置き換える
            let (before, after) = ((first.from() < a) as usize, (b < next) as usize);
            let rest = if after > 0 { row[i].face() } else { row[i + 1].face() };
            shift(row, i + 1, i + 1 - from, before + 1 + after);
            i = from + before + 1;
            row[i - 1] = Span::new(a, self.own, left);
            // 右どなりの区間の左端が new の右端なら、境目のずれは手前の方のもの
            row[i] = Span::new(b, rest, right);
            if next >= to {
                return;
            }
            (x, i) = (next, i + after);
        }
    }
}

// 画素 from から end の手前までで、面 own が、今ある面 old より手前にあるか。1/z を比べる
fn cross(setups: &[Setup], y: usize, own: u16, old: u16, from: u16, end: u16) -> Seen {
    let ((at, step), (other, other_step)) = (setups[own as usize].w.row(y), setups[old as usize].w.row(y));
    let (gap, slope) = (at - other, step - other_step);
    let (a, b) = (gap + slope * small(from as usize), gap + slope * small(end as usize - 1));
    // 符号はビットで見る（小数の比較は遅い）
    let (none, minus) = (|v: f32| v.to_bits() << 1 == 0, |v: f32| v.to_bits() >> 31 != 0);
    if none(a) && none(b) {
        // 同じ平面に重なる面は、足した順によらず、番号の小さい方を残す
        return if own < old { Seen::All } else { Seen::Not };
    }
    if (none(a) || minus(a)) && (none(b) || minus(b)) {
        return Seen::Not;
    }
    if (none(a) || !minus(a)) && (none(b) || !minus(b)) {
        return Seen::All;
    }
    let cross = -gap / slope;
    let middle = (cross as u16).saturating_add(1).clamp(from, end);
    // 画素 x の値は、画素の中心での値
    let part = ((cross + 0.5 - small(middle as usize)) * 256.0).clamp(-128.0, 128.0) as i16;
    match (minus(a), middle == from, middle == end) {
        (false, false, false) => Seen::Left(middle, part),
        (true, false, false) => Seen::Right(middle, part),
        (left, start, _) => if left == start { Seen::All } else { Seen::Not },
    }
}

// row の at から先を、その手前の old 個が now 個になるように、左右へずらす。
// 1 つずつ写す。まとめて写す命令に置き換わると、数個だけのときに遅いので、置き換えさせない
#[inline(always)]
fn shift(row: &mut Vec<Span>, at: usize, old: usize, now: usize) {
    let len = row.len();
    if now > old {
        row.reserve(now - old);
        // Safety: 場所は空けてあり、増えた分は、下で全部書く（at から先は写し、その手前は、呼んだ側がすぐに書く）
        unsafe {
            let base = row.as_mut_ptr();
            for k in (at..len).rev() {
                base.add(k + now - old).write_volatile(base.add(k).read_volatile());
            }
            row.set_len(len + now - old);
        }
    } else if now < old {
        unsafe {
            let base = row.as_mut_ptr();
            for k in at..len {
                base.add(k + now - old).write_volatile(base.add(k).read_volatile());
            }
            row.set_len(len + now - old);
        }
    }
}

// 奥行き（1/z）を、区間から 1 行分書き出す。line は 16 の倍数の場所から始まり、長さは 4 の倍数
pub(crate) struct Deepen<'a> {
    depth: &'a mut [u32], // 行 top から
    across: usize,
    deep: &'a mut [(u16, u16)],
    rows: &'a [Vec<Span>],
    setups: &'a [Setup],
    top: usize,
    left: usize,
    right: usize,
}

impl Job for Deepen<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Deepen { depth, across, deep, rows, setups, top, left, right } = self;
        assert!(left % 4 == 0 && right % 4 == 0 && right <= across && depth.as_ptr() as usize % 16 == 0 && across % 4 == 0);
        let (zero, ramp) = (L::zero(), L::setf([0.0, 1.0, 2.0, 3.0]));
        for (i, ((line, done), spans)) in depth.chunks_exact_mut(across).zip(deep).zip(rows).enumerate() {
            // 前に作った所には、人物や枝先が描き込んであるので、その左と右だけを足す
            let (from, to) = (done.0 as usize, done.1 as usize);
            let parts = if from < to { [(left, from), (to, right)] } else { [(left, right), (0, 0)] };
            *done = if from < to { (from.min(left) as u16, to.max(right) as u16) } else { (left as u16, right as u16) };
            for (mut from, to) in parts.into_iter().filter(|(from, to)| from < to) {
                let start = spans.partition_point(|span| span.from() as usize <= from) - 1;
                for pair in spans[start..].windows(2) {
                    // 右端の先は次の区間が書き直すので、4 の倍数の所まではみ出してよい。左端の手前は元のまま残す
                    let (end, first) = ((pair[1].from() as usize).min(to), from & !3);
                    let (at, step) = setups[pair[0].face() as usize].w.row(top + i);
                    let mut w = L::mulf(L::addf(L::allf(at + step * small(first)), L::mulf(L::allf(step), ramp)), L::allf(DEPTH));
                    let more = L::allf(step * 4.0 * DEPTH);
                    unsafe {
                        let base = line.as_mut_ptr();
                        let kept = L::load_a(base.add(first).cast());
                        let mut x = first;
                        while x < end {
                            L::store_a(base.add(x).cast(), L::whole(L::maxf(w, zero)));
                            w = L::addf(w, more);
                            x += 4;
                        }
                        let mask = L::load_a(KEEP[from - first].0.as_ptr().cast());
                        L::store_a(base.add(first).cast(), L::pick(mask, kept, L::load_a(base.add(first).cast())));
                    }
                    from = end;
                    if from >= to {
                        break;
                    }
                }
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
