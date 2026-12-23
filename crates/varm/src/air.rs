// 空気に散る光。霞や埃に当たった光が、窓から差す光の筋や、照明のまわりの明るみになって見える。
// 空間の升ごとの明るさは bake が焼いてある。絵を描くたびに、画面の粗い格子から視線に沿って足し集め、奥行きに応じて色に足す
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::MAX;
use crate::math::{Camera, Vec3, small, v3};
use crate::scene::Scene;
use crate::simd::Cpu;
use crate::twigs::Twigs;
use alloc::sync::Arc;
use alloc::vec::Vec;
use compression::deflate::Deflate;
use compression::inflate::Format;

const MAGIC: u32 = 0x3552_4941; // "AIR5"
pub const ROOF: f32 = 0.1;

pub const COLUMNS: (usize, usize) = (33, 25); // 視線の格子の、横と縦の点の数。端の点は画面の端に当たる
pub const SLICES: usize = 16; // 奥行きの区切りの数
pub const FAR: f32 = 80.0; // これより遠くの霞は足さない（m）
pub const SKY: f32 = 25.0; // 空には、この奥行きまでの分を足す。空の絵には、その奥の霞がもう描いてある
pub const SHIFT: f32 = 1.5; // 奥行きの区切りは、この分を足した値の対数で等間隔に置く
pub const SHAFT: f32 = 5.0; // 日なたの升に加わる光は、日の光を 4 で割った散り方の、この倍にして、日の筋を目立たせる
const FINE: u32 = 88; // code で、log の値の 1 段を何段に分けるかを決める倍率。FAR が 255 に収まる一番細かいもの
const FORWARD: f32 = 0.3; // 散る光の半分が、来た向きのまま前へ散る偏り。残りの半分は、どの向きにも同じだけ散る

// 空間の升ごとの明るさ
#[derive(Clone, Default)]
pub struct Air {
    pub corner: Vec3, // 最初の升の真ん中
    pub cell: f32,    // 升の一辺（m）
    pub haze: f32, // 1 m 進む間に、霞や埃に当たって散る光の割合。場所ごとの濃さの違いは、升の明るさに含めてある。0 なら霞がない
    pub fade: f32, // 1 m 進む間に、奥の光が減る割合
    pub sun: Vec3, // 日なたの升に加わる光
    pub snow: f32, // 降る雪の量。1 で本降り。0 なら降らない
    pub roof: Vec<u8>, // 横と奥行きの升ごとの、空から見て一番高い所の、corner からの高さ（ROOF m を 1 とする）。雪は、これより下には降らない
    pub steam: Vec<(Vec3, Vec3)>, // 湯気の立つ箱
    pub bulbs: Vec<Bulb>,
    pub twigs: Twigs, // 木や生け垣の枝先
    // 横、縦、奥行きの升の数と、升ごとの 日の当たる割合 << 24 | 赤 << 16 | 緑 << 8 | 青。色は、まわりから届く光の平均（light::encode した値）。
    // 2 つ目からは、升の一辺を倍にしたもの
    pub levels: Vec<([usize; 3], Vec<u32>)>,
}

// 飾りの電球 1 つ。小さくて形は見えないので、面ではなく光の粒として描く
#[derive(Clone, Copy)]
pub struct Bulb {
    pub at: Vec3,
    pub radius: f32,
    pub color: Vec3,
    pub wink: f32, // またたきの深さ。0 なら点いたまま、1 なら消えるまで暗くなる
}

impl Air {
    // 日の光の強さ
    pub fn sunlight(&self) -> Vec3 {
        self.sun * (4.0 / SHAFT)
    }

