// 手に持った銃の絵をレンダリングして、ゲームが重ねる画像にする
//   gun <出力.bin> [--weapon rifle|pistol|sniper|turntable|scratch] [--samples 数] [--png ファイル]
use canvas::encode_png;
use varm::light::encode;
use varm::math::{Vec3, v3};
use varm::sprite::{Disc, OFF, Sprite};
use std::f32::consts::TAU;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const HALF_HEIGHT: f32 = 0.6225; // 銃を写すときの縦の視野の半分の tan。手に持った銃は視野と関係なく描く
const HEIGHT: usize = 800; // 画面の高さいっぱいを、この画素数として描く
const WIDTH: usize = 1280;
const FAR: f32 = 1.6;

// 銃の座標: x は右、y は上、z は銃口の方
struct Weapon {
    scene: fn(Vec3) -> (f32, Stuff),
    place: Vec3, // 目から見た原点
    yaw: f32,    // 銃口を画面の中心へ寄せる
    pitch: f32,
    muzzle: Vec3,
    disc: Option<(Vec3, f32)>, // 回るラベルの中心と半径。ゲームが模様を描く
}

// 原点は機関部の中心
const RIFLE: Weapon = Weapon { scene: rifle, place: v3(0.135, -0.132, 0.40), yaw: -0.15, pitch: 0.05, muzzle: v3(0.0, 0.004, 0.475), disc: None };

#[derive(Clone, Copy)]
struct Stuff {
    color: Vec3,
    metal: f32,
    rough: f32,
    grain: f32, // 表面の細かい凹凸
}

const STEEL: Stuff = Stuff { color: v3(0.30, 0.31, 0.33), metal: 1.0, rough: 0.36, grain: 0.1 };
const BLACK: Stuff = Stuff { color: v3(0.030, 0.031, 0.034), metal: 0.0, rough: 0.40, grain: 0.15 };
const TAN: Stuff = Stuff { color: v3(0.43, 0.112, 0.030), metal: 0.0, rough: 0.55, grain: 0.2 };
const GLOVE: Stuff = Stuff { color: v3(0.050, 0.053, 0.048), metal: 0.0, rough: 0.8, grain: 1.0 };
const PAD: Stuff = Stuff { color: v3(0.115, 0.100, 0.075), metal: 0.0, rough: 0.7, grain: 0.7 };
const CLOTH: Stuff = Stuff { color: v3(0.095, 0.105, 0.062), metal: 0.0, rough: 0.95, grain: 1.4 };
const DARK: Stuff = Stuff { color: v3(0.10, 0.10, 0.11), metal: 1.0, rough: 0.30, grain: 0.1 };
const SAND: Stuff = Stuff { color: v3(0.36, 0.238, 0.117), metal: 0.0, rough: 0.51, grain: 0.33 };
const SATIN: Stuff = Stuff { color: v3(0.077, 0.087, 0.099), metal: 1.0, rough: 0.42, grain: 0.13 };
const GLASS: Stuff = Stuff { color: v3(0.03, 0.04, 0.06), metal: 1.0, rough: 0.05, grain: 0.0 };
const EDGE: Stuff = Stuff { color: v3(0.55, 0.56, 0.58), metal: 1.0, rough: 0.18, grain: 0.05 };
const GRIP: Stuff = Stuff { color: v3(0.026, 0.026, 0.028), metal: 0.0, rough: 0.62, grain: 0.4 };

fn turn(v: Vec3, yaw: f32, pitch: f32) -> Vec3 {
    let (s, c) = pitch.sin_cos();
    let v = v3(v.x, v.y * c + v.z * s, v.z * c - v.y * s);
    let (s, c) = yaw.sin_cos();
    v3(v.x * c + v.z * s, v.y, v.z * c - v.x * s)
}

fn back(v: Vec3, yaw: f32, pitch: f32) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    let v = v3(v.x * c - v.z * s, v.y, v.z * c + v.x * s);
    let (s, c) = pitch.sin_cos();
    v3(v.x, v.y * c - v.z * s, v.z * c + v.y * s)
}

fn abs(v: Vec3) -> Vec3 {
    v3(v.x.abs(), v.y.abs(), v.z.abs())
}

// 角を round だけ丸めた箱
fn block(p: Vec3, at: Vec3, half: Vec3, round: f32) -> f32 {
    let q = abs(p - at) - half + v3(round, round, round);
    v3(q.x.max(0.0), q.y.max(0.0), q.z.max(0.0)).length() + q.x.max(q.y).max(q.z).min(0.0) - round
}

// z に沿った円柱
fn tube(p: Vec3, x: f32, y: f32, from: f32, to: f32, radius: f32) -> f32 {
    let side = (p.x - x).hypot(p.y - y) - radius;
    let end = (p.z - (from + to) * 0.5).abs() - (to - from) * 0.5;
    side.max(0.0).hypot(end.max(0.0)) + side.max(end).min(0.0)
}

// x に沿った円柱（ねじやピン）
fn pin(p: Vec3, at: Vec3, half: f32, radius: f32) -> f32 {
    let side = (p.y - at.y).hypot(p.z - at.z) - radius;
    side.max((p.x - at.x).abs() - half)
}

// 太さの変わる棒（指や腕）
fn limb(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let t = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * t).length() - ra - (rb - ra) * t
}

