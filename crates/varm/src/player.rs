// 歩く人
use crate::grenade::Toss;
use crate::math::{Camera, Vec3, v3};
use crate::scene::{Scene, Solid};
use crate::weapon::Weapon;
use alloc::vec::Vec;

pub const RADIUS: f32 = 0.3;
const EYE: f32 = 1.55;
const BALLS: [f32; 3] = [0.3, 0.95, 1.5]; // 体を表す球の高さ
pub const STEP: f32 = 0.35; // 歩いて上がれる段差
pub const SPEED: f32 = 4.2;
const GRIP: f32 = 80.0; // 地面で速さを変える勢い（m/s²）。キーを離すと、すぐに止まる
const GRAVITY: f32 = 15.0;
const JUMP: f32 = 4.6;

#[derive(Clone, Copy, Default)]
pub struct Input {
    pub forward: f32, // -1〜1
    pub side: f32,
    pub turn: f32, // 向きを変える角度（ラジアン）
    pub look: f32,
    pub jump: bool,
    pub fire: bool, // 引き金を引いている
    pub reload: bool,
    pub act: bool, // 爆弾を置く、止める
    pub drop: bool, // 持っている爆弾を落とす
    pub toss: Option<(Toss, Option<Vec3>)>, // 投げる物と速さ。速さがなければ、見ている向きへ投げる
    pub walk: bool, // 足音を立てずに歩く
    pub run: bool, // ターンテーブルを持っているときの速さで走る。撃っている間とのぞいている間は効かない
    pub aim: bool, // スコープをのぞくボタンを押している
    pub weapon: Option<Weapon>, // 持ち替える武器
    pub wheel: i32, // ホイールを回した量。手前が正
}

pub struct Player {
    pub at: Vec3, // 足元
    pub yaw: f32,
    pub pitch: f32,
    speed: Vec3,
    ground: bool,
    sunk: f32, // 段差を上がったとき、目の高さを遅れて追いつかせる
    pub duck: f32, // しゃがんで目の下がっている高さ
}

impl Player {
    pub fn new(at: Vec3, yaw: f32) -> Player {
        Player { at, yaw, pitch: 0.0, speed: Vec3::default(), ground: true, sunk: 0.0, duck: 0.0 }
    }

    pub fn eye(&self) -> Vec3 {
        self.at + v3(0.0, EYE - self.sunk - self.duck, 0.0)
    }

    // 歩く速さ。1 で全速
    pub fn pace(&self) -> f32 {
        libm::sqrtf(self.speed.x * self.speed.x + self.speed.z * self.speed.z) / SPEED
    }

    // 前と右へ動く速さ。1 で全速
    pub fn way(&self) -> (f32, f32) {
        let flat = Camera::new(Vec3::default(), self.yaw, 0.0);
        (self.speed.dot(flat.forward) / SPEED, self.speed.dot(flat.right) / SPEED)
    }

    // 足元。段差を上がるときは、なめらかに動く
    pub fn foot(&self) -> Vec3 {
        self.at - v3(0.0, self.sunk, 0.0)
    }

    pub fn grounded(&self) -> bool {
        self.ground
    }

    // pace は、歩く速さに掛ける値
    pub fn step(&mut self, scene: &Scene, input: Input, pace: f32, seconds: f32) {
        self.yaw += input.turn;
        self.pitch = (self.pitch + input.look).clamp(-1.5, 1.5);
        let flat = Camera::new(Vec3::default(), self.yaw, 0.0);
        let mut want = flat.forward * input.forward + flat.right * input.side;
        let length = want.length();
        if length > 1.0 {
            want = want * (1.0 / length);
        }
        let (x, z) = (want.x * SPEED * pace - self.speed.x, want.z * SPEED * pace - self.speed.z);
        let grip = if self.ground {
            // 決まった勢いで近づけ、届いたらそこで止める。尾を引かない
            (GRIP * seconds / libm::sqrtf(x * x + z * z).max(1e-6)).min(1.0)
        } else {
            (seconds * 2.0).min(1.0)
        };
        self.speed.x += x * grip;
        self.speed.z += z * grip;
        self.speed.y -= GRAVITY * seconds;
        if input.jump && self.ground {
            self.speed.y = JUMP;
        }
        self.at = self.at + self.speed * seconds;
        self.sunk *= 1.0 - (seconds * 14.0).min(1.0);
        let walking = self.ground && self.speed.y <= 0.0;
        self.ground = false;
        const REACH: Vec3 = v3(1.0, 1.0, 1.0);
        let (low, high) = (self.at - REACH, self.at + REACH + v3(0.0, 1.8, 0.0));
        let near: Vec<&Solid> = scene.near(low, high).into_iter().map(|i| &scene.solids[i as usize]).filter(|s| {
            s.min.x < high.x && s.max.x > low.x && s.min.z < high.z && s.max.z > low.z && s.min.y < high.y && s.max.y > low.y
        }).collect();
        for _ in 0..3 {
            for solid in near.iter().copied() {
                if let Some(rise) = rise(solid, self.at).filter(|_| walking) {
                    self.at.y += rise;
                    self.sunk = (self.sunk + rise).min(STEP);
                    self.ground = true;
                    self.speed.y = 0.0;
                }
                for height in BALLS {
                    let Some(out) = push_out(solid, self.at + v3(0.0, height, 0.0)) else { continue };
                    self.at = self.at + out;
                    if out.y > out.length() * 0.7 {
                        self.ground = true;
                        self.speed.y = self.speed.y.max(0.0);
                    } else if out.y < 0.0 {
                        self.speed.y = self.speed.y.min(0.0);
                    }
                }
            }
        }
    }
}

// 足元が、上のほぼ平らな低い立体に入っていたら、その上までの高さ
fn rise(solid: &Solid, at: Vec3) -> Option<f32> {
    if !(0.02..STEP).contains(&(solid.max.y - at.y)) {
        return None;
    }
    // がれきのように少し傾いた物も、またげる
    let (n, d) = solid.planes.iter().find(|(n, _)| n.y > 0.95)?;
    let rise = ((d - n.x * at.x - n.z * at.z) / n.y).min(solid.max.y) - at.y;
    if rise < 0.02 {
        return None;
    }
    push_out(solid, at + v3(0.0, BALLS[0], 0.0)).map(|_| rise)
}

// 球が立体にめり込んでいたら、一番浅い面の向きへ押し出す量
pub fn push_out(solid: &Solid, p: Vec3) -> Option<Vec3> {
    let (a, b) = (solid.min, solid.max);
    if p.x < a.x - RADIUS || p.y < a.y - RADIUS || p.z < a.z - RADIUS || p.x > b.x + RADIUS || p.y > b.y + RADIUS || p.z > b.z + RADIUS {
        return None;
    }
    let (normal, depth) = solid.planes.iter().map(|(n, d)| (*n, n.dot(p) - d - RADIUS)).max_by(|a, b| a.1.total_cmp(&b.1))?;
    (depth < 0.0).then(|| normal * -depth)
}
