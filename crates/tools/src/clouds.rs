// 空の絵を作る。マップの太陽と空の色に合わせて、厚みのある雲を光が抜ける様子を計算し、夜なら星と月も描く。
// 絵の並べ方は varm::dome。ゲームはこれを貼るだけなので、どれだけ手を掛けても、描く速さは変わらない
use crate::level::Level;
use crate::threads::Threads;
use std::path::Path;
use varm::dome::{HIGH, SIDE, TALL, tall, toward};
use varm::light::{Sky, encode};
use varm::math::{Vec3, v3};
use varm::work::Workers;

const EARTH: f32 = 6.371e6; // 地球の半径（m）
const LOW: f32 = 1200.0; // 雲の底と、一番上の高さ（m）
const TOP: f32 = 3000.0;
const THIN: f32 = 8500.0; // 薄い筋雲の高さ
const DENSE: f32 = 0.045; // 一番濃い所で、1m 進むごとに散る光の割合
const SHAPE: usize = 128; // 雲の形の模様の、一辺の点の数と、長さ（m）
const SHAPE_WIDE: f32 = 4600.0;
const DETAIL: usize = 64; // ふちの細かい模様の、一辺の点の数と、長さ（m）
const DETAIL_WIDE: f32 = 620.0;
const REGION: usize = 768; // 雲の多い所と少ない所の表の、一辺の点の数と、間隔（m）
const REGION_STEP: f32 = 160.0;
const SUNLIT: f32 = 0.19; // 日の当たる雲の明るさ
const DARK: f32 = 0.3; // 地平線の色がこれより暗ければ、夜とみなす

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn blend(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ (z as u32).wrapping_mul(0xCB1A_B31F) ^ seed.wrapping_mul(0x9E37_79B1);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    h ^ h >> 15
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1 << 24) as f32
}

// なめらかな起伏（およそ -1〜1）。period 升でつながる
fn waves(p: Vec3, period: i32, seed: u32) -> f32 {
    let base = [p.x, p.y, p.z].map(f32::floor);
    let part = [p.x - base[0], p.y - base[1], p.z - base[2]];
    let ease = part.map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
    let corner = |dx: usize, dy: usize, dz: usize| {
        let at = |i: usize, d: usize| (base[i] as i32 + d as i32).rem_euclid(period);
        let h = hash(at(0, dx), at(1, dy), at(2, dz), seed);
        let (x, y, z) = (part[0] - dx as f32, part[1] - dy as f32, part[2] - dz as f32);
        let (u, v) = match h % 12 { 0..4 => (x, y), 4..8 => (x, z), _ => (y, z) };
        (if h & 16 == 0 { u } else { -u }) + if h & 32 == 0 { v } else { -v }
    };
    let row = |y: usize, z: usize| mix(corner(0, y, z), corner(1, y, z), ease[0]);
    let sheet = |z: usize| mix(row(0, z), row(1, z), ease[1]);
    mix(sheet(0), sheet(1), ease[2])
}

// もこもこした粒（0〜1。粒の中心が 1）。period 升でつながる
fn puffs(p: Vec3, period: i32, seed: u32) -> f32 {
    let base = [p.x, p.y, p.z].map(f32::floor);
    let part = v3(p.x - base[0], p.y - base[1], p.z - base[2]);
    let mut best = f32::MAX;
    for i in 0..27 {
        let step = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1];
        let at = |k: usize| (base[k] as i32 + step[k]).rem_euclid(period);
        let h = hash(at(0), at(1), at(2), seed);
        let spot = v3(step[0] as f32 + unit(h), step[1] as f32 + unit(h.wrapping_mul(0x9E37_79B1)), step[2] as f32 + unit(h.wrapping_mul(0x85EB_CA6B))) - part;
        best = best.min(spot.dot(spot));
    }
    1.0 - best.sqrt().min(1.0)
}

// 上下左右と前後がつながる、一辺 size の立体の模様
struct Volume {
    size: usize,
    values: Vec<f32>,
}