    // マップのデータの後ろに付ける
    pub fn tail(&self) -> Vec<u8> {
        let mut data = Vec::new();
        [self.corner, self.sun, v3(self.cell, self.haze, self.fade), v3(self.snow, 0.0, 0.0)].into_iter().flat_map(|v| [v.x, v.y, v.z]).for_each(|v| data.extend(v.to_le_bytes()));
        data.push(self.levels.len() as u8);
        for (size, texels) in &self.levels {
            size.iter().for_each(|v| data.extend((*v as u16).to_le_bytes()));
            // となりとの差にして、色ごとに並べる
            for shift in [0, 8, 16, 24] {
                let mut last = 0;
                data.extend(texels.iter().map(|texel| {
                    let value = (texel >> shift) as u8;
                    value.wrapping_sub(core::mem::replace(&mut last, value))
                }));
            }
        }
        data.extend(&self.roof);
        data.push(self.steam.len() as u8);
        self.steam.iter().flat_map(|(min, max)| [min.x, min.y, min.z, max.x, max.y, max.z]).for_each(|v| data.extend(v.to_le_bytes()));
        data.extend((self.bulbs.len() as u16).to_le_bytes());
        for bulb in &self.bulbs {
            [bulb.at.x, bulb.at.y, bulb.at.z].into_iter().for_each(|v| data.extend(v.to_le_bytes()));
            let color = crate::light::pack(bulb.color).to_le_bytes();
            data.extend([(bulb.radius * 1000.0 + 0.5) as u8, color[0], color[1], color[2], (bulb.wink * 255.0 + 0.5) as u8]);
        }
        self.twigs.write(&mut data);
        let mut deflate = Deflate::new(Format::Zlib);
        deflate.feed(&data);
        let mut tail = deflate.finish();
        let len = tail.len() as u32;
        [data.len() as u32, len, MAGIC].into_iter().for_each(|v| tail.extend(v.to_le_bytes()));
        tail
    }

    fn read(mut data: &[u8]) -> Option<Air> {
        let mut take = |len: usize| {
            let (head, rest) = data.split_at_checked(len)?;
            data = rest;
            Some(head)
        };
        let reals = |data: &[u8]| -> Vec<f32> { data.as_chunks::<4>().0.iter().map(|v| f32::from_le_bytes(*v)).collect() };
        let vec = |reals: &[f32]| v3(reals[0], reals[1], reals[2]);
        let head = reals(take(48)?);
        let mut air = Air { corner: vec(&head), sun: vec(&head[3..]), cell: head[6], haze: head[7], fade: head[8], snow: head[9], ..Air::default() };
        for _ in 0..take(1)?[0] {
            let sides = take(6)?;
            let size: [usize; 3] = core::array::from_fn(|i| u16::from_le_bytes([sides[i * 2], sides[i * 2 + 1]]) as usize);
            let count = size.iter().try_fold(1usize, |all, v| (*v >= 2).then(|| all.checked_mul(*v))?)?;
            let planes = take(count.checked_mul(4)?)?;
            let mut texels = alloc::vec![0; count];
            for (plane, shift) in planes.chunks_exact(count).zip([0, 8, 16, 24]) {
                let mut last = 0u8;
                for (texel, value) in texels.iter_mut().zip(plane) {
                    last = last.wrapping_add(*value);
                    *texel |= (last as u32) << shift;
                }
            }
            air.levels.push((size, texels));
        }
        air.roof = take(air.levels.first().map_or(0, |(size, _)| size[0] * size[2]))?.to_vec();
        let count = take(1)?[0] as usize;
        air.steam = reals(take(count * 24)?).chunks_exact(6).map(|v| (vec(v), vec(&v[3..]))).collect();
        let count = take(2)?;
        let bulbs = take(u16::from_le_bytes([count[0], count[1]]) as usize * 17)?.as_chunks::<17>().0;
        air.bulbs = bulbs.iter().map(|data| Bulb {
            at: vec(&reals(&data[..12])),
            radius: data[12] as f32 * 0.001,
            color: crate::light::unpack(u32::from_le_bytes([data[13], data[14], data[15], 0])),
            wink: data[16] as f32 * (1.0 / 255.0),
        }).collect();
        air.twigs = Twigs::read(take)?;
        (air.cell > 0.0).then_some(air)
    }

    // 升の番号。外なら None
    fn place(&self, p: Vec3) -> Option<[usize; 3]> {
        let size = self.levels.first()?.0;
        let at = (p - self.corner) * (1.0 / self.cell) + v3(0.5, 0.5, 0.5);
        let inside = at.x >= 0.0 && at.y >= 0.0 && at.z >= 0.0 && at.x < small(size[0]) && at.y < small(size[1]) && at.z < small(size[2]);
        inside.then_some([at.x as usize, at.y as usize, at.z as usize])
    }

