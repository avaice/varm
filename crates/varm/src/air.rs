// 空気に散る光。霞や埃に当たった光が、窓から差す光の筋や、照明のまわりの明るみになって見える。
// 空間の升ごとの明るさは bake が焼いてある。絵を描くたびに、画面の粗い格子から視線に沿って足し集め、奥行きに応じて色に足す
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::MAX;
use crate::math::{Camera, Vec3, small, v3};
use crate::simd::Cpu;
use alloc::vec::Vec;
use compression::deflate::Deflate;
use compression::inflate::Format;

const MAGIC: u32 = 0x3352_4941; // "AIR3"
pub const ROOF: f32 = 0.1;

pub const COLUMNS: (usize, usize) = (33, 25); // 視線の格子の、横と縦の点の数。端の点は画面の端に当たる
pub const SLICES: usize = 16; // 奥行きの区切りの数
pub const FAR: f32 = 80.0; // これより遠くの霞は足さない（m）
pub const SKY: f32 = 25.0; // 空には、この奥行きまでの分を足す。空の絵には、その奥の霞がもう描いてある
pub const SHIFT: f32 = 1.5; // 奥行きの区切りは、この分を足した値の対数で等間隔に置く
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
    // 横、縦、奥行きの升の数と、升ごとの 日の当たる割合 << 24 | 赤 << 16 | 緑 << 8 | 青。色は、まわりから届く光の平均（light::encode した値）。
    // 2 つ目からは、升の一辺を倍にしたもの
    pub levels: Vec<([usize; 3], Vec<u32>)>,
}

impl Air {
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

// 区切り SLICES 個の上での、1/z が near の奥行きの位置
fn deep(near: f32) -> f32 {
    let far = if near == 0.0 { SKY } else { 1.0 / near.max(1.0 / FAR) };
    let from = log(SHIFT);
    ((log(far + SHIFT) - from) * (small(SLICES) / (log(SHIFT + FAR) - from))).max(0.0)
}

// count 個並んだ升のうち i 番目の真ん中がある所の、格子の点（nodes 個）の番号と、次の点までの間での位置
fn spot(i: usize, count: usize, nodes: usize) -> (usize, f32) {
    let at = (small(i) + 0.5) * small(nodes - 1) / small(count);
    (at as usize, at - small(at as usize))
}

// 視線の格子の上に足し集めた光
#[derive(Default)]
pub struct Mist {
    pub nodes: Aligned, // 点ごとに SLICES + 1 個の、足す光（青、緑、赤）と、奥の光が残る割合。f32
    pub on: bool,
    pub depth: Vec<f32>, // 画面を size に分けた升ごとの、中で一番奥の 1/z。0 なら空
    pub size: (usize, usize),
}

impl Mist {
    // 画面の端の傾きが half の絵の分を、depth の奥行きまで求める
    pub fn gather(&mut self, air: &Air, camera: &Camera, half: (f32, f32), sun: Vec3, cpu: Cpu) {
        self.nodes.resize(COLUMNS.0 * COLUMNS.1 * (SLICES + 1) * 4);
        // 点ごとの、足し集める区切りの数。その点を読む升のうち、一番奥のものに合わせる
        let mut reach = [[0u8; COLUMNS.0]; COLUMNS.1];
        for (y, line) in self.depth.chunks_exact(self.size.0).enumerate() {
            let mut far = [f32::MAX; COLUMNS.0];
            for (x, near) in line.iter().enumerate() {
                let column = spot(x, self.size.0, COLUMNS.0).0;
                // 空には、途中までの分しか足さない
                let near = if *near == 0.0 { 1.0 / SKY } else { *near };
                far[column] = far[column].min(near);
                far[column + 1] = far[column + 1].min(near);
            }
            let row = spot(y, self.size.1, COLUMNS.1).0;
            for (x, near) in far.into_iter().enumerate() {
                let count = (deep(near) as u8 + 1).min(SLICES as u8);
                reach[row][x] = reach[row][x].max(count);
                reach[row + 1][x] = reach[row + 1][x].max(count);
            }
        }
        cpu.run(Gather { air, camera, half, sun, reach: reach.as_flattened(), nodes: &mut self.nodes });
    }

