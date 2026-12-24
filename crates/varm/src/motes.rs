// 空中を漂う、雪と埃。目の前の箱に決まった数だけ散らし、箱から出たものは反対側に回す。
// 場所は時刻だけから決まるので、粒ごとの場所を覚えておかなくてよい
use crate::air::Air;
use crate::lanes::{Job, Lanes};
use crate::math::{Camera, Vec3, floor, small, v3};
use crate::simd::Cpu;
use alloc::vec::Vec;

// 雪か埃の 1 粒。画面では、ふちのぼけた小さな丸になる
#[derive(Clone, Copy)]
pub struct Mote {
    pub at: Vec3,
    pub radius: f32,
    pub color: Vec3,
    pub cover: f32, // 真ん中の濃さ
    pub light: bool, // 光として足す
}

// 粒の層
struct Layer {
    far: f32, // 目から、この距離まで（m）
    count: usize,
    radius: f32,
    cover: f32,
    speed: Vec3, // 1 秒に進む距離。縦には、粒ごとに more までの分が加わる
    more: f32,
}

// 近くの雪、遠くまでの雪、埃。遠くの層には、大きな粒を散らす
const LAYERS: [Layer; 3] = [
    Layer { far: 7.0, count: 3200, radius: 0.010, cover: 1.0, speed: v3(0.45, -0.8, 0.25), more: -0.5 },
    Layer { far: 24.0, count: 4400, radius: 0.024, cover: 0.8, speed: v3(0.45, -0.8, 0.25), more: -0.5 },
    Layer { far: 3.6, count: 1100, radius: 0.0020, cover: 1.0, speed: v3(0.02, -0.015, 0.01), more: 0.02 },
];
const SNOW: usize = 2; // 初めのこの数は雪で、残りは埃
// 視野を囲む球の、真ん中までの距離と半径（見える距離を 1 とする）。箱はこの球を囲む大きさにする
const AHEAD: f32 = 0.53;
const REACH: f32 = 0.85;
const NEAR: f32 = 0.35; // これより近いものは出さない
const HALO: (f32, f32) = (4.5, 0.07); // 電球のまわりのにじみの、電球と比べた半径と明るさ

// i 番目の粒の、決まった乱れ（0〜1 を 4 つ）
fn hash(i: usize) -> [f32; 4] {
    let mut v = (i as u32).wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    [0; 4].map(|_: u32| {
        v = (v ^ v >> 15).wrapping_mul(0x85EB_CA6B) ^ v >> 13;
        (v >> 8) as f32 * (1.0 / (1u32 << 24) as f32)
    })
}

// p の空気に散る光。霞の濃さに関係しない、白い物が受ける光の目安
fn light(air: &Air, p: Vec3, thick: f32) -> Vec3 {
    let light = air.seen(p).unwrap_or_default() * (air.haze / thick.max(1e-6));
    v3(light.x.min(1.8), light.y.min(1.8), light.z.min(1.8))
}

pub struct Motes {
    cpu: Cpu,
    seeds: [Vec<[[f32; 4]; 4]>; LAYERS.len()], // 層ごとの、粒の乱れ。4 粒ずつまとめて、横、縦、奥行き、その他の順
    found: Vec<(u32, Vec3)>, // 見える粒の番号と、目からの位置
    list: Vec<Mote>,
}

impl Motes {
    pub fn new() -> Motes {
        Motes { cpu: Cpu::detect(), seeds: Default::default(), found: Vec::new(), list: Vec::new() }
    }

