// 火花、粉、薬莢、弾の光の筋、爆発
use crate::math::{Camera, Vec3, v3};
use crate::render::Draw;
use alloc::vec::Vec;

const PARTICLES: usize = 200;
const GLARE: f32 = 0.9; // 爆発の光が、まわりを照らす秒数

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
    Shell,
    Fire,
}

struct Particle {
    kind: Kind,
    at: Vec3,
    speed: Vec3,
    age: f32,
    life: f32,
    size: f32,
    color: Vec3,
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
    blast: Option<(Vec3, f32)>, // 爆発した所と、それからの秒数
}

impl Effects {
    pub fn new(seed: u32) -> Effects {
        Effects { dice: Dice(seed | 1), particles: Vec::with_capacity(PARTICLES), tracers: Vec::new(), blast: None }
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
        for p in &mut self.particles {
            p.age += seconds;
            p.at = p.at + p.speed * seconds;
            match p.kind {
                Kind::Dust => p.speed = p.speed * (1.0 - (seconds * 5.0).min(1.0)) + v3(0.0, seconds * 0.2, 0.0),
                Kind::Fire => p.speed = p.speed * (1.0 - (seconds * 2.5).min(1.0)) + v3(0.0, seconds * 2.0, 0.0),
                Kind::Spark | Kind::Shell => p.speed.y -= 9.8 * seconds,
            }
        }
        self.particles.retain(|p| p.age < p.life);
        for tracer in &mut self.tracers {
            tracer.far += seconds * 170.0 / (tracer.to - tracer.from).length().max(0.1);
        }
        self.tracers.retain(|tracer| tracer.far < 1.0);
        self.blast = self.blast.map(|(at, age)| (at, age + seconds)).filter(|(_, age)| *age < GLARE);
    }

    pub fn tracer(&mut self, from: Vec3, to: Vec3) {
        self.tracers.push(Tracer { from, to, far: 0.0 });
    }

    pub fn shell(&mut self, camera: &Camera, level: f32) {
        let any = self.any();
        let speed = camera.right * (1.6 + any.x * 0.3) + camera.up * (1.3 + any.y * 0.3) + camera.forward * 0.2;
        let at = camera.eye + camera.forward * 0.42 + camera.right * 0.17 - camera.up * 0.11;
        self.add(Particle { kind: Kind::Shell, at, speed, age: 0.0, life: 0.6, size: 0.005, color: v3(0.85, 0.55, 0.2) * level });
    }

    // 弾の当たった所の、粉と火花
    pub fn burst(&mut self, at: Vec3, normal: Vec3, color: Vec3, sparks: usize) {
        for i in 0..4 {
            let speed = normal * (0.5 + i as f32 * 0.55) + self.any() * 0.35;
            let life = 0.45 + self.dice.side() * 0.15;
            self.add(Particle { kind: Kind::Dust, at: at + normal * 0.03, speed, age: 0.0, life, size: 0.045, color });
        }
        for _ in 0..sparks {
            let speed = normal * (2.0 + self.dice.side()) + (self.any() + v3(0.0, 0.4, 0.0)) * 2.2;
            let life = 0.16 + self.dice.side() * 0.08;
            self.add(Particle { kind: Kind::Spark, at: at + normal * 0.02, speed, age: 0.0, life, size: 0.0016, color: v3(3.4, 1.9, 0.7) });
        }
    }

    pub fn explode(&mut self, at: Vec3) {
        self.particles.clear();
        self.blast = Some((at + v3(0.0, 1.0, 0.0), 0.0));
        for i in 0..70 {
            let way = (self.any() + v3(0.0, 0.5, 0.0)) * 1.0;
            let fast = 3.0 + self.dice.part() * 9.0;
            let fire = i % 2 == 0;
            let life = if fire { 0.35 + self.dice.part() * 0.5 } else { 1.4 + self.dice.part() * 1.6 };
            let color = if fire { v3(3.6, 1.7, 0.5) } else { v3(0.10, 0.09, 0.08) };
            self.add(Particle { kind: if fire { Kind::Fire } else { Kind::Dust }, at: at + way * 0.4, speed: way * fast, age: 0.0, life, size: if fire { 0.9 } else { 0.7 }, color });
        }
        for _ in 0..60 {
            let speed = (self.any() + v3(0.0, 0.6, 0.0)) * 14.0;
            let life = 0.5 + self.dice.part() * 0.6;
            self.add(Particle { kind: Kind::Spark, at, speed, age: 0.0, life, size: 0.0025, color: v3(3.8, 2.2, 0.8) });
        }
    }

    pub fn draw(&self, renderer: &mut impl Draw, camera: &Camera) {
        if let Some((at, age)) = self.blast {
            let left = 1.0 - age / GLARE;
            renderer.lamp(at, v3(90.0, 45.0, 14.0) * (left * left * left));
        }
        for p in &self.particles {
            let left = 1.0 - p.age / p.life;
            match p.kind {
                Kind::Dust => renderer.disc(camera, p.at, p.size * (1.0 + p.age / p.life * 3.0), p.color, left * if p.size > 0.5 { 0.75 } else { 0.42 }, false),
                Kind::Fire => renderer.disc(camera, p.at, p.size * (0.6 + p.age / p.life * 1.4), p.color * left, left * 0.8, true),
                Kind::Shell => renderer.disc(camera, p.at, p.size, p.color, 1.0, false),
                Kind::Spark => renderer.streak(camera, p.at - p.speed * 0.018, p.at, p.size, p.color * left),
            }
        }
        for tracer in &self.tracers {
            let way = tracer.to - tracer.from;
            let tail = (tracer.far + 2.4 / way.length().max(0.1)).min(1.0);
            renderer.streak(camera, tracer.from + way * tracer.far, tracer.from + way * tail, 0.0022, v3(2.6, 1.7, 0.7));
        }
    }
}
