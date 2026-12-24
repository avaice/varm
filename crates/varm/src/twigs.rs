// 枝先。葉が一枚ずつ見える小さな絵を、木の葉の塊や蔦の表面にたくさん並べる。塊の角ばった輪郭が隠れ、風でそよぐ。
// 場所、向き、届く光は bake が決めてある。絵は、根元から先への軸のまわりに回して、いつも平らな側を目に向ける
use crate::air::codes;
use crate::flare::{Lamp, arriving};
use crate::lanes::{Job, Lanes};
use crate::light::{cbrt, pack, unpack};
use crate::math::{Camera, Vec3, floor, small, v3};
use crate::render::Renderer;
use crate::scene::Scene;
use crate::sight::{DEPTH, Sight, TILE, first as edge};
use crate::simd::Cpu;
use alloc::vec::Vec;

pub const SIDE: usize = 128; // 絵の一辺
pub const STEPS: usize = 5; // 半分ずつ縮めた段の数
const ROOM: f32 = 2.5; // 近くの枝先をまとめる升の一辺（m）
pub const NEAR: (f32, f32) = (0.15, 0.40); // 目からの距離が、この間にあるものは、近いほど小さくする（m）
pub const FAR: f32 = 16.0; // これより遠い所では、距離に反比例して数を減らし、その分だけ大きくする（m）
pub const LEAST: f32 = 0.2; // 一番遠い所で描く割合
pub const ASIDE: f32 = 0.45; // 面を横から見る所では、重なって見える分だけ、この割合まで減らす
pub const SLOW: f32 = 0.15; // 減らすときは、消す手前の、この割合の間で小さくしていく
pub const SHORT: f32 = 0.55; // 先が目の方を向いていても、この割合より短くは見せない
pub const WIND: Vec3 = v3(0.82, 0.18, 0.54); // 揺れる向き
// 葉は日の光を半分ほど通すので、裏からも光って見える。通り抜けた光は、黄色くなる
pub const FRONT: f32 = 0.82;
pub const BACK: Vec3 = v3(0.74, 0.80, 0.36);

#[derive(Clone, Copy)]
pub struct Twig {
    pub root: Vec3,
    pub way: Vec3,  // 根元から先まで
    pub wide: f32,  // 幅（m）。負なら、左右を裏返す
    pub kind: u8,   // 絵の番号
    pub sway: f32,  // 先の揺れる幅。長さに対する割合
    pub soft: Vec3, // 空、照り返し、照明の光
    pub sunny: f32, // 日の当たる割合
}

// 近くの枝先のまとまりと、それを包む球
#[derive(Clone, Copy)]
pub struct Bush {
    pub middle: Vec3,
    pub reach: f32,
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Default)]
pub struct Twigs {
    pub list: Vec<Twig>, // まとまりごとに続けて並べてある
    pub bushes: Vec<Bush>,
    pub kinds: usize, // 絵の数
    pub frames: Vec<[[f32; 4]; 2]>, // 絵ごとの、葉のある範囲の始まりと終わり。横、縦、横 + 縦、横 - 縦（絵の一辺を 1 とする）
    pub pictures: Vec<u32>, // 段ごとに、絵を番号の順に。色は light::encode した値に濃さを掛けたもの、上の 8 ビットが濃さ
}

const SIZE: usize = 26; // ファイルの中での、枝先 1 つの大きさ

impl Twigs {
    // pictures は、SIDE 四方の絵を番号の順に並べたもの
    pub fn new(mut list: Vec<Twig>, mut pictures: Vec<u32>) -> Twigs {
        let room = |twig: &Twig| [twig.root.x, twig.root.y, twig.root.z].map(|v| floor(v * (1.0 / ROOM)) as i32);
        list.sort_by_key(room);
        let mut bushes = Vec::new();
        let mut from = 0;
        for part in list.chunk_by(|a, b| room(a) == room(b)) {
            let middle = part.iter().fold(Vec3::default(), |sum, twig| sum + twig.root + twig.way * 0.5) * (1.0 / part.len() as f32);
            let reach = part.iter().map(|twig| (twig.root + twig.way * 0.5 - middle).length() + twig.way.length() * 0.5 + twig.wide.abs() * 0.5).fold(0.0, f32::max);
            bushes.push(Bush { middle, reach, from, to: from + part.len() });
            from += part.len();
        }
        let kinds = pictures.len() / (SIDE * SIDE);
        pictures.truncate(kinds * SIDE * SIDE);
        (0..kinds).for_each(|kind| trim(&mut pictures[kind * SIDE * SIDE..], SIDE));
        let frames = pictures.chunks_exact(SIDE * SIDE).map(|picture| {
            let leaf = picture.iter().enumerate().filter(|(_, texel)| *texel >> 24 > 16);
            leaf.fold([[1.0, 1.0, 2.0, 1.0], [0.0, 0.0, 0.0, -1.0]], |[low, high]: [[f32; 4]; 2], (i, _)| {
                let [u, v] = [i % SIDE, i / SIDE].map(|v| (small(v) + 0.5) * (1.0 / SIDE as f32));
                let at = [u, v, u + v, u - v];
                [core::array::from_fn(|k| low[k].min(at[k])), core::array::from_fn(|k| high[k].max(at[k]))]
            })
        }).collect();
        for level in 1..STEPS {
            let side = SIDE >> level;
            for kind in 0..kinds {
                let from = place(kinds, level - 1, kind);
                let mut picture = half(&pictures[from..][..side * side * 4], side);
                trim(&mut picture, side);
                pictures.extend(picture);
            }
        }
        Twigs { list, bushes, kinds, frames, pictures }
    }