impl Volume {
    fn new(size: usize, value: impl Fn(Vec3) -> f32 + Sync) -> Volume {
        let mut values = vec![0.0; size * size * size];
        Threads::new().each(values.chunks_mut(size * size).enumerate().collect(), |(z, sheet)| {
            for (i, out) in sheet.iter_mut().enumerate() {
                *out = value(v3((i % size) as f32, (i / size) as f32, z as f32) * (1.0 / size as f32));
            }
        });
        Volume { size, values }
    }

    // p は 1 で一周
    fn at(&self, p: Vec3) -> f32 {
        let split = |v: f32| {
            let v = v * self.size as f32;
            let whole = v.floor();
            let index = (whole as i64).rem_euclid(self.size as i64) as usize;
            (index, (index + 1) % self.size, v - whole)
        };
        let ((x0, x1, tx), (y0, y1, ty), (z0, z1, tz)) = (split(p.x), split(p.y), split(p.z));
        let row = |y: usize, z: usize| {
            let line = &self.values[(z * self.size + y) * self.size..][..self.size];
            mix(line[x0], line[x1], tx)
        };
        mix(mix(row(y0, z0), row(y1, z0), ty), mix(row(y0, z1), row(y1, z1), ty), tz)
    }
}

pub struct Weather {
    sky: Sky,
    sun: Vec3,   // 太陽か月の向き。長さ 0 なら、どちらもない
    light: Vec3, // その光の色
    cover: f32,  // 雲が空を覆う割合
    drift: Vec3, // マップごとに違う雲にするための、ずれ
    seed: u32,
    shape: Volume,
    detail: Volume,
    region: Vec<f32>, // 真上を中心とした表
}

impl Weather {
    pub fn new(sky: Sky, sun: Vec3, light: Vec3, cover: f32, seed: u32) -> Weather {
        let sum = |p: Vec3, first: i32, seed: u32| puffs(p * first as f32, first, seed) * 0.625 + puffs(p * (first * 2) as f32, first * 2, seed + 1) * 0.25 + puffs(p * (first * 4) as f32, first * 4, seed + 2) * 0.125;
        let shape = Volume::new(SHAPE, |p| {
            let (mut wave, mut size, mut freq) = (0.0, 0.5, 4);
            for i in 0..4 {
                wave += waves(p * freq as f32, freq, seed + i) * size;
                (size, freq) = (size * 0.5, freq * 2);
            }
            // 起伏の低い所を粒の形にくぼませて、入道雲のような丸みにする
            let lumps = sum(p, 5, seed + 10);
            ((wave * 0.62 + 0.5 - (lumps - 1.0)) / (2.0 - lumps)).clamp(0.0, 1.0)
        });
        let detail = Volume::new(DETAIL, |p| sum(p, 4, seed + 20));
        let drift = v3(unit(hash(1, 0, 0, seed)), 0.0, unit(hash(2, 0, 0, seed))) * 60_000.0;
        // 広い範囲で、雲の多い所と少ない所を作る
        let region = (0..REGION * REGION).map(|i| {
            let [x, z] = [i % REGION, i / REGION].map(|v| (v as f32 - REGION as f32 / 2.0) * REGION_STEP);
            let (x, z) = (x + drift.x, z + drift.z);
            waves(v3(x / 11_000.0, 7.3, z / 11_000.0), 64, seed + 30) * 0.36 + waves(v3(x / 4_100.0, 3.1, z / 4_100.0), 64, seed + 31) * 0.22
        }).collect();
        Weather { sky, sun, light, cover, drift, seed, shape, detail, region }
    }

    fn night(&self) -> bool {
        self.sky.horizon.y < DARK
    }

