// 距離の場の部品。どれも、点 p から表面までの距離（中なら負）を返す。単位は m
use varm::math::{Vec3, v3};

pub fn abs(v: Vec3) -> Vec3 {
    v3(v.x.abs(), v.y.abs(), v.z.abs())
}

// 角を round だけ丸めた箱
pub fn block(p: Vec3, at: Vec3, half: Vec3, round: f32) -> f32 {
    let q = abs(p - at) - half + v3(round, round, round);
    v3(q.x.max(0.0), q.y.max(0.0), q.z.max(0.0)).length() + q.x.max(q.y).max(q.z).min(0.0) - round
}

// 断面の角だけを丸めた、z に沿った棒。端の角は edge だけ丸める
pub fn bar(p: Vec3, at: Vec3, half: Vec3, round: f32, edge: f32) -> f32 {
    let q = p - at;
    let (x, y) = (q.x.abs() - half.x + round, q.y.abs() - half.y + round);
    let side = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - round;
    cap(side, q.z.abs() - half.z, edge)
}

// 横の距離 side と端の距離 end の、どちらも負の所。角は round だけ丸める
pub fn cap(side: f32, end: f32, round: f32) -> f32 {
    let (a, b) = (side + round, end + round);
    a.max(0.0).hypot(b.max(0.0)) + a.max(b).min(0.0) - round
}

// z に沿った円柱
pub fn tube(p: Vec3, x: f32, y: f32, from: f32, to: f32, radius: f32) -> f32 {
    cap((p.x - x).hypot(p.y - y) - radius, (p.z - (from + to) * 0.5).abs() - (to - from) * 0.5, 0.0)
}

// 端の角を丸めた、z に沿った円柱
pub fn rod(p: Vec3, x: f32, y: f32, from: f32, to: f32, radius: f32, round: f32) -> f32 {
    cap((p.x - x).hypot(p.y - y) - radius, (p.z - (from + to) * 0.5).abs() - (to - from) * 0.5, round)
}

// x に沿った円柱（ねじやピン）
pub fn pin(p: Vec3, at: Vec3, half: f32, radius: f32) -> f32 {
    cap((p.y - at.y).hypot(p.z - at.z) - radius, (p.x - at.x).abs() - half, 0.0004)
}

// y に沿った円柱
pub fn disc(p: Vec3, at: Vec3, radius: f32, from: f32, to: f32) -> f32 {
    cap((p.x - at.x).hypot(p.z - at.z) - radius, (p.y - (from + to) * 0.5).abs() - (to - from) * 0.5, 0.0)
}

pub fn ball(p: Vec3, at: Vec3, radius: f32) -> f32 {
    (p - at).length() - radius
}

// 太さの変わる棒（指や腕）
pub fn limb(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let t = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * t).length() - ra - (rb - ra) * t
}

// なめらかにつないだ和
pub fn blend(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

// 角を丸めて切り取る。a から、b の中を除く
pub fn carve(a: f32, b: f32, k: f32) -> f32 {
    -blend(-a, b, k)
}

pub fn repeat(v: f32, step: f32) -> f32 {
    v - (v / step).round() * step
}

// 0 から 1 へなめらかに変わる
pub fn ease(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn blur(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

fn hash(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ (z as u32).wrapping_mul(0xCB1A_B31F);
    h = (h ^ h >> 13).wrapping_mul(0x5BD1_E995);
    h ^ h >> 15
}

// 升ごとに決まる乱数（0〜1）
pub fn dice(x: i32, y: i32, z: i32) -> f32 {
    (hash(x, y, z) & 0xFFFF) as f32 / 65536.0
}

// なめらかな乱れ（-1〜1）
pub fn noise(p: Vec3) -> f32 {
    let cell = v3(p.x.floor(), p.y.floor(), p.z.floor());
    let f = p - cell;
    let f = v3(f.x * f.x * (3.0 - 2.0 * f.x), f.y * f.y * (3.0 - 2.0 * f.y), f.z * f.z * (3.0 - 2.0 * f.z));
    let (x, y, z) = (cell.x as i32, cell.y as i32, cell.z as i32);
    let at = |dx: i32, dy: i32, dz: i32| dice(x + dx, y + dy, z + dz) * 2.0 - 1.0;
    let row = |dy: i32, dz: i32| mix(at(0, dy, dz), at(1, dy, dz), f.x);
    mix(mix(row(0, 0), row(1, 0), f.y), mix(row(0, 1), row(1, 1), f.y), f.z)
}

// 細かさを倍にしながら重ねた乱れ（ほぼ -1〜1）
pub fn murmur(p: Vec3, layers: u32) -> f32 {
    let (mut sum, mut size, mut p) = (0.0, 0.5, p);
    for _ in 0..layers {
        sum += noise(p) * size;
        size *= 0.5;
        p = v3(p.y * 2.03 + 17.1, p.z * 2.03 - 5.3, p.x * 2.03 + 9.7);
    }
    sum
}

// 引っかき傷。向きのそろわない細い線の、線の中ほど 1〜0
pub fn scratches(u: f32, v: f32, cell: f32, width: f32, seed: i32) -> f32 {
    let (cu, cv) = ((u / cell).floor(), (v / cell).floor());
    let mut best = 0.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (x, y) = (cu as i32 + dx, cv as i32 + dy);
            let at = |k: i32| dice(x, y, seed * 16 + k);
            if at(0) > 0.55 {
                continue;
            }
            let angle = at(1) * std::f32::consts::TAU;
            let (s, c) = angle.sin_cos();
            let (a, b) = (u - (x as f32 + at(2)) * cell, v - (y as f32 + at(3)) * cell);
            let (along, off) = (a * c + b * s, b * c - a * s);
            let long = cell * (0.25 + 0.65 * at(4));
            let fade = 1.0 - (along.abs() / long).min(1.0);
            let line = 1.0 - ((off + along * along * (at(5) - 0.5) * 4.0 / cell).abs() / width).min(1.0);
            best = best.max(line * fade.sqrt() * (0.35 + 0.65 * at(6)));
        }
    }
    best
}