    // p の升から目に届く光。濃さが haze のときの、1 m 分の haze 倍になる前の値
    pub fn seen(&self, p: Vec3) -> Option<Vec3> {
        let [x, y, z] = self.place(p)?;
        let (size, texels) = &self.levels[0];
        let texel = texels[(z * size[1] + y) * size[0] + x];
        Some(crate::light::unpack(texel & 0xFF_FFFF) + self.sun * (small((texel >> 24) as usize) * (1.0 / 255.0)))
    }

    // p に雪が降ってくるか
    pub fn falls(&self, p: Vec3) -> bool {
        self.place(p).is_some_and(|[x, _, z]| p.y - self.corner.y > small(self.roof[z * self.levels[0].0[0] + x] as usize) * ROOF)
    }

    pub fn clear(&self) -> bool {
        self.haze <= 0.0 || self.levels.is_empty()
    }
}

// data を、マップと空気に分ける
pub(crate) fn split(data: &[u8]) -> (&[u8], Air) {
    let found = || {
        let (rest, tail) = data.split_at_checked(data.len().checked_sub(12)?)?;
        let [size, len, magic] = [0, 4, 8].map(|i| u32::from_le_bytes(tail[i..i + 4].try_into().unwrap()));
        if magic != MAGIC {
            return None;
        }
        let (rest, packed) = rest.split_at_checked(rest.len().checked_sub(len as usize)?)?;
        Some((rest, Air::read(&crate::scene::unpack(packed, size as usize)?)?))
    };
    found().unwrap_or((data, Air::default()))
}

// 後ろに付いているものを除いた、マップだけのデータ
pub fn cut(data: &[u8]) -> &[u8] {
    split(crate::dome::split(crate::minimap::Minimap::split(data).0).0).0
}

// 対数のだいたいの値。2 の累乗の間は直線でつなぐので、逆の計算と必ず合う
fn log(v: f32) -> f32 {
    small((v.to_bits() >> 8) as usize) * (1.0 / 32768.0)
}

fn power(v: f32) -> f32 {
    f32::from_bits(((v * 32768.0) as u32) << 8)
}

// 区切り i の奥行き
fn slice(i: f32) -> f32 {
    let (from, to) = (log(SHIFT), log(SHIFT + FAR));
    power(from + (to - from) * i / SLICES as f32) - SHIFT
}

// 画素の一番上の 8 ビットに入れる、奥行きの番号。霞を画素ごとに掛けるのに使う。区切りと同じく、SHIFT を足した値の対数で等間隔。
// ふちをなめらかにするとき、色と一緒に混ぜれば、霞も同じ割合で混ざる
pub(crate) const fn code(z: f32) -> u32 {
    (((if z < FAR { z } else { FAR }) + SHIFT).to_bits() - SHIFT.to_bits()).wrapping_mul(FINE) & 0xFF00_0000
}

// 4 つの奥行きの、code の番号を一番上の 8 ビットに置いた数。下の 24 ビットは、番号の間の位置
#[inline(always)]
pub(crate) fn codes<L: Lanes>(z: L::V) -> L::V {
    let bits = L::sub32(L::addf(L::minf(z, L::allf(FAR)), L::allf(SHIFT)), L::all32(SHIFT.to_bits() as i32));
    // FINE 倍
    L::add32(L::shl32::<6>(bits), L::add32(L::shl32::<4>(bits), L::shl32::<3>(bits)))
}

// 番号 code の、区切り SLICES 個の上での位置
#[inline(always)]
fn deep(code: u8) -> f32 {
    const STEP: f32 = SLICES as f32 * (1u32 << 24) as f32 / (FINE as f32 * ((SHIFT + FAR).to_bits() - SHIFT.to_bits()) as f32);
    (small(code as usize) + 0.5) * STEP
}

// count 個並んだ升のうち i 番目の真ん中がある所の、格子の点（nodes 個）の番号と、次の点までの間での位置
fn spot(i: usize, count: usize, nodes: usize) -> (usize, f32) {
    let at = (small(i) + 0.5) * small(nodes - 1) / small(count);
    (at as usize, at - small(at as usize))
}