fn blend(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn repeat(v: f32, step: f32) -> f32 {
    v - (v / step).round() * step
}

// 一番近い物までの距離と、その材質。p は銃の座標
fn rifle(p: Vec3) -> (f32, Stuff) {
    let mut best = (f32::MAX, BLACK);
    let mut add = |d: f32, stuff: Stuff| {
        if d < best.0 {
            best = (d, stuff);
        }
    };

    // 機関部
    let upper = blend(block(p, v3(0.0, 0.004, 0.005), v3(0.0165, 0.022, 0.105), 0.006), tube(p, 0.0, 0.004, -0.10, 0.11, 0.0185), 0.008);
    let port = block(p, v3(0.018, 0.006, 0.02), v3(0.006, 0.009, 0.032), 0.002);
    let seam = (p.y + 0.018).abs() - 0.0006;
    add(upper.max(-port), BLACK);
    add(block(p, v3(0.010, 0.006, 0.02), v3(0.005, 0.008, 0.033), 0.002), STEEL);
    let lower = block(p, v3(0.0, -0.034, -0.025), v3(0.0145, 0.0165, 0.078), 0.004);
    let well = block(p, v3(0.0, -0.046, 0.050), v3(0.0165, 0.029, 0.036), 0.004);
    add(blend(lower, well, 0.006).max(-(seam.max(upper - 0.003))), BLACK);
    // 左側の部品
    for (y, z, r) in [(-0.030, 0.082, 0.0042), (-0.028, -0.082, 0.0042), (-0.040, -0.030, 0.0030), (-0.034, -0.052, 0.0062)] {
        add(pin(p, v3(0.0, y, z), 0.0168, r) - 0.0004, STEEL);
    }
    add(block(p, v3(-0.0165, -0.034, -0.060), v3(0.0025, 0.0032, 0.013), 0.0015), BLACK); // 切り替えレバー
    add(block(p, v3(-0.0165, -0.033, 0.004), v3(0.0025, 0.010, 0.005), 0.002), BLACK);
    add(block(p, v3(0.0, 0.024, -0.104), v3(0.020, 0.0035, 0.008), 0.002), BLACK); // 槓桿

    // 上面のプレス模様。反射の線が画面の奥へ収束するようにする。
    let cover = tube(p, 0.0, 0.012, -0.099, 0.110, 0.018);
    let ridge = (repeat(p.z, 0.041).abs() - 0.002).max(p.z.abs() - 0.052);
    add(cover.min((cover - 0.0012).max(ridge) - 0.0006), SATIN);
    add(block(p, v3(0.0, 0.0295, -0.010), v3(0.0055, 0.0012, 0.070), 0.001), BLACK);
    add(block(p, v3(0.0, 0.032, 0.090), v3(0.013, 0.008, 0.031), 0.003), BLACK);

    // ハンドガードと銃身
    let round = (p.x * p.x + p.y * p.y).sqrt();
    if (0.08..0.50).contains(&(p.z + 0.02)) || round > 0.06 {
        // 木目は長手に沿ってゆがめ、濃淡の周期を重ねる。
        let phase = p.y * 740.0 + (p.z * 51.0 + p.x * 81.0).sin() * 2.3 + p.x * 260.0;
        let grain = phase.sin() * 0.17 + (phase * 2.27 + p.z * 33.0).sin() * 0.08;
        let wood = Stuff { color: v3(0.255, 0.073, 0.026) * (1.0 + grain), rough: 0.46, ..TAN };
        add(block(p, v3(0.0, -0.009, 0.218), v3(0.025, 0.019, 0.105), 0.012), wood);
        add(tube(p, 0.0, 0.019, 0.139, 0.292, 0.016), wood);
        for z in [0.139, 0.292] {
            add(tube(p, 0.0, 0.019, z - 0.004, z + 0.004, 0.0165) - 0.0007, SATIN);
        }
        add(tube(p, 0.0, 0.019, 0.10, 0.352, 0.013), BLACK);
        add(block(p, v3(0.0, 0.019, 0.315), v3(0.011, 0.019, 0.009), 0.003), BLACK);
        add(tube(p, 0.0, 0.004, 0.10, 0.425, 0.0082), STEEL);
        let device = tube(p, 0.0, 0.004, 0.425, 0.475, 0.0112);
        let angle = repeat(p.x.atan2(p.y - 0.004), TAU / 6.0) * 0.0112;
        let cut = ((angle.abs() - 0.0018).max((p.z - 0.452).abs() - 0.014)).max(0.006 - p.x.hypot(p.y - 0.004));
        add(device.max(-cut).max(-tube(p, 0.0, 0.004, 0.43, 0.50, 0.0055)), BLACK);
    }
    // 照星
    let sight = block(p, v3(0.0, 0.046, 0.315), v3(0.009, 0.012, 0.010), 0.002).max(-block(p, v3(0.0, 0.054, 0.315), v3(0.0055, 0.010, 0.02), 0.001));
    add(sight, BLACK);
    add(block(p, v3(0.0, 0.050, 0.315), v3(0.0011, 0.009, 0.0015), 0.0003), STEEL);

    // 弾倉。下に行くほど前へ曲がる
    let bend = (p.y + 0.07).min(0.0);
    let q = v3(p.x, p.y, p.z - 0.050 - bend * bend * 2.6);
    let ribs = (repeat(q.z, 0.0125).abs() - 0.0022).max(q.y + 0.085) ;
    add((block(q, v3(0.0, -0.125, 0.0), v3(0.0118, 0.075, 0.0305), 0.003) + (0.0008 * (1.0 - (ribs * 500.0).clamp(0.0, 1.0)))) * 0.8, BLACK);
    add(block(q, v3(0.0, -0.203, 0.0), v3(0.0140, 0.006, 0.034), 0.003), BLACK);

    // 握りと引き金
    let g = v3(p.x, p.y + 0.052, p.z + 0.058);
    let g = v3(g.x, g.y * 0.94 - g.z * 0.34, g.z * 0.94 + g.y * 0.34);
    add(block(g, v3(0.0, -0.045, 0.0), v3(0.0125, 0.050, 0.0185), 0.009), TAN);
    let hoop = block(p, v3(0.0, -0.064, -0.018), v3(0.0055, 0.017, 0.030), 0.004).max(-block(p, v3(0.0, -0.061, -0.018), v3(0.02, 0.015, 0.027), 0.006));
    add(hoop, BLACK);

    // 後ろの筒と銃床
    add(tube(p, 0.0, 0.0, -0.30, -0.10, 0.0145), BLACK);
    add(tube(p, 0.0, 0.0, -0.113, -0.104, 0.019), BLACK);
    let slope = 0.030 + (-0.15 - p.z).clamp(0.0, 0.15) * 0.22;
    add(block(p, v3(0.0, -0.012 - slope * 0.3, -0.225), v3(0.0165, slope, 0.062), 0.007) * 0.8, TAN);

    // 手。銃から離れた所では調べない
    if p.x < 0.07 && p.y < 0.05 && p.z > 0.0 || p.y < -0.03 {
        hands(p, &mut add);
    }
    best
}

fn hands(p: Vec3, add: &mut impl FnMut(f32, Stuff)) {
    // 左手。ハンドガードを下から包む
    let palm = blend(limb(p, v3(-0.010, -0.044, 0.180), v3(-0.004, -0.044, 0.245), 0.0235, 0.0215), limb(p, v3(-0.030, -0.030, 0.185), v3(-0.026, -0.030, 0.240), 0.0125, 0.0115), 0.018);
    let mut hand = palm;
    let mut knuckles = f32::MAX;
    for i in 0..4 {
        let z = 0.183 + i as f32 * 0.0208;
        let size = [0.0103, 0.0108, 0.0106, 0.0094][i];
        let (a, b, c, d) = (v3(0.006, -0.048, z), v3(0.0330, -0.032, z + 0.002), v3(0.0385, -0.006, z + 0.003), v3(0.0290, 0.0135, z + 0.004));
        let finger = blend(blend(limb(p, a, b, size * 1.1, size), limb(p, b, c, size, size * 0.95), 0.005), limb(p, c, d, size * 0.93, size * 0.82), 0.004);
        hand = blend(hand, finger, 0.005);
        knuckles = knuckles.min(limb(p, b, (b + c) * 0.5, size * 0.85, size * 0.8) - 0.0035);
    }
    // 親指は左の面に沿って前へ
    let thumb = blend(limb(p, v3(-0.030, -0.030, 0.176), v3(-0.0385, -0.002, 0.196), 0.0135, 0.0115), limb(p, v3(-0.0385, -0.002, 0.196), v3(-0.0345, 0.0115, 0.234), 0.0112, 0.0092), 0.006);
    hand = blend(hand, thumb, 0.010);
    let seam = limb(p, v3(-0.048, -0.008, 0.190), v3(-0.044, 0.010, 0.236), 0.0014, 0.0014);
    let wrist = v3(-0.030, -0.078, 0.128);
    hand = blend(hand, limb(p, v3(-0.014, -0.050, 0.185), wrist, 0.0245, 0.0265), 0.02);
    add(hand.max(-seam), GLOVE);
    add(knuckles.max(0.0), PAD);
    // 甲の当て布
    add((hand - 0.0016).max(limb(p, v3(-0.034, -0.048, 0.170), v3(-0.030, -0.048, 0.225), 0.018, 0.016)), PAD);
    let elbow = v3(-0.165, -0.300, -0.130);
    let way = (elbow - wrist).unit();
    let along = (p - wrist).dot(way);
    // 手首の帯と袖。袖はしわを寄せる
    add((limb(p, wrist, wrist + way * 0.030, 0.0290, 0.0300)).max(0.004 - along) , PAD);
    let fold = ((along * 95.0 + (p.x * 60.0).sin() * 1.3 + (p.y * 45.0).sin()).sin() * 0.0022) * (1.0 - (along * 5.0).min(0.75));
    add((limb(p, wrist + way * 0.036, elbow, 0.0345, 0.0560) + fold) * 0.75, CLOTH);

    // 右手。握りを包む
    let mut right = blend(limb(p, v3(0.004, -0.075, -0.082), v3(0.004, -0.118, -0.096), 0.026, 0.024), limb(p, v3(-0.021, -0.058, -0.078), v3(-0.0235, -0.048, -0.040), 0.0115, 0.0095), 0.012);
    for i in 0..3 {
        let y = -0.080 - i as f32 * 0.0205;
        let z = -0.050 - i as f32 * 0.0065;
        right = blend(right, blend(limb(p, v3(0.020, y, z), v3(0.004, y, z + 0.019), 0.0105, 0.0105), limb(p, v3(0.004, y, z + 0.019), v3(-0.0175, y, z + 0.004), 0.0104, 0.0088), 0.005), 0.004);
    }
    let finger = limb(p, v3(0.019, -0.052, -0.048), v3(0.0165, -0.050, -0.012), 0.0102, 0.0088);
    let right = blend(right, finger, 0.006);
    add(right, GLOVE);
    let (wrist, elbow) = (v3(0.018, -0.125, -0.140), v3(0.110, -0.300, -0.330));
    add(limb(p, v3(0.006, -0.100, -0.095), wrist, 0.025, 0.030), GLOVE);
    add((limb(p, wrist, elbow, 0.037, 0.055) + fold * 0.6) * 0.8, CLOTH);
}

// 3 節の指。a が付け根、d が指先
fn finger(p: Vec3, a: Vec3, b: Vec3, c: Vec3, d: Vec3, size: f32) -> f32 {
    blend(blend(limb(p, a, b, size * 1.1, size), limb(p, b, c, size, size * 0.95), 0.005), limb(p, c, d, size * 0.93, size * 0.82), 0.004)
}

// 手首の帯と袖。袖はしわを寄せる
fn sleeve(p: Vec3, wrist: Vec3, elbow: Vec3, add: &mut impl FnMut(f32, Stuff)) {
    let way = (elbow - wrist).unit();
    let along = (p - wrist).dot(way);
    add(limb(p, wrist, wrist + way * 0.030, 0.0290, 0.0300).max(0.004 - along), PAD);
    let fold = ((along * 95.0 + (p.x * 60.0).sin() * 1.3 + (p.y * 45.0).sin()).sin() * 0.0022) * (1.0 - (along * 5.0).min(0.75));
    add((limb(p, wrist + way * 0.036, elbow, 0.0345, 0.0560) + fold) * 0.75, CLOTH);
}

// 傾いた握りの座標。top から握りの軸に沿って y が下へ伸びる
fn lean(p: Vec3, top: Vec3, s: f32, c: f32) -> Vec3 {
    let g = p - top;
    v3(g.x, g.y * c + g.z * s, g.z * c - g.y * s)
}

// Beretta 92FS のゲーム用外観
const PISTOL: Weapon = Weapon { scene: pistol, place: v3(0.085, -0.068, 0.30), yaw: -0.28, pitch: 0.07, muzzle: v3(0.0, 0.0, 0.121), disc: None };

fn pistol(p: Vec3) -> (f32, Stuff) {
    let mut best = (f32::MAX, BLACK);
    let mut add = |d: f32, stuff: Stuff| {
        if d < best.0 {
            best = (d, stuff);
        }
    };
    let g = lean(p, v3(0.0, -0.025, -0.048), 0.28, 0.96);
    let bound = block(p, v3(0.0, -0.053, 0.012), v3(0.022, 0.080, 0.118), 0.0);
    if bound > 0.01 {
        add(bound, BLACK);
    } else {
        // スライド。上面は大きく切り欠かれて銃身が見える
        let slide = block(p, v3(0.0, 0.0, 0.015), v3(0.0115, 0.0125, 0.105), 0.0035).max((p.z - 0.124 - p.y) * 0.7071);
        let open = block(p, v3(0.0, 0.031, 0.049), v3(0.02, 0.031, 0.051), 0.012);
        let port = block(p, v3(0.012, 0.004, 0.016), v3(0.006, 0.006, 0.016), 0.003);
        let teeth = (repeat(p.z + 0.074, 0.0026).abs() - 0.0007).max(block(p, v3(0.0, -0.0055, -0.0745), v3(0.02, 0.0065, 0.0135), 0.0)).max(0.0108 - p.x.abs());
        add(slide.max(-open).max(-port).max(-teeth).max(-tube(p, 0.0, 0.0, -0.004, 0.13, 0.0082)), SATIN);
        // 黒染めの上面に細い反射の縁。側面の面とは明度を変える。
        let lip = block(p, v3(0.0, 0.012, -0.048), v3(0.007, 0.0009, 0.035), 0.0008);
        add(lip, BLACK);
        // 照門と照星
        add(block(p, v3(0.0, 0.0145, -0.079), v3(0.0075, 0.0035, 0.0045), 0.001).max(-block(p, v3(0.0, 0.019, -0.079), v3(0.0016, 0.0032, 0.01), 0.0003)), BLACK);
        add(block(p, v3(0.0, 0.0145, 0.111), v3(0.0016, 0.0045, 0.0055), 0.0008), BLACK);
        // 銃身
        let barrel = tube(p, 0.0, 0.0, -0.004, 0.121, 0.0068).min(tube(p, 0.0, 0.0, -0.004, 0.026, 0.0076));
        add(barrel.max(-tube(p, 0.0, 0.0, 0.0, 0.13, 0.0045)), DARK);
        // 安全装置。スライドの後ろの両側
        let q = v3(p.x.abs(), p.y, p.z);
        let lever = limb(q, v3(0.0128, 0.004, -0.073), v3(0.0128, 0.0068, -0.087), 0.0034, 0.0030).max((q.x - 0.0128).abs() - 0.0014);
        add(lever.min(pin(q, v3(0.0125, 0.004, -0.073), 0.0016, 0.0044)), BLACK);
        // リングハンマー
        let ring = (((p.y - 0.0015).hypot(p.z + 0.0965) - 0.0049).abs() - 0.0018).max(p.x.abs() - 0.0034);
        add(ring.min(block(p, v3(0.0, -0.010, -0.0935), v3(0.0034, 0.0095, 0.0035), 0.001)), SATIN);

        // フレーム
        let frame = block(p, v3(0.0, -0.019, 0.008), v3(0.0105, 0.0065, 0.096), 0.002).max((p.z - 0.104 - (p.y + 0.0125) * 0.9) * 0.74);
        let tang = block(p, v3(0.0, -0.024, -0.083), v3(0.0105, 0.0115, 0.010), 0.006).max(-block(p, v3(0.0, -0.010, -0.094), v3(0.0040, 0.012, 0.012), 0.0));
        // 握りの背は丸くふくらむ
        let grip = block(g, v3(0.0, -0.047, -0.002), v3(0.0125, 0.047, 0.028), 0.008).max(pin(g, v3(0.0, -0.052, 0.20), 0.05, 0.229));
        add(blend(blend(frame, tang, 0.006), grip, 0.010), BLACK);
        // 握りの板。縁を残してチェッカリング
        let panel = block(g, v3(0.0, -0.049, -0.002), v3(0.0158, 0.041, 0.021), 0.004);
        let check = ((repeat(g.y + g.z, 0.0032).abs().min(repeat(g.y - g.z, 0.0032).abs())) * 0.7071 - 0.0005).max(0.0150 - g.x.abs()).max(block(g, v3(0.0, -0.049, -0.002), v3(0.02, 0.034, 0.016), 0.0));
        add(panel.max(-check), GRIP);
        add(block(g, v3(0.0, -0.097, -0.001), v3(0.0130, 0.0035, 0.025), 0.002), GRIP);
        // 前面がくぼんだ用心鉄と、引き金
        let guard = block(p, v3(0.0, -0.0385, 0.012), v3(0.0055, 0.0135, 0.034), 0.006)
            .max(-block(p, v3(0.0, -0.0345, 0.010), v3(0.02, 0.0125, 0.0295), 0.008))
            .max(-pin(p, v3(0.0, -0.039, 0.060), 0.02, 0.017));
        add(guard, BLACK);
        let trigger = (((p.y + 0.034).hypot(p.z - 0.040) - 0.030).abs() - 0.0017).max(p.x.abs() - 0.0028).max(p.y + 0.024).max(-0.047 - p.y).max(p.z - 0.030);
        add(trigger, BLACK);
        // 左側の部品。スライドストップ、分解レバー、弾倉の留め金、ピン
        add(block(p, v3(-0.0112, -0.0165, -0.016), v3(0.0012, 0.0026, 0.016), 0.001).min(block(p, v3(-0.0116, -0.0185, -0.030), v3(0.0016, 0.0042, 0.0045), 0.0015)), BLACK);
        let takedown = limb(p, v3(-0.0113, -0.0205, 0.030), v3(-0.0113, -0.0275, 0.041), 0.0032, 0.0026).max((p.x + 0.0113).abs() - 0.0012);
        add(takedown.min(pin(p, v3(-0.0110, -0.0205, 0.030), 0.0014, 0.0048)), BLACK);
        add(pin(p, v3(0.0110, -0.0205, 0.030), 0.0012, 0.0030), BLACK);
        add(block(p, v3(-0.0132, -0.040, -0.0235), v3(0.0016, 0.0052, 0.0042), 0.0015), BLACK);
        for (y, z) in [(-0.0195, 0.006), (-0.022, -0.083), (-0.031, -0.075)] {
            add(pin(p, v3(0.0, y, z), 0.0110, 0.0017), DARK);
        }
    }
    pistol_hands(p, g, &mut add);
    best
}

// 右手で握り、左手を添える
fn pistol_hands(p: Vec3, g: Vec3, add: &mut impl FnMut(f32, Stuff)) {
    // 右手。指の付け根は握りの右の面、水かきは撃鉄の下
    let wrist = v3(0.012, -0.070, -0.140);
    let mut right = limb(p, v3(0.002, -0.040, -0.097), v3(0.014, -0.060, -0.122), 0.013, 0.020);
    let mut knuckles = f32::MAX;
    for (i, (y, z)) in [(-0.036, -0.036), (-0.054, -0.040), (-0.070, -0.046), (-0.085, -0.053)].into_iter().enumerate() {
        let base = v3(0.026, y, z);
        right = blend(right, limb(p, v3(0.016, -0.064 - i as f32 * 0.006, -0.122), base, 0.012, 0.0105), 0.012);
        knuckles = knuckles.min((p - base).length() - 0.0115);
    }
    right = blend(right, limb(p, v3(0.004, -0.072, -0.100), v3(0.010, -0.088, -0.118), 0.015, 0.016), 0.012);
    for (i, y) in [-0.030, -0.047, -0.064].into_iter().enumerate() {
        let size = [0.0100, 0.0096, 0.0085][i];
        right = blend(right, finger(g, v3(0.027, y, -0.012), v3(0.024, y, 0.032), v3(-0.002, y, 0.0355), v3(-0.022, y, 0.024), size), 0.004);
    }
    // 人さし指は引き金に、親指は左の面に沿って前へ
    right = blend(right, finger(p, v3(0.027, -0.036, -0.036), v3(0.016, -0.039, 0.002), v3(0.004, -0.040, 0.021), v3(-0.008, -0.041, 0.017), 0.0092), 0.006);
    let thumb = finger(p, v3(-0.012, -0.050, -0.100), v3(-0.024, -0.031, -0.070), v3(-0.0225, -0.020, -0.040), v3(-0.0205, -0.0175, -0.014), 0.0108);
    right = blend(blend(right, limb(p, v3(-0.004, -0.058, -0.108), v3(-0.016, -0.046, -0.092), 0.016, 0.014), 0.012), thumb, 0.008);
    right = blend(right, limb(p, v3(0.012, -0.066, -0.115), wrist, 0.024, 0.025), 0.015);
    add(right, GLOVE);
    add((right - 0.0016).max(knuckles), PAD);
    sleeve(p, wrist, v3(0.10, -0.30, -0.33), add);

    // 左手。手のひらを左の板に当て、指を右手の指に重ねる。親指は右の親指の下
    let wrist = v3(-0.042, -0.112, -0.108);
    let heel = lean(wrist, v3(0.0, -0.025, -0.048), 0.28, 0.96);
    let mut left = limb(p, v3(-0.036, -0.075, -0.070), v3(-0.040, -0.100, -0.098), 0.018, 0.021);
    for (i, y) in [-0.022, -0.039, -0.056, -0.073].into_iter().enumerate() {
        let size = [0.0100, 0.0104, 0.0098, 0.0086][i];
        left = blend(left, limb(g, v3(-0.034, y, 0.006), heel + v3(0.0, 0.012 - i as f32 * 0.008, 0.0), 0.0115, 0.013), 0.012);
        left = blend(left, finger(g, v3(-0.034, y, 0.010), v3(-0.022, y, 0.047), v3(0.006, y, 0.050), v3(0.026, y, 0.036), size), 0.004);
    }
    let thumb = finger(p, v3(-0.036, -0.068, -0.075), v3(-0.031, -0.047, -0.040), v3(-0.024, -0.038, -0.010), v3(-0.021, -0.036, 0.016), 0.0108);
    left = blend(left, thumb, 0.010);
    left = blend(left, limb(p, v3(-0.040, -0.098, -0.092), wrist, 0.024, 0.026), 0.015);
    add(left, GLOVE);
    // 甲の当て布
    add((left - 0.0016).max(limb(g, v3(-0.046, -0.032, -0.012), v3(-0.048, -0.066, -0.032), 0.016, 0.015)), PAD);
    sleeve(p, wrist, v3(-0.17, -0.32, -0.30), add);
}

// ASW.338 のゲーム用外観
const SNIPER: Weapon = Weapon { scene: sniper, place: v3(0.135, -0.15, 0.43), yaw: -0.15, pitch: 0.05, muzzle: v3(0.0, 0.0, 0.846), disc: None };

fn sniper(p: Vec3) -> (f32, Stuff) {
    let mut best = (f32::MAX, BLACK);
    let mut add = |d: f32, stuff: Stuff| {
        if d < best.0 {
            best = (d, stuff);
        }
    };
    let round = p.x.hypot(p.y);
    // 銃身。中ほどに溝を彫り、先にマズルブレーキ
    let bound = block(p, v3(0.0, 0.0, 0.465), v3(0.016, 0.016, 0.39), 0.0);
    if bound > 0.01 {
        add(bound, DARK);
    } else {
        let r = 0.0140 - (p.z - 0.10).clamp(0.0, 0.66) * 0.0045;
        let barrel = (round - r).max((p.z - 0.423).abs() - 0.343);
        let angle = repeat(p.x.atan2(p.y), TAU / 6.0) * round;
        let flute = (angle.abs() - 0.0022).max(r - 0.0018 - round).max((p.z - 0.44).abs() - 0.19);
        add(barrel.max(-flute) * 0.9, DARK);
        let brake = tube(p, 0.0, 0.0, 0.766, 0.846, 0.0135).max(-tube(p, 0.0, 0.0, 0.83, 0.86, 0.006));
        let ports = block(v3(p.x, p.y, repeat(p.z - 0.796, 0.021)), Vec3::default(), v3(0.02, 0.0068, 0.0058), 0.002).max((p.z - 0.796).abs() - 0.03);
        add(brake.max(-ports), DARK);
    }

    // 機関部と、上のレール
    let rail = block(p, v3(0.0, 0.0205, -0.015), v3(0.0105, 0.0045, 0.115), 0.001);
    let slots = (repeat(p.z, 0.010).abs() - 0.0026).max(0.0215 - p.y).max(p.x.abs() - 0.0075);
    add(tube(p, 0.0, 0.0, -0.135, 0.095, 0.0175).min(rail.max(-slots)), BLACK);
    // ボルト。右に出た握りと丸いノブ
    add(tube(p, 0.0, 0.0, -0.165, -0.130, 0.0135), DARK);
    add(limb(p, v3(0.012, 0.001, -0.118), v3(0.056, -0.010, -0.126), 0.0055, 0.0045), DARK);
    add(limb(p, v3(0.060, -0.011, -0.127), v3(0.068, -0.013, -0.128), 0.0105, 0.0105), BLACK);

    // スコープ
    let s = v3(p.x, p.y - 0.060, p.z);
    let bound = block(s, v3(0.0, 0.004, 0.035), v3(0.042, 0.042, 0.215), 0.0);
    if bound > 0.01 {
        add(bound, BLACK);
    } else {
        let eyepiece = tube(s, 0.0, 0.0, -0.175, -0.110, 0.0205).min(limb(s, v3(0.0, 0.0, -0.110), v3(0.0, 0.0, -0.075), 0.0205, 0.0150));
        let knurl = (repeat(s.x.atan2(s.y), TAU / 48.0).abs() * 0.0205 - 0.0006).max((s.z + 0.130).abs() - 0.012).max(0.0195 - s.x.hypot(s.y));
        let body = tube(s, 0.0, 0.0, -0.090, 0.130, 0.0150).min(eyepiece.max(-knurl));
        let objective = limb(s, v3(0.0, 0.0, 0.125), v3(0.0, 0.0, 0.175), 0.0150, 0.0310).min(tube(s, 0.0, 0.0, 0.170, 0.245, 0.0310));
        let saddle = block(s, v3(0.0, 0.0, 0.025), v3(0.0185, 0.0185, 0.024), 0.008);
        let hollow = tube(s, 0.0, 0.0, -0.190, -0.168, 0.0168).min(tube(s, 0.0, 0.0, 0.238, 0.26, 0.027));
        add(body.min(objective).min(saddle).max(-hollow), BLACK);
        // 接眼部に青緑から紫に変わるコーティング。中央より縁で反射が強い。
        let radial = (s.x * s.x + s.y * s.y) / (0.017 * 0.017);
        let tint = (0.5 + 24.0 * s.y - 12.0 * s.x).clamp(0.0, 1.0);
        let color = (v3(0.042, 0.021, 0.076) * (1.0 - tint) + v3(0.010, 0.106, 0.132) * tint)
            * (0.55 + radial.min(1.0));
        let lens = v3(s.x, s.y, s.z - radial.min(1.0) * 0.002);
        add(tube(lens, 0.0, 0.0, -0.172, -0.166, 0.0170) * 0.96, Stuff { color, ..GLASS });
        let rim = tube(s, 0.0, 0.0, -0.175, -0.169, 0.0215).max(0.0185 - s.x.hypot(s.y));
        add(rim - 0.0005, SATIN);
        // 上と右のつまみ。ふちに滑り止め
        let up = v3(s.x, s.z - 0.025, s.y);
        let top = tube(up, 0.0, 0.0, 0.016, 0.042, 0.0145);
        let grip = (repeat(up.x.atan2(up.y), TAU / 36.0).abs() * 0.0145 - 0.0008).max(0.034 - up.z).max(0.0135 - up.x.hypot(up.y));
        add(top.max(-grip), BLACK);
        let side = v3(s.y, s.z - 0.025, s.x);
        add(tube(side, 0.0, 0.0, 0.016, 0.040, 0.0130).max(-((repeat(side.x.atan2(side.y), TAU / 36.0).abs() * 0.013 - 0.0008).max(0.032 - side.z).max(0.012 - side.x.hypot(side.y)))), BLACK);
        // マウントリング
        for z in [-0.050, 0.085] {
            add(tube(s, 0.0, 0.0, z - 0.009, z + 0.009, 0.0195).min(block(p, v3(0.0, 0.032, z), v3(0.012, 0.010, 0.009), 0.002)), SAND);
            let tab = block(abs(s - v3(0.0, 0.0, z)), v3(0.018, 0.0, 0.0), v3(0.005, 0.0045, 0.009), 0.002);
            add(tab, SAND);
            add(pin(s, v3(0.0, 0.0, z), 0.0235, 0.0025), DARK);
            add(pin(s, v3(0.0, -0.016, z), 0.0175, 0.0028), DARK);
        }
    }

    // ストック。前の台と、機関部の下
    let bound = block(p, v3(0.0, -0.075, 0.0), v3(0.035, 0.11, 0.41), 0.0);
    if bound > 0.01 {
        add(bound, SAND);
    } else {
        // ASW.338 の角張った砂色の外装。面取りと反復模様を一つの距離場で描く。
        let fore = block(p, v3(0.0, -0.018, 0.20), v3(0.026, 0.035, 0.20), 0.005);
        let bevel = (p.x.abs() + (p.y + 0.018).abs() - 0.050) * 0.7071;
        let fore = fore.max(bevel).max((p.z - p.y * 0.5 - 0.392) * 0.89);
        let panel = block(v3(p.x.abs(), p.y, p.z), v3(0.026, -0.015, 0.240), v3(0.0025, 0.013, 0.135), 0.002);
        let stripe = (repeat(p.z - 0.24, 0.014).abs() - 0.003).max((p.y + 0.015).abs() - 0.009);
        let fore = fore.max(-panel);
        add(panel.max(stripe).max(p.x.abs() - 0.0239), SATIN);
        let middle = block(p, v3(0.0, -0.036, -0.035), v3(0.026, 0.024, 0.100), 0.008);
        // 握り、頬当て、床尾
        let comb = block(p, v3(0.0, -0.020, -0.205), v3(0.021, 0.024, 0.085), 0.010);
        let grip = limb(p, v3(0.0, -0.055, -0.103), v3(0.0, -0.150, -0.135), 0.0195, 0.0185);
        let butt = block(p, v3(0.0, -0.058, -0.315), v3(0.023, 0.066, 0.068), 0.012);
        add(grip, GRIP);
        let stock = blend(blend(blend(fore, middle, 0.006), comb, 0.008), butt, 0.008);
        add(stock.max(-tube(p, 0.0, 0.0, 0.0, 0.5, 0.0165)), SAND);
        add(block(p, v3(0.0, 0.017, -0.245), v3(0.0185, 0.0085, 0.062), 0.007), SAND);
        for z in [-0.285, -0.205] {
            add(limb(p, v3(0.0, -0.002, z), v3(0.0, 0.012, z), 0.0032, 0.0032), STEEL);
        }
        add(block(p, v3(0.0, -0.058, -0.392), v3(0.0225, 0.0675, 0.009), 0.007), GRIP);
        // 両側のねじ
        for (y, z) in [(-0.032, 0.30), (-0.032, 0.14), (-0.040, -0.010), (-0.040, -0.110), (-0.020, -0.180)] {
            add(pin(p, v3(0.0, y, z), 0.0265, 0.0034).max(-pin(p, v3(0.0, y, z), 0.03, 0.0016)), DARK);
        }
        // 弾倉と用心鉄と引き金
        add(block(p, v3(0.0, -0.068, 0.034), v3(0.0135, 0.028, 0.034), 0.003), BLACK);
        add(block(p, v3(0.0, -0.096, 0.034), v3(0.0150, 0.004, 0.036), 0.002), BLACK);
        let guard = block(p, v3(0.0, -0.072, -0.046), v3(0.0055, 0.018, 0.036), 0.004).max(-block(p, v3(0.0, -0.068, -0.046), v3(0.02, 0.018, 0.031), 0.006));
        add(guard, BLACK);
        let trigger = (((p.y + 0.068).hypot(p.z) - 0.040).abs() - 0.0018).max(p.x.abs() - 0.003).max(p.y + 0.058).max(-0.080 - p.y).max(p.z + 0.020);
        add(trigger, DARK);
    }
    sniper_hands(p, &mut add);
    best
}

fn sniper_hands(p: Vec3, add: &mut impl FnMut(f32, Stuff)) {
    // 左手。前の台を下から支え、指は右の面、親指は左の面に沿う
    let bound = block(p, v3(-0.005, -0.090, 0.10), v3(0.075, 0.10, 0.17), 0.0);
    if bound > 0.01 {
        add(bound, GLOVE);
    } else {
        let mut hand = blend(limb(p, v3(-0.010, -0.072, 0.180), v3(-0.004, -0.072, 0.245), 0.0235, 0.0215), limb(p, v3(-0.032, -0.058, 0.185), v3(-0.028, -0.058, 0.240), 0.0125, 0.0115), 0.018);
        for i in 0..4 {
            let z = 0.183 + i as f32 * 0.0208;
            let size = [0.0103, 0.0108, 0.0106, 0.0094][i];
            hand = blend(hand, finger(p, v3(0.008, -0.076, z), v3(0.035, -0.060, z + 0.002), v3(0.0395, -0.034, z + 0.003), v3(0.0335, -0.013, z + 0.004), size), 0.005);
        }
        let thumb = blend(limb(p, v3(-0.032, -0.058, 0.176), v3(-0.0395, -0.030, 0.196), 0.0135, 0.0115), limb(p, v3(-0.0395, -0.030, 0.196), v3(-0.0365, -0.016, 0.234), 0.0112, 0.0092), 0.006);
        hand = blend(hand, thumb, 0.010);
        let wrist = v3(-0.030, -0.106, 0.128);
        hand = blend(hand, limb(p, v3(-0.014, -0.078, 0.185), wrist, 0.0245, 0.0265), 0.02);
        add(hand, GLOVE);
        add((hand - 0.0016).max(limb(p, v3(-0.036, -0.076, 0.170), v3(-0.032, -0.076, 0.225), 0.018, 0.016)), PAD);
    }
    sleeve(p, v3(-0.030, -0.106, 0.128), v3(-0.175, -0.330, -0.150), add);

    // 右手。サムホールの握りを包み、親指は穴を通して左の面へ
    let bound = block(p, v3(0.010, -0.110, -0.1175), v3(0.065, 0.09, 0.1075), 0.0);
    if bound > 0.01 {
        add(bound, GLOVE);
    } else {
        let g = lean(p, v3(0.0, -0.055, -0.103), 0.32, 0.95);
        let mut hand = blend(limb(g, v3(0.027, -0.020, -0.006), v3(0.027, -0.070, -0.010), 0.013, 0.012), limb(g, v3(0.016, -0.018, -0.030), v3(0.012, -0.072, -0.034), 0.016, 0.017), 0.012);
        hand = blend(hand, limb(g, v3(0.000, -0.010, -0.034), v3(-0.018, -0.030, -0.028), 0.012, 0.013), 0.012);
        for (i, y) in [-0.035, -0.052, -0.069].into_iter().enumerate() {
            let size = [0.0100, 0.0096, 0.0085][i];
            hand = blend(hand, finger(g, v3(0.027, y, -0.008), v3(0.022, y, 0.027), v3(-0.004, y, 0.030), v3(-0.024, y, 0.016), size), 0.004);
        }
        hand = blend(hand, finger(p, v3(0.027, -0.066, -0.088), v3(0.020, -0.068, -0.052), v3(0.008, -0.072, -0.028), v3(-0.004, -0.076, -0.032), 0.0092), 0.006);
        hand = blend(hand, finger(p, v3(-0.012, -0.070, -0.132), v3(-0.030, -0.052, -0.120), v3(-0.036, -0.038, -0.098), v3(-0.034, -0.032, -0.078), 0.0105), 0.010);
        let wrist = v3(0.020, -0.165, -0.185);
        hand = blend(hand, limb(p, v3(0.016, -0.120, -0.140), wrist, 0.024, 0.026), 0.015);
        add(hand, GLOVE);
    }
    sleeve(p, v3(0.020, -0.165, -0.185), v3(0.12, -0.33, -0.40), add);
}

// 持ち運べるターンテーブル。原点は回転盤の中心の高さの天板で、y は上、z は奥。幅 36cm、奥行 29cm
const SCRATCH: Weapon = Weapon { scene: scratch, disc: None, ..TURNTABLE };
const TURNTABLE: Weapon = Weapon { scene: turntable, place: v3(0.05, -0.20, 0.53), yaw: -0.12, pitch: 0.58, muzzle: v3(0.0, 0.03, 0.0), disc: Some((v3(-0.045, 0.0112, 0.0), 0.046)) };

const VINYL: Stuff = Stuff { color: v3(0.016, 0.016, 0.018), metal: 1.0, rough: 0.26, grain: 0.0 }; // 照り返しを、ふつうの黒より抑える
const CARTRIDGE: Stuff = Stuff { color: v3(0.62, 0.20, 0.035), metal: 0.0, rough: 0.75, grain: 0.3 };
const DISC: Stuff = Stuff { color: v3(0.70, 0.70, 0.70), metal: 0.0, rough: 0.8, grain: 0.3 }; // ラベル。模様はゲームが掛ける
const ALUMINUM: Stuff = Stuff { color: v3(0.55, 0.56, 0.58), metal: 1.0, rough: 0.30, grain: 0.08 };

// y に沿った円柱
fn disc(p: Vec3, at: Vec3, radius: f32, from: f32, to: f32) -> f32 {
    let side = (p.x - at.x).hypot(p.z - at.z) - radius;
    let end = (p.y - (from + to) * 0.5).abs() - (to - from) * 0.5;
    side.max(0.0).hypot(end.max(0.0)) + side.max(end).min(0.0)
}

fn turntable(p: Vec3) -> (f32, Stuff) {
    let mut best = (f32::MAX, BLACK);
    let mut add = |d: f32, stuff: Stuff| {
        if d < best.0 {
            best = (d, stuff);
        }
    };
    let center = v3(-0.045, 0.0, 0.0);
    let bound = block(p, v3(0.0, -0.005, 0.0), v3(0.185, 0.05, 0.15), 0.0);
    if bound > 0.01 {
        add(bound, SATIN);
    } else {
        // 本体。天板の縁は丸め、前の面に回転のボタンと速さのボタン
        let body = block(p, v3(0.0, -0.026, 0.0), v3(0.180, 0.026, 0.145), 0.008);
        let well = disc(p, center, 0.1395, -0.004, 0.01);
        add(body.max(-well), SATIN);
        add(block(p, v3(0.0, -0.040, 0.0), v3(0.181, 0.010, 0.146), 0.006), BLACK);
        add(block(p, v3(-0.150, 0.0, -0.118), v3(0.020, 0.0035, 0.016), 0.003), ALUMINUM); // 回す・止める
        for x in [-0.112, -0.090] {
            add(block(p, v3(x, 0.0, -0.126), v3(0.008, 0.0025, 0.007), 0.002), ALUMINUM);
        }
        // 回転盤。側面に点を並べる
        let local = p - center;
        let r = local.x.hypot(local.z);
        let platter = disc(p, center, 0.136, -0.004, 0.009);
        add(platter, ALUMINUM);
        let arc = local.z.atan2(local.x) * 0.136;
        let dot = repeat(arc, 0.0052).hypot(repeat(p.y - 0.0025, 0.0042).max(-0.0021).min(0.0021)) - 0.0011;
        add(dot.max((r - 0.1366).abs() - 0.0009).max(p.y - 0.0085).max(-0.0035 - p.y), EDGE);
        // レコード。溝を同心円に刻み、曲の切れ目は少し広く空ける
        let groove = if (0.050..0.121).contains(&r) {
            let gap = (repeat(r - 0.05, 0.0175).abs() - 0.0008).clamp(0.0, 1.0) * 1200.0;
            (r * 4300.0).sin() * 0.00002 * gap.min(1.0)
        } else {
            0.0
        };
        add(disc(p, center, 0.1245, 0.009, 0.0108) + groove, VINYL);
        add(disc(p, center, 0.046, 0.0108, 0.0112) - 0.0002, DISC);
        add(disc(p, center, 0.0036, 0.0, 0.024) - 0.0008, STEEL);
        // トーンアーム。支点から S 字に曲がって前へ伸び、先のヘッドシェルの針が盤に触れる
        let pivot = v3(0.132, 0.034, 0.088);
        add(disc(p, v3(0.132, 0.0, 0.088), 0.030, -0.002, 0.008) - 0.002, ALUMINUM);
        add(disc(p, v3(0.132, 0.0, 0.088), 0.020, 0.008, 0.016) - 0.002, BLACK);
        add(disc(p, pivot, 0.011, 0.012, 0.040) - 0.002, STEEL);
        let bend = v3(0.118, 0.030, -0.020);
        let neck = v3(0.082, 0.028, -0.070);
        let arm = limb(p, pivot, bend, 0.0040, 0.0038).min(limb(p, bend, neck, 0.0038, 0.0036));
        add(arm, EDGE);
        add(limb(p, pivot, v3(0.140, 0.036, 0.148), 0.0045, 0.0045), EDGE);
        add(limb(p, v3(0.139, 0.036, 0.130), v3(0.142, 0.036, 0.158), 0.0125, 0.0125) - 0.0015, DARK); // 重り
        let shell = v3(0.068, 0.023, -0.088);
        add(block(p, shell, v3(0.011, 0.003, 0.017), 0.002), BLACK);
        add(limb(p, shell + v3(0.010, 0.002, -0.012), shell + v3(0.026, 0.006, -0.018), 0.0015, 0.0015), EDGE); // 指かけ
        add(block(p, shell + v3(0.0, -0.007, 0.0), v3(0.007, 0.004, 0.011), 0.0015), CARTRIDGE);
        add(limb(p, shell + v3(0.0, -0.010, -0.006), shell + v3(0.0, -0.0115, -0.008), 0.0008, 0.0004), EDGE);
        add(limb(p, v3(0.162, 0.0, 0.010), v3(0.162, 0.022, 0.010), 0.0035, 0.0030), DARK); // 腕置き
        // 速さを変えるつまみの溝と、つまみ
        add(block(p, v3(0.160, 0.0, -0.080), v3(0.009, 0.0016, 0.048), 0.0012), BLACK);
        add(block(p, v3(0.160, 0.004, -0.072), v3(0.008, 0.004, 0.006), 0.002), DARK);
    }
    right_hand(p, &mut add);
    best
}

// スクラッチで動く左手と袖は本体と別に描く
fn scratch(p: Vec3) -> (f32, Stuff) {
    let center = v3(-0.045, 0.0, 0.0);
    let mut best = (f32::MAX, BLACK);
    let mut add = |d: f32, stuff: Stuff| {
        if d < best.0 {
            best = (d, stuff);
        }
    };
    // 左手は手のひらを下にして、指を開いてレコードにのせる。指は盤の中心の方へ向く
    let way = v3(0.62, 0.0, 0.78).unit();
    let side = v3(-way.z, 0.0, way.x); // 小指の方
    let index = center + v3(-0.060, 0.030, -0.092);
    let wrist = index - way * 0.080 + side * 0.026 + v3(0.0, 0.026, 0.0);
    let bound = block(p, v3(-0.110, 0.035, -0.105), v3(0.085, 0.05, 0.085), 0.0);
    if bound > 0.01 {
        add(bound, GLOVE);
    } else {
        let pinky = index + side * 0.058 - way * 0.010;
        let mut hand = blend(limb(p, wrist, index, 0.020, 0.0125), limb(p, wrist + side * 0.012, pinky, 0.020, 0.0110), 0.022);
        // 手の甲の中央を埋め、指の付け根を横につなぐ
        hand = blend(hand, limb(p, wrist, (index + pinky) * 0.5, 0.019, 0.013), 0.012);
        hand = blend(hand, limb(p, index, pinky, 0.012, 0.010), 0.008);
        for i in 0..4 {
            let k = i as f32;
            let base = index + (pinky - index) * (k / 3.0);
            let fan = (way + side * (0.14 * k - 0.16)).unit();
            let length = [0.056, 0.062, 0.058, 0.046][i];
            let size = [0.0090, 0.0094, 0.0090, 0.0080][i];
            let at = |t: f32, y: f32| {
                let q = base + fan * (length * t);
                v3(q.x, y, q.z)
            };
            let (mid, near, tip) = (at(0.42, base.y + 0.004), at(0.76, 0.0108 + size * 1.6), at(1.0, 0.0108 + size * 0.85));
            hand = blend(hand, finger(p, base, mid, near, tip, size), 0.003);
        }
        let thumb = finger(p, wrist - side * 0.012 + way * 0.020, index - side * 0.024 - way * 0.020, index - side * 0.036 + way * 0.006, index - side * 0.040 + way * 0.026 - v3(0.0, 0.010, 0.0), 0.0100);
        hand = blend(hand, thumb, 0.012);
        add(hand, GLOVE);
        add((hand - 0.0016).max(limb(p, wrist + way * 0.012, index + side * 0.028 - way * 0.020, 0.024, 0.020) - 0.0).max(-(p.y - wrist.y + 0.004)), PAD);
    }
    sleeve(p, wrist, wrist + v3(-0.060, -0.110, -0.260), &mut add);
    best
}

// 右手は本体の右手前の角を下から持つ
fn right_hand(p: Vec3, add: &mut impl FnMut(f32, Stuff)) {
    let bound = block(p, v3(0.165, -0.040, -0.145), v3(0.06, 0.06, 0.06), 0.0);
    if bound > 0.01 {
        add(bound, GLOVE);
    } else {
        // 親指は天板の上、ほかの指は底へ回す
        let mut hand = limb(p, v3(0.196, -0.036, -0.170), v3(0.186, -0.060, -0.150), 0.024, 0.022);
        hand = blend(hand, finger(p, v3(0.192, -0.020, -0.165), v3(0.178, 0.004, -0.150), v3(0.165, 0.008, -0.135), v3(0.152, 0.008, -0.124), 0.0105), 0.010);
        for (i, z) in [-0.148, -0.130, -0.112].into_iter().enumerate() {
            let size = [0.0102, 0.0100, 0.0090][i];
            hand = blend(hand, finger(p, v3(0.184, -0.064, z - 0.020), v3(0.168, -0.062, z), v3(0.150, -0.060, z + 0.008), v3(0.136, -0.056, z + 0.010), size), 0.005);
        }
        let wrist = v3(0.205, -0.070, -0.195);
        hand = blend(hand, limb(p, v3(0.192, -0.048, -0.170), wrist, 0.024, 0.026), 0.015);
        add(hand, GLOVE);
    }
    sleeve(p, v3(0.205, -0.070, -0.195), v3(0.250, -0.200, -0.450), add);
}

// なめらかな乱れ（-1〜1）
fn noise(p: Vec3) -> f32 {
    let cell = v3(p.x.floor(), p.y.floor(), p.z.floor());
    let f = p - cell;
    let f = v3(f.x * f.x * (3.0 - 2.0 * f.x), f.y * f.y * (3.0 - 2.0 * f.y), f.z * f.z * (3.0 - 2.0 * f.z));
    let hash = |dx: f32, dy: f32, dz: f32| {
        let (x, y, z) = ((cell.x + dx) as i32 as u32, (cell.y + dy) as i32 as u32, (cell.z + dz) as i32 as u32);
        let mut h = x.wrapping_mul(0x8DA6_B343) ^ y.wrapping_mul(0xD816_3841) ^ z.wrapping_mul(0xCB1A_B31F);
        h = (h ^ h >> 13).wrapping_mul(0x5BD1_E995);
        ((h ^ h >> 15) & 0xFFFF) as f32 / 32768.0 - 1.0
    };
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x = |dy: f32, dz: f32| mix(hash(0.0, dy, dz), hash(1.0, dy, dz), f.x);
    mix(mix(x(0.0, 0.0), x(1.0, 0.0), f.y), mix(x(0.0, 1.0), x(1.0, 1.0), f.y), f.z)
}

// 光の線が当たる距離と材質
fn march(scene: fn(Vec3) -> (f32, Stuff), from: Vec3, dir: Vec3, mut t: f32) -> Option<(f32, Stuff)> {
    for _ in 0..160 {
        let (d, stuff) = scene(from + dir * t);
        if d < 0.00012 + t * 0.00008 {
            return Some((t, stuff));
        }
        t += d * 0.9;
        if t > FAR {
            break;
        }
    }
    None
}

fn normal(scene: fn(Vec3) -> (f32, Stuff), p: Vec3, grain: f32) -> Vec3 {
    const E: f32 = 0.00022;
    let at = |dx: f32, dy: f32, dz: f32| {
        let q = p + v3(dx, dy, dz) * E;
        let rough = if grain > 0.0 { (noise(q * 900.0) + noise(q * 2100.0) * 0.5) * grain * 0.00003 } else { 0.0 };
        scene(q).0 + rough
    };
    let (a, b, c, d) = (at(1.0, -1.0, -1.0), at(-1.0, -1.0, 1.0), at(-1.0, 1.0, -1.0), at(1.0, 1.0, 1.0));
    v3(a - b - c + d, -a - b + c + d, -a + b - c + d).unit()
}

// まわりの明かり。上からの広い光、右上の窓、床の照り返し
fn around(dir: Vec3) -> Vec3 {
    let up = dir.y * 0.5 + 0.5;
    let base = v3(0.36, 0.29, 0.22) * (1.0 - up) + v3(0.70, 0.76, 0.86) * up;
    let window = |at: Vec3, size: f32| ((dir.dot(at.unit()) - size) / (1.0 - size) * 5.0).clamp(0.0, 1.0);
    base * 0.8 + v3(6.2, 5.4, 4.3) * window(v3(-0.55, 0.78, 0.25), 0.90) + v3(2.6, 3.0, 3.6) * window(v3(0.9, 0.45, -0.1), 0.88)
}

struct Random(u32);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

fn tangents(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.y.abs() > 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
    let a = a.cross(n).unit();
    (a, n.cross(a))
}

fn shade(scene: fn(Vec3) -> (f32, Stuff), mut p: Vec3, mut dir: Vec3, mut stuff: Stuff, rng: &mut Random) -> Vec3 {
    let (mut through, mut sum) = (v3(1.0, 1.0, 1.0), Vec3::default());
    for _ in 0..3 {
        let n = normal(scene, p, stuff.grain);
        // 使い込んだ跡。むらと、角の地金
        let spots = noise(p * 130.0) * 0.5 + noise(p * 420.0) * 0.3;
        if stuff.metal == 0.0 && stuff.rough < 0.55 && stuff.rough > 0.1 {
            let edge = scene(p - n * 0.0016).0 + 0.0016;
            if edge > 0.00042 - spots * 0.00035 && edge < 0.0015 {
                stuff.color = stuff.color * 1.8 + v3(0.05, 0.05, 0.05);
            }
        }
        stuff.color = stuff.color * (1.0 + spots * 0.28);
        let rough = (stuff.rough * (1.0 + spots * 0.25)).clamp(0.04, 1.0);
        let (a, b) = tangents(n);
        // 鏡のような反射の向き
        let alpha = rough * rough;
        let (u, v) = (rng.next(), rng.next() * TAU);
        let cos = ((1.0 - u) / (1.0 + (alpha * alpha - 1.0) * u)).sqrt();
        let sin = (1.0 - cos * cos).max(0.0).sqrt();
        let half = a * (v.cos() * sin) + b * (v.sin() * sin) + n * cos;
        let grazing = (1.0 + dir.dot(half)).clamp(0.0, 1.0).powi(5);
        let base = if stuff.metal > 0.0 { stuff.color } else { v3(0.04, 0.04, 0.04) };
        let shine = base + (v3(1.0, 1.0, 1.0) - base) * (grazing * (1.0 - rough * 0.8));
        let chance = if stuff.metal > 0.0 { 1.0 } else { (shine.y * 2.0).clamp(0.15, 0.9) };
        if rng.next() < chance {
            dir = dir - half * (2.0 * dir.dot(half));
            if dir.dot(n) <= 0.0 {
                break;
            }
            through = through * shine * (1.0 / chance);
        } else {
            let (angle, r) = (rng.next() * TAU, rng.next());
            dir = a * (angle.cos() * r.sqrt()) + b * (angle.sin() * r.sqrt()) + n * (1.0 - r).sqrt();
            through = through * stuff.color * (1.0 / (1.0 - chance));
        }
        p = p + n * 0.0006;
        match march(scene, p, dir, 0.0) {
            None => return sum + through * around(dir),
            Some((t, next)) => (p, stuff) = (p + dir * t, next),
        }
    }
    sum = sum + through * 0.02;
    sum
}

// 画素の中心を通る線が回るラベルに当たれば、ラベルの上の位置
fn spot(weapon: &Weapon, eye: Vec3, x: usize, y: usize) -> u16 {
    let Some((center, size)) = weapon.disc else { return OFF };
    let scale = HALF_HEIGHT * 2.0 / HEIGHT as f32;
    let ray = v3((x as f32 + 0.5 - WIDTH as f32 * 0.5) * scale, (HEIGHT as f32 * 0.5 - y as f32 - 0.5) * scale, 1.0).unit();
    let dir = back(ray, weapon.yaw, weapon.pitch);
    match march(weapon.scene, eye, dir, 0.04) {
        Some((t, stuff)) if stuff.color == DISC.color => {
            let local = eye + dir * t - center;
            let angle = (local.z.atan2(local.x) / TAU).rem_euclid(1.0) * 256.0;
            let radius = (local.x.hypot(local.z) / size * 255.0).min(255.0);
            (angle as u16 & 255) << 8 | radius as u16
        }
        _ => OFF,
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("gun <出力.bin> [--weapon rifle|pistol|sniper|turntable|scratch] [--samples 数] [--png ファイル]")?;
    let (mut samples, mut png, mut weapon) = (64, None, &RIFLE);
    while let Some(option) = args.next() {
        let value = args.next().ok_or(format!("{option} の値がありません"))?;
        match option.as_str() {
            "--samples" => samples = value.parse().map_err(|_| "--samples は数で書きます")?,
            "--png" => png = Some(value),
            "--weapon" => {
                weapon = match value.as_str() {
                    "rifle" => &RIFLE,
                    "pistol" => &PISTOL,
                    "sniper" => &SNIPER,
                    "turntable" => &TURNTABLE,
                    "scratch" => &SCRATCH,
                    _ => return Err(format!("unknown weapon: {value}")),
                }
            }
            _ => return Err(format!("unknown option: {option}")),
        }
    }
    let scale = HALF_HEIGHT * 2.0 / HEIGHT as f32;
    let eye = back(-weapon.place, weapon.yaw, weapon.pitch);
    let (next, rows) = (AtomicUsize::new(0), Mutex::new(vec![Vec::new(); HEIGHT]));
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            scope.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= HEIGHT {
                    break;
                }
                let mut rng = Random((y as u32 + 1).wrapping_mul(0x9E37_79B1));
                let row: Vec<(Vec3, f32, u16)> = (0..WIDTH).map(|x| {
                    let (mut sum, mut cover) = (Vec3::default(), 0.0);
                    for i in 0..samples {
                        // まわりの 4 点が外れたら、何もない所とみなす
                        if i == 4 && cover == 0.0 {
                            return (sum, 0.0, OFF);
                        }
                        let (dx, dy) = if i < 4 { ((i % 2) as f32 * 0.8 + 0.1, (i / 2) as f32 * 0.8 + 0.1) } else { (rng.next(), rng.next()) };
                        let ray = v3((x as f32 + dx - WIDTH as f32 * 0.5) * scale, (HEIGHT as f32 * 0.5 - y as f32 - dy) * scale, 1.0).unit();
                        let dir = back(ray, weapon.yaw, weapon.pitch);
                        if let Some((t, stuff)) = march(weapon.scene, eye, dir, 0.04) {
                            let color = shade(weapon.scene, eye + dir * t, dir, stuff, &mut rng);
                            sum = sum + v3(color.x.min(6.0), color.y.min(6.0), color.z.min(6.0));
                            cover += 1.0;
                        }
                    }
                    (sum * (1.0 / f32::max(cover, 1.0)), cover / samples as f32, spot(weapon, eye, x, y))
                }).collect();
                rows.lock().unwrap()[y] = row;
            });
        }
    });
    let rows = rows.into_inner().unwrap();
    let covered = |x: usize, y: usize| rows[y][x].1 > 0.0;
    let left = (0..WIDTH).find(|x| (0..HEIGHT).any(|y| covered(*x, y))).ok_or("銃が画面に入っていません")?;
    let right = (0..WIDTH).rev().find(|x| (0..HEIGHT).any(|y| covered(*x, y))).unwrap() + 1;
    let top = (0..HEIGHT).find(|y| (left..right).any(|x| covered(x, *y))).unwrap();
    let pixels = (top..HEIGHT).flat_map(|y| rows[y][left..right].iter().map(|(c, cover, _)| {
        // 画面の絵と同じ詰め方。仕上げで色がつくので、ここでは明るさだけを合わせる
        ((cover * 255.0 + 0.5) as u32) << 24 | (encode(c.x) as u32) << 16 | (encode(c.y) as u32) << 8 | encode(c.z) as u32
    })).collect::<Vec<_>>();
    // 回るラベルの画素を囲む範囲
    let labeled: Vec<(usize, usize)> = (top..HEIGHT).flat_map(|y| (left..right).map(move |x| (x, y))).filter(|(x, y)| rows[*y][*x].2 != OFF).collect();
    let disc = labeled.first().map(|_| {
        let (x0, x1) = (labeled.iter().map(|p| p.0).min().unwrap(), labeled.iter().map(|p| p.0).max().unwrap() + 1);
        let (y0, y1) = (labeled.iter().map(|p| p.1).min().unwrap(), labeled.iter().map(|p| p.1).max().unwrap() + 1);
        let spots = (y0..y1).flat_map(|y| rows[y][x0..x1].iter().map(|p| p.2)).collect();
        Disc { left: x0 - left, top: y0 - top, width: x1 - x0, height: y1 - y0, spots }
    });
    let tip = turn(weapon.muzzle, weapon.yaw, weapon.pitch) + weapon.place;
    let sprite = Sprite {
        width: right - left,
        height: HEIGHT - top,
        unit: HEIGHT as f32,
        at: (left as f32 - WIDTH as f32 * 0.5, top as f32 - HEIGHT as f32 * 0.5),
        muzzle: (tip.x / tip.z / scale, -tip.y / tip.z / scale),
        pixels,
        disc,
    };
    if let Some(png) = png {
        let show: Vec<u32> = sprite.pixels.iter().map(|p| {
            let a = p >> 24;
            let c = |s: u32| ((((p >> s & 255) as f32 / 255.0).powi(3) * 4.0).min(1.0).powf(1.0 / 2.2) * a as f32 + 110.0 * (1.0 - a as f32 / 255.0)) as u32;
            0xFF00_0000 | c(16).min(255) << 16 | c(8).min(255) << 8 | c(0).min(255)
        }).collect();
        std::fs::write(&png, encode_png(sprite.width, sprite.height, &show)).map_err(|e| format!("{png}: {e}"))?;
    }
    let data = sprite.write();
    println!("{out}: {}x{}, {} KB", sprite.width, sprite.height, data.len() / 1024);
    std::fs::write(&out, data).map_err(|e| format!("{out}: {e}"))
}