    // 高さ high（0〜1）の場所 p の、雲の濃さ（0〜1）。rough なら、ふちの細かい形を省く
    fn density(&self, p: Vec3, high: f32, rough: bool) -> f32 {
        if !(0.0..1.0).contains(&high) {
            return 0.0;
        }
        let [x, z] = [p.x, p.z].map(|v| (v / REGION_STEP + REGION as f32 / 2.0).clamp(0.0, REGION as f32 - 1.01));
        let line = &self.region[z as usize * REGION + x as usize..];
        let region = mix(mix(line[0], line[1], x.fract()), mix(line.get(REGION).copied().unwrap_or(line[0]), line.get(REGION + 1).copied().unwrap_or(line[1]), x.fract()), z.fract());
        let cover = (self.cover + region).clamp(0.0, 1.0);
        if cover <= 0.02 {
            return 0.0;
        }
        // 底は平らで、上へ行くほど細る。雲の多い所ほど高く育つ
        let tall = mix(0.30, 1.0, smooth(0.15, 0.85, cover));
        let body = smooth(0.0, 0.07, high) * (1.0 - smooth(tall * 0.35, tall, high));
        let p = p + self.drift;
        let shape = self.shape.at(v3(p.x, p.y * 1.15, p.z) * (1.0 / SHAPE_WIDE)) * body;
        let dense = ((shape - (1.0 - cover)) / cover.max(0.05)).clamp(0.0, 1.0);
        if dense <= 0.0 || rough {
            return (dense * 4.0).min(1.0);
        }
        // ふちを細かく削る。底は糸のように、上は粒のように
        let fine = self.detail.at(p * (1.0 / DETAIL_WIDE)) * 0.72 + self.detail.at(p * (3.7 / DETAIL_WIDE)) * 0.28;
        let fine = mix(1.0 - fine, fine, smooth(0.02, 0.25, high));
        let cut = (1.0 - fine) * 0.38;
        // 雲の中は、ふちからすぐに濃くなる
        ((dense - cut) / (1.0 - cut) * 7.0).clamp(0.0, 1.0)
    }

    // 地面から dir へ進んで、高さ high（m）に届くまでの距離
    fn reach(dir: Vec3, high: f32) -> f32 {
        let b = dir.y * EARTH;
        (b * b + high * (2.0 * EARTH + high)).sqrt() - b
    }

    fn high(far: f32, dir: Vec3) -> f32 {
        // 地球の丸みの分だけ、遠いほど高くなる
        let flat = far * far * (1.0 - dir.y * dir.y);
        (dir.y * far + flat / (2.0 * EARTH) - LOW) / (TOP - LOW)
    }

