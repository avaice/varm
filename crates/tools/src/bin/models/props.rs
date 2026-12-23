// 手に持つ銃とターンテーブル、置いた爆弾の形。狙撃銃は、オープニングだけに出る。一人称の絵と同じ距離の場から作る。座標は x が右、y が上、z が前で、足元が 0
use super::carve::{Mold, Steps, carve};
use varm::body::WAIST;
use varm::math::{Vec3, v3};
use varm::model::Part;
use varm_tools::arms::{Pile, Stuff, bomb, rifle, sniper, table};

// 粗い段でも、銃身や弾倉がつぶれて消えない所で止める
const GUN: Steps = [(0.0005, 512), (0.0014, 512), (0.0025, 384), (0.0040, 256), (0.0060, 192), (0.0085, 128), (0.0100, 128), (0.0200, 64)];
const GRIP: Vec3 = v3(0.10, 1.484, 0.275); // 人物の手に合わせた、銃の原点
const REAR: f32 = -0.104; // 機関部の後ろの端
const SHORT: f32 = 0.71;  // 銃床は、肩に収まるように詰める
const LONG: f32 = 1.10;   // 前は、伸ばした左手に合わせる

fn held(p: Vec3) -> (f32, Stuff) {
    let q = p - GRIP;
    let z = if q.z > 0.0 { q.z / LONG } else if q.z < REAR { REAR + (q.z - REAR) / SHORT } else { q.z };
    // 弾倉の底は、一人称では見えないので平らに作ってある。ここでは、反りに合わせて傾ける
    let y = (0..4).fold(q.y, |y, _| {
        let bend = (y + 0.055).min(0.0);
        let along = z - 0.056 - bend * bend * 2.5;
        q.y + along * 5.0 * bend * ((0.080 - along.abs()) / 0.012).clamp(0.0, 1.0)
    });
    let mut pile = Pile::default();
    rifle::body(v3(q.x, y, z), &mut pile);
    // 縮めた所では、場の値が実際の距離より大きくなる
    let (far, stuff) = pile.0;
    (far * if q.z < 0.02 || q.y < -0.05 { SHORT } else { 1.0 }, stuff)
}

pub fn rifle() -> Part {
    carve(&Mold { scene: held, low: v3(0.045, 1.250, -0.080), high: v3(0.155, 1.545, 0.820), step: 0.0016, label: None }, &GUN, WAIST)
}

// 狙撃銃は、寸法を変えない。銃床の後ろは体に隠れる
const LONG_GRIP: Vec3 = v3(0.10, 1.490, 0.310);

fn long(p: Vec3) -> (f32, Stuff) {
    let mut pile = Pile::default();
    sniper::body(p - LONG_GRIP, &mut pile);
    pile.0
}

pub fn sniper() -> Part {
    carve(&Mold { scene: long, low: LONG_GRIP + v3(-0.050, -0.170, -0.416), high: LONG_GRIP + v3(0.090, 0.116, 0.852), step: 0.0016, label: None }, &GUN, WAIST)
}

// ターンテーブルは、胸の前で、天板を上にして両手で持つ。ラベルは人物の色
const DECK: Vec3 = v3(0.05, 1.37, 0.33);

fn deck(p: Vec3) -> (f32, Stuff) {
    let mut pile = Pile::default();
    table::body(p - DECK, &mut pile);
    pile.0
}

pub fn table() -> Part {
    let label = Some((DECK + table::CENTER, table::LABEL_SIZE));
    carve(&Mold { scene: deck, low: DECK - v3(0.196, 0.075, 0.180), high: DECK + v3(0.196, 0.070, 0.180), step: 0.0016, label }, &GUN, WAIST)
}

// 爆弾。底の真ん中が原点
pub fn bomb() -> Part {
    let steps = [(0.0005, 512), (0.0016, 512), (0.0028, 384), (0.0044, 256), (0.0066, 192), (0.0100, 128), (0.0140, 96), (0.0250, 64)];
    carve(&Mold { scene: bomb::bomb, low: v3(-0.200, -0.006, -0.130), high: v3(0.200, 0.215, 0.130), step: 0.0016, label: None }, &steps, Vec3::default())
}