    pub(crate) fn write(&self, data: &mut Vec<u8>) {
        data.extend((self.list.len() as u32).to_le_bytes());
        for twig in &self.list {
            [twig.root.x, twig.root.y, twig.root.z].into_iter().for_each(|v| data.extend(v.to_le_bytes()));
            [twig.way.x, twig.way.y, twig.way.z, twig.wide].into_iter().for_each(|v| data.extend((libm::roundf(v * 1000.0) as i16).to_le_bytes()));
            let soft = pack(twig.soft).to_le_bytes();
            data.extend([twig.kind, (twig.sway * 255.0 + 0.5) as u8, soft[0], soft[1], soft[2], (twig.sunny * 255.0 + 0.5) as u8]);
        }
        data.push(self.kinds as u8);
        // となりとの差にして、色ごとに並べる
        for shift in [0, 8, 16, 24] {
            let mut last = 0;
            data.extend(self.pictures[..self.kinds * SIDE * SIDE].iter().map(|texel| {
                let value = (texel >> shift) as u8;
                value.wrapping_sub(core::mem::replace(&mut last, value))
            }));
        }
    }

    pub(crate) fn read<'a>(mut take: impl FnMut(usize) -> Option<&'a [u8]>) -> Option<Twigs> {
        let count = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let list = take(count.checked_mul(SIZE)?)?.as_chunks::<SIZE>().0.iter().map(|data| {
            let real = |at: usize| f32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
            let part = |at: usize| i16::from_le_bytes([data[at], data[at + 1]]) as f32 * 0.001;
            Twig {
                root: v3(real(0), real(4), real(8)),
                way: v3(part(12), part(14), part(16)),
                wide: part(18),
                kind: data[20],
                sway: data[21] as f32 * (1.0 / 255.0),
                soft: unpack(u32::from_le_bytes([data[22], data[23], data[24], 0])),
                sunny: data[25] as f32 * (1.0 / 255.0),
            }
        }).collect::<Vec<Twig>>();
        let kinds = take(1)?[0] as usize;
        if list.iter().any(|twig| twig.kind as usize >= kinds) {
            return None;
        }
        let count = kinds * SIDE * SIDE;
        let mut pictures = alloc::vec![0u32; count];
        let planes = take(count * 4)?;
        for (i, shift) in [0, 8, 16, 24].into_iter().enumerate() {
            let mut last = 0u8;
            for (texel, value) in pictures.iter_mut().zip(&planes[i * count..]) {
                last = last.wrapping_add(*value);
                *texel |= (last as u32) << shift;
            }
        }
        Some(Twigs::new(list, pictures))
    }
}

// 段 level の、kind 番目の絵の始まり
pub fn place(kinds: usize, level: usize, kind: usize) -> usize {
    let side = SIDE >> level;
    (0..level).map(|level| (SIDE >> level) * (SIDE >> level)).sum::<usize>() * kinds + kind * side * side
}

// ふちの 1 点を透明にする。はみ出した所を読んでも、何も描かれないようにする
fn trim(picture: &mut [u32], side: usize) {
    for i in 0..side {
        [i, i * side, i * side + side - 1, side * (side - 1) + i].into_iter().for_each(|at| picture[at] = 0);
    }
}

// 半分に縮めた、一辺 side の絵。色は、濃さで重みを付けて、光の量のまま平均する
fn half(picture: &[u32], side: usize) -> Vec<u32> {
    (0..side * side).map(|i| {
        let at = i / side * 2 * side * 2 + i % side * 2;
        let four = [at, at + 1, at + side * 2, at + side * 2 + 1].map(|at| picture[at]);
        let cover: u32 = four.iter().map(|texel| texel >> 24).sum();
        let mut out = (cover + 2) / 4 << 24;
        if cover > 0 {
            for shift in [0, 8, 16] {
                let sum: f32 = four.iter().filter(|texel| *texel >> 24 > 0).map(|texel| {
                    let (cover, value) = ((texel >> 24) as f32, (texel >> shift & 255) as f32);
                    let own = value / cover;
                    own * own * own * cover
                }).sum();
                let value = libm::cbrtf(sum / cover as f32) * cover as f32 * 0.25;
                out |= ((value + 0.5) as u32).min(out >> 24) << shift;
            }
        }
        out
    }).collect()
}