// 升（post::CELL 画素四方）の中の、画素の奥行きの番号
#[derive(Clone, Copy, Default)]
pub(crate) struct Deep {
    pub low: [u8; 4], // 縦横に半分ずつ分けた所（左上、右上、左下、右下）ごとの、一番手前
    pub high: [u8; 4], // 一番奥
    pub middle: u8, // 升の真ん中
}

// となり合う 4 つの升の真ん中を角とする四角の中の、奥行きの番号の範囲
#[derive(Clone, Copy, Default)]
pub(crate) struct Range {
    pub near: u8,
    pub far: u8,
    // 角の升の真ん中も含めた範囲。画面の端の外の角は、一番近い升
    pub low: u8,
    pub high: u8,
}

// 絵を描いたときの、霞を求めるのに要るもの
struct View {
    air: Arc<Air>,
    camera: Camera,
    half: (f32, f32), // 画面の端の傾き
    sun: Vec3,
    share: f32,
}

// 視線の格子の上に足し集めた光
#[derive(Default)]
pub struct Mist {
    pub nodes: Aligned, // 点ごとに SLICES + 1 個の、足す光（青、緑、赤）と、奥の光が残る割合。f32
    pub(crate) share: Option<f32>, // 次の begin で、霞の濃さに掛ける割合
    view: Option<View>, // 霞のないマップでは None
    size: (usize, usize), // 升の数
    pub(crate) ranges: Vec<Range>, // 四角ごと。横と縦に、升の数 + 1 個
}

impl Mist {
    // これから描く絵のマップと目を覚えておく
    pub(crate) fn begin(&mut self, scene: &Scene, camera: &Camera, half: (f32, f32)) {
        let share = self.share.take().unwrap_or(1.0);
        self.view = (!scene.air.clear()).then(|| View { air: scene.air.clone(), camera: *camera, half, sun: scene.sun, share });
    }

    // 描き終えた絵の、升ごとの奥行き deeps（size 個）から、升の真ん中での、足す光と残る割合を cells に入れる。霞がなければ false
    pub(crate) fn settle(&mut self, deeps: &[Deep], size: (usize, usize), cells: &mut Aligned, cpu: Cpu) -> bool {
        let Some(View { air, camera, half, sun, share }) = self.view.take() else { return false };
        self.size = size;
        self.measure(deeps);
        self.gather(&air, &camera, half, sun, share, self.reach().as_flattened(), cpu);
        cells.resize(size.0 * size.1 * 4);
        cpu.run(Spread { mist: self, deeps, cells });
        true
    }

    // 四角ごとの、奥行きの範囲を求める
    fn measure(&mut self, deeps: &[Deep]) {
        let (wide, tall) = self.size;
        assert!(deeps.len() == wide * tall);
        self.ranges.resize((wide + 1) * (tall + 1), Range::default());
        for (y, line) in self.ranges.chunks_exact_mut(wide + 1).enumerate() {
            let row = |y: usize| &deeps[y.min(tall - 1) * wide..][..wide];
            // 画面の端の外は、端の升の、反対側の半分を見る
            let ((above, a), (below, b)) = ((row(y.saturating_sub(1)), if y > 0 { 2 } else { 0 }), (row(y), if y < tall { 0 } else { 2 }));
            for (x, range) in line.iter_mut().enumerate() {
                let ((left, l), (right, r)) = ((x.saturating_sub(1), (x > 0) as usize), (x.min(wide - 1), (x == wide) as usize));
                let four = [(&above[left], a + l), (&above[right], a + r), (&below[left], b + l), (&below[right], b + r)];
                let near = four[0].0.low[four[0].1].min(four[1].0.low[four[1].1]).min(four[2].0.low[four[2].1]).min(four[3].0.low[four[3].1]);
                let far = four[0].0.high[four[0].1].max(four[1].0.high[four[1].1]).max(four[2].0.high[four[2].1]).max(four[3].0.high[four[3].1]);
                let low = four.iter().fold(near, |low, (deep, _)| low.min(deep.middle));
                let high = four.iter().fold(far, |high, (deep, _)| high.max(deep.middle));
                *range = Range { near, far, low, high };
            }
        }
    }