    // 升ごとの、足す光と残る割合を cells に入れる
    pub fn spread(&self, cells: &mut Aligned, cpu: Cpu) {
        cells.resize(self.size.0 * self.size.1 * 4);
        cpu.run(Spread { nodes: &self.nodes, depth: &self.depth, size: self.size, cells });
    }
}

struct Gather<'a> {
    air: &'a Air,
    camera: &'a Camera,
    half: (f32, f32),
    sun: Vec3,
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
        let Gather { air, camera, half, sun, reach, nodes } = self;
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
                sum = L::addf(sum, L::mulf(found, all(left * air.haze * long * step.wide)));
                left /= 1.0 + air.fade * long * step.wide * small(step.count);
                unsafe {
                    let to = out.add((i + 1) * 4);
                    L::store_a(to.cast(), sum);
                    to.add(3).write(left.to_bits());
                }
            }
        }
    }
}

struct Spread<'a> {
    nodes: &'a [u32],
    depth: &'a [f32],
    size: (usize, usize),
    cells: &'a mut [u32],
}

impl Job for Spread<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Spread { nodes, depth, size: (wide, tall), cells } = self;
        assert!(depth.len() >= wide * tall && cells.len() >= wide * tall * 4 && nodes.len() >= COLUMNS.0 * COLUMNS.1 * (SLICES + 1) * 4);
        let mix = |a: L::V, b: L::V, part: L::V| L::addf(a, L::mulf(L::subf(b, a), part));
        for y in 0..tall {
            let (row, fy) = spot(y, tall, COLUMNS.1);
            let fy = L::allf(fy);
            for x in 0..wide {
                let (column, fx) = spot(x, wide, COLUMNS.0);
                let at = deep(depth[y * wide + x]);
                let first = (at as usize).min(SLICES - 1);
                let part = L::allf(at - small(first));
                let read = |node: usize| unsafe {
                    let at = nodes.as_ptr().add((node * (SLICES + 1) + first) * 4);
                    mix(L::load_a(at.cast()), L::load_a(at.add(4).cast()), part)
                };
                let node = row * COLUMNS.0 + column;
                let fx = L::allf(fx);
                let v = mix(mix(read(node), read(node + 1), fx), mix(read(node + COLUMNS.0), read(node + COLUMNS.0 + 1), fx), fy);
                unsafe { L::store_a(cells.as_mut_ptr().add((y * wide + x) * 4).cast(), v) };
            }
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
        Air { corner: v3(-2.0, 0.0, -2.0), cell: 0.5, haze: 0.05, fade: 0.02, sun: v3(1.0, 0.8, 0.6), snow: 1.0, roof, steam: vec![(v3(1.0, 2.0, 3.0), v3(4.0, 5.0, 6.0))], levels: vec![level([16, 8, 12]), level([8, 4, 6])] }
    }

    #[test]
    fn tail_keeps_everything() {
        let air = air();
        let data = [vec![1, 2, 3], air.tail()].concat();
        let (rest, read) = split(&data);
        assert_eq!(rest, [1, 2, 3]);
        assert!(read.levels == air.levels && read.roof == air.roof && read.steam == air.steam && read.snow == air.snow && read.haze == air.haze && read.fade == air.fade && read.cell == air.cell);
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
            let depth: Vec<f32> = [1000.0, 0.5, 0.1, 0.02].into_iter().flat_map(|v| [v; 4]).collect();
            let mut mist = Mist { depth, size: (4, 4), ..Mist::default() };
            mist.gather(&air(), &camera, (1.0, 0.75), v3(0.0, 1.0, 0.0), cpu);
            let mut cells = Aligned::default();
            let get = |cells: &Aligned, i: usize| [0, 1, 2, 3].map(|k| f32::from_bits(cells[i * 4 + k]));
            mist.spread(&mut cells, cpu);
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
}
