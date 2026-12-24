// 武器と、それを持つ手の形。距離の場で持っていて、一人称の絵（bin/gun）にも、人物が持つ形（bin/models）にも使う
pub mod bomb;
pub mod field;
pub mod finish;
mod hands;
mod pistol;
pub mod rifle;
pub mod sniper;
pub mod table;

use field::block;
use finish::GLOVE;
pub use finish::{Finish, Stuff};
use varm::math::{Vec3, v3};

// 一番近い物までの距離と、その材質
#[derive(Clone, Copy)]
pub struct Pile(pub (f32, Stuff));

impl Default for Pile {
    fn default() -> Pile {
        Pile((f32::MAX, GLOVE))
    }
}

impl Pile {
    pub fn add(&mut self, d: f32, stuff: Stuff) {
        if d < self.0.0 {
            self.0 = (d, stuff);
        }
    }

    // 箱の近くにいるか。遠ければ、箱までの距離だけを入れて、中の部品は調べずに済ませる
    pub fn near(&mut self, p: Vec3, at: Vec3, half: Vec3) -> bool {
        const MARGIN: f32 = 0.012; // 角の擦れやくぼみを調べる距離より広く取る
        let d = block(p, at, half, 0.0);
        if d >= self.0.0 {
            return false;
        }
        if d > MARGIN {
            self.add(d, GLOVE);
        }
        d <= MARGIN
    }
}

pub type Scene = fn(Vec3) -> (f32, Stuff);

// 面の向きを調べるために、まわりを見る 4 点
pub const WAYS: [Vec3; 4] = [v3(1.0, -1.0, -1.0), v3(-1.0, -1.0, 1.0), v3(-1.0, 1.0, -1.0), v3(1.0, 1.0, 1.0)];
pub const NEAR: f32 = 0.00018;

// WAYS の向きに NEAR だけ離れた 4 点の値から、外へ向かう傾きを求める
pub fn slope(values: [f32; 4]) -> Vec3 {
    (0..4).fold(Vec3::default(), |sum, k| sum + WAYS[k] * values[k]) * (0.25 / NEAR)
}

// 角の尖り具合と、くぼみの深さ（どちらも 0〜1）。少し中へ入った所と、少し離れた所の距離から見積もる
pub fn wear(scene: impl Fn(Vec3) -> f32, p: Vec3, flat: Vec3, steep: f32) -> (f32, f32) {
    const IN: f32 = 0.0012;
    const OUT: f32 = 0.0040;
    ((1.0 + scene(p - flat * IN) / (IN * steep)).clamp(0.0, 1.0), (1.0 - scene(p + flat * OUT) / (OUT * steep)).clamp(0.0, 1.0))
}

// 手に持った物。銃の座標は、x が右、y が上、z が銃口の方
pub struct Weapon {
    pub name: &'static str,
    pub scene: Scene,
    pub place: Vec3, // 目から見た原点
    pub yaw: f32,    // 銃口を画面の中心へ寄せる
    pub pitch: f32,
    pub muzzle: Vec3,
    pub lamp: Lamp,
    pub disc: Option<(Vec3, f32)>, // 回るラベルの中心と半径。ゲームが模様を描く
}

// 物に付いた明かり。銃では撃ったときの銃口の火で、強さと色はゲームが決める
pub struct Lamp {
    pub at: Vec3,
    pub radius: f32,
    pub power: Vec3, // 25cm 離れた白い面の明るさ
}

const FIRE: Vec3 = v3(1.0, 1.0, 1.0);

pub const WEAPONS: [Weapon; 5] = [
    Weapon { name: "rifle", scene: rifle::rifle, place: v3(0.135, -0.132, 0.40), yaw: -0.15, pitch: 0.05, muzzle: v3(0.0, 0.004, 0.475), lamp: Lamp { at: v3(0.0, 0.010, 0.535), radius: 0.045, power: FIRE }, disc: None },
    Weapon { name: "sniper", scene: sniper::sniper, place: v3(0.135, -0.15, 0.43), yaw: -0.15, pitch: 0.05, muzzle: v3(0.0, 0.0, 0.846), lamp: Lamp { at: v3(0.0, 0.006, 0.916), radius: 0.055, power: FIRE }, disc: None },
    Weapon { name: "pistol", scene: pistol::pistol, place: v3(0.085, -0.068, 0.30), yaw: -0.28, pitch: 0.07, muzzle: v3(0.0, 0.0, 0.121), lamp: Lamp { at: v3(0.0, 0.006, 0.176), radius: 0.040, power: FIRE }, disc: None },
    Weapon { name: "turntable", scene: table::turntable, disc: Some((table::CENTER, table::LABEL_SIZE)), ..TABLE },
    Weapon { name: "scratch", scene: table::scratch, ..TABLE },
];

const TABLE: Weapon = Weapon { name: "", scene: table::turntable, place: v3(0.05, -0.20, 0.53), yaw: -0.12, pitch: 0.58, muzzle: v3(0.0, 0.03, 0.0), lamp: Lamp { at: table::LAMP, radius: 0.0025, power: v3(0.0042, 0.00022, 0.00012) }, disc: None };

impl Weapon {
    // 銃の向きから、目の向きへ
    pub fn turn(&self, v: Vec3) -> Vec3 {
        let (s, c) = self.pitch.sin_cos();
        let v = v3(v.x, v.y * c + v.z * s, v.z * c - v.y * s);
        let (s, c) = self.yaw.sin_cos();
        v3(v.x * c + v.z * s, v.y, v.z * c - v.x * s)
    }

    // 目の向きから、銃の向きへ
    pub fn back(&self, v: Vec3) -> Vec3 {
        let (s, c) = self.yaw.sin_cos();
        let v = v3(v.x * c - v.z * s, v.y, v.z * c + v.x * s);
        let (s, c) = self.pitch.sin_cos();
        v3(v.x, v.y * c - v.z * s, v.z * c + v.y * s)
    }
}
