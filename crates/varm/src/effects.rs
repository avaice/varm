// 火花、粉、薬莢、弾の光の筋、爆発
use crate::flare::{Dark, Lamp};
use crate::math::{Camera, Vec3, v3};
use crate::puff::{Puff, SOFTER};
use crate::render::Draw;
use crate::scene::Scene;
use crate::shade::{CELL, Shade};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

const PARTICLES: usize = 200;
const GLARE: f32 = 0.9; // 爆発の光が、まわりを照らす秒数
const FIRE: Vec3 = v3(90.0, 45.0, 14.0); // その光の、始まりの強さ
const UP: Vec3 = v3(0.0, 1.0, 0.0);
const DARK: (Vec3, Vec3) = (v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 0.0));
const SOOT: (usize, f32) = (96, 3.6); // 焦げ跡の絵の一辺と、届く半径（m）

// 乱数
pub struct Dice(pub u32);

impl Dice {
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    // -1〜1
    pub fn side(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    // 0〜1
    pub fn part(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn below(&mut self, count: usize) -> usize {
        (self.next() >> 8) as usize % count.max(1)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Dust,
    Spark,
    Ember, // 火の粉
    Shell,
}

// 場所は、始まりと、それからの秒数だけで決まる。オープニングは、好きな時刻の絵を 1 度に作る
struct Particle {
    kind: Kind,
    from: Vec3,
    speed: Vec3,
    age: f32,
    life: f32,
    size: f32,
    color: Vec3,
}

impl Particle {
    fn at(&self, age: f32) -> Vec3 {
        // 空気に止められる速さと、上向きの力
        let (drag, lift) = match self.kind {
            Kind::Dust => (5.0, 0.2),
            Kind::Ember => (1.6, 1.1),
            Kind::Spark | Kind::Shell => (0.0, -9.8),
        };
        glide(self.from, self.speed, drag, age) + v3(0.0, lift * 0.5 * age * age, 0.0)
    }
}

// speed で動き始めて、drag の強さで止まっていくものの、age 秒後の場所
fn glide(from: Vec3, speed: Vec3, drag: f32, age: f32) -> Vec3 {
    from + speed * if drag > 0.0 { (1.0 - libm::expf(-drag * age)) / drag } else { age }
}

// 爆発の煙と炎の塊
struct Billow {
    from: Vec3,
    speed: Vec3,
    drag: f32,
    rise: f32, // 昇る速さ（m/s）。だんだん、この速さになる
    born: f32, // 爆発から、出てくるまでの秒数
    life: f32,
    size: (f32, f32), // 出てきたときと、広がりきったときの半径
    kind: usize,
    turn: f32,
    spin: f32,
    heat: f32,
    cool: f32, // 冷めきるまでの秒数
    tone: Vec3, // 煙の色
    cover: f32,
    light: (Vec3, Vec3), // 行き着く所に届く、まわりからの光と、日の光
}

struct Blast {
    sun: Vec3, // 日の光の来る向き
    age: f32,
    billows: Vec<Billow>,
    flames: Vec<(Vec3, f32)>, // 燃え残る火の場所と、消えるまでの秒数
    dark: Arc<Dark>, // 物の陰になる所
}

impl Blast {
    // 炎の真ん中と、その光の強さ
    fn glare(&self, age: f32) -> (Vec3, Vec3) {
        let left = (1.0 - age / GLARE).max(0.0);
        (self.dark.at() + UP * (age * 1.2), FIRE * (left * left * left))
    }
}

struct Tracer {
    from: Vec3,
    to: Vec3,
    far: f32, // 進んだ割合
}

pub struct Effects {
    pub dice: Dice,
    particles: Vec<Particle>,
    tracers: Vec<Tracer>,
    blast: Option<Blast>,
    soot: Vec<Shade>, // 焦げ跡
    plan: Option<(Vec3, Dark)>, // 爆弾の場所と、そのまわりの下調べ
}

// 格子の点ごとに決まった乱れ（0〜1）を、なめらかにつないだもの
fn rough(x: f32, y: f32, seed: u32) -> f32 {
    let (column, row) = (libm::floorf(x), libm::floorf(y));
    let smooth = |v: f32| v * v * (3.0 - 2.0 * v);
    let (right, down) = (smooth(x - column), smooth(y - row));
    let at = |dx: i32, dy: i32| {
        let mut dice = Dice(((column as i32 + dx) as u32).wrapping_mul(0x9E37_79B1) ^ ((row as i32 + dy) as u32).wrapping_mul(0x85EB_CA6B) ^ seed | 1);
        dice.next();
        dice.part()
    };
    let along = |dy: i32| at(0, dy) + (at(1, dy) - at(0, dy)) * right;
    along(0) + (along(1) - along(0)) * down
}

// at での爆発が残す焦げ跡。光の届く床と壁を、放射状に黒くする
fn soot(scene: &Scene, at: Vec3, dark: &Dark, seed: u32) -> Vec<Shade> {
    let (side, reach) = SOOT;
    // 同じ平面に並ぶ面は、1 枚の絵にまとめる
    let mut planes: Vec<(f32, Vec<u16>)> = Vec::new();
    for (i, face) in scene.faces.iter().enumerate() {
        let high = face.normal.dot(at) - face.distance;
        if !(0.0..reach * 0.85).contains(&high) || scene.textures[face.texture].skin.mirror() > 0.97 {
            continue;
        }
        let offset = at - face.origin;
        let (s, t) = (offset.dot(face.s), offset.dot(face.t));
        let (ds, dt) = (s - s.clamp(0.0, face.width), t - t.clamp(0.0, face.height));
        if high * high + ds * ds + dt * dt > reach * reach * 0.8 {
            continue;
        }
        match planes.iter_mut().find(|(other, faces)| (other - high).abs() < 0.003 && scene.faces[faces[0] as usize].normal.dot(face.normal) > 0.9999) {
            Some((_, faces)) => faces.push(i as u16),
            None => planes.push((high, vec![i as u16])),
        }
    }
    planes.sort_by(|a, b| a.0.total_cmp(&b.0));
    planes.truncate(12);
    planes.into_iter().enumerate().map(|(i, (high, faces))| {
        let face = &scene.faces[faces[0] as usize];
        let middle = at - face.normal * high;
        let half = libm::sqrtf(reach * reach - high * high);
        let step = half * 2.0 / side as f32;
        // 陰になる所は汚れない。粗い格子の点だけで調べて、間はつなぐ
        const GRID: usize = 17;
        let spot = |x: f32, y: f32| middle + face.s * x + face.t * y;
        let open: Vec<f32> = (0..GRID * GRID).map(|k| {
            let place = |k: usize| (k as f32 / (GRID - 1) as f32 * 2.0 - 1.0) * half;
            dark.seen(spot(place(k % GRID), place(k / GRID)), face.normal)
        }).collect();
        let mut shade = Shade {
            corner: spot(-half, -half),
            across: face.s * (0.5 / half),
            down: face.t * (0.5 / half),
            size: (side, side),
            faces,
            ..Shade::default()
        };
        shade.keep.resize(side * side);
        let seed = seed ^ (i as u32) << 8;
        for y in 0..side {
            for x in 0..side {
                let (px, py) = ((x as f32 + 0.5) * step - half, (y as f32 + 0.5) * step - half);
                let flat = libm::sqrtf(px * px + py * py);
                let far = libm::sqrtf(flat * flat + high * high) / reach;
                if far >= 1.0 {
                    shade.keep[y * side + x] = !0;
                    continue;
                }
                // 筋になって、遠くまで届く向きがある
                let (dx, dy) = (px / flat.max(1e-3), py / flat.max(1e-3));
                let ray = rough(dx * 4.0 + 20.0, dy * 4.0 + 20.0, seed) * 0.6 + rough(dx * 11.0 + 40.0, dy * 11.0 + 40.0, seed ^ 1) * 0.4;
                let blot = rough(px * 2.6 + 30.0, py * 2.6 + 30.0, seed ^ 2) * 0.6 + rough(px * 8.0 + 60.0, py * 8.0 + 60.0, seed ^ 3) * 0.4;
                let dark = ((1.0 - far / (0.42 + 0.58 * ray)) / 0.8).clamp(0.0, 1.0);
                let (u, v) = ((px / half + 1.0) * 0.5 * (GRID - 1) as f32, (py / half + 1.0) * 0.5 * (GRID - 1) as f32);
                let (c, r) = ((u as usize).min(GRID - 2), (v as usize).min(GRID - 2));
                let (u, v) = (u - c as f32, v - r as f32);
                let line = |r: usize| open[r * GRID + c] * (1.0 - u) + open[r * GRID + c + 1] * u;
                let dark = dark * dark * (3.0 - 2.0 * dark) * (0.70 + 0.45 * blot).min(1.0) * (line(r) * (1.0 - v) + line(r + 1) * v);
                let part = |much: f32| (libm::cbrtf(1.0 - dark * much) * 255.0 + 0.5) as u32;
                let keep = 0xFF00_0000 | part(0.90) << 16 | part(0.92) << 8 | part(0.94);
                shade.keep[y * side + x] = keep;
                if keep != !0 {
                    shade.busy[y / CELL] |= 1 << (x / CELL);
                }
            }
        }
        shade
    }).collect()
}

impl Effects {
    pub fn new(seed: u32) -> Effects {
        Effects { dice: Dice(seed | 1), particles: Vec::with_capacity(PARTICLES), tracers: Vec::new(), blast: None, soot: Vec::new(), plan: None }
    }

    fn add(&mut self, particle: Particle) {
        if self.particles.len() < PARTICLES {
            self.particles.push(particle);
        }
    }

    fn any(&mut self) -> Vec3 {
        v3(self.dice.side(), self.dice.side(), self.dice.side())
    }

    pub fn step(&mut self, seconds: f32) {
        self.particles.iter_mut().for_each(|p| p.age += seconds);
        self.particles.retain(|p| p.age < p.life);
        for tracer in &mut self.tracers {
            tracer.far += seconds * 170.0 / (tracer.to - tracer.from).length().max(0.1);
        }
        self.tracers.retain(|tracer| tracer.far < 1.0);
        if let Some(blast) = &mut self.blast {
            blast.age += seconds;
            if blast.billows.iter().all(|b| blast.age > b.born + b.life) {
                self.blast = None;
            }
        }
    }

    // ラウンドの始まり。前のラウンドの爆発の跡を消す
    pub fn clear(&mut self) {
        self.blast = None;
        self.soot.clear();
        self.plan = None;
    }

    // at での爆発に備えて、まわりの物までの距離を count 方向ずつ調べておく。一度に調べると、爆発の瞬間に絵が遅れる
    pub fn prepare(&mut self, scene: &Scene, at: Vec3, count: usize) {
        if self.plan.as_ref().is_none_or(|(other, _)| *other != at) {
            // 炎の真ん中。上に物があれば、その下
            let open = scene.trace(at, UP, 1.2).map_or(1.2, |hit| hit.far);
            self.plan = Some((at, Dark::new(at + UP * (open * 0.65))));
        }
        if let Some((_, dark)) = &mut self.plan {
            dark.look(scene, count);
        }
    }

    // 今から seconds 秒後に、爆発がまわりを照らす明かり
    pub fn lamps(&self, seconds: f32) -> Vec<Lamp> {
        let Some(blast) = &self.blast else { return Vec::new() };
        let age = blast.age + seconds;
        let (at, power) = blast.glare(age);
        let mut lamps = Vec::new();
        if age >= 0.0 && power.x > 0.0 {
            lamps.push(Lamp { at, power, size: 1.4, dark: Some(blast.dark.clone()) });
        }
        for (i, (at, last)) in blast.flames.iter().enumerate() {
            let dim = ((last - age) * 1.2).clamp(0.0, 1.0) * (age * 3.0 - 0.6).clamp(0.0, 1.0);
            if dim > 0.0 {
                // ゆらめき
                let beat = 0.75 + 0.16 * libm::sinf(age * 17.0 + i as f32 * 2.1) + 0.09 * libm::sinf(age * 31.0 + i as f32 * 4.7);
                lamps.push(Lamp { at: *at + UP * 0.35, power: v3(0.85, 0.36, 0.09) * (dim * beat), size: 0.35, dark: None });
            }
        }
        lamps
    }

    pub fn tracer(&mut self, from: Vec3, to: Vec3) {
        self.tracers.push(Tracer { from, to, far: 0.0 });
    }

    pub fn shell(&mut self, camera: &Camera, level: f32) {
        let any = self.any();
        let speed = camera.right * (1.6 + any.x * 0.3) + camera.up * (1.3 + any.y * 0.3) + camera.forward * 0.2;
        let at = camera.eye + camera.forward * 0.42 + camera.right * 0.17 - camera.up * 0.11;
        self.add(Particle { kind: Kind::Shell, from: at, speed, age: 0.0, life: 0.6, size: 0.005, color: v3(0.85, 0.55, 0.2) * level });
    }

    // 弾の当たった所の、粉と火花
    pub fn burst(&mut self, at: Vec3, normal: Vec3, color: Vec3, sparks: usize) {
        for i in 0..4 {
            let speed = normal * (0.5 + i as f32 * 0.55) + self.any() * 0.35;
            let life = 0.45 + self.dice.side() * 0.15;
            self.add(Particle { kind: Kind::Dust, from: at + normal * 0.03, speed, age: 0.0, life, size: 0.045, color });
        }
        for _ in 0..sparks {
            let speed = normal * (2.0 + self.dice.side()) + (self.any() + v3(0.0, 0.4, 0.0)) * 2.2;
            let life = 0.16 + self.dice.side() * 0.08;
            self.add(Particle { kind: Kind::Spark, from: at + normal * 0.02, speed, age: 0.0, life, size: 0.0016, color: v3(3.4, 1.9, 0.7) });
        }
    }

    // 爆発。at は、床から少し浮いた所
    pub fn explode(&mut self, scene: &Scene, at: Vec3) {
        self.particles.clear();
        // 撃つ向きなどの乱数は、火花の数に左右されないようにする
        let mut dice = Dice(self.dice.next() | 1);
        self.prepare(scene, at, usize::MAX);
        let Some((_, dark)) = self.plan.take() else { return };
        self.soot = soot(scene, at, &dark, dice.next());
        let mut any = move |low: f32, high: f32| low + (high - low) * dice.part();
        let mut billows = Vec::with_capacity(384);
        // 壁や床を抜けないように、手前で止める
        let tame = |mut b: Billow| {
            let reach = b.speed.length() / b.drag;
            if let Some(hit) = scene.trace(b.from, b.speed.unit(), reach + b.size.1 * 0.5) {
                b.speed = b.speed * ((hit.far - b.size.1 * 0.5).max(0.1) / reach).min(1.0);
            }
            b.light = scene.open_light(glide(b.from, b.speed, b.drag, b.life) + UP * (b.rise * b.life * 0.5));
            b
        };
        // 四方へ噴き出す炎。冷めると、黒い煙が残る
        for i in 0..18 {
            let (angle, high) = (i as f32 * 2.4 + any(-0.4, 0.4), any(-0.05, 0.95));
            let flat = libm::sqrtf(1.0 - high * high);
            let way = v3(libm::cosf(angle) * flat, high, libm::sinf(angle) * flat);
            billows.push(tame(Billow {
                from: at + way * 0.25, speed: way * any(6.0, 15.5), drag: 5.0, rise: any(0.9, 1.9), born: 0.0, life: any(1.5, 2.7), size: (0.4, any(1.15, 1.8)),
                kind: i, turn: any(0.0, 6.28), spin: any(-0.8, 0.8), heat: any(1.0, 1.2), cool: any(0.6, 1.15), tone: v3(1.0, 0.94, 0.88) * any(0.10, 0.17), cover: 0.96, light: DARK,
            }));
        }
        // 真上へ昇る煙の柱
        for i in 0..11 {
            let speed = v3(any(-1.3, 1.3), any(3.5, 11.0), any(-1.3, 1.3));
            billows.push(tame(Billow {
                from: at + v3(any(-0.3, 0.3), 0.1, any(-0.3, 0.3)), speed, drag: 2.3, rise: any(0.7, 1.5), born: 0.0, life: any(2.6, 4.2), size: (0.45, any(1.5, 2.2)),
                kind: i + 1, turn: any(0.0, 6.28), spin: any(-0.45, 0.45), heat: any(1.05, 1.25), cool: any(0.85, 1.45), tone: v3(1.0, 0.96, 0.92) * any(0.13, 0.21), cover: 0.94, light: DARK,
            }));
        }
        // 床を走る土埃の輪。床の色に近づける
        let earth = v3(0.42, 0.38, 0.32) * 0.5 + scene.tone_under(at) * 0.5;
        for i in 0..16 {
            let angle = i as f32 * core::f32::consts::TAU / 16.0 + any(-0.2, 0.2);
            let way = v3(libm::cosf(angle), any(0.0, 0.07), libm::sinf(angle));
            billows.push(tame(Billow {
                from: at + way * 0.4, speed: way * any(9.0, 16.0), drag: 3.1, rise: 0.25, born: 0.0, life: any(1.6, 3.0), size: (0.25, any(0.85, 1.35)),
                kind: i + 2, turn: any(0.0, 6.28), spin: any(-0.6, 0.6), heat: 0.55, cool: 0.12, tone: earth, cover: 0.55, light: DARK,
            }));
        }
        // 飛び散る破片が引く、煙の尾
        for i in 0..7 {
            let angle = i as f32 * core::f32::consts::TAU / 7.0 + any(-0.4, 0.4);
            let speed = v3(libm::cosf(angle) * any(3.0, 8.5), any(5.0, 10.0), libm::sinf(angle) * any(3.0, 8.5));
            let mut light = None;
            for k in 0..9 {
                let born = 0.05 + k as f32 * 0.055;
                let from = at + speed * born + v3(0.0, -4.9 * born * born, 0.0);
                if scene.cast(at, (from - at).unit(), (from - at).length(), true).is_some() {
                    break;
                }
                billows.push(Billow {
                    from, speed: speed * 0.10, drag: 2.0, rise: 0.15, born, life: any(0.8, 1.6), size: (0.10, 0.48 - k as f32 * 0.03),
                    kind: i + k, turn: any(0.0, 6.28), spin: any(-1.0, 1.0), heat: 1.05 - k as f32 * 0.05, cool: 0.22, tone: v3(0.24, 0.22, 0.20), cover: 0.62 - k as f32 * 0.04,
                    light: *light.get_or_insert_with(|| scene.open_light(from)),
                });
            }
        }
        // 燃え残る火。小さな炎が次々に昇って、煙になる
        let mut flames = Vec::new();
        for i in 0..6 {
            let angle = i as f32 * 2.4 + any(-0.5, 0.5);
            let way = v3(libm::cosf(angle), 0.0, libm::sinf(angle));
            let far = if i == 0 { 0.05 } else { any(0.7, 2.6) };
            let open = scene.trace(at, way, far + 0.3).map_or(far, |hit| (hit.far - 0.3).max(0.0));
            let over = at + way * open;
            let Some(hit) = scene.trace(over, UP * -1.0, 1.5) else { continue };
            let (from, big) = (over - UP * hit.far, if i == 0 { 1.0 } else { any(0.45, 0.8) });
            let (light, last) = (scene.open_light(from + UP), if i == 0 { 7.0 } else { any(3.2, 6.0) });
            flames.push((from, last));
            // 一番大きな火からは、煙が昇り続ける
            for k in 0..if i == 0 { 15 } else { 0 } {
                billows.push(tame(Billow {
                    from: from + v3(any(-0.2, 0.2), 0.5, any(-0.2, 0.2)), speed: v3(any(-0.25, 0.25), any(0.8, 1.3), any(-0.25, 0.25)), drag: 0.8, rise: any(1.0, 1.5), born: 0.7 + k as f32 * 0.38,
                    life: any(3.0, 4.0), size: (0.3, any(1.0, 1.5)), kind: k, turn: any(0.0, 6.28), spin: any(-0.5, 0.5), heat: 0.0, cool: 1.0, tone: v3(1.0, 0.97, 0.94) * any(0.13, 0.20), cover: 0.6, light: DARK,
                }));
            }
            let mut born = 0.25 + any(0.0, 0.1);
            while born < last {
                // 消える前は小さくなる
                let left = ((last - born) * 1.4).min(1.0) * big;
                billows.push(Billow {
                    from: from + v3(any(-0.13, 0.13), 0.08, any(-0.13, 0.13)) * big, speed: v3(any(-0.2, 0.2), any(0.5, 1.0), any(-0.2, 0.2)), drag: 1.0, rise: any(1.0, 1.4), born,
                    life: any(1.1, 1.7), size: (0.15 * left, any(0.34, 0.5) * left),
                    kind: i + (born * 9.0) as usize, turn: any(0.0, 6.28), spin: any(-1.6, 1.6), heat: any(1.1, 1.3), cool: any(0.45, 0.65) * (0.5 + 0.5 * big), tone: v3(0.11, 0.105, 0.10), cover: 0.62, light,
                });
                born += any(0.09, 0.14);
            }
        }
        // 煙は光を通すので、場所ごとの明るさの差は半分にする
        let share = 1.0 / billows.len() as f32;
        let (soft, sun) = billows.iter().fold(DARK, |sum, b| (sum.0 + b.light.0 * share, sum.1 + b.light.1 * share));
        billows.iter_mut().for_each(|b| b.light = ((b.light.0 + soft) * 0.5, (b.light.1 + sun) * 0.5));
        self.blast = Some(Blast { sun: scene.sun, age: 0.0, billows, flames, dark: Arc::new(dark) });
        for _ in 0..70 {
            let speed = (self.any() + v3(0.0, 0.6, 0.0)) * 15.0;
            let life = 0.5 + self.dice.part() * 0.6;
            self.add(Particle { kind: Kind::Spark, from: at, speed, age: 0.0, life, size: 0.0022, color: v3(3.0, 1.25, 0.24) });
        }
        for _ in 0..60 {
            let speed = (self.any() + v3(0.0, 0.7, 0.0)) * 4.5;
            let life = 1.0 + self.dice.part() * 2.4;
            self.add(Particle { kind: Kind::Ember, from: at + v3(0.0, 0.4, 0.0), speed, age: 0.0, life, size: 0.0014, color: v3(3.6, 1.5, 0.35) });
        }
    }

    fn blaze(blast: &Blast, renderer: &mut impl Draw, camera: &Camera, age: f32) {
        let (middle, glare) = blast.glare(age);
        let puffs: Vec<Puff> = blast.billows.iter().filter(|b| age >= b.born && age < b.born + b.life).map(|b| {
            let t = age - b.born;
            let at = glide(b.from, b.speed, b.drag, t) + v3(0.0, b.rise * (t - (1.0 - libm::expf(-2.0 * t)) * 0.5), 0.0);
            // 始めは速く、後はゆっくり広がる
            let radius = b.size.0 + (b.size.1 - b.size.0) * (1.0 - libm::expf(-3.2 * t)) + b.size.1 * t * 0.08;
            let fade = ((t / b.life - 0.35) / 0.65).max(0.0);
            // まわりからの光、日の光、真ん中の炎の光。日の光は、煙の向こう側ほど弱まる
            let gap = middle - at;
            let near = 1.0 / (gap.dot(gap) + 1.6);
            let (soft, sun) = b.light;
            let sun = sun * (0.55 - gap.dot(blast.sun) * 0.22).clamp(0.12, 1.0);
            // 燃えている間は煤が濃く、黒い
            let heat = (b.heat * (1.0 - t / b.cool)).max(0.0);
            let tone = b.tone * (1.0 - 0.7 * heat.min(1.0));
            let [base, right, up] = Puff::lit(camera, tone, soft * 0.6 + glare * (near * 0.10), &[(UP, soft * 0.8), (blast.sun, sun), (gap.unit(), glare * (near * 0.28))]);
            Puff {
                at, radius, kind: b.kind % SOFTER, turn: b.turn + b.spin * t, base, right, up,
                heat,
                cover: b.cover * (t * 40.0 + 0.4).min(1.0) * (1.0 - fade * fade * (3.0 - 2.0 * fade)),
            }
        }).collect();
        renderer.puffs(camera, &puffs, None);
        // 始めの、目のくらむ光。ふちが見えないように、広く薄いものと重ねる
        let burst = 1.0 - age / 0.10;
        if burst > 0.0 {
            renderer.disc(camera, middle, 6.5, v3(0.9, 0.5, 0.18) * burst, burst, true);
            renderer.disc(camera, middle, 3.4, v3(2.2, 1.5, 0.7) * burst, burst, true);
            renderer.disc(camera, middle, 1.5, v3(9.0, 6.4, 3.0) * burst, burst, true);
        }
    }

    // 焦げ跡。影と同じく、人物より先に描く
    pub fn stain(&self, renderer: &mut impl Draw, camera: &Camera) {
        self.soot.iter().for_each(|shade| renderer.shade(camera, shade));
    }

    // 今から seconds 秒後の様子のうち、here が true を返す場所の物を描く
    pub fn draw(&self, renderer: &mut impl Draw, camera: &Camera, seconds: f32, here: &dyn Fn(Vec3) -> bool) {
        if let Some(blast) = self.blast.as_ref().filter(|blast| here(blast.glare(blast.age + seconds).0)) {
            Effects::blaze(blast, renderer, camera, blast.age + seconds);
        }
        for p in self.particles.iter().filter(|p| p.age + seconds < p.life) {
            let age = p.age + seconds;
            let (part, at) = (age / p.life, p.at(age));
            if !here(at) {
                continue;
            }
            let left = 1.0 - part;
            match p.kind {
                Kind::Dust => renderer.disc(camera, at, p.size * (1.0 + part * 3.0), p.color, left * 0.42, false),
                Kind::Shell => renderer.disc(camera, at, p.size, p.color, 1.0, false),
                Kind::Spark | Kind::Ember => {
                    // 後ろほど細く暗い尾を引く
                    let back = |seconds: f32| p.at((age - seconds).max(0.0));
                    renderer.streak(camera, back(0.045), back(0.018), p.size * 0.6, p.color * (left * 0.22));
                    renderer.streak(camera, back(0.018), at, p.size, p.color * left);
                }
            }
        }
        for tracer in &self.tracers {
            let way = tracer.to - tracer.from;
            let tail = (tracer.far + 2.4 / way.length().max(0.1)).min(1.0);
            let (from, to) = (tracer.from + way * tracer.far, tracer.from + way * tail);
            if here(to) {
                renderer.streak(camera, from, to, 0.0022, v3(2.6, 1.7, 0.7));
            }
        }
    }
}