    // 格子の点ごとの、足し集める区切りの数。その点を読む四角のうち、一番奥のものに合わせる
    fn reach(&self) -> [[u8; COLUMNS.0]; COLUMNS.1] {
        let (wide, tall) = self.size;
        // 四角の角の升を求めるのに読む、点の範囲
        let nodes = |i: usize, count: usize, nodes: usize| spot(i.saturating_sub(1), count, nodes).0..spot(i.min(count - 1), count, nodes).0 + 2;
        let mut reach = [[0u8; COLUMNS.0]; COLUMNS.1];
        for (y, line) in self.ranges.chunks_exact(wide + 1).enumerate() {
            let mut far = [0u8; COLUMNS.0];
            for (x, range) in line.iter().enumerate() {
                far[nodes(x, wide, COLUMNS.0)].iter_mut().for_each(|far| *far = (*far).max(range.high));
            }
            for row in &mut reach[nodes(y, tall, COLUMNS.1)] {
                row.iter_mut().zip(&far).for_each(|(reach, far)| *reach = (*reach).max(*far));
            }
        }
        reach.map(|row| row.map(|code| (deep(code) as u8 + 1).min(SLICES as u8)))
    }

    // 画面の端の傾きが half の絵の分を求める。share は霞の濃さに掛ける割合、reach は、点ごとの、足し集める区切りの数
    #[allow(clippy::too_many_arguments)]
    pub fn gather(&mut self, air: &Air, camera: &Camera, half: (f32, f32), sun: Vec3, share: f32, reach: &[u8], cpu: Cpu) {
        self.nodes.resize(COLUMNS.0 * COLUMNS.1 * (SLICES + 1) * 4);
        cpu.run(Gather { air, camera, half, sun, haze: air.haze * share, fade: air.fade * share, reach, nodes: &mut self.nodes });
    }

    // 升 (x, y) の真ん中で、奥行きの番号が code の所の、足す光と残る割合
    #[inline(always)]
    pub(crate) fn at<L: Lanes>(&self, x: usize, y: usize, code: u8) -> L::V {
        self.read::<L>(spot(x, self.size.0, COLUMNS.0), spot(y, self.size.1, COLUMNS.1), code)
    }

    // 四角 (x, y) の真ん中で、奥行きの番号が code の所の、足す光と残る割合
    #[inline(always)]
    pub(crate) fn between<L: Lanes>(&self, x: usize, y: usize, code: u8) -> L::V {
        let spot = |i: usize, count: usize, nodes: usize| {
            let at = small(i * (nodes - 1)) / small(count);
            let node = (at as usize).min(nodes - 2);
            (node, at - small(node))
        };
        self.read::<L>(spot(x, self.size.0, COLUMNS.0), spot(y, self.size.1, COLUMNS.1), code)
    }

    #[inline(always)]
    fn read<L: Lanes>(&self, (column, fx): (usize, f32), (row, fy): (usize, f32), code: u8) -> L::V {
        let mix = |a: L::V, b: L::V, part: L::V| L::addf(a, L::mulf(L::subf(b, a), part));
        let at = deep(code);
        let first = (at as usize).min(SLICES - 1);
        let nodes = &self.nodes[((row * COLUMNS.0 + column) * (SLICES + 1) + first) * 4..][..((COLUMNS.0 + 1) * (SLICES + 1) + 2) * 4];
        let part = L::allf(at - small(first));
        let read = |node: usize| unsafe {
            let at = nodes.as_ptr().add(node * (SLICES + 1) * 4);
            mix(L::load_a(at.cast()), L::load_a(at.add(4).cast()), part)
        };
        let fx = L::allf(fx);
        mix(mix(read(0), read(1), fx), mix(read(COLUMNS.0), read(COLUMNS.0 + 1), fx), L::allf(fy))
    }
}

struct Gather<'a> {
    air: &'a Air,
    camera: &'a Camera,
    half: (f32, f32),
    sun: Vec3,
    haze: f32,
    fade: f32,
    reach: &'a [u8],
    nodes: &'a mut [u32],
}