// 周期 1 の、sin に似た波（-1〜1）。v は -4096 より大きいもの
#[inline(always)]
fn wave<L: Lanes>(v: L::V) -> L::V {
    let v = L::subf(v, L::subf(L::small(L::whole(L::addf(v, L::allf(4096.5)))), L::allf(4096.0)));
    let size = L::and(v, L::all32(i32::MAX));
    L::mulf(v, L::subf(L::allf(8.0), L::mulf(size, L::allf(16.0))))
}

// 画面の上での、枝先 1 つの形
#[derive(Clone, Copy)]
pub struct Spray {
    pub near: f32, // 1/z
    pub sides: [u16; 4], // 塗る範囲（左、右、上、下）
    pub at: [f32; 2], // 塗る範囲の左上の角での、絵の上の位置（0〜1。横は左から、縦は先から）
    pub across: [f32; 2], // 右へ 1 画素進むごとに、絵の上で進む量
    pub down: [f32; 2],
    pub kind: u8,
    level: u8, // 使う絵の段
    pub color: u32, // 掛ける光。上の 8 ビットは、奥行きの番号（air::code）
}

// 目に入るまとまり
#[derive(Clone, Copy)]
struct Clump {
    from: usize,
    to: usize,
    share: f32, // 描く割合
}

// 今の絵で見える枝先。GPU で描く側も、ここで選んだものを描く
#[derive(Default)]
pub struct Canopy {
    clumps: Vec<Clump>,
    sprays: Vec<Spray>,
    order: Vec<u64>, // 遠い順に並べた番号。下の 32 ビット
    bands: Vec<(u16, u16)>, // TILE 行ごとの、枝先の掛かる横の範囲
}

// 見る側
pub struct Stand<'a> {
    camera: &'a Camera,
    size: (usize, usize), // 絵の画素の数
    pitch: f32, // 1 画素が、1m 先で何 m になるか
    sun: (Vec3, Vec3), // 日の向きと光
    lamps: &'a [Lamp],
    time: f32, // 秒
    pub(crate) sight: Option<&'a Sight>, // あれば、マップに隠れるものを省く
}

impl<'a> Stand<'a> {
    pub fn new(scene: &Scene, camera: &'a Camera, size: (usize, usize), pitch: f32, lamps: &'a [Lamp], time: f32) -> Stand<'a> {
        Stand { camera, size, pitch, sun: (scene.sun, scene.air.sunlight()), lamps, time, sight: None }
    }
}

impl Canopy {
    // 遠いものから順に
    pub fn sprays(&self) -> impl Iterator<Item = &Spray> {
        self.order.iter().map(|i| &self.sprays[*i as u32 as usize])
    }

    // 見える枝先を選んで、画面の上の形にする
    pub fn gather(&mut self, twigs: &Twigs, stand: &Stand, cpu: Cpu) {
        (self.sprays.clear(), self.order.clear(), self.clumps.clear());
        let (camera, pitch, (width, height)) = (stand.camera, stand.pitch, stand.size);
        let (wide, tall) = (width as f32, height as f32);
        let half = (wide * 0.5 * pitch, tall * 0.5 * pitch);
        // 視野の端の面からの、内側への距離に掛ける値
        let slant = (1.0 / libm::sqrtf(1.0 + half.0 * half.0), 1.0 / libm::sqrtf(1.0 + half.1 * half.1));
        for bush in &twigs.bushes {
            let gap = bush.middle - camera.eye;
            let (x, y, z) = (gap.dot(camera.right), gap.dot(camera.up), gap.dot(camera.forward));
            let outside = |side: f32, half: f32, slant: f32| (side.abs() - z * half) * slant > bush.reach;
            if z + bush.reach < NEAR.0 || outside(x, half.0, slant.0) || outside(y, half.1, slant.1) {
                continue;
            }
            let nearest = z - bush.reach;
            if let (true, Some(sight)) = (nearest > 0.5, stand.sight) {
                let (scale, near) = (1.0 / (z * pitch), 1.0 / nearest);
                let (x, y, size) = (wide * 0.5 + x * scale, tall * 0.5 - y * scale, bush.reach * near / pitch);
                let sides = [edge(x - size, width), edge(x + size, width), edge(y - size, height), edge(y + size, height)];
                if sides[0] >= sides[1] || sides[2] >= sides[3] || sight.masked(sides, near) {
                    continue;
                }
            }
            // 遠い所では、まとまりの中で前の方にあるものだけを、大きくして描く
            self.clumps.push(Clump { from: bush.from, to: bush.to, share: (FAR / z.max(1e-3)).clamp(LEAST, 1.0) });
        }
        cpu.run(Sprout { twigs, stand, canopy: self });
        self.order.sort_unstable();
    }
}

