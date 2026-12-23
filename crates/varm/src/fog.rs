// 煙玉の煙の見た目。もくもくした塊を、大きなこぶのある形の表面に並べて、下から上へゆっくり巻き上げる。
// 向こうを隠す範囲は、真ん中の芯（puff::Core）が決める
use crate::effects::Dice;
use crate::light::MAX;
use crate::math::{Camera, Vec3, v3};
use crate::puff::{Core, Puff, SOFTER};
use crate::render::Draw;
use crate::scene::Scene;
use alloc::vec::Vec;

const LARGE: usize = 36; // 大きな塊の数
const SMALL: usize = 22; // 表面に浮く、小さな塊の数
const SKIRT: usize = 13; // 床に広がる裾の塊の数
const FLOOR: f32 = 1.2; // 床から、煙の真ん中までの高さ（m）
const LOW: f32 = -0.45; // 塊を並べる一番低い所（煙の半径に対する割合）。これより下は、床の下になる
const TONE: Vec3 = v3(0.56, 0.57, 0.59);
const UP: Vec3 = v3(0.0, 1.0, 0.0);

// 煙の形を作る球の、真ん中から見た位置と半径（どちらも煙の半径に対する割合）
const LUMPS: [(Vec3, f32); 5] = [
    (v3(0.55, -0.10, 0.20), 0.60), (v3(-0.45, 0.05, 0.40), 0.62), (v3(-0.15, 0.00, -0.55), 0.62), (v3(0.15, 0.45, 0.05), 0.62), (v3(0.0, 0.0, 0.0), 0.94),
];

// 真ん中から dir の向きの、表面までの距離
fn surface(dir: Vec3) -> f32 {
    LUMPS.iter().fold(0.0f32, |far, (at, size)| {
        let along = dir.dot(*at);
        let gap = along * along - at.dot(*at) + size * size;
        if gap > 0.0 { far.max(along + libm::sqrtf(gap)) } else { far }
    })
}

// 煙の中の、ある所に届く光
#[derive(Clone, Copy, Default)]
pub struct Lit {
    pub at: Vec3,
    pub soft: Vec3, // どの向きからも来る光
    pub over: Vec3, // 下の床に、上から届いている光
    pub sun: Vec3,
}

// 真ん中が at の煙の、あちこちに届く光。煙の開いた所で 1 度だけ調べる
pub fn probe(scene: &Scene, at: Vec3, radius: f32) -> [Lit; 9] {
    core::array::from_fn(|i| {
        let angle = i as f32 * core::f32::consts::FRAC_PI_4;
        let way = match i {
            0 => v3(0.0, 0.3, 0.0),
            i if i % 2 == 1 => v3(libm::cosf(angle) * 0.7, 0.05, libm::sinf(angle) * 0.7),
            _ => v3(libm::cosf(angle) * 0.5, 0.6, libm::sinf(angle) * 0.5),
        } * radius;
        // 壁の中には入らない
        let far = way.length();
        let open = scene.trace(at, way.unit(), far + 0.3).map_or(far, |hit| (hit.far - 0.3).max(0.0));
        let at = at + way.unit() * open;
        let (soft, sun) = scene.open_light(at);
        let over = scene.light_above(at);
        // 明かりのすぐ下でも、明るくなりすぎないようにする
        let top = over.x.max(over.y).max(over.z);
        let over = over * if top > 1.0 { (1.0 + libm::logf(top) * 0.35) / top } else { 1.0 };
        // まわりの色は、煙の中で何度も散って薄まる
        let mild = |v: Vec3| {
            let gray = v.x * 0.30 + v.y * 0.59 + v.z * 0.11;
            v * 0.55 + v3(gray, gray, gray) * 0.45
        };
        Lit { at, soft: mild(soft), over: mild(over), sun }
    })
}

pub struct Fog<'a> {
    pub at: Vec3, // 真ん中
    pub radius: f32,
    pub age: f32,
    pub cover: f32,
    pub lights: &'a [Lit],
    pub sun: Vec3, // 日の光の来る向き
    pub lamps: &'a [(Vec3, Vec3)], // 明かりの場所と、1 m の所での強さ
}

