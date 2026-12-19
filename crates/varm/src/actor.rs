// 1 人の兵士。体力、弾、反動を持つ
use crate::body::Body;
use crate::bot::Brain;
use crate::math::{Camera, Vec3, v3};
use crate::player::{Input, Player};
use crate::scene::Scene;
use crate::weapon::{ALL, WEAPONS, Weapon, ZOOM};

pub const FLASH: f32 = 0.045; // 銃口の火が見える秒数

pub struct Actor {
    pub name: &'static str,
    pub team: usize,
    pub player: Player,
    pub body: Body,
    pub brain: Option<Brain>, // なければ人が動かす
    pub health: i32,
    pub(crate) flinch: f32, // 被弾して顔をしかめる残り時間
    pub kills: u32,
    pub deaths: u32,
    pub weapon: Weapon,
    gun: Weapon, // 最後に持っていた銃。ターンテーブルから戻る先
    pub ammo: u32, // 今持っている武器の弾
    pub spare: u32,
    stock: [(u32, u32); WEAPONS], // 武器ごとの、持ち替えたときの弾
    pub scoped: bool, // スコープをのぞいている
    pub music: bool, // ターンテーブルを回している
    pub hand: bool,  // ターンテーブルのレコードを手で押さえている
    pub push: f32,   // 手でレコードを動かした量（秒）。読んだ側が 0 に戻す
    pub raise: f32, // 持ち替えてから構え終わるまでの秒数
    pub bolt: f32, // 次の弾を送る音が鳴るまでの秒数
    pub quiet: bool, // 足音を立てずに歩いている
    pub fast: bool, // input.run で速く走っている
    pub wait: f32,   // 次に撃てるまでの秒数
    pub reload: f32, // 弾倉を替え終わるまでの秒数
    pub heat: f32,   // 撃ち続けている度合い（発）
    pub punch: (f32, f32), // 反動でずれた向き（横、縦）
    pub kick: f32,   // 銃が手前に跳ねた度合い
    pub flash: f32,
    pub act: f32,    // 爆弾を置く、止める操作を続けた秒数
    pub smokes: u32,
    pub flashes: u32,
    pub blind: f32,  // 目がくらんでいる残りの秒数
    held: bool, // 前の周で引き金を引いていた
    aimed: bool, // 前の周でスコープのボタンを押していた
}

const SCRATCH: f32 = 0.6; // 視線を 1 ラジアン動かすだけマウスを動かすと、レコードが何秒ぶん動くか

fn full() -> [(u32, u32); WEAPONS] {
    ALL.map(|weapon| (weapon.spec().magazine, weapon.spec().spare))
}

impl Actor {
    pub fn new(scene: &Scene, name: &'static str, team: usize, brain: Option<Brain>) -> Actor {
        let player = Player::new(Vec3::default(), 0.0);
        Actor {
            name,
            team,
            body: Body::new(scene, &player),
            player,
            brain,
            health: 100,
            flinch: 0.0,
            kills: 0,
            deaths: 0,
            weapon: Weapon::Rifle,
            gun: Weapon::Rifle,
            ammo: full()[0].0,
            spare: full()[0].1,
            stock: full(),
            scoped: false,
            music: false,
            hand: false,
            push: 0.0,
            raise: 0.0,
            bolt: 0.0,
            quiet: false,
            fast: false,
            wait: 0.0,
            reload: 0.0,
            heat: 0.0,
            punch: (0.0, 0.0),
            kick: 0.0,
            flash: 0.0,
            act: 0.0,
            smokes: 1,
            flashes: 1,
            blind: 0.0,
            held: false,
            aimed: false,
        }
    }