impl Renderer {
    // 今の絵で見える枝先を選んでおく。look の後に呼ぶ
    pub(crate) fn sprout(&mut self, scene: &Scene, camera: &Camera) {
        self.leaves = (!scene.air.twigs.list.is_empty()).then(|| scene.air.clone());
        if self.leaves.is_some() {
            let stand = Stand { sight: Some(&self.sight), ..Stand::new(scene, camera, (self.width, self.height), self.pitch(), &self.lamps, self.clock) };
            self.canopy.gather(&scene.air.twigs, &stand, self.cpu);
        }
    }

    // 選んでおいた枝先を描く。人物の後に呼ぶ
    pub(crate) fn foliage(&mut self) {
        let Some(air) = self.leaves.take().filter(|_| !self.canopy.sprays.is_empty()) else { return };
        // TILE 行ごとに、枝先の掛かる範囲の奥行きを用意する
        let Canopy { sprays, bands, .. } = &mut self.canopy;
        bands.clear();
        bands.resize(self.height.div_ceil(TILE), (u16::MAX, 0));
        for [left, right, top, bottom] in sprays.iter().map(|spray| spray.sides) {
            for band in &mut bands[top as usize / TILE..(bottom as usize).div_ceil(TILE)] {
                *band = (band.0.min(left), band.1.max(right));
            }
        }
        for (i, (left, right)) in bands.iter().enumerate().filter(|(_, (left, right))| left < right) {
            self.sight.sound(self.cpu, (*left as usize, *right as usize), (i * TILE, ((i + 1) * TILE).min(self.height)));
        }
        let (width, height, stride, across, cpu) = (self.width, self.height, self.stride(), self.sight.across(), self.cpu);
        cpu.run(Foliage { twigs: &air.twigs, canopy: &self.canopy, width, height, stride, across, pixels: &mut self.pixels, depth: &mut self.sight.depth });
    }
}

struct Sprout<'a> {
    twigs: &'a Twigs,
    stand: &'a Stand<'a>,
    canopy: &'a mut Canopy,
}