impl Fog<'_> {
    // at に届く光
    fn light(&self, at: Vec3) -> Lit {
        let (mut sum, mut all) = (Lit::default(), 0.0);
        for lit in self.lights {
            let gap = lit.at - at;
            let part = 1.0 / (gap.dot(gap) + 0.3 * self.radius).max(0.01);
            let part = part * part;
            (sum.soft, sum.over, sum.sun, all) = (sum.soft + lit.soft * part, sum.over + lit.over * part, sum.sun + lit.sun * part, all + part);
        }
        let all = 1.0 / all.max(1e-9);
        // 明かりは、煙の中で散って、離れた所まで少し届く
        let wide = self.lamps.iter().fold(Vec3::default(), |sum, (lamp, power)| {
            let far = 0.8 + (*lamp - self.at).length();
            sum + *power * (0.25 / (far * far))
        });
        Lit { at, soft: sum.soft * all + wide, over: sum.over * all, sun: sum.sun * all }
    }

    // eye から at を見ると、この煙が掛かるか
    fn covers(&self, eye: Vec3, at: Vec3) -> bool {
        let way = at - eye;
        let t = ((self.at - eye).dot(way) / way.dot(way).max(1e-4)).clamp(0.0, 1.0);
        (eye + way * t - self.at).length() < self.radius * 0.85
    }

    // 塊の間を埋めて、向こうを隠すもの
    pub fn core(&self) -> Core {
        let light = self.light(self.at);
        let light = light.soft * 0.42 + light.over * 0.39 + light.sun * 0.16;
        let part = |color: f32, light: f32| libm::cbrtf((color * light / MAX).clamp(0.0, 1.0));
        Core { at: self.at, radius: self.radius, floor: self.at.y - FLOOR, tone: v3(part(TONE.x, light.x), part(TONE.y, light.y), part(TONE.z, light.z)), cover: self.cover }
    }

    pub fn draw(&self, renderer: &mut impl Draw, camera: &Camera) {
        let mut dice = Dice((self.at.x * 64.0) as i32 as u32 ^ ((self.at.z * 64.0) as i32 as u32).rotate_left(16) | 1);
        // 煙ごとに、形の向きを変える
        let turned = dice.part() * core::f32::consts::TAU;
        let (sin, cos) = (libm::sinf(turned), libm::cosf(turned));
        let spread = 1.0 - libm::expf(-3.5 * self.age).min(0.999);
        let puffs: Vec<Puff> = (0..LARGE + SMALL + SKIRT).map(|i| {
            let mut any = |low: f32, high: f32| low + (high - low) * dice.part();
            let sway = any(0.05, 0.14) * libm::sinf(self.age * any(0.4, 0.9) + any(0.0, 6.28));
            // 広がる速さは、塊ごとに違う
            let grown = ((1.0 - libm::expf(-any(2.4, 5.2) * self.age)) / spread).clamp(0.75, 1.12);
            let (dir, far, size, ends) = if i < LARGE + SMALL {
                let (order, count) = if i < LARGE { (i, LARGE as f32) } else { (i - LARGE, SMALL as f32) };
                // 下から昇って上で消え、また下から出る。渦を巻く線の上に並べると、どの高さでも同じくらい込み合う
                let step = (order as f32 + 0.5 + self.age * count * if i < LARGE { 0.03 } else { 0.05 }) % count;
                let high = LOW + (1.0 - LOW) * step / count;
                let angle = order as f32 * 2.399_963 + (i / LARGE) as f32 + sway;
                let flat = libm::sqrtf((1.0 - high * high).max(0.0));
                let dir = v3(libm::cosf(angle) * flat, high, libm::sinf(angle) * flat);
                let size = if i < LARGE { any(0.34, 0.50) } else { any(0.16, 0.27) };
                let out = surface(v3(dir.x * cos + dir.z * sin, dir.y, dir.z * cos - dir.x * sin));
                (dir, out - size * any(0.66, 0.86), size, (step.min(count - step) * 24.0 / count).min(1.0))
            } else {
                // 床に広がる裾
                let angle = (i - LARGE - SMALL) as f32 * (core::f32::consts::TAU / SKIRT as f32) + turned + sway;
                let size = any(0.27, 0.36);
                (v3(libm::cosf(angle), (size * 0.45 - FLOOR / self.radius.max(1.0)).max(-0.6), libm::sinf(angle)), any(0.74, 0.88) * (0.75 + 0.25 * spread), size, 1.0)
            };
            let at = self.at + if i < LARGE + SMALL { dir * (far * grown * self.radius) } else { v3(dir.x * far * grown, dir.y, dir.z * far * grown) * self.radius };
            let size = size * (1.0 + 0.07 * libm::sinf(self.age * any(0.5, 1.1) + any(0.0, 6.28))) * (0.6 + 0.4 * ends);
            // 下と裏側ほど、まわりの煙に光を遮られる
            let light = self.light(at);
            let open = 0.52 + 0.48 * (dir.y * 0.5 + 0.5);
            let facing = (0.40 + 0.60 * dir.dot(self.sun)).clamp(0.08, 1.0);
            let mut lights: Vec<(Vec3, Vec3)> = Vec::with_capacity(2 + self.lamps.len());
            lights.extend([(UP, (light.soft * 0.25 + light.over * 0.6) * open), (self.sun, light.sun * (0.48 * facing))]);
            let mut soft = (light.soft * 0.65 + light.over * 0.45) * open;
            for (lamp, power) in self.lamps {
                let gap = *lamp - at;
                let light = *power * (0.5 / (gap.dot(gap) + 0.6));
                soft = soft + light;
                lights.push((gap.unit(), light));
            }
            let [base, right, up] = Puff::lit(camera, TONE, soft, &lights);
            Puff {
                at, radius: size * self.radius, kind: SOFTER + any(0.0, 4.0) as usize,
                // 開くときは速く回る
                turn: any(0.0, 6.28) + any(-0.2, 0.2) * (self.age - 4.0 * libm::expf(-self.age * 2.5)),
                base, right, up, heat: 0.0, cover: ends * if i < LARGE { 0.97 } else { 0.85 },
            }
        }).collect();
        renderer.puffs(camera, &puffs, Some(&self.core()));
    }
}

// 煙と、火や火花などのほかの透ける物を、遠い順に重ねる。others は、受け取った関数が true を返す場所の物だけを描く
pub fn layers<R: Draw>(renderer: &mut R, camera: &Camera, mut fogs: Vec<Fog>, mut others: impl FnMut(&mut R, &dyn Fn(Vec3) -> bool)) {
    let far = |fog: &Fog| (fog.at - camera.eye).length();
    fogs.sort_by(|a, b| far(b).total_cmp(&far(a)));
    for i in 0..=fogs.len() {
        // 物に掛かる煙のうち、一番遠いもののすぐ前に描く。どの煙も掛からなければ、最後に描く
        others(renderer, &|at| fogs.iter().position(|fog| fog.covers(camera.eye, at)).unwrap_or(fogs.len()) == i);
        if let Some(fog) = fogs.get(i) {
            fog.draw(renderer, camera);
        }
    }
}
