// 手に持つ武器
use crate::body::Place;

pub const WEAPONS: usize = 4;
pub const ZOOM: f32 = 4.0; // スコープをのぞいたときの倍率

// 数字の 1 から順に
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Weapon {
    Rifle,
    Sniper, // ASW.338
    Pistol, // Beretta 92
    Turntable, // 右ボタンを押している間は曲を流し、左ボタンでレコードを押さえてこする。右を押していなければ左で声
}

pub const ALL: [Weapon; WEAPONS] = [Weapon::Rifle, Weapon::Sniper, Weapon::Pistol, Weapon::Turntable];

pub struct Spec {
    pub magazine: u32, // 0 なら弾を使わない
    pub spare: u32,
    pub interval: f32, // 1 発ごとの秒数
    pub auto: bool,    // 引き金を引いている間、撃ち続ける
    pub reload: f32,
    pub raise: f32,    // 持ち替えてから使えるまでの秒数
    pub damage: [i32; 3], // 頭、胸、脚
    pub range: f32,
    pub spread: f32,   // 止まって撃つ 1 発目の散る角度
    pub stray: f32,    // 全速で歩いているときに増える角度
    pub kick: f32,     // 反動の大きさ
    pub pace: f32,     // 歩く速さに掛ける値
}

impl Weapon {
    pub fn spec(self) -> &'static Spec {
        match self {
            Weapon::Rifle => &Spec { magazine: 30, spare: 90, interval: 0.1, auto: true, reload: 2.2, raise: 0.5, damage: [110, 35, 24], range: 200.0, spread: 0.0015, stray: 0.0105, kick: 1.0, pace: 1.0 },
            Weapon::Sniper => &Spec { magazine: 5, spare: 20, interval: 1.4, auto: true, reload: 3.0, raise: 0.8, damage: [400, 115, 85], range: 300.0, spread: 0.0004, stray: 0.06, kick: 2.0, pace: 1.0 },
            Weapon::Pistol => &Spec { magazine: 15, spare: 45, interval: 0.13, auto: false, reload: 1.6, raise: 0.3, damage: [80, 28, 20], range: 200.0, spread: 0.003, stray: 0.008, kick: 1.3, pace: 1.0 },
            Weapon::Turntable => &Spec { magazine: 0, spare: 0, interval: 0.12, auto: false, reload: 0.0, raise: 0.3, damage: [0, 0, 0], range: 0.0, spread: 0.0, stray: 0.0, kick: 0.0, pace: 1.5 },
        }
    }

    pub fn damage(self, place: Place) -> i32 {
        self.spec().damage[match place {
            Place::Head => 0,
            Place::Chest => 1,
            Place::Leg => 2,
        }]
    }

    // 弾を撃つ武器か
    pub fn gun(self) -> bool {
        self != Weapon::Turntable
    }
}