// 区切り 1 つの、読む所
struct Step<'a, V> {
    texels: &'a [u32],
    size: [usize; 3],
    scale: f32, // 升 1 つを単位にする割合と、ずれ
    shift: f32,
    wide: f32, // 区切りの厚み
    at: [f32; 2], // 読む奥行き
    count: usize, // そのうち、使う数
    limit: V,
}

impl Job for Gather<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Gather { air, camera, half, sun, haze, fade, reach, nodes } = self;
        let (all, zero) = (L::allf, L::zero());
        let vec = |v: Vec3| L::setf([v.x, v.y, v.z, 0.0]);
        let steps: [Step<L::V>; SLICES] = core::array::from_fn(|i| {
            let (from, to) = (slice(i as f32), slice(i as f32 + 1.0));
            let wide = to - from;
            // 読む間隔より細かい升は、間を飛ばさないよう、縮めたもので読む
            let level = (0..air.levels.len() - 1).take_while(|level| wide * 0.5 > air.cell * 1.7 * small(1 << level)).count();
            let (size, texels) = &air.levels[level];
            let size = *size;
            assert!(texels.len() == size[0] * size[1] * size[2] && size.iter().all(|v| *v >= 2));
            let part = 1.0 / small(1 << level);
            let [a, b, c] = size.map(|v| small(v) - 1.001);
            // 薄い区切りは、真ん中の 1 か所だけ読む
            let (at, count) = if wide < air.cell * 2.0 { ([from + wide * 0.5; 2], 1) } else { ([from + wide * 0.25, from + wide * 0.75], 2) };
            Step { texels, size, scale: part / air.cell, shift: (part - 1.0) * 0.5, wide: wide / small(count), at, count, limit: L::setf([a, b, c, 0.0]) }
        });
        let start = vec(camera.eye - air.corner);
        let shine = L::setf([air.sun.z, air.sun.y, air.sun.x, 0.0]);
        let unit = all(1.0 / (255.0 * 128.0));
        let count = COLUMNS.0 * COLUMNS.1;
        assert!(nodes.len() >= count * (SLICES + 1) * 4 && reach.len() == count);
        for k in 0..count {
            let out = unsafe { nodes.as_mut_ptr().add(k * (SLICES + 1) * 4) };
            let across = (small(k % COLUMNS.0) * 2.0 / small(COLUMNS.0 - 1) - 1.0) * half.0;
            let up = (1.0 - small(k / COLUMNS.0) * 2.0 / small(COLUMNS.1 - 1)) * half.1;
            let way = camera.forward + camera.right * across + camera.up * up;
            let root = |v: f32| L::getf(L::sqrtf(all(v)))[0];
            let long = root(1.0 + across * across + up * up);
            // 太陽の方を見るほど明るい
            let near = 1.0 / (1.0 + FORWARD * FORWARD - 2.0 * FORWARD * way.dot(sun) / long);
            let shine = L::mulf(shine, all(0.5 + 0.5 * (1.0 - FORWARD * FORWARD) * near * root(near)));
            let way = vec(way);
            let (mut sum, mut left) = (zero, 1.0f32);
            unsafe { L::store_a(out.cast(), L::setf([0.0, 0.0, 0.0, 1.0])) };
            for (i, step) in steps.iter().enumerate().take(reach[k] as usize) {
                let mut found = zero;
                for z in step.at.into_iter().take(step.count) {
                    let p = L::addf(L::mulf(L::addf(start, L::mulf(way, all(z))), all(step.scale)), all(step.shift));
                    let p = L::minf(L::maxf(p, zero), step.limit);
                    let whole = L::whole(p);
                    // 升の中での位置。同じ値を 16 ビットずつ 2 つ並べる
                    let part = L::whole(L::mulf(L::subf(p, L::small(whole)), all(32767.0)));
                    let part = L::or(part, L::shl32::<16>(part));
                    let (low, up) = (L::low32s(part, part), L::up32s(part, part));
                    let (fx, fy, fz) = (L::low64(low, low), L::up64(low, low), L::low64(up, up));
                    let [x, y, deep, _] = L::get32(whole).map(|v| v as usize);
                    let (row, sheet) = (step.size[0], step.size[0] * step.size[1]);
                    let first = deep * sheet + y * row + x;
                    // となり合う 2 升
                    let read = |at: usize| unsafe { L::shl16::<7>(L::low8(L::load8(step.texels.as_ptr().add(at).cast()), zero)) };
                    let mix = |a: L::V, b: L::V, part: L::V| L::add16(a, L::mulr16(L::sub16(b, a), part));
                    let two = mix(mix(read(first), read(first + row), fy), mix(read(first + sheet), read(first + sheet + row), fy), fz);
                    let one = mix(two, L::up64(two, two), fx);
                    let v = L::mulf(L::small(L::low16(one, zero)), unit);
                    let sunny = L::up32s(v, v);
                    let bright = L::mulf(L::mulf(L::mulf(v, v), v), all(MAX));
                    found = L::addf(found, L::addf(bright, L::mulf(shine, L::up64(sunny, sunny))));
                }
                sum = L::addf(sum, L::mulf(found, all(left * haze * long * step.wide)));
                left /= 1.0 + fade * long * step.wide * small(step.count);
                unsafe {
                    let to = out.add((i + 1) * 4);
                    L::store_a(to.cast(), sum);
                    to.add(3).write(left.to_bits());
                }
            }
        }
    }
}