    // 雲を通して見える光と、雲の後ろが透ける割合
    fn clouds(&self, dir: Vec3, jitter: f32) -> (Vec3, f32) {
        if dir.y < 0.008 || self.cover <= 0.0 {
            return (Vec3::default(), 1.0);
        }
        let (near, far) = (Weather::reach(dir, LOW), Weather::reach(dir, TOP).min(60_000.0));
        if far <= near {
            return (Vec3::default(), 1.0);
        }
        // 雲のない所は大きく、雲の中は細かく進む。遠い雲ほど小さく見えるので、どちらも広げてよい
        let wide = |at: f32| (at * 0.022).clamp(50.0, 500.0);
        const FINE: f32 = 0.2;
        let lit = self.sun.length() > 0.0;
        let along = if lit { dir.dot(self.sun) } else { 0.0 };
        // 光は前へ強く散る（太陽の近くの雲のふちが輝く）
        let lobe = |g: f32| (1.0 - g * g) / (1.0 + g * g - 2.0 * g * along).max(1e-3).powf(1.5);
        let (zenith, horizon) = (self.sky.zenith, self.sky.horizon);
        let (mut sum, mut clear) = (Vec3::default(), 1.0f32);
        let (mut depth, mut weight) = (0.0, 0.0);
        let mut at = near + wide(near) * jitter;
        let mut inside = 0; // 細かく進む残りの回数
        while at < far {
            let (p, high) = (dir * at, Weather::high(at, dir));
            if inside == 0 {
                if self.density(p, high, true) <= 0.0 {
                    at += wide(at);
                    continue;
                }
                // 雲に入る手前まで戻って、細かく進む
                at = (at - wide(at) * (1.0 - FINE * jitter)).max(near);
                inside = 12;
                continue;
            }
            let step = wide(at) * FINE;
            let dense = self.density(p, high, false);
            at += step;
            if dense <= 0.002 {
                inside -= 1;
                continue;
            }
            inside = 12;
            let thick = dense * DENSE;
            let mut light = Vec3::default();
            if lit {
                // 光の来る方へ進んで、どれだけ雲を通ってきたか
                let (mut shade, mut far, mut wide) = (0.0, 0.0, 24.0);
                for k in 0..6 {
                    let mid = far + wide * 0.5;
                    let q = p + self.sun * mid;
                    shade += self.density(q, high + self.sun.y * mid / (TOP - LOW), k > 2) * wide;
                    (far, wide) = (far + wide, wide * 1.9);
                }
                let shade = shade * DENSE;
                // 何度も散った光ほど、奥まで届いて、向きがなくなる
                let mut part = 0.0;
                let (mut gain, mut soft) = (1.0, 1.0);
                for _ in 0..5 {
                    part += gain * (-shade * soft).exp() * (lobe(0.72 * soft) * 0.5 + lobe(-0.2 * soft) * 0.5);
                    (gain, soft) = (gain * 0.60, soft * 0.36);
                }
                light = self.light * (part * SUNLIT);
            }
            // 空からの光。上ほど強く、底は地面の照り返しで少し温かい
            let around = blend(horizon * 0.30 + zenith * 0.12, zenith * 0.80 + horizon * 0.34, high.clamp(0.0, 1.0));
            light = light + around;
            let left = (-thick * step).exp();
            let gain = clear * (1.0 - left);
            sum = sum + light * gain;
            (depth, weight) = (depth + at * gain, weight + gain);
            clear *= left;
            if clear < 0.01 {
                clear = 0.0;
                break;
            }
        }
        if weight > 0.0 {
            // 遠い雲は、空気の色にかすむ
            let far = depth / weight;
            let haze = 1.0 - (-far / 26_000.0).exp();
            sum = blend(sum, self.air(dir) * weight, haze);
        }
        // 地平線の近くは、空気に溶ける
        let fade = smooth(0.008, 0.075, dir.y);
        (sum * fade, 1.0 - (1.0 - clear) * fade)
    }

    // 高い所の薄い筋雲の濃さ
    fn wisps(&self, dir: Vec3) -> f32 {
        if dir.y < 0.02 {
            return 0.0;
        }
        let p = dir * Weather::reach(dir, THIN) + self.drift;
        let (x, z) = (p.x / 1000.0, p.z / 1000.0);
        // 風に引かれて、一方向に伸びる
        let bend = waves(v3(x * 0.05, 1.7, z * 0.05), 256, self.seed + 40) * 6.0;
        let (u, v) = (x * 0.80 + z * 0.60, z * 0.80 - x * 0.60 + bend);
        let mut fibre = 0.0;
        for (i, (long, thin, size)) in [(0.035, 0.16, 0.5), (0.08, 0.42, 0.28), (0.17, 1.0, 0.15), (0.4, 2.3, 0.08)].into_iter().enumerate() {
            fibre += waves(v3(u * long, i as f32 * 3.7, v * thin), 512, self.seed + 41 + i as u32) * size;
        }
        let region = waves(v3(x * 0.03, 9.1, z * 0.03), 256, self.seed + 50) * 0.5 + 0.35;
        smooth(0.02, 0.62, fibre + region * 0.45) * smooth(0.02, 0.16, dir.y)
    }

    // 雲のない空
    fn air(&self, dir: Vec3) -> Vec3 {
        let up = v3(dir.x, dir.y.max(0.0), dir.z);
        let mut color = self.sky.color(up, self.sun);
        if !self.night() {
            // 雲が映えるように、青みを少し強める
            let grey = color.x * 0.25 + color.y * 0.6 + color.z * 0.15;
            color = blend(v3(grey, grey, grey), color, 1.28) * mix(0.90, 0.82, smooth(0.0, 0.6, up.unit().y));
        }
        if self.sun.length() > 0.0 && !self.night() {
            // 太陽のすぐまわりの強い光と、地平線の近くの明るい帯
            let near = up.unit().dot(self.sun).max(0.0);
            color = color + self.light * (near.powi(160) * 0.10 + near.powi(24) * 0.022);
        }
        color
    }