impl Job for Sprout<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Sprout { twigs, stand: &Stand { camera, size, pitch, sun, lamps, time, sight }, canopy: Canopy { clumps, sprays, order: lined, .. } } = self;
        let (width, height) = (size.0 as f32, size.1 as f32);
        let all = |v: Vec3| [v.x, v.y, v.z].map(|v| L::allf(v));
        let dot = |a: [L::V; 3], b: [L::V; 3]| L::addf(L::addf(L::mulf(a[0], b[0]), L::mulf(a[1], b[1])), L::mulf(a[2], b[2]));
        let (eye, right, up, forward, wind) = (all(camera.eye), all(camera.right), all(camera.up), all(camera.forward), all(WIND));
        let (toward, bright) = (all(sun.0), all(sun.1));
        let (zero, one, half, bare) = (L::zero(), L::allf(1.0), L::allf(0.5), L::all32(i32::MAX));
        let (middle, center) = (L::allf(width * 0.5), L::allf(height * 0.5));
        let (most, tallest) = (L::allf(width), L::allf(height));
        let (first, step) = (L::setf([0.0, 1.0, 2.0, 3.0]), L::allf(1.0 / pitch));
        for clump in clumps.iter() {
            let grown = L::allf(libm::sqrtf(1.0 / clump.share));
            let (count, share) = (1.0 / small(clump.to - clump.from), L::allf(clump.share));
            for i in (clump.from..clump.to).step_by(4) {
                let four: [&Twig; 4] = core::array::from_fn(|k| &twigs.list[(i + k).min(clump.to - 1)]);
                let gather = |read: fn(&Twig) -> f32| L::setf(four.map(read));
                let root = [gather(|twig| twig.root.x), gather(|twig| twig.root.y), gather(|twig| twig.root.z)];
                let way = [gather(|twig| twig.way.x), gather(|twig| twig.way.y), gather(|twig| twig.way.z)];
                let gap: [L::V; 3] = core::array::from_fn(|k| L::subf(root[k], eye[k]));
                let (length, far) = (L::sqrtf(dot(way, way)), L::sqrtf(dot(gap, gap)));
                // まとまりの中での順番が、描く割合の中に入るもの。向こうを向いて重なって見える所では、数を減らす
                let order = L::addf(L::allf(small(i)), first);
                let facing = L::mulf(L::and(dot(way, gap), bare), L::over(L::mulf(length, far)));
                let part = L::mulf(share, L::minf(L::addf(L::allf(ASIDE), L::mulf(facing, L::allf(1.0))), one));
                let left = L::mulf(L::subf(part, L::mulf(L::subf(order, L::allf(small(clump.from))), L::allf(count))), L::allf(1.0 / SLOW));
                // 風
                let along = L::addf(L::mulf(root[0], wind[0]), L::mulf(root[2], wind[2]));
                let own = L::mulf(order, L::allf(0.618_034));
                let own = L::subf(own, L::small(L::whole(own)));
                let swing = |pace: f32, spread: f32, own: L::V| wave::<L>(L::addf(L::subf(L::allf(time * pace), L::mulf(along, L::allf(spread))), own));
                let gust = L::addf(L::allf(0.55), L::mulf(swing(0.11, 0.025, zero), L::allf(0.45)));
                let swings = L::addf(swing(0.42, 0.13, L::mulf(own, L::allf(0.35))), L::mulf(swing(1.05, 0.2, own), L::allf(0.45)));
                let blown = L::mulf(L::mulf(L::mulf(length, gather(|twig| twig.sway)), gust), swings);
                // 画面の上での根元と、先への向き
                let (x, y, z) = (dot(gap, right), dot(gap, up), dot(gap, forward));
                let tip: [L::V; 3] = core::array::from_fn(|k| L::addf(way[k], L::mulf(blown, wind[k])));
                let (tx, ty, tz) = (L::addf(x, dot(tip, right)), L::addf(y, dot(tip, up)), L::addf(z, dot(tip, forward)));
                let deep = L::mulf(L::addf(z, tz), half);
                let shown = L::and(L::and(L::moref(left, zero), L::moref(deep, L::allf(NEAR.0))), L::moref(L::minf(z, tz), L::allf(0.05)));
                if L::signs(shown) == 0 {
                    continue;
                }
                let size = L::mulf(L::mulf(grown, L::minf(left, one)), L::minf(L::mulf(L::subf(deep, L::allf(NEAR.0)), L::allf(1.0 / (NEAR.1 - NEAR.0))), one));
                let near = L::divf(one, deep);
                let (a, b, scale) = (L::divf(step, z), L::divf(step, tz), L::mulf(near, step));
                let (x, y) = (L::addf(middle, L::mulf(x, a)), L::subf(center, L::mulf(y, a)));
                let (dx, dy) = (L::subf(L::addf(middle, L::mulf(tx, b)), x), L::subf(L::subf(center, L::mulf(ty, b)), y));
                // 先が目の方を向いているものは、短くなりすぎないようにする
                let seen = L::addf(L::addf(L::mulf(dx, dx), L::mulf(dy, dy)), L::allf(1e-4));
                let full = L::mulf(length, scale);
                let long = L::sqrtf(L::addf(seen, L::mulf(L::maxf(L::subf(L::mulf(full, full), seen), zero), L::allf(SHORT * SHORT))));
                let unit = L::divf(one, L::sqrtf(seen));
                let (dx, dy, long) = (L::mulf(dx, unit), L::mulf(dy, unit), L::mulf(long, size));
                let breadth = L::mulf(L::mulf(gather(|twig| twig.wide), scale), size);
                let side = L::mulf(L::and(breadth, bare), half);
                let (tx, ty) = (L::addf(x, L::mulf(dx, long)), L::addf(y, L::mulf(dy, long)));
                let (ex, ey) = (L::mulf(L::and(dy, bare), side), L::mulf(L::and(dx, bare), side));
                // 画素の真ん中が中にある範囲
                let edge = |v: L::V, most: L::V| L::small(L::whole(L::minf(L::maxf(L::addf(v, half), zero), most)));
                let (from, to) = (edge(L::subf(L::minf(x, tx), ex), most), edge(L::addf(L::maxf(x, tx), ex), most));
                let (top, bottom) = (edge(L::subf(L::minf(y, ty), ey), tallest), edge(L::addf(L::maxf(y, ty), ey), tallest));
                let area = L::mulf(long, side);
                let shown = L::and(L::and(shown, L::moref(area, L::allf(0.3))), L::and(L::moref(to, from), L::moref(bottom, top)));
                let shown = L::signs(shown);
                if shown == 0 {
                    continue;
                }
                // 日の光のうち、目の方へ返る分。葉はいろいろな向きに付いているので、横から見ると暗い
                let turn = L::mulf(L::mulf(dot(gap, toward), L::over(far)), half);
                let shine = |h: L::V| L::mulf(h, L::addf(L::allf(0.3), L::mulf(h, L::allf(0.7))));
                let (front, back) = (shine(L::subf(half, turn)), shine(L::addf(half, turn)));
                let sunny = gather(|twig| twig.sunny);
                let color = |k: usize, back_share: f32, soft: L::V| {
                    let direct = L::addf(L::mulf(front, L::allf(FRONT)), L::mulf(back, L::allf(back_share)));
                    L::addf(soft, L::mulf(L::mulf(direct, bright[k]), sunny))
                };
                let light = [
                    color(0, BACK.x, gather(|twig| twig.soft.x)),
                    color(1, BACK.y, gather(|twig| twig.soft.y)),
                    color(2, BACK.z, gather(|twig| twig.soft.z)),
                ];
                // 絵の横は、軸に直角な向き。縦は、先が 0 で根元が 1
                let (ux, uy) = (L::divf(L::subf(zero, dy), breadth), L::divf(dx, breadth));
                let tall = L::divf(one, long);
                let (vx, vy) = (L::subf(zero, L::mulf(dx, tall)), L::subf(zero, L::mulf(dy, tall)));
                let (cx, cy) = (L::subf(from, x), L::subf(top, y));
                let u = L::addf(half, L::addf(L::mulf(cx, ux), L::mulf(cy, uy)));
                let v = L::addf(one, L::addf(L::mulf(cx, vx), L::mulf(cy, vy)));
                // 絵の 1 点が画面の 1 画素に占める面積の逆数から、段を選ぶ
                let texels = L::mulf(L::over(area), L::allf((SIDE * SIDE) as f32 / (2.0 * 1.96)));
                let paint = |light: [L::V; 3]| {
                    let part = |v: L::V| L::whole(L::minf(L::addf(cbrt::<L>(L::maxf(v, L::allf(1e-6)), 255.0 / 1.587_401_1), half), L::allf(255.0)));
                    let [r, g, b] = light.map(part);
                    L::or(L::or(L::shl32::<16>(r), L::shl32::<8>(g)), L::or(b, L::and(codes::<L>(deep), L::all32(0xFF00_0000u32 as i32))))
                };
                let colors = if lamps.is_empty() {
                    L::get32(paint(light))
                } else {
                    let mut own = light.map(|v| L::getf(v));
                    for k in 0..4 {
                        let light = arriving(lamps, four[k].root + four[k].way * 0.5) * 0.6;
                        (own[0][k], own[1][k], own[2][k]) = (own[0][k] + light.x, own[1][k] + light.y, own[2][k] + light.z);
                    }
                    L::get32(paint(own.map(|v| L::setf(v))))
                };
                let [near, from, to, top, bottom, texels] = [near, from, to, top, bottom, texels].map(|v| L::getf(v));
                let [u, v, ux, uy, vx, vy] = [u, v, ux, uy, vx, vy].map(|v| L::getf(v));
                for k in (0..4.min(clump.to - i)).filter(|k| shown >> k & 1 != 0) {
                    let sides = [from[k], to[k], top[k], bottom[k]].map(|v| v as i32 as usize);
                    if sight.is_some_and(|sight| sight.masked(sides, near[k])) {
                        continue;
                    }
                    let level = ((texels[k].to_bits() >> 23) as i32 - 127 + 2).max(0) >> 1;
                    lined.push((near[k].to_bits() as u64) << 32 | sprays.len() as u64);
                    sprays.push(Spray {
                        near: near[k],
                        sides: sides.map(|v| v as u16),
                        at: [u[k], v[k]],
                        across: [ux[k], vx[k]],
                        down: [uy[k], vy[k]],
                        kind: four[k].kind,
                        level: level.min(STEPS as i32 - 1) as u8,
                        color: colors[k],
                    });
                }
            }
        }
    }
}