    // camera から見えていそうな粒。wide は、画面の角までの傾き。time は秒
    pub fn gather(&mut self, air: &Air, camera: &Camera, wide: f32, time: f32) -> &[Mote] {
        self.list.clear();
        if air.clear() {
            return &self.list;
        }
        for (k, (layer, seeds)) in LAYERS.iter().zip(&mut self.seeds).enumerate() {
            let snow = k < SNOW;
            let count = layer.count as f32 * if snow { air.snow } else { 1.0 };
            let groups = (count as usize).min(layer.count) / 4;
            while seeds.len() < groups {
                let four = [0, 1, 2, 3].map(|i| hash(seeds.len() * 4 + i + k * 10_000));
                seeds.push(core::array::from_fn(|axis| four.map(|v| v[axis])));
            }
            self.found.clear();
            self.cpu.run(Sift { layer, seeds: &seeds[..groups], camera, wide, time, found: &mut self.found });
            for (i, gap) in &self.found {
                let seed = |axis: usize| seeds[*i as usize / 4][axis][*i as usize % 4];
                let (a, d) = (seed(0), seed(3));
                let z = gap.dot(camera.forward);
                let fade = ((layer.far - z) / (layer.far * 0.3)).min(1.0) * ((z - NEAR) / 0.5).min(1.0);
                // 揺れながら落ちる
                let sway = libm::sinf(time * (0.9 + d) * if snow { 1.0 } else { 0.3 } + a * 40.0) * 0.14;
                let at = camera.eye + *gap + v3(sway, 0.0, sway * 0.6);
                if snow {
                    if air.falls(at) {
                        self.list.push(Mote { at, radius: layer.radius * (0.7 + d), color: light(air, at, air.fade) * 3.5, cover: layer.cover * fade, light: false });
                    }
                } else if let Some(light) = air.seen(at) {
                    self.list.push(Mote { at, radius: layer.radius * (0.7 + d), color: light * (6.0 * fade), cover: layer.cover, light: true });
                }
            }
        }
        &self.list
    }

    // 飾りの電球。明るい芯と、そのまわりのにじみの 2 粒で描く。またたく速さは、電球ごとに違う
    pub fn bulbs(&mut self, air: &Air, camera: &Camera, wide: f32, time: f32) -> &[Mote] {
        self.list.clear();
        for (i, bulb) in air.bulbs.iter().enumerate() {
            let gap = bulb.at - camera.eye;
            let z = gap.dot(camera.forward);
            if z < NEAR || gap.dot(gap) > z * z * (1.1 + wide * wide) {
                continue;
            }
            let [turn, fast, ..] = hash(70_000 + i);
            let dim = 0.5 + 0.5 * libm::sinf(time * (1.2 + 2.6 * fast) + turn * 40.0);
            let power = 1.0 - bulb.wink * dim * dim * dim;
            for (radius, power) in [(bulb.radius * HALO.0, power * HALO.1), (bulb.radius, power)] {
                self.list.push(Mote { at: bulb.at, radius, color: bulb.color * power, cover: 1.0, light: true });
            }
        }
        &self.list
    }
}

// 目の前にある粒を選ぶ
struct Sift<'a> {
    layer: &'a Layer,
    seeds: &'a [[[f32; 4]; 4]],
    camera: &'a Camera,
    wide: f32,
    time: f32,
    found: &'a mut Vec<(u32, Vec3)>,
}

impl Job for Sift<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Sift { layer, seeds, camera, wide, time, found } = self;
        let all = L::allf;
        let side = layer.far * REACH * 2.0;
        let middle = camera.forward * (layer.far * AHEAD);
        // 箱の一辺を 1 とした、時刻と目の位置によるずれ。負にならないように、整数を足しておく
        let start = (layer.speed * time - camera.eye - middle) * (1.0 / side) + v3(0.5, 0.5, 0.5);
        let start = [start.x, start.y, start.z].map(|v| v - floor(v));
        let more = layer.more * time / side;
        let rise = if more < 0.0 { 1.0 - floor(more) } else { 0.0 };
        let (start, more) = ([start[0], start[1] + rise, start[2]].map(all), all(more));
        let (middle, forward) = ([middle.x, middle.y, middle.z], [camera.forward.x, camera.forward.y, camera.forward.z]);
        let (near, far, wide) = (all(NEAR), all(layer.far * layer.far), all(1.0 + wide * wide));
        for (k, seed) in seeds.iter().enumerate() {
            let read = |axis: usize| unsafe { L::load(seed[axis].as_ptr().cast()) };
            let gap: [L::V; 3] = core::array::from_fn(|axis| {
                let mut v = L::addf(read(axis), start[axis]);
                if axis == 1 {
                    v = L::addf(v, L::mulf(read(3), more));
                }
                let v = L::subf(v, L::small(L::whole(v)));
                L::addf(L::mulf(L::subf(v, all(0.5)), all(side)), all(middle[axis]))
            });
            let dot = |a: [L::V; 3], b: [L::V; 3]| L::addf(L::addf(L::mulf(a[0], b[0]), L::mulf(a[1], b[1])), L::mulf(a[2], b[2]));
            let z = dot(gap, forward.map(all));
            let most = L::minf(L::mulf(L::mulf(z, z), wide), far);
            let mut seen = L::signs(L::and(L::moref(z, near), L::moref(most, dot(gap, gap))));
            if seen != 0 {
                let [x, y, z] = gap.map(|v| L::getf(v));
                while seen != 0 {
                    let i = seen.trailing_zeros() as usize;
                    found.push(((k * 4 + i) as u32, v3(x[i], y[i], z[i])));
                    seen &= seen - 1;
                }
            }
        }
    }
}