    // 太陽の丸、月、星。雲の後ろにある
    fn lamps(&self, dir: Vec3, wide: f32) -> Vec3 {
        let mut color = Vec3::default();
        let lit = self.sun.length() > 0.0;
        if lit {
            let apart = dir.cross(self.sun).length().atan2(dir.dot(self.sun)); // 向きの差（ラジアン）
            if self.night() {
                const MOON: f32 = 0.021; // 本物の 4.5 倍の大きさ
                let edge = smooth(MOON + wide * 0.7, MOON - wide * 0.7, apart);
                if edge > 0.0 {
                    let side = v3(0.0, 1.0, 0.0).cross(self.sun).unit();
                    let up = self.sun.cross(side);
                    let (x, y) = (dir.dot(side) / MOON, dir.dot(up) / MOON);
                    let p = v3(x, y, (1.0 - x * x - y * y).max(0.0).sqrt());
                    // 暗い海と、細かい凹凸
                    let sea = waves(p * 1.6 + v3(5.2, 1.3, 9.7), 64, 7) * 0.8 + waves(p * 3.7, 64, 8) * 0.4;
                    let rough = waves(p * 9.0, 64, 9) * 0.08 + waves(p * 21.0, 128, 10) * 0.05;
                    let bright = 1.0 - smooth(-0.05, 0.55, sea) * 0.42 + rough;
                    color = color + v3(2.6, 2.75, 2.9) * (bright * (0.72 + 0.28 * p.z) * edge);
                }
                // 月のまわりの、かすんだ光の輪
                color = color + self.light * ((-apart / 0.045).exp() * 0.40 + (-apart / 0.20).exp() * 0.13);
            } else {
                const DISC: f32 = 0.012;
                color = color + self.light * (smooth(DISC + wide, DISC - wide, apart) * 1.5 + (-apart / 0.020).exp() * 0.30);
            }
        }
        if self.night() {
            color = color + self.stars(dir, wide);
        }
        color
    }

    fn stars(&self, dir: Vec3, wide: f32) -> Vec3 {
        let mut color = Vec3::default();
        // 向きを立方体の升に分けて、升ごとに 1 つずつ置く
        let (x, y, z) = (dir.x.abs(), dir.y.abs(), dir.z.abs());
        let top = x.max(y).max(z);
        let (axis, u, v) = if y == top { (0, dir.x / y, dir.z / y) } else if x == top { (if dir.x > 0.0 { 1 } else { 2 }, dir.z / x, dir.y / x) } else { (if dir.z > 0.0 { 3 } else { 4 }, dir.x / z, dir.y / z) };
        for (layer, (cells, power)) in [(46.0, 1.0f32), (92.0, 0.30)].into_iter().enumerate() {
            let (cu, cv) = (u * cells, v * cells);
            for i in 0..9 {
                let (gu, gv) = (cu.floor() as i32 + i % 3 - 1, cv.floor() as i32 + i / 3 - 1);
                let h = hash(gu, gv, axis + layer as i32 * 8, self.seed + 60);
                if h % 100 >= 46 {
                    continue;
                }
                let (h1, h2, h3) = (unit(h.wrapping_mul(0x9E37_79B1)), unit(h.wrapping_mul(0x85EB_CA6B)), unit(h.wrapping_mul(0xC2B2_AE35)));
                let (du, dv) = ((gu as f32 + h1 - cu) / cells, (gv as f32 + h2 - cv) / cells);
                let far = (du * du + dv * dv).sqrt() / top.max(0.5);
                let size = wide * 0.62;
                let glow = (-(far / size) * (far / size)).exp();
                if glow < 1e-3 {
                    continue;
                }
                // 明るい星ほど少ない。色は青白いものから橙まで
                let bright = power * (0.10 + 1.9 * h3.powi(9) + 0.35 * h3.powi(3));
                let warm = unit(h.wrapping_mul(0x27D4_EB2F));
                let tint = blend(v3(0.72, 0.86, 1.15), v3(1.12, 0.92, 0.72), warm * warm);
                color = color + tint * (bright * glow);
            }
        }
        // 天の川のような、ぼんやりした帯
        let axis = v3(0.55, 0.42, -0.72).unit();
        let band = dir.dot(axis).abs();
        let dust = waves(dir * 7.0 + v3(3.0, 1.0, 5.0), 64, self.seed + 70) * 0.5 + waves(dir * 17.0, 128, self.seed + 71) * 0.3 + 0.5;
        color = color + v3(0.050, 0.058, 0.085) * ((-(band / 0.20) * (band / 0.20)).exp() * dust.max(0.0));
        color * smooth(0.0, 0.22, dir.y)
    }