struct Foliage<'a> {
    twigs: &'a Twigs,
    canopy: &'a Canopy,
    width: usize,
    height: usize,
    stride: usize,
    across: usize,
    pixels: &'a mut [u32],
    depth: &'a mut [u32],
}

impl Job for Foliage<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Foliage { twigs, canopy, width, height, stride, across, pixels, depth } = self;
        assert!(width % 4 == 0 && stride >= width && across >= width && pixels.len() >= (height - 1) * stride + width && depth.len() >= height * across);
        let (zero, whole, middle, round) = (L::zero(), L::all32(256), L::all32(127), L::all16(128));
        let (order, high, sign) = (L::order(), L::all32(-65536), L::all32(i32::MIN));
        for spray in canopy.sprays() {
            let side = SIDE >> spray.level;
            let picture = &twigs.pictures[place(twigs.kinds, spray.level as usize, spray.kind as usize)..][..side * side];
            let (above, below) = (picture.as_ptr(), picture[side..].as_ptr());
            let (limit, step) = (L::all32((side as i32 - 2) << 16 | (side as i32 - 2)), L::all32((side as i32) << 16 | 1));
            let last = L::all16((side as i32 * 128 - 129) as i16); // 絵の端の点の、すぐ手前
            // 光は、2 画素ずつ、16 ビットに広げておく
            let power = L::all32(spray.color as i32);
            let power = L::low8(power, power);
            let near = L::all32((spray.near * DEPTH) as i32);
            let [left, right, top, bottom] = spray.sides.map(|v| v as usize);
            debug_assert!(right <= width && bottom <= height);

            // 葉のある範囲を、横、縦、斜め 2 つの帯の重なりで囲む。行ごとに、それぞれの帯に入る所と出る所を進める
            let four = |[u, v]: [f32; 2]| L::setf([u, v, u + v, u - v]);
            let (start, across_by, down_by) = (four(spray.at), four(spray.across), four(spray.down));
            let steep = L::or(L::and(across_by, sign), L::maxf(L::without(across_by, sign), L::allf(1e-6)));
            let turn = L::divf(L::allf(1.0), steep);
            let frame = &twigs.frames[spray.kind as usize];
            let spare = L::mulf(L::setf([1.0, 1.0, 1.4, 1.4]), L::allf(1.0 / side as f32));
            let begin = L::subf(L::subf(L::setf(frame[0]), spare), start);
            let end = L::subf(L::addf(L::setf(frame[1]), spare), start);
            let (begin, end) = (L::mulf(begin, turn), L::mulf(end, turn));
            let slope = L::subf(zero, L::mulf(down_by, turn));
            let inset = L::addf(L::mulf(slope, L::allf(0.5)), L::allf(0.5));
            let (mut enter, mut leave) = (L::addf(L::minf(begin, end), inset), L::addf(L::maxf(begin, end), inset));
            let bound = L::setf([0.0, -((right - left) as f32), 0.0, 0.0]);

            // 絵の上の位置は、上の 16 ビットを 1/128 点の刻みにした、32 ビットの整数で進める
            let fine = side as f32 * 128.0 * 65536.0;
            let fixed = |v: f32| (v * fine) as i64 as i32;
            let steps = spray.across.map(fixed);
            let ramps = steps.map(|by| L::set32([0, by, by.wrapping_mul(2), by.wrapping_mul(3)]));
            let skips = steps.map(|by| L::all32(by.wrapping_mul(4)));
            let falls = spray.down.map(fixed);
            let mut at: [i32; 2] = core::array::from_fn(|k| fixed(spray.at[k] + (spray.across[k] + spray.down[k]) * 0.5) - (64 << 16));
            for y in top..bottom {
                let ends = L::subf(zero, leave);
                let most = L::maxf(L::low32s(enter, ends), L::up32s(enter, ends));
                let most = L::whole(L::maxf(L::maxf(most, L::up64(most, most)), bound));
                let (from, to) = (left as i32 + L::low32(most) as i32, left as i32 - L::low32(L::slip(most, most)) as i32);
                let row = at;
                at = [at[0].wrapping_add(falls[0]), at[1].wrapping_add(falls[1])];
                (enter, leave) = (L::addf(enter, slope), L::addf(leave, slope));
                if from >= to {
                    continue;
                }
                let from = from & !3;
                let ahead = from - left as i32;
                let (from, to) = (from as usize, to as usize);
                let begin = |k: usize| L::add32(L::all32(row[k].wrapping_add(steps[k].wrapping_mul(ahead))), ramps[k]);
                let (mut u, mut v) = (begin(0), begin(1));
                unsafe {
                    let line = pixels.as_mut_ptr().add(y * stride);
                    let deep = depth.as_mut_ptr().add(y * across);
                    let mut x = from;
                    while x < to {
                        let spot = L::or(L::shr32::<16>(u), L::and(v, high));
                        (u, v) = (L::add32(u, skips[0]), L::add32(v, skips[1]));
                        let to: *mut u8 = deep.add(x).cast();
                        let line: *mut u8 = line.add(x).cast();
                        x += 4;
                        let old = L::load_a(to);
                        let seen = L::more32(near, old);
                        if L::signs(seen) == 0 {
                            continue;
                        }
                        let spot = L::max16(L::min16(spot, last), zero);
                        let color = L::and(L::four(above, below, spot, limit, step, order, None), seen);
                        let cover = L::shr32::<24>(color);
                        let rest = L::sub32(whole, L::add32(cover, L::shr32::<7>(cover)));
                        let rest = L::or(rest, L::shl32::<16>(rest));
                        let back = L::load_a(line);
                        // 8 ビットの小数を付けて、下の色の残る分と足す
                        let mix = |back: L::V, rest: L::V, color: L::V| {
                            let sum = L::add16(L::mul16(back, rest), L::high16(color, power));
                            L::shr16::<8>(L::adds16(sum, round))
                        };
                        let low = mix(L::low8(back, zero), L::low32s(rest, rest), L::low8(zero, color));
                        let up = mix(L::up8(back, zero), L::up32s(rest, rest), L::up8(zero, color));
                        L::store_a(line, L::pack16(low, up));
                        L::store_a(to, L::pick(L::more32(cover, middle), near, old));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lanes::Aligned;
    use alloc::vec;

    const SIZE: (usize, usize) = (64, 48);

    fn twig(x: f32, z: f32, soft: Vec3) -> Twig {
        Twig { root: v3(x, -0.3, z), way: v3(0.1, 0.6, 0.0), wide: -0.5, kind: 0, sway: 0.0, soft, sunny: 0.0 }
    }

    // 丸い葉が 1 枚の絵
    fn twigs(list: Vec<Twig>) -> Twigs {
        let middle = SIDE as f32 * 0.5 - 0.5;
        Twigs::new(list, (0..SIDE * SIDE).map(|i| {
            let (x, y) = (small(i % SIDE) - middle, small(i / SIDE) - middle);
            if x * x + y * y < 50.0 * 50.0 { 0xFFFF_FFFF } else { 0 }
        }).collect())
    }

    // 絵の右半分には、2.5 m 先に壁がある
    fn drawn(twigs: &Twigs, cpu: Cpu) -> (Aligned, Aligned) {
        let ((width, height), camera) = (SIZE, Camera::new(Vec3::default(), 0.0, 0.0));
        let mut canopy = Canopy::default();
        canopy.gather(twigs, &Stand { camera: &camera, size: SIZE, pitch: 2.0 / width as f32, sun: (v3(0.0, 1.0, 0.0), Vec3::default()), lamps: &[], time: 3.0, sight: None }, cpu);
        let across = width + 16;
        let (mut pixels, mut depth) = (Aligned::default(), Aligned::default());
        (pixels.resize(width * height), depth.resize(across * height));
        (0..across * height).filter(|i| i % across >= width / 2).for_each(|i| depth[i] = (DEPTH / 2.5) as u32);
        cpu.run(Foliage { twigs, canopy: &canopy, width, height, stride: width, across, pixels: &mut pixels, depth: &mut depth });
        (pixels, depth)
    }

    #[test]
    fn every_cpu_draws_the_same() {
        let at = |x: usize, y: usize| y * SIZE.0 + x;
        let twigs = twigs(vec![twig(-0.7, 2.0, v3(4.0, 0.5, 0.5)), twig(0.6, 2.0, v3(0.5, 4.0, 0.5)), twig(1.7, 4.0, v3(4.0, 4.0, 4.0))]);
        let (plain, deep) = drawn(&twigs, Cpu::every()[0]);
        // 左の赤い葉、右の壁の手前の緑の葉。壁の奥の葉は出ない
        let (red, green) = (plain[at(22, 24)], plain[at(42, 24)]);
        assert!(red >> 16 & 255 > 250 && (100..150).contains(&(red >> 8 & 255)) && green >> 8 & 255 > 250 && red >> 24 == crate::air::code(2.0) >> 24, "{red:x} {green:x}");
        assert!([(47, 24), (48, 24), (5, 24), (22, 2)].iter().all(|&(x, y)| plain[at(x, y)] & 0xFFFC_FCFC == 0));
        assert_eq!(deep[24 * (SIZE.0 + 16) + 22], (DEPTH / 2.0) as u32);
        for cpu in Cpu::every() {
            let (found, _) = drawn(&twigs, cpu);
            for (i, (a, b)) in plain.iter().zip(&*found).enumerate() {
                assert!([0, 8, 16, 24].iter().all(|shift| (a >> shift & 255).abs_diff(b >> shift & 255) < 6), "{cpu:?} {i} {a:x} {b:x}");
            }
        }
    }

    // 縮めた段でも、葉の色は薄まらず、濃さだけが減る
    #[test]
    fn small_steps_keep_the_color() {
        let twigs = twigs(vec![twig(0.0, 2.0, v3(1.0, 1.0, 1.0))]);
        for level in 0..STEPS {
            let side = SIDE >> level;
            let picture = &twigs.pictures[place(1, level, 0)..][..side * side];
            assert!(picture.iter().all(|texel| (texel & 255).abs_diff(texel >> 24) < 3) && picture[side * side / 2 + side / 2] >> 24 > 250 && picture[side / 2] == 0, "{level}");
        }
        assert_eq!(twigs.pictures.len(), place(1, STEPS, 0));
    }
}