// 升の真ん中の霞を求める
struct Spread<'a> {
    mist: &'a Mist,
    deeps: &'a [Deep],
    cells: &'a mut [u32],
}

impl Job for Spread<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Spread { mist, deeps, cells } = self;
        for (i, (deep, cell)) in deeps.iter().zip(cells.as_chunks_mut::<4>().0).enumerate() {
            let v = mist.at::<L>(i % mist.size.0, i / mist.size.0, deep.middle);
            unsafe { L::store_a(cell.as_mut_ptr().cast(), v) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    // 明るさの決まった空気。日の当たるのは x が 2 m より大きい側
    fn air() -> Air {
        let level = |size: [usize; 3]| (size, (0..size[0] * size[1] * size[2]).map(|i| if i % size[0] >= size[0] / 2 { 0xFF40_4040 } else { 0x0040_4040 }).collect());
        let roof = (0..16 * 12).map(|i| if i % 16 < 8 { 30 } else { 0 }).collect();
        Air { corner: v3(-2.0, 0.0, -2.0), cell: 0.5, haze: 0.05, fade: 0.02, sun: v3(1.0, 0.8, 0.6), snow: 1.0, roof, steam: vec![(v3(1.0, 2.0, 3.0), v3(4.0, 5.0, 6.0))], bulbs: vec![Bulb { at: v3(0.5, 2.0, 1.0), radius: 0.02, color: v3(4.0, 1.0, 0.0), wink: 1.0 }; 300], levels: vec![level([16, 8, 12]), level([8, 4, 6])], ..Air::default() }
    }

    #[test]
    fn tail_keeps_everything() {
        use crate::twigs::{SIDE, Twig, Twigs};
        let twig = Twig { root: v3(1.0, 2.5, -30.0), way: v3(0.1, -0.35, 0.02), wide: -0.3, kind: 1, sway: 0.2, soft: v3(0.5, 0.25, 1.0), sunny: 0.6 };
        let picture = (0..SIDE * SIDE * 2).map(|i| (i as u32 & 255) << 24 | (i as u32 & 127) << 8).collect();
        let air = Air { twigs: Twigs::new(vec![twig; 3], picture), ..air() };
        let data = [vec![1, 2, 3], air.tail()].concat();
        let (rest, read) = split(&data);
        assert_eq!(rest, [1, 2, 3]);
        assert!(read.levels == air.levels && read.roof == air.roof && read.steam == air.steam && read.snow == air.snow && read.haze == air.haze && read.fade == air.fade && read.cell == air.cell);
        let (bulb, last) = (air.bulbs[0], read.bulbs[299]);
        assert!(read.bulbs.len() == 300 && last.at == bulb.at && last.wink == bulb.wink && (last.radius - bulb.radius).abs() < 1e-4 && (last.color - bulb.color).length() < 0.02);
        let own = read.twigs.list[2];
        assert!(read.twigs.list.len() == 3 && own.root == twig.root && (own.way - twig.way).length() < 1e-3 && (own.wide - twig.wide).abs() < 1e-3 && own.kind == 1);
        assert!((own.soft - twig.soft).length() < 0.02 && (own.sway - twig.sway).abs() < 5e-3 && (own.sunny - twig.sunny).abs() < 5e-3 && read.twigs.pictures == air.twigs.pictures);
        assert_eq!(split(&[5; 40]).0, [5; 40]);
    }

    #[test]
    fn snow_stays_out_of_the_roofed_side() {
        let air = air();
        assert!(!air.falls(v3(0.0, 1.0, 0.0)) && air.falls(v3(0.0, 3.4, 0.0)) && air.falls(v3(4.0, 1.0, 0.0)));
        assert!(!air.falls(v3(40.0, 1.0, 0.0)) && air.seen(v3(0.0, -9.0, 0.0)).is_none());
        assert!(air.seen(v3(4.0, 1.0, 0.0)).unwrap().x > air.seen(v3(0.0, 1.0, 0.0)).unwrap().x + 0.9);
    }

    #[test]
    fn far_things_get_more_haze_and_the_sunny_side_is_brighter() {
        let camera = Camera::new(v3(2.0, 1.5, -1.0), 0.0, 0.0);
        for cpu in Cpu::every() {
            // 手に持った物と、2 m、10 m、50 m 先
            let deeps: Vec<Deep> = [0.0, 2.0, 10.0, 50.0].into_iter().flat_map(|z| [z; 4]).map(|z| {
                let code = (code(z) >> 24) as u8;
                Deep { low: [code; 4], high: [code; 4], middle: code }
            }).collect();
            let view = View { air: Arc::new(air()), camera, half: (1.0, 0.75), sun: v3(0.0, 1.0, 0.0), share: 1.0 };
            let mut mist = Mist { view: Some(view), ..Mist::default() };
            let mut cells = Aligned::default();
            let get = |cells: &Aligned, i: usize| [0, 1, 2, 3].map(|k| f32::from_bits(cells[i * 4 + k]));
            assert!(mist.settle(&deeps, (4, 4), &mut cells, cpu));
            assert!(get(&cells, 0)[0] < 1e-3 && get(&cells, 0)[3] > 0.999);
            for (near, far) in [(1, 5), (5, 9), (9, 13)] {
                assert!(get(&cells, near)[2] < get(&cells, far)[2] && get(&cells, near)[3] > get(&cells, far)[3], "{cpu:?}");
            }
            let stay = libm::expf(-0.02 * 10.0 * libm::sqrtf(1.0 + 0.25 * 0.25 + 0.19 * 0.19));
            assert!((get(&cells, 9)[3] - stay).abs() < 0.03, "{cpu:?} {} {stay}", get(&cells, 9)[3]);
            // 日なたは、画面の片側だけ
            let (a, b) = (get(&cells, 8)[2], get(&cells, 11)[2]);
            assert!((a - b).abs() > 0.02, "{cpu:?} {a} {b}");
        }
    }

    #[test]
    fn the_code_tells_the_depth() {
        struct Codes([f32; 4]);
        impl Job for Codes {
            type Out = [u32; 4];
            #[inline(always)]
            fn run<L: Lanes>(self) -> [u32; 4] { L::get32(codes::<L>(L::setf(self.0))) }
        }
        let depth = |code: u8| slice(deep(code));
        let mut last = 0;
        for i in 0..4000 {
            let z = 0.04 * libm::powf(2.0, i as f32 / 360.0);
            let own = code(z);
            assert!(own >= last && own & 0xFF_FFFF == 0);
            last = own;
            // 番号 1 つ分の半分より、少し大きいくらいまでのずれ
            let far = z.min(FAR);
            assert!((depth((own >> 24) as u8) - far).abs() < (far + SHIFT) * 0.02, "{z} {}", depth((own >> 24) as u8));
            for cpu in Cpu::every() {
                assert!(cpu.run(Codes([z, 0.0, 1e9, z])).map(|v| v & 0xFF00_0000) == [own, 0, code(FAR), own], "{cpu:?} {z}");
            }
        }
        assert!(last >> 24 >= 253);
    }
}
