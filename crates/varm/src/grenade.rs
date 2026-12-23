// 投げ物。煙は見通しを切り、閃光は見た人の目をくらませる
use crate::fog::{Fog, Lit};
use crate::math::{Vec3, v3};
use crate::nav::sees;
use crate::scene::Scene;
use alloc::vec::Vec;

pub const SMOKE: f32 = 2.8; // 広がった煙の半径
const LIFE: f32 = 14.0; // 煙の続く秒数
const FADE: f32 = 2.0; // 煙が消えていく秒数
pub const FUSE: f32 = 1.5; // 投げてから開くまで
const THROW: f32 = 15.0;
const GRAVITY: f32 = 11.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Toss {
    Smoke,
    Flash,
}

// 飛んでいる投げ物
pub struct Grenade {
    pub kind: Toss,
    pub team: usize,
    pub at: Vec3,
    pub speed: Vec3,
    pub age: f32,
}

pub struct Smoke {
    pub at: Vec3, // 真ん中
    pub age: f32,
    pub light: [Lit; 9], // あちこちに届く光（fog::probe）。見た目にだけ使う
}

impl Smoke {
    pub fn radius(&self) -> f32 {
        SMOKE * (1.0 - libm::expf(-self.age * 3.5))
    }

    // 濃さ。1 で向こうが見えない
    pub fn cover(&self) -> f32 {
        ((LIFE - self.age) / FADE).clamp(0.0, 1.0)
    }

    pub fn over(&self) -> bool {
        self.age > LIFE
    }

    // 見た目。lamps は明かりの場所と、1 m の所での強さ
    pub fn fog<'a>(&'a self, scene: &Scene, lamps: &'a [(Vec3, Vec3)]) -> Fog<'a> {
        Fog { at: self.at, radius: self.radius(), age: self.age, cover: self.cover(), lights: &self.light, sun: scene.sun, lamps }
    }

    // 中に隠れられるか
    pub fn wraps(&self, at: Vec3) -> bool {
        self.cover() > 0.5 && (at + v3(0.0, 1.0, 0.0) - self.at).length() < self.radius() * 0.75
    }

    // 2 点の間を遮っているか
    pub fn hides(&self, from: Vec3, to: Vec3) -> bool {
        let way = to - from;
        let t = ((self.at - from).dot(way) / way.dot(way).max(1e-4)).clamp(0.0, 1.0);
        self.cover() > 0.5 && (from + way * t - self.at).length() < self.radius() * 0.85
    }
}

// 跳ね返りながら進む
pub fn fly(scene: &Scene, at: &mut Vec3, speed: &mut Vec3, seconds: f32) {
    speed.y -= GRAVITY * seconds;
    let way = *speed * seconds;
    let far = way.length();
    if far < 1e-4 {
        return;
    }
    let dir = way * (1.0 / far);
    match scene.trace(*at, dir, far + 0.06) {
        Some(hit) => {
            *at = *at + dir * (hit.far - 0.06).max(0.0);
            let into = speed.dot(hit.normal);
            *speed = (*speed - hit.normal * (into * 1.4)) * 0.6;
        }
        None => *at = *at + way,
    }
}

// 見ている向きへ投げる速さ
pub fn ahead(forward: Vec3) -> Vec3 {
    forward * THROW + v3(0.0, 2.0, 0.0)
}

// 開くときにある所
pub fn land(scene: &Scene, from: Vec3, speed: Vec3) -> Vec3 {
    let (mut at, mut speed, mut left) = (from, speed, FUSE);
    while left > 0.0 {
        fly(scene, &mut at, &mut speed, 0.05);
        left -= 0.05;
    }
    at
}

// from から投げて、開くときに to の近くにある速さ。閃光は、to から見える所で開くものだけ。なければ None
pub fn aim(scene: &Scene, from: Vec3, to: Vec3, kind: Toss) -> Option<Vec3> {
    let way = v3(to.x - from.x, 0.0, to.z - from.z).unit();
    let mut best: Option<(f32, Vec3)> = None;
    let ways = [THROW, 12.0, 9.0, 6.5, 4.0].into_iter().flat_map(|power| [-0.5, 0.05, 0.3, 0.6, 0.95].map(|rise| (power, rise)));
    for (power, rise) in ways {
        let start = way * (libm::cosf(rise) * power) + v3(0.0, libm::sinf(rise) * power, 0.0);
        let end = land(scene, from, start);
        let gap = (end - to).length();
        let reach = if kind == Toss::Flash { 7.0 } else { 3.0 };
        if gap < reach && best.is_none_or(|(least, _)| gap < least) && (kind == Toss::Smoke || sees(scene, end + v3(0.0, 0.1, 0.0), to)) {
            best = Some((gap, start));
        }
    }
    best.map(|(_, start)| start)
}

// 近くの同じ投げ物と重ならないように覚えておく
pub struct Tossed {
    pub kind: Toss,
    pub team: usize,
    pub to: Vec3,
    pub age: f32,
}

pub fn taken(list: &[Tossed], kind: Toss, team: usize, to: Vec3, once: bool) -> bool {
    let wait = if kind == Toss::Smoke || once { 12.0 } else { 3.0 };
    list.iter().any(|old| old.kind == kind && old.team == team && old.age < wait && (old.to - to).length() < 5.0)
}

pub fn age(list: &mut Vec<Tossed>, seconds: f32) {
    list.iter_mut().for_each(|old| old.age += seconds);
    list.retain(|old| old.age < 12.0);
}