const PUFFS: usize = 8; // 湯気の箱 1 つに浮かぶ、湯気のかたまりの数
const RISE: f32 = 0.16; // かたまりが箱の上の端まで昇る速さ（1 秒に進む割合）

// 湯気のかたまり。遠いものから順に
pub fn steam(air: &Air, camera: &Camera, time: f32) -> Vec<Mote> {
    let mut puffs: Vec<Mote> = air.steam.iter().enumerate().flat_map(|(k, (min, max))| {
        // 湯気のすぐ上の、霞だけの所の光を借りる
        let color = light(air, v3((min.x + max.x) * 0.5, max.y + air.cell * 1.5, (min.z + max.z) * 0.5), air.fade) * 3.0;
        (0..PUFFS).map(move |i| {
            let up = time * RISE + small(i) / small(PUFFS);
            let turn = floor(up);
            let up = up - turn;
            // 昇りきるたびに、別の所から出し直す
            let [a, b, c, d] = hash(9000 + k * 97 + i + turn as usize * 31);
            let sway = libm::sinf(time * 0.8 + d * 40.0) * 0.12 * up;
            let part = v3(0.2 + a * 0.6, up, 0.2 + b * 0.6);
            let at = v3(min.x + (max.x - min.x) * part.x + sway + 0.35 * up, min.y + (max.y - min.y) * part.y, min.z + (max.z - min.z) * part.z + sway);
            let cover = (up * 5.0).min(1.0) * (1.0 - up) * (0.65 + 0.25 * c);
            Mote { at, radius: 0.22 + 0.5 * up + 0.12 * c, color, cover, light: false }
        })
    }).collect();
    puffs.sort_by(|a, b| (b.at - camera.eye).length().total_cmp(&(a.at - camera.eye).length()));
    puffs
}

#[cfg(test)]
mod tests {
    use super::*;

    // 目が少し動いても、見えている粒は同じ場所にある
    #[test]
    fn motes_stay_where_they_are_when_the_eye_moves() {
        let layer = &LAYERS[0];
        let seeds: Vec<[[f32; 4]; 4]> = (0..400).map(|k| core::array::from_fn(|axis| [0, 1, 2, 3].map(|i| hash(k * 4 + i)[axis]))).collect();
        for cpu in Cpu::every() {
            let look = |x: f32| {
                let camera = Camera::new(v3(100.0 + x, -3.0, 7.0), 0.7, 0.1);
                let mut found = Vec::new();
                cpu.run(Sift { layer, seeds: &seeds, camera: &camera, wide: 1.6, time: 123.4, found: &mut found });
                found.into_iter().map(|(i, gap)| (i, camera.eye + gap)).collect::<Vec<_>>()
            };
            let (a, b) = (look(0.0), look(0.05));
            assert!(a.len() > 200 && a.len() < 800, "{cpu:?} {}", a.len());
            let kept = a.iter().filter(|(i, at)| b.iter().any(|(j, to)| i == j && (*to - *at).length() < 0.01)).count();
            assert!(kept * 100 > a.len() * 95, "{cpu:?} {kept} / {}", a.len());
            assert!(a.iter().all(|(_, at)| (*at - v3(100.0, -3.0, 7.0)).length() <= layer.far * 1.001));
        }
    }
}