    // ラウンドの始まりに、元気にして場所へ置く
    pub fn spawn(&mut self, scene: &Scene, at: Vec3, yaw: f32) {
        self.player = Player::new(at, yaw);
        self.body = Body::new(scene, &self.player);
        self.health = 100;
        // 銃を持って始める。弾は全部の武器で満たす
        (self.weapon, self.stock) = (self.gun, full());
        (self.ammo, self.spare) = self.stock[self.weapon as usize];
        (self.scoped, self.music, self.raise, self.bolt) = (false, false, 0.0, 0.0);
        (self.wait, self.reload, self.heat, self.punch) = (0.0, 0.0, 0.0, (0.0, 0.0));
        (self.kick, self.flash, self.act) = (0.0, 0.0, 0.0);
        (self.smokes, self.flashes, self.blind) = (1, 1, 0.0);
        self.flinch = 0.0;
        (self.hand, self.push) = (false, 0.0);
        self.held = true;
    }

    pub fn alive(&self) -> bool {
        self.health > 0
    }

    pub fn camera(&self) -> Camera {
        let Player { yaw, pitch, .. } = self.player;
        Camera::new(self.player.eye(), yaw + self.punch.0, (pitch + self.punch.1).clamp(-1.55, 1.55))
    }

    // 弾の散る角度
    pub fn spread(&self) -> f32 {
        let spec = self.weapon.spec();
        // のぞかずに撃つスナイパーは当たらない
        let blind = if self.weapon == Weapon::Sniper && !self.scoped { 0.035 } else { 0.0 };
        spec.spread + blind + self.heat.min(12.0) * 0.0011 + self.player.pace() * spec.stray + if self.player.grounded() { 0.0 } else { 0.05 }
    }

    // 見えている大きさの倍率
    pub fn zoom(&self) -> f32 {
        if self.scoped && self.alive() { ZOOM } else { 1.0 }
    }

    // 武器を持ち替える
    fn take(&mut self, weapon: Weapon) {
        if weapon == self.weapon {
            return;
        }
        self.stock[self.weapon as usize] = (self.ammo, self.spare);
        (self.ammo, self.spare) = self.stock[weapon as usize];
        self.weapon = weapon;
        if weapon.gun() {
            self.gun = weapon;
        }
        let raise = weapon.spec().raise;
        (self.raise, self.wait) = (raise, raise);
        (self.reload, self.scoped, self.music, self.heat, self.bolt) = (0.0, false, false, 0.0, 0.0);
    }

    // ターンテーブルの声のために、引き金を引いている
    pub fn singing(&self) -> bool {
        self.alive() && self.weapon == Weapon::Turntable && self.held
    }

