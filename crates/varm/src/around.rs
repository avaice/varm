// 手に持った物に映る、まわりの明るさの偏り。目の位置から決まった向きへ光線を飛ばし、当たった面の明るさを覚えておく
use crate::math::{Camera, Vec3, v3};
use crate::scene::Scene;
use crate::sprite::{LOBES, lobes};

const WAYS: usize = 32; // 光線の向きの数
const ONCE: usize = 8; // 1 度に調べ直す数。重くならないように、少しずつ調べる
const STUDIO: [f32; LOBES] = [0.95, 0.80, 1.45, 0.35, 1.00, 0.65]; // どこでも形が分かるように混ぜておく、決まった偏り
const OWN: f32 = 0.35; // それを混ぜる割合

#[derive(Default)]
pub struct Around {
    lights: [Vec3; WAYS],
    next: usize,
    sunny: f32, // 日が当たっている度合い
    ready: bool,
}

// 球の上にむらなく並べた向き
fn way(i: usize) -> Vec3 {
    let y = 1.0 - (i as f32 + 0.5) * 2.0 / WAYS as f32;
    let (r, turn) = (libm::sqrtf(1.0 - y * y), i as f32 * 2.399_963);
    v3(r * libm::cosf(turn), y, r * libm::sinf(turn))
}

impl Around {
    pub fn update(&mut self, scene: &Scene, eye: Vec3, seconds: f32) {
        let (count, follow) = if self.ready { (ONCE, (seconds * 24.0).min(1.0)) } else { (WAYS, 1.0) };
        for _ in 0..count {
            let light = &mut self.lights[self.next];
            *light = *light + (scene.glance(eye, way(self.next)) - *light) * follow;
            self.next = (self.next + 1) % WAYS;
        }
        let sunny = scene.sun.y > 0.0 && scene.trace(eye, scene.sun, 200.0).is_none();
        self.sunny += (sunny as u32 as f32 - self.sunny) * if self.ready { (seconds * 8.0).min(1.0) } else { 1.0 };
        self.ready = true;
    }

    // 目から見た向き（sprite::lobes の順）ごとの光の、平均に対する割合
    pub fn lobes(&self, camera: &Camera, sun: Vec3) -> [Vec3; LOBES] {
        let split = |dir: Vec3| lobes(v3(dir.dot(camera.right), dir.dot(camera.up), dir.dot(camera.forward)));
        let mut sums = [(Vec3::default(), 1e-6); LOBES];
        for (i, light) in self.lights.iter().enumerate() {
            for (sum, part) in sums.iter_mut().zip(split(way(i))) {
                *sum = (sum.0 + *light * part, sum.1 + part);
            }
        }
        let found = sums.map(|(sum, all)| sum * (1.0 / all));
        let mean = found.iter().fold(Vec3::default(), |sum, light| sum + *light) * (1.0 / LOBES as f32);
        // 色の偏りは、半分だけ残す
        let grey = (mean.x + mean.y + mean.z) / 3.0;
        let share = |v: f32, mean: f32| (v / ((mean + grey) * 0.5).max(1e-4)).clamp(0.15, 3.5);
        // 日なたでは、残りの光に、太陽の向きからの強い光が加わる
        let (rest, bright) = (1.0 - self.sunny * 0.5, split(sun).map(|part| part * self.sunny * 1.6));
        core::array::from_fn(|i| {
            let own = STUDIO[i] * OWN;
            let light = v3(share(found[i].x, mean.x), share(found[i].y, mean.y), share(found[i].z, mean.z)) * (1.0 - OWN) + v3(own, own, own);
            light * rest + v3(1.0, 0.93, 0.80) * bright[i]
        })
    }
}