    // dir の向きに見える色。wide は、絵の 1 点の幅（ラジアン）
    fn color(&self, dir: Vec3, wide: f32, jitter: f32) -> Vec3 {
        let mut color = self.air(dir) + self.lamps(dir, wide);
        let thin = self.wisps(dir) * if self.night() { 0.30 } else { 0.55 } * smooth(0.0, 0.5, self.cover);
        if thin > 0.0 {
            let along = dir.dot(self.sun).max(0.0);
            let lit = self.light * (0.10 + along.powi(12) * 0.16) + self.sky.horizon * 0.62 + self.sky.zenith * 0.25;
            color = blend(color, lit, thin);
        }
        let (cloud, clear) = self.clouds(dir, jitter);
        color * clear + cloud
    }

    // 絵にする。色は light::encode した値。draft なら、縦横 4 点に 1 つだけを計算して伸ばす
    pub fn paint(&self, draft: bool) -> Vec<[u8; 3]> {
        const FINE: usize = 2; // 1 点を、縦横この数に分けて平均する
        const ROUGH: usize = 4;
        let mut pixels = vec![[0u8; 3]; SIDE * HIGH];
        Threads::new().each(pixels.chunks_mut(SIDE).enumerate().collect(), |(row, line)| {
            let face = (row / TALL).min(4);
            let y = row - face * TALL;
            debug_assert!(y < tall(face));
            if draft && y % ROUGH != 0 {
                return;
            }
            for (x, out) in line.iter_mut().enumerate().filter(|(x, _)| !draft || x % ROUGH == 0) {
                let mut sum = Vec3::default();
                for i in 0..FINE * FINE {
                    let part = |k: usize| (k as f32 + 0.5) / FINE as f32;
                    let ray = toward(face, x as f32 + part(i % FINE), y as f32 + part(i / FINE));
                    let wide = 2.0 / SIDE as f32 / ray.length();
                    // 進む間隔のむらが縞に見えないように、点ごとに始まりをずらす
                    let jitter = (unit(hash(x as i32, row as i32, 0, 1)) + (i as f32 + 0.5) / (FINE * FINE) as f32).fract();
                    sum = sum + self.color(ray.unit(), wide, jitter);
                }
                let color = sum * (1.0 / (FINE * FINE) as f32);
                *out = [color.x, color.y, color.z].map(encode);
            }
        });
        if draft {
            for row in 0..HIGH {
                let y = row - (row / TALL).min(4) * TALL;
                for x in 0..SIDE {
                    pixels[row * SIDE + x] = pixels[(row - y % ROUGH) * SIDE + x / ROUGH * ROUGH];
                }
            }
        }
        pixels
    }
}

// マップの空の様子。雲の形は、マップの名前ごとに変わる
pub fn weather(level: &Level, path: &Path) -> Weather {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let seed = name.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    let sun = if level.sunlight == Vec3::default() { Vec3::default() } else { level.sun };
    Weather::new(level.sky, sun, level.sunlight, level.cloud, seed)
}

// マップの末尾に付ける JPEG
pub fn picture(weather: &Weather, draft: bool) -> Vec<u8> {
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 88)
        .encode(weather.paint(draft).as_flattened(), SIDE as u16, HIGH as u16, jpeg_encoder::ColorType::Rgb)
        .expect("JPEG を作れません");
    out
}