    // 動かして、この周で撃つ発数を返す
    pub fn step(&mut self, scene: &Scene, mut input: Input, seconds: f32, ready: bool) -> usize {
        if self.alive() {
            // ホイールは、手前でターンテーブル、奥で元の銃
            let wheel = if input.wheel > 0 { Some(Weapon::Turntable) } else { Some(self.gun).filter(|_| input.wheel < 0) };
            if let Some(weapon) = input.weapon.or(wheel) {
                self.take(weapon);
            }
            if self.weapon == Weapon::Sniper && input.aim && !self.aimed && self.reload <= 0.0 && self.raise <= 0.0 {
                self.scoped ^= true;
            }
            // ターンテーブルは、右ボタンを押している間だけ回す。左ボタンも押すとレコードを押さえ、マウスを左右に動かすとこする
            self.music = !ready && self.weapon == Weapon::Turntable && input.aim && self.raise <= 0.0;
            self.hand = self.music && input.fire;
            if self.hand {
                self.push -= input.turn * SCRATCH;
                (input.turn, input.look) = (0.0, 0.0);
            }
            // のぞいている間は、同じ手の動きで同じだけ画面が動く
            (input.turn, input.look) = (input.turn / self.zoom(), input.look / self.zoom());
            self.quiet = input.walk;
            self.fast = input.run && !input.walk && !input.fire && !input.aim && !self.scoped;
            let pace = if self.fast { Weapon::Turntable.spec().pace } else { self.weapon.spec().pace * if input.walk { 0.5 } else { 1.0 } };
            self.player.step(scene, input, pace, seconds);
        }
        self.aimed = input.aim;
        self.body.table = self.weapon == Weapon::Turntable;
        self.body.step(scene, &self.player, seconds);
        self.player.duck = self.body.duck();

        // 反動は、撃ち終わると戻る
        let back = libm::expf(-seconds * if self.wait > -0.05 { 2.4 } else { 7.5 });
        self.punch = (self.punch.0 * back, self.punch.1 * back);
        self.kick *= libm::expf(-seconds * 16.0);
        self.flash = (self.flash - seconds).max(0.0);
        self.wait -= seconds;
        self.flinch = (self.flinch - seconds).max(0.0);
        self.blind = (self.blind - seconds).max(0.0);
        self.raise = (self.raise - seconds).max(0.0);
        self.bolt = (self.bolt - seconds).max(0.0);
        if self.wait < -0.05 {
            self.heat = (self.heat - seconds * 14.0).max(0.0);
        }
        if !self.alive() {
            (self.music, self.hand) = (false, false);
            return 0;
        }

        let spec = self.weapon.spec();
        // ターンテーブルを回している間の左ボタンは、こするのに使う
        let fire = input.fire && !(self.weapon == Weapon::Turntable && input.aim);
        let pressed = fire && !self.held;
        self.held = fire;
        if self.reload > 0.0 {
            self.reload -= seconds;
            if self.reload <= 0.0 {
                let count = (spec.magazine - self.ammo).min(self.spare);
                (self.ammo, self.spare) = (self.ammo + count, self.spare - count);
            }
        } else if self.spare > 0 && self.ammo < spec.magazine && (input.reload || self.ammo == 0 && pressed) {
            (self.reload, self.scoped) = (spec.reload, false);
        }
        // 単発の銃は、引き金を引き直すたびに 1 発
        let limit = if spec.auto { usize::MAX } else { pressed as usize };
        let mut shots = 0;
        while fire && shots < limit && self.reload <= 0.0 && (self.ammo > 0 || spec.magazine == 0) && self.wait <= 0.0 {
            self.wait = self.wait.max(-seconds) + spec.interval;
            self.ammo = self.ammo.saturating_sub(1);
            shots += 1;
        }
        shots
    }

    // 1 発撃った反動。上へ跳ね、撃ち続けると左右に流れる。side と rise は -1〜1 のばらつき
    pub fn recoil(&mut self, side: f32, rise: f32) {
        let kick = self.weapon.spec().kick;
        let up = if self.heat < 9.0 { 0.0165 } else { 0.0085 };
        let drift = if self.heat < 4.0 { 0.0 } else { libm::sinf((self.heat - 4.0) * 0.55) * 0.0095 };
        self.punch.0 += (drift + side * 0.0025) * kick;
        let vertical = if self.weapon == Weapon::Rifle { kick * 1.12 } else { kick };
        self.punch.1 += (up + rise * 0.0015) * vertical;
        self.heat = (self.heat + 1.0).min(30.0);
        self.kick = 1.0;
        self.flash = FLASH;
        self.body.kick();
    }

    // 目から見た、胸の位置
    pub fn chest(&self) -> Vec3 {
        self.body.kneeling().map_or_else(|| self.player.foot() + v3(0.0, 1.25, 0.0), |(chest, _)| chest)
    }

    pub fn head(&self) -> Vec3 {
        self.body.kneeling().map_or_else(|| self.player.foot() + v3(0.0, 1.60, 0.0), |(_, head)| head)
    }

    // 胸と頭のほかに、角から出やすい所。両肩、両腰、両すね
    pub fn parts(&self) -> [Vec3; 6] {
        let right = Camera::new(Vec3::default(), self.player.yaw, 0.0).right;
        let (foot, chest) = (self.player.foot(), self.chest());
        // しゃがむと低くなる
        let low = ((chest.y - foot.y) / 1.25).min(1.0 - self.player.duck / 1.55);
        [(0.24, 1.38), (-0.24, 1.38), (0.16, 0.95), (-0.16, 0.95), (0.12, 0.45), (-0.12, 0.45)].map(|(side, up)| v3(chest.x, foot.y + up * low, chest.z) + right * side)
    }
}
