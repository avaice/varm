// BOT の判断。見えた敵を撃ち、陣営の目的に向かって歩く
use crate::actor::Actor;
use crate::app::Lang;
use crate::effects::Dice;
use crate::game::{ATTACK, Bomb, DEFUSE, Game, Phase, SITE_REACH, SIZE};
use crate::grenade::{self, SMOKE, Toss};
use crate::math::{Camera, Vec3, v3};
use crate::nav::sees;
use crate::player::{Input, SPEED};
use crate::radio::Say;
use crate::roster::{BEST, Traits, between};
use crate::scene::Scene;
use crate::tactics::{Job, Step};
use crate::weapon::Weapon;
use alloc::vec::Vec;
use core::f32::consts::{PI, TAU};

const KEEP: f32 = 3.0; // 見失った敵を覚えている秒数
const HEAD: f32 = 1.55; // 先に照準を置く、頭の高さ

// 味方と撃ち合っている敵へ、別の角度から向かう
struct Trade {
    enemy: Vec3,
    from: Option<Vec3>, // 敵が向いていそうな方にいる味方
    left: f32,
    spot: Option<Vec3>, // 撃つ場所
    why: Chase,
}

// 敵へ向かう理由
#[derive(Clone, Copy, PartialEq)]
pub enum Chase {
    Taunt,  // 挑発された
    Avenge, // 倒された味方の撃ち返し
    Pinch,  // 味方の撃ち合いを、別の角度から助ける
    Flash,  // 閃光に合わせて飛び出す
    Vanish, // 煙に巻いて、敵の向いていない方へ回る
    Pierce, // 煙を抜けて不意を突く
}

struct Enemy {
    index: usize,
    at: Vec3,
    seen: f32,  // 見え始めてからの秒数
    lost: f32,  // 見えなくなってからの秒数
    react: f32, // 撃ち始めるまでの秒数
    head: bool, // 頭を狙う
    part: Option<usize>, // 胸も頭も隠れていて、Actor::parts のこれだけが見えている
}

impl Enemy {
    // 狙う所
    fn mark(&self, other: &Actor) -> Vec3 {
        match self.part {
            Some(k) => other.parts()[k],
            None if self.head => other.head(),
            None => other.chest(),
        }
    }
}

// 守る場所と、そこから見張る所
#[derive(Clone, Copy)]
pub struct Post {
    pub at: Vec3,
    pub watch: Vec3,
}

// 味方に付いて守る
pub struct Escort {
    pub who: usize,
    pub left: f32,
    near: bool, // そばに着いた
    watch: Option<Vec3>,
}

impl Escort {
    pub fn new(who: usize, left: f32) -> Escort {
        Escort { who, left, near: false, watch: None }
    }
}

pub struct Brain {
    pub base: Traits,   // 生まれつき
    pub traits: Traits, // base に heat を加えた、今の値
    pub heat: f32,      // -1（落ち込み）〜1（かっとなっている）
    pub luck: f32,      // その日の好不調
    pub lang: Lang,     // チャットで使う言葉
    pub streak: i32,    // 続けて倒した数。倒されてばかりなら負
    pub out: Vec<(Say, Vec<(usize, Vec3)>)>, // 無線で言うこと
    dice: Dice,
    enemy: Option<Enemy>,
    look: f32,
    error: (f32, f32), // 狙いのずれ（ラジアン）
    burst: i32,        // 続けて撃つ残りの発数
    rest: f32,         // 次に撃ち始めるまでの秒数
    ammo: u32,
    strafe: f32,
    turn: f32,         // 横に動く向きを変えるまでの秒数
    path: Vec<Vec3>,
    next: usize,
    goal: Vec3,
    plan: f32, // 道を探し直すまでの秒数
    stuck: f32,  // 次の所に近づけていない秒数
    best: f32,   // 次の所に、一番近づいた距離
    caught: u32, // 続けて引っかかった回数
    tried: bool, // 前の周で、道のとおりに歩こうとした
    post: Option<(u32, Post)>, // 何のための持ち場か
    route: u32, // 道の選び方のくせ
    late: f32,  // 歩き出すまでの秒数
    seen: Vec<(usize, Vec3)>, // 今見えている敵
    steps: Option<(usize, Vec3)>, // 足音の聞こえた敵
    said: f32,  // 次に報告するまでの秒数
    sore: f32,  // 撃たれてからの動揺の残り（秒）
    noise: Option<(Vec3, f32)>, // 銃声のした所と、気にする残りの秒数
    trade: Option<Trade>,
    pub escort: Option<Escort>,
    stare: Option<Vec3>, // 気になって見ている所
    glance: f32,         // それを選び直すまでの秒数
    angle: Option<Vec3>, // 次に見えてくる、敵のいそうな所
    scan: f32,           // それを選び直すまでの秒数
    hold: f32,           // 向いた所を、見続ける残りの秒数
    emerge: Option<(Vec3, Vec3)>, // 聞こえた敵の所と、出てきそうな所
    trace: f32,          // それを探し直すまでの秒数
    avert: Option<(Vec3, f32)>, // 目をそらしている閃光と、残りの秒数
    sloppy: bool,        // 今は、止まらずに撃っている
    pierced: bool,       // 煙を抜けた
    feint: Option<bool>, // 置くふりをするか。一度だけ決める
    vanish: f32,         // 煙に巻いて、忍び足で動いている残りの秒数
    corner: usize, // 確認し終えた曲がり角
    pause: f32,
    step: Option<Job>,
    stop: usize, // 裏へ回る道の、次に向かう所
    behind: Option<usize>, // 守りで、攻められた場所の敵の背後へ回っている
    cover: Option<Vec3>, // 隠れに行く所
    hide: f32,     // 隠れている残りの秒数
    duck: f32,     // 次に隠れるか考えるまでの秒数
    swing: f32,    // 閃光に合わせて飛び出す残りの秒数
    tossing: f32,  // 次に投げ物を考えるまでの秒数
    alert: f32,    // 知らせを受けて動き出すまでの秒数
    moved: Option<usize>, // 寄っている場所
    moves: u32,    // 持ち場を変えた回数
    back: bool,    // 場所の中まで下がった
    trick: Option<bool>, // 解除するふりをするか。一度だけ決める
    bait: f32,     // ふりの後、顔を出す敵を待つ残りの秒数
    told: bool,    // 拾う、置く、解除するを言った
    roam: Option<(Vec3, f32)>, // TDM で、敵を探しに行く所と、諦めるまでの秒数
    wanted: Want,  // 最後に決めた動き
    gloat: Option<Gloat>,
}

// 倒した敵の死体を煽る
#[derive(Clone, Copy)]
struct Gloat {
    who: usize, // 倒した敵
    spin: bool, // 上でターンテーブルを回す。false なら撃つ
    wait: f32,  // 倒れ切るのを待つ残りの秒数
    left: f32,  // 始められないまま、諦めるまでの秒数
    play: f32,  // 回す残りの秒数
    shots: u32, // 撃つ残りの数
}

const SING: f32 = 2.0; // 回し終える前の、この秒数は声を入れる

// 角度の差を -π〜π にする
fn wrap(v: f32) -> f32 {
    let v = libm::fmodf(v + PI, TAU);
    if v < 0.0 { v + PI } else { v - PI }
}

fn angles(from: Vec3, to: Vec3) -> (f32, f32) {
    let d = to - from;
    (libm::atan2f(d.x, d.z), libm::atan2f(d.y, libm::sqrtf(d.x * d.x + d.z * d.z)))
}

pub fn flat(v: Vec3) -> f32 {
    libm::sqrtf(v.x * v.x + v.z * v.z)
}

#[derive(Clone, Copy)]
enum Want {
    Stay,
    Go(Vec3),
    Guard(Post),
    Act,
}

impl Brain {
    pub fn new(seed: u32, traits: Traits, lang: Lang) -> Brain {
        Brain {
            base: traits,
            traits,
            heat: 0.0,
            luck: 0.0,
            lang,
            streak: 0,
            out: Vec::new(),
            dice: Dice(seed.wrapping_mul(2_654_435_761) | 1),
            enemy: None,
            look: 0.0,
            error: (0.0, 0.0),
            burst: 0,
            rest: 0.0,
            ammo: 0,
            strafe: 0.0,
            turn: 0.0,
            path: Vec::new(),
            next: 0,
            goal: Vec3::default(),
            plan: 0.0,
            stuck: 0.0,
            best: f32::MAX,
            caught: 0,
            tried: false,
            post: None,
            route: 1,
            late: 0.0,
            seen: Vec::new(),
            steps: None,
            said: 0.0,
            sore: 0.0,
            noise: None,
            trade: None,
            escort: None,
            stare: None,
            glance: 0.0,
            angle: None,
            scan: 0.0,
            hold: 0.0,
            emerge: None,
            trace: 0.0,
            avert: None,
            sloppy: false,
            pierced: false,
            feint: None,
            vanish: 0.0,
            corner: 0,
            pause: 0.0,
            step: None,
            stop: 0,
            behind: None,
            cover: None,
            hide: 0.0,
            duck: 0.0,
            swing: 0.0,
            tossing: 0.0,
            alert: 0.0,
            moved: None,
            moves: 0,
            back: false,
            trick: None,
            bait: 0.0,
            told: false,
            roam: None,
            wanted: Want::Stay,
            gloat: None,
        }
    }

    pub fn reset(&mut self) {
        let dice = Dice(self.dice.next() | 1);
        let route = self.dice.next() % 5 + 1;
        *self = Brain { dice, route, heat: self.heat * 0.75, luck: self.luck, streak: self.streak, ..Brain::new(1, self.base, self.lang) };
        self.stir(0.0);
    }

    // 死体を煽って、気分が良くなる。かっとなるほどには上がらない
    pub fn gloated(&mut self) {
        let before = self.heat;
        self.stir(0.03);
        self.heat = self.heat.min(before.max(BEST));
        self.traits = self.base.heated(self.heat, self.luck);
    }

    // 気持ちが動く。冷静な人ほど動かない
    pub fn stir(&mut self, by: f32) {
        self.heat = (self.heat + by * between(1.6, 0.5, self.base.calm)).clamp(-1.0, 1.0);
        self.traits = self.base.heated(self.heat, self.luck);
    }

    // 落ち着く。part は平静に戻る割合
    pub fn soothe(&mut self, part: f32) {
        self.heat *= 1.0 - part;
        self.stir(0.0);
    }

    // 倒された。倒せないまま続くほど、落ち込む
    pub fn fell(&mut self) {
        self.streak = self.streak.min(0) - 1;
        self.gloat = None;
        self.stir(-0.06 - 0.06 * self.streak.unsigned_abs().min(4) as f32);
    }

    // 敵の挑発を聞いた
    pub fn taunted(&mut self, at: Vec3, far: f32) {
        self.stir(0.15);
        if self.enemy.is_none() {
            self.noise = Some((at, 2.0));
        }
        if far < 60.0 && self.chance(self.traits.drive * between(0.9, 0.4, self.traits.judge)) {
            self.trade = Some(Trade { enemy: at, from: None, left: 12.0, spot: None, why: Chase::Taunt });
        }
    }

    fn chance(&mut self, part: f32) -> bool {
        self.dice.part() < part
    }

    // 見せ場の動きは、味方が合わせられるように必ず言う
    fn call(&mut self, say: Say) {
        self.out.push((say, Vec::new()));
    }

    // 無線で言う。無口な人は、言わないことがある
    fn tell(&mut self, say: Say) {
        if self.chance(between(0.25, 1.0, self.traits.talk)) {
            self.out.push((say, Vec::new()));
        }
    }

    // 撃たれた。撃った相手の方を見る
    pub fn hurt(&mut self, from: Vec3, index: usize) {
        self.sore = 2.5;
        if self.enemy.as_ref().is_none_or(|enemy| enemy.lost > 0.4) {
            let react = between(0.62, 0.14, self.traits.react) + self.dice.part() * 0.15;
            self.enemy = Some(Enemy { index, at: from, seen: 0.0, lost: 0.5, react, head: false, part: None });
        }
    }

    // 敵を倒した。口の悪い人や熱くなった人は、死体を煽る
    pub fn mock(&mut self, who: usize) {
        let mouth = (1.0 - self.base.calm) * 0.55 + (1.0 - self.base.team) * 0.45 + self.heat.max(0.0) * 0.45;
        if self.chance(((mouth - 0.45) * 1.2).clamp(0.0, 0.6)) {
            let spin = self.chance(0.4);
            let (wait, play, shots) = (0.8 + self.dice.part() * 0.6, 5.0 + self.dice.part() * 4.0, 3 + self.dice.below(5) as u32);
            self.gloat = Some(Gloat { who, spin, wait, left: 25.0, play, shots });
        }
    }

    // 煽るか。爆弾ですることがあれば、やめる。ほかの敵が見えている間は、後回しにする
    fn gloating(&mut self, me: usize, game: &Game, seconds: f32) -> Option<Gloat> {
        let gloat = self.gloat.as_mut()?;
        (gloat.wait, gloat.left) = (gloat.wait - seconds, gloat.left - seconds);
        let actor = &game.actors[me];
        let corpse = &game.actors[gloat.who];
        let far = flat(corpse.player.at - actor.player.at);
        let threat = !self.seen.is_empty() || self.enemy.as_ref().is_some_and(|enemy| game.actors[enemy.index].alive() && enemy.lost < 3.0);
        let duty = game.phase == Phase::Ready || game.bomb == Bomb::Held(me) || matches!(game.bomb, Bomb::Planted { .. }) && game.side(actor.team) != ATTACK;
        let done = if gloat.spin { gloat.play <= 0.0 } else { gloat.shots == 0 };
        if duty || done || far > 30.0 || corpse.alive() || gloat.left <= 0.0 {
            self.gloat = None;
            return None;
        }
        // ほかの敵がいる間は、後回し
        (!threat).then_some(*gloat)
    }

    // 敵を倒した。守っているなら、場所を変えて待ち直す
    pub fn scored(&mut self, game_area: Say, defending: bool, last: bool) {
        self.streak = self.streak.max(0) + 1;
        self.stir(0.08 + 0.05 * self.streak.min(4) as f32);
        // 熱くなると、報告より先に挑発する
        let part = (self.heat - 0.25).max(0.0) * 0.5 * between(0.4, 1.0, self.traits.talk);
        if self.chance(part) {
            self.out.push((Say::Taunt, Vec::new()));
        } else {
            self.tell(game_area);
        }
        if self.seen.len() < 2 && (last || self.chance(self.traits.craft * 0.8)) {
            self.moves += 1; // 1 人なら、撃った場所に留まらない
        }
        if defending && self.seen.len() < 2 && self.chance(between(0.1, 0.9, self.traits.judge) * between(1.0, 0.4, self.traits.drive)) {
            self.fall_back();
        }
    }

    fn fall_back(&mut self) {
        (self.back, self.moves) = (true, self.moves + 1);
        // 敵のいた方を見たまま下がる
        if let Some(enemy) = self.enemy.take() {
            self.noise = Some((enemy.at, 2.5));
        }
        self.tell(Say::Back);
    }

    // 近くの味方が倒された。倒した敵の所へ、すぐ撃ち返しに行く
    pub fn avenge(&mut self, enemy: Vec3, from: Vec3) {
        if self.chance(between(0.0, 1.2, self.traits.team)) {
            self.trade = Some(Trade { enemy, from: Some(from), left: 5.5, spot: None, why: Chase::Avenge });
        }
    }

    // 味方が敵を見つけた。手が空いていれば、別の角度から挟みに行く
    pub fn pinch(&mut self, enemy: Vec3, from: Vec3) {
        if self.trade.is_none() && self.enemy.is_none() && self.escort.is_none() && self.chance(between(0.0, 0.9, self.traits.team)) {
            self.trade = Some(Trade { enemy, from: Some(from), left: 5.0, spot: None, why: Chase::Pinch });
        }
    }

    pub fn hear(&mut self, at: Vec3, far: f32) {
        if far < between(12.0, 40.0, self.traits.sense) && self.enemy.is_none() {
            self.noise = Some((at, 1.6));
        }
    }

    // 敵の足音を聞いた。だいたいの場所が分かる
    pub fn tread(&mut self, index: usize, at: Vec3, far: f32) {
        if far > between(9.0, 17.0, self.traits.sense) || self.enemy.is_some() {
            return;
        }
        let near = at + v3(self.dice.side(), 0.0, self.dice.side()) * (far * 0.15);
        if self.noise.is_none() {
            self.noise = Some((near, 1.4));
        }
        self.steps = Some((index, near));
    }

    pub fn fights(&self) -> bool {
        self.enemy.as_ref().is_some_and(|enemy| enemy.lost < 0.6)
    }

    // 追い込まれたときの乱れ。0 で平静
    fn stress(&self, me: usize, game: &Game) -> f32 {
        let team = game.actors[me].team;
        let alone = game.actors.iter().filter(|a| a.team == team && a.alive()).count() == 1;
        let weak = game.actors[me].health < 40;
        (1.0 - self.traits.calm) * ((self.sore > 0.0) as u32 as f32 * 0.9 + alone as u32 as f32 * 0.6 + weak as u32 as f32 * 0.4)
    }

    pub fn think(&mut self, me: usize, game: &Game, scene: &Scene, seconds: f32) -> Input {
        let actor = &game.actors[me];
        let eye = actor.player.eye();
        let stress = self.stress(me, game);
        self.sore -= seconds;
        self.noise.iter_mut().for_each(|(_, left)| *left -= seconds);
        self.noise.take_if(|(_, left)| *left <= 0.0);
        self.trade.iter_mut().for_each(|trade| trade.left -= seconds);
        self.trade.take_if(|trade| trade.left <= 0.0);
        self.escort.iter_mut().for_each(|escort| escort.left -= seconds);
        self.escort.take_if(|escort| escort.left <= 0.0 || !game.actors[escort.who].alive());
        self.vanish -= seconds;
        self.soothe(seconds / 70.0);
        self.watch(me, game, scene, seconds, stress);
        self.report(me, game, seconds);

        let mut input = Input::default();
        let plant = game.tactics.planter == Some(me) && game.bomb == Bomb::Held(me);
        let gloat = if plant { None } else { self.gloating(me, game, seconds) };
        // 煽るときは、回すなら死体の上まで、撃つなら死体が見える近くまで行く
        let ready = |gloat: &Gloat, at: Vec3| if gloat.spin { flat(at - actor.player.at) < 0.9 } else { flat(at - actor.player.at) < 12.0 && sees(scene, eye, at + v3(0.0, 0.2, 0.0)) };
        let over = gloat.map(|gloat| (gloat, game.actors[gloat.who].player.at)).filter(|(gloat, at)| gloat.wait <= 0.0 && ready(gloat, *at));
        let want = if game.phase == Phase::Ready {
            Want::Stay
        } else if plant {
            // サイトに入ったら味方を待たず、フェイクもせずに置く。
            self.feint = Some(false);
            self.bait = 0.0;
            if game.in_site(actor.player.at).is_some() {
                self.once(Say::Plant);
                Want::Act
            } else {
                Want::Go(game.spots[game.tactics.site])
            }
        } else if let Some(gloat) = gloat {
            let at = game.actors[gloat.who].player.at;
            if over.is_none() && !ready(&gloat, at) { Want::Go(at) } else { Want::Stay }
        } else {
            self.want(me, game, scene, seconds)
        };
        self.wanted = want;
        let acting = matches!(want, Want::Act);
        let seeing = self.enemy.as_ref().is_some_and(|enemy| enemy.lost == 0.0);
        let fighting = seeing && !acting;

        // 動く向き
        let mut way = Vec3::default();
        let mut gaze = None;
        self.late -= seconds;
        match want {
            Want::Act => input.act = true,
            Want::Stay => {}
            Want::Go(to) => (way, gaze) = self.walk(game, actor, to, seconds),
            Want::Guard(post) => {
                if flat(post.at - actor.player.at) > 0.5 {
                    (way, gaze) = self.walk(game, actor, post.at, seconds);
                } else {
                    gaze = Some(post.watch);
                }
            }
        }
        let wary = self.enemy.as_ref().is_some_and(|enemy| enemy.lost < between(KEEP, 0.4, self.traits.drive));
        let pressed = self.pressed(me, game);
        let path = way;
        self.hide -= seconds;
        self.duck -= seconds;
        self.swing -= seconds;
        if seeing && !acting {
            self.shelter(me, game, scene);
        }
        if let Some(cover) = self.cover.filter(|_| self.hide > 0.0 && !acting) {
            way = if flat(cover - actor.player.at) > 0.4 { self.walk(game, actor, cover, seconds).0 } else { Vec3::default() };
        } else if fighting {
            let go = way;
            way = self.dodge(actor, scene, seconds);
            // 時間がなければ、撃ち合いながらでも進む
            let far = self.enemy.as_ref().map_or(0.0, |enemy| flat(enemy.at - actor.player.at));
            if pressed && far > 25.0 {
                way = go;
            } else if pressed && far > 6.0 && way.length() > 0.1 {
                way = (go + way * 0.5).unit();
            }
        } else if self.swing > 0.0 && self.late <= 0.0 {
            // 閃光が開いたら、待たずに出る
        } else if wary && !pressed || self.late > 0.0 {
            way = Vec3::default(); // 見失った所に銃を向けて、出てくるのを待つ
        }

        // 止まるときは、味方と重ならないように離れる
        if way.length() < 0.1 && !acting && game.phase == Phase::Fight {
            way = self.spread(me, game, scene);
        }

        // 歩きながら壁の向こうを気にすると、目線が行き来するので、見通せる所だけを見る
        self.glance -= seconds;
        if self.glance <= 0.0 {
            self.glance = 0.4;
            let walking = way.length() > 0.1;
            let covering = self.escort.as_ref().is_some_and(|escort| escort.near);
            let spot = self.noise.map(|(at, _)| at).or(game.rumor(me, eye)).filter(|_| !covering);
            self.stare = spot.filter(|at| !walking || sees(scene, eye, *at + v3(0.0, 1.2, 0.0)));
        }
        self.scan -= seconds;
        self.trace -= seconds;
        self.hold -= seconds;
        if self.scan <= 0.0 && !fighting {
            self.scan = 0.16;
            let walking = way.length() > 0.1;
            // 向いたばかりの所は、見えているうちは見続ける
            let keep = self.hold > 0.0 && self.angle.is_some_and(|at| sees(scene, eye, at + v3(0.0, HEAD, 0.0)));
            if !keep {
                let ahead = if walking { Some(way) } else { gaze.map(|at| at - eye) };
                let old = self.angle;
                self.angle = ahead.filter(|_| self.traits.craft > 0.1).and_then(|way| self.clear(me, game, scene, eye, way, walking));
                let turned = |at: Vec3, old: Vec3| v3(at.x - eye.x, 0.0, at.z - eye.z).unit().dot(v3(old.x - eye.x, 0.0, old.z - eye.z).unit()) < 0.97;
                if self.angle.is_some_and(|at| old.is_none_or(|old| turned(at, old))) {
                    self.hold = if walking { 0.7 } else { 1.6 };
                }
            }
            self.emerge(me, game, scene, eye);
        }
        self.flinch(me, game, scene, eye, seconds);

        // 見る向き
        let (mut yaw, mut pitch) = (actor.player.yaw, 0.0);
        let mut quick = 5.0;
        if let Some(enemy) = self.enemy.as_mut().filter(|enemy| enemy.lost < KEEP) {
            (yaw, pitch) = angles(eye, enemy.at);
            if enemy.lost == 0.0 {
                enemy.seen += seconds;
                quick = between(10.0, 14.0, self.traits.react);
                // 狙いのずれは、見ているうちに小さくなる
                let settle = libm::expf(-seconds * between(2.2, 4.2, self.traits.aim));
                let far = (enemy.at - eye).length().max(1.0);
                let rest = (0.006 + 0.05 / far) * between(1.7, 0.65, self.traits.aim) * (1.0 + stress);
                let drift = (self.dice.side() * rest, self.dice.side() * rest);
                self.error = (self.error.0 * settle + drift.0 * (1.0 - settle) * 4.0, self.error.1 * settle + drift.1 * (1.0 - settle) * 4.0);
                yaw += self.error.0;
                pitch += self.error.1;
                // 反動を、だいたい打ち消す
                let hold = between(0.15, 1.0, self.traits.recoil);
                yaw -= actor.punch.0 * hold;
                pitch -= actor.punch.1 * hold;
            }
        } else if let Some(at) = self.emerge.map(|(_, at)| at).or(self.stare).or(self.angle).or(gaze) {
            // 慣れない人は、足元に照準が下がる
            let craft = self.traits.craft;
            (yaw, pitch) = angles(eye, at + v3(0.0, between(0.75, HEAD, (craft * 1.6).min(1.0)), 0.0));
            quick = between(3.5, 9.0, craft);
            pitch = pitch.clamp(-0.35, 0.35);
        }
        // 煽る死体を見下ろす
        if let Some((gloat, at)) = over {
            let down = angles(eye, at + v3(0.0, 0.15, 0.0));
            (yaw, pitch, quick) = (if gloat.spin && flat(at - eye) < 0.3 { actor.player.yaw } else { down.0 }, if gloat.spin { -0.75 } else { down.1 }, 6.0);
        }
        // 煙の向こうへ撃つ。見失ってすぐか、煙の中で解除されているとき
        let veil = self.veil(me, game, scene);
        if let Some(at) = veil {
            (yaw, pitch) = angles(eye, at);
            (yaw, pitch) = (yaw - actor.punch.0 * 0.6, pitch - actor.punch.1 * 0.6);
            quick = 9.0;
        }
        if let Some((from, _)) = self.avert {

            (yaw, pitch, quick) = (angles(from, eye).0, 0.0, 14.0);
        }
        // 撃たれた直後は、慌てて振り向く
        let top = between(8.5, 14.0, self.traits.react) * if self.sore > 0.0 { 1.25 } else { 1.0 };
        let follow = |gap: f32, quick: f32| (gap * quick).clamp(-top, top) * seconds;
        let gap = (wrap(yaw - actor.player.yaw), pitch - actor.player.pitch);
        input.turn = follow(gap.0, quick).clamp(-gap.0.abs(), gap.0.abs());
        input.look = follow(gap.1, quick).clamp(-gap.1.abs(), gap.1.abs());

        // 撃つ
        self.rest -= seconds;
        if fighting {
            let enemy = self.enemy.as_ref().unwrap();
            let far = (enemy.at - eye).length();
            if enemy.seen > enemy.react && self.rest <= 0.0 && actor.reload <= 0.0 {
                if self.burst <= 0 {
                    self.burst = if far > 20.0 { 2 + self.dice.below(3 + ((0.5 - self.traits.craft).max(0.0) * 16.0) as usize) as i32 } else if far > 9.0 { 4 + self.dice.below(4) as i32 } else { 9 + self.dice.below(6) as i32 };
                    self.ammo = actor.ammo;
                }
                let close = gap.0.abs() < 0.03 + 0.30 / far && gap.1.abs() < 0.03 + 0.45 / far;
                input.fire = close && !game.blocked(me, eye, enemy.at);
                if self.ammo as i32 - actor.ammo as i32 >= self.burst {
                    (self.burst, input.fire) = (0, false);
                    self.rest = 0.18 + self.dice.part() * 0.25;
                }
            }
        } else if let Some(at) = veil {
            // 少しずつ散らして、短く区切って撃つ
            if self.burst <= 0 {
                (self.burst, self.ammo) = (4 + self.dice.below(4) as i32, actor.ammo);
            }
            input.fire = self.rest <= 0.0 && actor.reload <= 0.0 && gap.0.abs() < 0.08 && gap.1.abs() < 0.10 && !game.blocked(me, eye, at);
            if self.ammo as i32 - actor.ammo as i32 >= self.burst {
                (self.burst, input.fire) = (0, false);
                self.rest = 0.25 + self.dice.part() * 0.35;
            }
        } else if let Some((gloat, _)) = over {
            self.burst = 0;
            if gloat.spin {
                // 曲を流して、終わり際に声を入れる
                if actor.weapon != Weapon::Turntable {
                    input.weapon = Some(Weapon::Turntable);
                }
                let singing = gloat.play < SING;
                input.aim = !singing;
                input.fire = singing && self.rest <= 0.0;
                if input.fire {
                    self.rest = 0.45 + self.dice.part() * 0.4;
                }
                if actor.music || singing {
                    self.gloat.iter_mut().for_each(|gloat| gloat.play -= seconds);
                }
            } else {
                input.fire = self.rest <= 0.0 && actor.reload <= 0.0 && actor.ammo > 0 && gap.0.abs() < 0.05 && gap.1.abs() < 0.08;
                if input.fire {
                    self.rest = 0.15 + self.dice.part() * 0.3;
                    self.gloat.iter_mut().for_each(|gloat| gloat.shots -= 1);
                }
            }
        } else {
            self.burst = 0;
        }
        input.reload = actor.ammo == 0 || !seeing && actor.ammo < if self.traits.craft < 0.3 { 24 } else { 12 } && (!wary || self.traits.craft < 0.2);

        if self.sneaks(me, game) {
            way = way * 0.5;
        }
        if !seeing && !acting && gloat.is_none() {
            input.toss = self.toss(me, game, scene, seconds);
        }
        // 煽り終えたら、銃に持ち替える
        if actor.weapon == Weapon::Turntable {
            input.reload = false;
            if gloat.is_none() {
                input.wheel = -1;
            }
        }
        self.tried = path.length() > 0.1 && way.dot(path) > 0.3;
        if !self.tried {
            (self.stuck, self.best) = (0.0, f32::MAX);
        }
        let local = Camera::new(Vec3::default(), actor.player.yaw, 0.0);
        (input.forward, input.side) = (way.dot(local.forward), way.dot(local.right));
        input
    }

    // 敵が一番出てきそうな方向。進むと見えてくる角を重く、もう見えている所を軽くみる
    fn clear(&mut self, me: usize, game: &Game, scene: &Scene, eye: Vec3, way: Vec3, walking: bool) -> Option<Vec3> {
        const WIDE: f32 = 0.97; // まとめて見張れる向きの差（余弦、約 14 度）
        let high = v3(0.0, HEAD, 0.0);
        let way = v3(way.x, 0.0, way.z).unit();
        let next = eye + way * if walking && scene.trace(eye, way, 1.4).is_none() { 1.3 } else { 0.0 };
        let team = game.actors[me].team;
        let craft = self.traits.craft;
        let front = |p: &Vec3| {
            let to = *p - eye;
            let far = flat(to);
            (3.0..34.0).contains(&far) && (to.x * way.x + to.z * way.z) > far * if walking { 0.3 } else { 0.6 }
        };
        let enemy = 1 - game.side(team);
        // 自分や味方が見たばかりの所は、後回しにする。歩いているときは、確かめ終えた角へ戻らない
        let least = if walking { 0.3 } else { 0.6 };
        let fresh = |p: Vec3| game.sweep.near(p).map_or(1.0, |k| least + (1.0 - least) * (game.sweep.stale(team, enemy, k) / 6.0).min(1.0));
        let places: Vec<Vec3> = game.tactics.lurks[1 - game.side(team)].iter().copied().filter(front).collect();
        // 前に撃ち合った所は、必ず確かめる
        let known = game.minds[team].haunts.iter().copied().filter(|p| craft > 0.5 && front(p)).map(|p| (p, 2.5 * fresh(p)));
        let mut ideas: Vec<(Vec3, f32)> = known.collect();
        if !places.is_empty() {
            ideas.extend((0..4 + (craft * 20.0) as usize).map(|_| places[self.dice.below(places.len())]).map(|p| (p, fresh(p))));
        }
        // しばらく味方の誰も見ていない所。横や後ろでも、回り込まれているかもしれない
        let open: Vec<(Vec3, f32)> = game.sweep.points.iter().enumerate().filter_map(|(k, p)| {
            let (far, stale) = (flat(*p - eye), game.sweep.stale(team, enemy, k));
            ((4.0..30.0).contains(&far) && (p.y - eye.y).abs() < 4.0 && stale > 2.5).then(|| (*p, ((stale - 2.0) / 4.0).min(1.0)))
        }).collect();
        if !open.is_empty() {
            let worry = between(1.2, 2.4, craft) * if walking { 0.8 } else { 1.0 };
            ideas.extend((0..3 + (craft * 8.0) as usize).map(|_| open[self.dice.below(open.len())]).map(|(p, part)| (p, part * worry)));
        }
        let mut seen: Vec<(Vec3, Vec3, f32)> = Vec::new();
        for (p, weight) in ideas {
            let now = game.sees(scene, eye, p + high);
            if now || walking && sees(scene, next, p + high) {
                let to = p - eye;
                seen.push((p, v3(to.x, 0.0, to.z).unit(), weight * if now { 1.0 } else { 3.0 } / (1.0 + flat(to) / 18.0)));
            }
        }
        // 今見ている向きを優先して、照準が行き来しないようにする
        let old = self.angle.map(|at| v3(at.x - eye.x, 0.0, at.z - eye.z).unit());
        let total = |dir: Vec3| seen.iter().filter(|(_, other, _)| other.dot(dir) > WIDE).map(|(_, _, weight)| weight).sum::<f32>() * if old.is_some_and(|old| old.dot(dir) > WIDE) { 2.0 } else { 1.0 };
        // 気にするほどでもない所は見ない。後ろを向くのは、より気になるときだけ
        let worth = |dir: &Vec3, score: f32| score > 0.4 + 0.4 * (-dir.dot(way)).max(0.0);
        seen.iter().map(|(p, dir, _)| (*p, *dir, total(*dir))).filter(|(_, dir, score)| worth(dir, *score)).max_by(|a, b| a.2.total_cmp(&b.2)).map(|(p, ..)| p)
    }

    // 音や報告のあった敵が、出てきそうな所を探す
    fn emerge(&mut self, me: usize, game: &Game, scene: &Scene, eye: Vec3) {
        let source = self.noise.map(|(at, _)| at).or(game.rumor(me, eye)).filter(|at| self.traits.craft > 0.45 && flat(*at - eye) < 24.0);
        let Some(source) = source else {
            self.emerge = None;
            return;
        };
        if self.emerge.is_some_and(|(old, _)| flat(source - old) < 2.0) || self.trace > 0.0 || !game.may_plan() {
            return;
        }
        self.trace = 1.0;
        let high = v3(0.0, HEAD, 0.0);
        let path = game.nav.path(source, game.actors[me].player.at, 0).unwrap_or_default();
        self.emerge = path.windows(2).flat_map(|pair| {
            let count = (flat(pair[1] - pair[0]) / 0.8) as usize + 1;
            (0..count).map(move |i| pair[0] + (pair[1] - pair[0]) * (i as f32 / count as f32))
        }).take(40).find(|p| sees(scene, eye, *p + high)).map(|at| (source, at)).filter(|(_, at)| flat(*at - eye) > 1.5);
    }

    // 敵の閃光が見えたら、開く前に目をそらす
    fn flinch(&mut self, me: usize, game: &Game, scene: &Scene, eye: Vec3, seconds: f32) {
        if let Some((_, left)) = &mut self.avert {
            *left -= seconds;
            if *left <= 0.0 {
                self.avert = None;
            }
            return;
        }
        let team = game.actors[me].team;
        let Some(flash) = game.grenades.iter().find(|one| one.kind == Toss::Flash && one.team != team && one.age > grenade::FUSE * 0.6 && (one.at - eye).length() < 22.0) else { return };
        // 1 秒あたりの気づきやすさ
        if self.chance(self.traits.craft * self.traits.craft * 5.0 * seconds) && sees(scene, eye, flash.at) {
            self.avert = Some((flash.at, grenade::FUSE - flash.age + 0.08));
        }
    }

    // 煙の向こうの、撃ち込む所
    fn veil(&self, me: usize, game: &Game, scene: &Scene) -> Option<Vec3> {
        let actor = &game.actors[me];
        if game.smokes.is_empty() || actor.ammo < 6 || actor.blind > 0.3 || game.phase != Phase::Fight {
            return None;
        }
        let lost = self.enemy.as_ref().filter(|enemy| enemy.lost > 0.0 && enemy.lost < between(0.5, 1.6, self.traits.drive)).map(|enemy| enemy.at);
        let defusing = match game.bomb {
            Bomb::Planted { at, .. } if game.side(actor.team) == ATTACK => Some(at + v3(0.0, 0.9, 0.0)).filter(|_| game.defusing() > between(1.6, 0.6, self.traits.judge)),
            _ => None,
        };
        // 煙の中で置いていそうなら、決め撃ちする
        let planting = match game.bomb {
            Bomb::Held(_) if game.side(actor.team) != ATTACK && game.planting() > between(2.4, 0.6, self.traits.craft) => game.spots.iter().copied().find(|spot| flat(*spot - actor.player.at) < 26.0 && game.cloaked(*spot)).map(|spot| spot + v3(0.0, 0.9, 0.0)),
            _ => None,
        };
        let eye = actor.player.eye();
        let at = defusing.or(planting).or(lost)?;
        (self.enemy.as_ref().is_none_or(|enemy| enemy.lost > 0.0) && game.smokes.iter().any(|smoke| smoke.hides(eye, at)) && sees(scene, eye, at)).then_some(at)
    }

    // 弾倉を替えるときや、体力が減ったときに、敵から見えない近くの所へ引く
    fn shelter(&mut self, me: usize, game: &Game, scene: &Scene) {
        let actor = &game.actors[me];
        let Some(enemy) = self.enemy.as_ref() else { return };
        let (at, from) = (actor.player.at, game.actors[enemy.index].player.eye());
        let weak = self.sore > 2.2 && actor.health < 55 || actor.blind > 0.4;
        // 2 人以上に見られたら、1 人とだけ撃ち合える所へずれる
        let many = self.seen.len() > 1 && self.traits.craft > 0.45 && !self.pressed(me, game);
        if self.duck > 0.0 || flat(enemy.at - at) < 5.0 || actor.reload <= 0.0 && !weak && !many {
            return;
        }
        self.duck = 2.5;
        if !self.chance(between(0.15, 0.95, self.traits.judge)) {
            return;
        }
        let alone = many && !weak && actor.reload <= 0.0;
        let mut near: Vec<(f32, Vec3)> = game.nav.nodes.iter().map(|node| (flat(node.at - at), node.at)).filter(|(far, p)| (0.7..if alone { 2.4 } else { 5.0 }).contains(far) && (p.y - at.y).abs() < 0.8).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        // 全部は重いので、間を空けて調べる
        let step = near.len() / 24 + 1;
        let mut spots = near.into_iter().step_by(step).map(|(_, p)| p);
        let open = |from: Vec3, p: Vec3| sees(scene, from, p + v3(0.0, 1.5, 0.0));
        self.cover = if alone {
            spots.find(|p| self.seen.iter().filter(|(i, _)| open(game.actors[*i].player.eye(), *p)).count() == 1)
        } else {
            spots.find(|p| !open(from, *p))
        };
        if self.cover.is_some() {
            self.hide = actor.reload.max(0.9) + self.dice.part() * 0.8;
        }
    }

    // 味方の閃光に合わせて飛び出す。left は開くまでの秒数
    pub fn follow(&mut self, to: Vec3, left: f32) {
        if self.escort.is_none() && self.enemy.as_ref().is_none_or(|enemy| enemy.lost > 0.2) && self.chance(between(0.3, 1.2, self.traits.team)) {
            (self.late, self.swing) = (left + 0.1, left + 2.6);
            self.trade = Some(Trade { enemy: to, from: None, left: left + 2.6, spot: None, why: Chase::Flash });
        }
    }

    // すぐそばの味方から離れる向き。両方が動かないように、番号の小さい方が動く
    fn spread(&self, me: usize, game: &Game, scene: &Scene) -> Vec3 {
        let actor = &game.actors[me];
        let gap = |other: &Actor| actor.player.at - other.player.at;
        let Some(other) = game.actors[me + 1..].iter().find(|other| other.team == actor.team && other.alive() && flat(gap(other)) < 1.0 && gap(other).y.abs() < 1.0) else { return Vec3::default() };
        let away = v3(gap(other).x, 0.0, gap(other).z).unit();
        let side = v3(away.z, 0.0, -away.x);
        let free = |way: &Vec3| scene.trace(actor.chest(), *way, 0.7).is_none() && scene.trace(actor.chest() + *way * 0.6, v3(0.0, -1.0, 0.0), 1.8).is_some();
        [away, side, -side].into_iter().find(free).map_or(Vec3::default(), |way| way * 0.5)
    }

    // 止まっていると、解除や設置に間に合わなくなるか
    fn pressed(&self, me: usize, game: &Game) -> bool {
        let actor = &game.actors[me];
        // 道は曲がっているので、まっすぐの 1.4 倍とみる
        let trip = |to: Vec3| flat(to - actor.player.at) * 1.4 / SPEED;
        match game.bomb {
            // 取り返しに入ったら、もう様子を見ない
            Bomb::Planted { at, left } => game.side(actor.team) != ATTACK && (game.tactics.retake || left < DEFUSE + 5.0 + trip(at)),
            // 煙が効いているうちに、強引に置きに行く
            Bomb::Held(i) if i == me && self.traits.craft > 0.4 && game.cloaked(game.spots[game.tactics.site]) => true,
            Bomb::Held(_) | Bomb::Dropped(_) => game.side(actor.team) == ATTACK && game.time < 9.0 + trip(game.spots[game.tactics.site]),
            _ => false,
        }
    }

    // 1 人で残り、急ぐ理由もないか
    fn alone(&self, me: usize, game: &Game) -> bool {
        let team = game.actors[me].team;
        let left = |team: usize| game.left(team);
        let hurry = match game.bomb {
            // 遠い間は走る
            Bomb::Planted { at, left } => game.side(team) != ATTACK && (left < 20.0 || flat(at - game.actors[me].player.at) > 22.0),
            _ => game.side(team) == ATTACK && game.time < 35.0,
        };
        left(team) == 1 && left(1 - team) > 1 && !hurry
    }

    // 気づかれないように、足音を立てずに歩くか
    fn sneaks(&self, me: usize, game: &Game) -> bool {
        let actor = &game.actors[me];
        if self.vanish > 0.0 && self.enemy.is_none() {
            return true;
        }
        // 1 人で残ったら、どちらの側でも忍び足で 1 人ずつ狙う
        if self.enemy.is_none() && self.alone(me, game) {
            return self.traits.judge > 0.35;
        }
        if self.enemy.is_some() || self.trade.is_some() || self.traits.judge < 0.4 || game.side(actor.team) != ATTACK || game.deathmatch() {
            return false;
        }
        // 引きつけ役は、わざと音を立てる
        match game.tactics.job(me % SIZE) {
            Job::Hold { site, lane } => !game.tactics.loud(me % SIZE) && flat(game.tactics.gates[site][lane].slots[0] - actor.player.at) < 10.0,
            // 近くまでは走り、背後に近づいたら忍び足にする
            Job::Flank(site) => game.tactics.flanks[site].last().is_some_and(|last| flat(*last - actor.player.at) < 12.0) && game.tactics.step != Step::Push,
            Job::Enter(_) => false,
        }
    }

    // 投げ物を使う所を決める
    fn toss(&mut self, me: usize, game: &Game, scene: &Scene, seconds: f32) -> Option<(Toss, Option<Vec3>)> {
        self.tossing -= seconds;
        let actor = &game.actors[me];
        if self.tossing > 0.0 || game.phase != Phase::Fight || actor.blind > 0.0 || actor.smokes + actor.flashes == 0 || game.left(1 - actor.team) == 0 {
            return None;
        }
        self.tossing = 0.4 + self.dice.part() * 0.4;
        let (at, team, high) = (actor.player.at, actor.team, v3(0.0, 1.0, 0.0));
        let threat = |spot: Vec3| game.threat(team, spot).filter(|p| flat(*p - spot) < 18.0);
        let mut ideas: Vec<(Toss, Vec3)> = Vec::new();
        // 角の向こうに隠れた敵へ
        let corner = self.enemy.as_ref().filter(|enemy| (0.25..3.0).contains(&enemy.lost)).map(|enemy| enemy.at);
        // 不利なら、間に煙を張って姿を消し、別の所から狙い直す
        let craft = self.traits.craft;
        let behind = game.left(team) < game.left(1 - team);
        let cornered = actor.health < 60 || game.left(team) + 1 < game.left(1 - team) || behind && game.left(team) == 1;
        let vanish = corner.filter(|to| craft > 0.45 && actor.act <= 0.0 && cornered && game.bomb != Bomb::Held(me) && (6.0..26.0).contains(&flat(*to - at))).map(|to| at + (to - at).unit() * (flat(to - at) * 0.4).clamp(3.0, 7.0));
        ideas.extend(vanish.map(|to| (Toss::Smoke, to)));
        ideas.extend(corner.map(|at| (Toss::Flash, at + v3(0.0, 0.5, 0.0))));
        match (game.side(team) == ATTACK, game.bomb) {
            // 入る前に目をくらませ、寄ってくる道を煙で切る
            (true, Bomb::Held(_) | Bomb::Dropped(_)) if game.tactics.step == Step::Push => {
                let lure = game.tactics.loud(me % SIZE) && game.tactics.since < 6.0;
                if lure {
                    // 本気で来たと思わせる
                    ideas.push((Toss::Smoke, game.spots[game.tactics.other]));
                    ideas.push((Toss::Flash, game.spots[game.tactics.other] + high));
                } else if let Job::Enter(site) = game.tactics.job(me % SIZE) {
                    let spot = game.spots[site];
                    // 敵が待っていても、煙の中で置けばいい
                    let near = matches!(game.bomb, Bomb::Held(i) if flat(game.actors[i].player.at - spot) < 14.0);
                    let tight = game.known(team, site, 8.0) > 0 || game.time < 35.0 || behind;
                    if near && craft > 0.4 && tight && (game.bomb == Bomb::Held(me) || me % 2 == 0) {
                        ideas.push((Toss::Smoke, spot));
                    }
                    if game.in_site(at).is_none() {
                        ideas.push((Toss::Flash, threat(spot).unwrap_or(spot) + high));
                    }
                    ideas.push((Toss::Smoke, game.tactics.cuts[site]));
                }
            }
            // 取り返しに入る
            (false, Bomb::Planted { at: spot, .. }) if game.tactics.retake => {
                ideas.push((Toss::Flash, spot + high));
                // 人数が少なければ、煙に隠れて解除する
                if game.left(team) < 3 || craft > 0.5 && flat(spot - at) < 12.0 {
                    ideas.push((Toss::Smoke, spot));
                }
            }
            // 攻めてくる入口を煙でふさぎ、来る敵の目をくらませる
            (false, Bomb::Held(_) | Bomb::Dropped(_)) => {
                let site = game.tactics.bases[me % SIZE].1.filter(|site| game.known(team, *site, 4.0) >= 2);
                if let Some((site, enemy)) = site.and_then(|site| Some((site, threat(game.spots[site])?))) {
                    let gates = game.tactics.gates[site].iter().map(|gate| gate.watch);
                    ideas.extend(gates.min_by(|a, b| flat(*a - enemy).total_cmp(&flat(*b - enemy))).map(|gate| (Toss::Smoke, gate)));
                    ideas.push((Toss::Flash, enemy + high));
                }
            }
            _ => {}
        }
        // 取り返しで一斉に使うと、手薄な所を取られた痛みがなくなる
        let once = matches!(game.bomb, Bomb::Planted { .. });
        for (kind, to) in ideas {
            let left = if kind == Toss::Smoke { actor.smokes } else { actor.flashes };
            if left == 0 || !(if kind == Toss::Smoke { 1.5 } else { 5.0 }..24.0).contains(&flat(to - at)) || grenade::taken(&game.tossed, kind, team, to, once) {
                continue;
            }
            // 入るときの投げ物は、作戦のうちなので忘れにくい
            let drilled = game.side(team) == ATTACK && game.tactics.step == Step::Push;
            if !self.chance(if drilled { between(0.5, 1.0, craft) } else { between(0.2, 0.9, self.traits.judge) }) {
                self.tossing = 3.0; // 思いつかなかった
                return None;
            }
            if let Some(speed) = grenade::aim(scene, actor.player.eye(), to, kind) {
                if vanish == Some(to) {
                    self.call(Say::Vanish);
                    // 開くまで物陰で待ち、敵の向いていない方へ回る
                    let wait = grenade::FUSE + 0.5;
                    (self.late, self.hide, self.vanish, self.moves) = (wait, wait, wait + 9.0, self.moves + 1);
                    self.trade = corner.map(|enemy| Trade { enemy, from: Some(at), left: wait + 9.0, spot: None, why: Chase::Vanish });
                    self.enemy = None;
                } else if kind == Toss::Smoke {
                    self.tell(Say::Smoke);
                } else {
                    // 合わせて動けるように、必ず言う
                    self.out.push((Say::Flash, Vec::new()));
                    if corner.is_some() {
                        (self.late, self.swing) = (grenade::FUSE + 0.1, grenade::FUSE + 2.6);
                        self.trade = Some(Trade { enemy: to, from: None, left: grenade::FUSE + 2.6, spot: None, why: Chase::Flash });
                    }
                }
                return Some((kind, Some(speed)));
            }
            self.tossing = 1.2;
        }
        None
    }

    // 見える敵を探す
    fn watch(&mut self, me: usize, game: &Game, scene: &Scene, seconds: f32, stress: f32) {
        let actor = &game.actors[me];
        if let Some(enemy) = &mut self.enemy {
            let other = &game.actors[enemy.index];
            if !other.alive() {
                self.enemy = None;
                self.rest = 0.2;
            } else if enemy.lost == 0.0 {
                enemy.at = enemy.mark(other);
            } else {
                enemy.lost += seconds;
            }
        }
        self.look -= seconds;
        if self.look > 0.0 {
            return;
        }
        self.look = between(0.17, 0.06, self.traits.sense);
        let side = between(0.90, 1.45, self.traits.sense); // 見える範囲の、正面からの角度
        let eye = actor.player.eye();
        let facing = Camera::new(eye, actor.player.yaw, 0.0).forward;
        let sight = Camera::new(eye, actor.player.yaw, actor.player.pitch).forward;
        let kept = self.enemy.as_ref().filter(|enemy| enemy.lost < 1.0).map(|enemy| enemy.index);
        let mut seen = core::mem::take(&mut self.seen);
        seen.clear();
        let best = game.actors.iter().enumerate().filter(|(_, other)| other.team != actor.team && other.alive()).filter_map(|(i, other)| {
            let way = other.chest() - eye;
            let far = way.length();
            let wide = if kept == Some(i) { PI } else if far < 2.5 { 2.4 } else { side };
            let ahead = flat(way) < 0.1 || (way.x * facing.x + way.z * facing.z) / flat(way) > libm::cosf(wide);
            if !ahead || far > 70.0 || actor.blind > 0.3 {
                return None;
            }
            let chest = game.sees(scene, eye, other.chest());
            let found = chest || game.sees(scene, eye, other.head());
            // 胸も頭も隠れていても、肩や脚がはみ出ていれば気づく。見えている所が少ないほど遅れる
            let (part, shown) = if found || far > 45.0 {
                (None, 0)
            } else {
                let shown: Vec<usize> = other.parts().iter().enumerate().filter(|(_, p)| game.sees(scene, eye, **p)).map(|(k, _)| k).collect();
                (shown.first().copied(), shown.len())
            };
            if !found && part.is_none() {
                return None;
            }
            seen.push((i, other.player.at));
            // 全身の見える敵を先に相手にする
            let rank = far * if kept == Some(i) { 0.5 } else { 1.0 } * if found { 1.0 } else { 1.4 };
            Some((i, rank, chest, part, shown))
        }).min_by(|a, b| a.1.total_cmp(&b.1));
        self.seen = seen;
        let Some((index, far, chest, part, shown)) = best else {
            if let Some(enemy) = self.enemy.as_mut().filter(|enemy| enemy.lost == 0.0) {
                enemy.lost = 0.001;
            }
            return;
        };
        let other = &game.actors[index];
        let same = kept == Some(index);
        // 照準を置いていた所に出てきたら、すぐ正確に撃てる。外れていたら遅れる
        let off = libm::acosf((other.head() - eye).unit().dot(sight).clamp(-1.0, 1.0));
        // 来ないと思っている所では、向いていても気が緩んでいる
        let slack = game.poise(me) > 1.0;
        let ready = between(if slack { 1.1 } else { 0.45 }, 1.3, (off / 0.55).min(1.0));
        // 冷静な人は、1 人で残ると集中する
        let last = !game.actors.iter().enumerate().any(|(i, a)| i != me && a.team == actor.team && a.alive());
        let poise = game.poise(me) * if last { between(1.2, 0.55, self.base.calm) } else { 1.0 };
        if !same {
            let wide = (0.055 + 0.12 / far.max(1.0)) * between(1.8, 0.65, self.traits.aim) * (1.0 + stress) * poise * ready;
            let angle = self.dice.part() * TAU;
            self.error = (libm::cosf(angle) * wide, libm::sinf(angle) * wide * 0.6);
        }
        let peek = if part.is_some() { 1.25 + 0.5 / shown as f32 } else { 1.0 };
        let react = (between(0.62, 0.15, self.traits.react) + self.dice.part() * 0.18) * (1.0 + stress * 0.4) * poise * ready * peek + (far * 0.005).min(0.15);
        let head = self.chance(between(0.04, 0.24, self.traits.aim) + if off < 0.12 { self.traits.craft * 0.16 } else { 0.0 });
        match self.enemy.as_mut().filter(|_| same) {
            Some(enemy) => {
                if enemy.lost > 0.0 {
                    (enemy.seen, enemy.react) = (0.0, react * between(0.7, 0.25, self.traits.craft)); // 待っていた所に出てきた
                }
                enemy.lost = 0.0;
                enemy.head |= !chest && part.is_none();
                enemy.part = part;
            }
            None => self.enemy = Some(Enemy { index, at: other.chest(), seen: 0.0, lost: 0.0, react, head: head || !chest && part.is_none(), part }),
        }
        let enemy = self.enemy.as_mut().unwrap();
        enemy.at = enemy.mark(other);
    }

    // 見えた敵を味方に知らせる
    fn report(&mut self, me: usize, game: &Game, seconds: f32) {
        self.said -= seconds;
        let steps = self.steps.take();
        if self.said > 0.0 {
            return;
        }
        if self.seen.is_empty() {
            if let Some((index, at)) = steps {
                self.said = between(6.5, 2.2, self.traits.talk);
                if self.chance(between(0.2, 0.8, self.traits.talk)) {
                    self.out.push((Say::Steps(game.area(at)), alloc::vec![(index, at)]));
                }
            }
            return;
        }
        self.said = between(6.5, 2.2, self.traits.talk);
        if !self.chance(between(0.30, 1.0, self.traits.talk)) {
            return;
        }
        let area = game.area(self.seen[0].1);
        let carrier = self.seen.iter().any(|(i, _)| game.bomb == Bomb::Held(*i));
        let say = if game.actors[me].health < 55 && self.sore > 0.0 && self.traits.team > 0.4 {
            Say::Help(game.area(game.actors[me].player.at))
        } else if carrier {
            Say::Carrier(area)
        } else {
            Say::Seen(area, self.seen.len())
        };
        self.out.push((say, self.seen.clone()));
    }

    // 撃ち合いの間の動き。撃つときは止まり、合間に左右へ動く
    fn dodge(&mut self, actor: &Actor, scene: &Scene, seconds: f32) -> Vec3 {
        self.turn -= seconds;
        if self.turn <= 0.0 {
            self.turn = 0.35 + self.dice.part() * 0.6;
            self.strafe = if self.dice.side() > 0.0 { 1.0 } else { -1.0 };
            self.sloppy = self.chance(0.8 - self.traits.craft * 2.0);
            // 上手い人は、近い物陰の方へ寄る
            if self.chance(self.traits.craft * 1.5 - 0.3) {
                let (eye, enemy) = (actor.player.eye(), self.enemy.as_ref().unwrap().at);
                let right = Camera::new(Vec3::default(), actor.player.yaw, 0.0).right;
                let hide = |side: f32| (1..4).map(|i| i as f32).find(|far| !sees(scene, eye + right * (side * far), enemy)).filter(|far| scene.trace(actor.chest(), right * side, *far * 0.6).is_none());
                self.strafe = match (hide(1.0), hide(-1.0)) {
                    (Some(a), Some(b)) => if a < b { 1.0 } else { -1.0 },
                    (Some(_), None) => 1.0,
                    (None, Some(_)) => -1.0,
                    _ => self.strafe,
                };
            }
        }
        let enemy = self.enemy.as_ref().unwrap();
        let far = (enemy.at - actor.player.at).length();
        if far > 7.0 && !self.sloppy && actor.reload <= 0.0 && self.rest <= 0.05 && enemy.seen > enemy.react * 0.5 {
            return Vec3::default();
        }
        let local = Camera::new(Vec3::default(), actor.player.yaw, 0.0);
        let way = local.right * self.strafe;
        if scene.trace(actor.chest(), way, 0.7).is_some() {
            self.strafe = -self.strafe;
        }
        way
    }

    // to へ歩く向きと、見ておく所
    fn walk(&mut self, game: &Game, actor: &Actor, to: Vec3, seconds: f32) -> (Vec3, Option<Vec3>) {
        let at = actor.player.at;
        self.plan -= seconds;
        // 角をこすって震えていても気づけるように、次の所へ近づいたかで見る
        if let Some(gap) = self.path.get(self.next).map(|point| flat(*point - at)) {
            if gap < self.best - 0.1 {
                (self.best, self.stuck) = (gap, 0.0);
            } else if self.tried {
                self.stuck += seconds;
            }
        }
        let stuck = self.stuck > 0.6;
        let changed = (to - self.goal).length() > 1.0;
        if changed || self.path.is_empty() || stuck {
            if self.plan <= 0.0 && game.may_plan() {
                // 引っかかったら、升の真ん中へ戻ってから行き直す。続くなら、別の道を選ぶ
                if stuck {
                    self.caught += 1;
                    if self.caught > 1 {
                        self.route = self.dice.next() % 97 + 1;
                    }
                }
                (self.goal, self.plan, self.next, self.corner) = (to, 0.5, !stuck as usize, 0);
                (self.stuck, self.best) = (0.0, f32::MAX);
                let seed = if (to - at).length() < 12.0 { 0 } else { self.route };
                self.path = game.nav.path(at, to, seed).unwrap_or_default();
            }
            if self.path.is_empty() {
                return (Vec3::default(), None);
            }
        }
        while self.next + 1 < self.path.len() && flat(self.path[self.next] - at) < if self.next == 0 { 0.08 } else { 0.35 } {
            self.next += 1;
            (self.stuck, self.best) = (0.0, f32::MAX);
            if self.next > 2 {
                self.caught = 0;
            }
            // 慎重な人ほど、角で止まって先を見る
            if self.corner != self.next {
                self.corner = self.next;
                let hurry = game.side(actor.team) == ATTACK && game.tactics.step == Step::Push || matches!(game.bomb, Bomb::Planted { .. });
                self.pause = (self.traits.care - 0.15).max(0.0) * if hurry || self.escort.is_some() { 0.25 } else { 0.9 };
            }
        }
        let Some(point) = self.path.get(self.next) else { return (Vec3::default(), None) };
        let way = v3(point.x - at.x, 0.0, point.z - at.z);
        let far = flat(way);
        if self.next + 1 >= self.path.len() && far < 0.25 {
            self.path.clear();
            return (Vec3::default(), None);
        }
        // 曲がり角の近くでは、その先を見る
        let gaze = if far < 2.0 { self.path.get(self.next + 1).copied().unwrap_or(*point + way) } else { *point };
        self.pause -= seconds;
        if self.pause > 0.0 {
            return (Vec3::default(), Some(*point));
        }
        (way * (1.0 / far.max(0.01)), Some(gaze))
    }

    // 持ち場を、目的が変わったときに選び直す
    fn guard(&mut self, me: usize, game: &Game, scene: &Scene, key: u32, center: Vec3, from: Vec3) -> Want {
        if self.post.is_none_or(|(old, _)| old != key) && game.may_plan() {
            self.post = Some((key, game.post(scene, &mut self.dice, me, self.traits.craft, center, from)));
        }
        self.post.filter(|(old, _)| *old == key).map_or(Want::Stay, |(_, post)| Want::Guard(post))
    }

    // 爆弾を拾う、置く、解除するを、一度だけ言う
    fn once(&mut self, say: Say) {
        if !core::mem::replace(&mut self.told, true) {
            self.tell(say);
        }
    }

    fn want(&mut self, me: usize, game: &Game, scene: &Scene, seconds: f32) -> Want {
        let actor = &game.actors[me];
        let at = actor.player.at;
        let safe = self.enemy.as_ref().is_none_or(|enemy| enemy.lost > 0.6) || self.traits.judge < 0.35;
        let closest = |to: Vec3| {
            let rank = |other: &Actor| (other.player.at - to).length();
            // 途中で代わると、解除が最初からになる
            let busy = game.actors.iter().position(|other| other.team == actor.team && other.act > 0.0);
            busy.is_none_or(|i| i == me) && !game.actors.iter().any(|other| actor.act <= 0.0 && other.team == actor.team && other.alive() && other.brain.is_some() && rank(other) < rank(actor) - 0.1)
        };
        let attacking = game.side(actor.team) == ATTACK;
        let carrying = game.bomb == Bomb::Held(me);
        // 解除に行く人は、ほかのことに気を取られない。敵がいなければ、全員が忘れる
        let defuser = match game.bomb {
            Bomb::Planted { at: spot, .. } => !attacking && (game.tactics.retake && closest(spot) || game.left(1 - actor.team) == 0),
            _ => false,
        };
        if defuser {
            (self.escort, self.trade) = (None, None);
        }
        if let Some(escort) = self.escort.as_mut().filter(|_| actor.act <= 0.0) {
            let friend = &game.actors[escort.who];
            let spot = friend.player.at;
            let far = (spot - at).length();
            // 着いたら、離れるまでその場で一緒に敵を見張る
            let near = far < if escort.near { 7.0 } else { 3.5 };
            if let Some(threat) = game.threat(actor.team, spot) {
                escort.watch = Some(threat);
            } else if near && !escort.near {
                escort.watch = escort.watch.or(Some(spot + Camera::new(spot, friend.player.yaw, 0.0).forward * 12.0));
            }
            escort.near = near;
            return if near { Want::Guard(Post { at, watch: escort.watch.unwrap_or(spot) }) } else { Want::Go(spot) };
        }
        self.pierce(me, game, scene);
        if let Some(trade) = self.trade.as_mut().filter(|_| !carrying) {
            if let Some(from) = trade.from.take() {
                trade.spot = game.angle(scene, me, self.traits.craft, trade.enemy, from);
            }
            return match trade.spot {
                Some(spot) if flat(spot - at) > 0.6 => Want::Go(spot),
                Some(spot) => Want::Guard(Post { at: spot, watch: trade.enemy }),
                None => Want::Go(trade.enemy),
            };
        }
        if game.deathmatch() {
            return self.hunt(me, game, seconds);
        }
        // もう解除できないので、爆発から離れる
        if let Bomb::Planted { at: spot, left } = game.bomb {
            if left < DEFUSE - 0.5 && game.defusing() <= 0.0 {
                let exits = game.tactics.gates.iter().flatten().map(|gate| gate.slots[0]).chain([game.tactics.bases[me % SIZE].0]);
                let exit = exits.filter(|exit| flat(*exit - spot) > 14.0).min_by(|a, b| flat(*a - at).total_cmp(&flat(*b - at)));
                return match exit {
                    Some(exit) if flat(spot - at) < 16.0 => Want::Go(exit),
                    _ => Want::Guard(Post { at, watch: spot }),
                };
            }
        }
        if attacking { self.attack(me, game, scene, safe, closest, seconds) } else { self.defend(me, game, scene, safe, closest, seconds) }
    }

    // TDM。見失った敵、味方が見た敵、銃声や足音の方へ向かう。手がかりがなければ、マップを歩き回って探す
    fn hunt(&mut self, me: usize, game: &Game, seconds: f32) -> Want {
        let actor = &game.actors[me];
        let (at, team) = (actor.player.at, actor.team);
        // 見た敵や銃声は胸や目の高さなので、そのままでは歩ける所が見つからない。足元まで下ろす
        let ground = |spot: Vec3| if game.nav.nearest(spot).is_some() { spot } else { spot - v3(0.0, 1.4, 0.0) };
        // 見失ってしばらくは、最後に見た所へ詰める
        if let Some(enemy) = self.enemy.as_ref().filter(|enemy| (0.0..8.0).contains(&enemy.lost) && flat(enemy.at - at) > 2.0 && game.actors[enemy.index].alive()) {
            return Want::Go(ground(enemy.at));
        }
        let heard = self.noise.map(|(spot, _)| spot).or(self.steps.map(|(_, spot)| spot));
        if let Some(spot) = game.threat(team, at).or(heard).filter(|spot| flat(*spot - at) > 2.5) {
            return Want::Go(ground(spot));
        }
        // 味方が少し前に見た敵のうち、近いもの
        let told = game.rumors[team].iter().flatten().filter(|rumor| rumor.age < 12.0).map(|rumor| rumor.at).min_by(|a, b| flat(*a - at).total_cmp(&flat(*b - at)));
        if let Some(spot) = told.filter(|spot| flat(*spot - at) > 2.5) {
            return Want::Go(ground(spot));
        }
        self.roam.iter_mut().for_each(|(_, left)| *left -= seconds);
        self.roam.take_if(|(spot, left)| *left <= 0.0 || flat(*spot - at) < 2.5);
        let nodes = &game.nav.nodes;
        if self.roam.is_none() && !nodes.is_empty() {
            for _ in 0..8 {
                let node = &nodes[self.dice.below(nodes.len())];
                if !node.edge() && flat(node.at - at) > 15.0 {
                    self.roam = Some((node.at, 30.0));
                    break;
                }
            }
        }
        self.roam.map_or(Want::Stay, |(spot, _)| Want::Go(spot))
    }

    // 目の前の煙を抜けて、向こうの敵の不意を突く。1 ラウンドに 1 度だけ
    fn pierce(&mut self, me: usize, game: &Game, scene: &Scene) {
        let actor = &game.actors[me];
        let at = actor.player.at;
        let bold = self.traits.drive > 0.35 && self.traits.craft > 0.4;
        if self.pierced || !bold || self.enemy.is_some() || self.trade.is_some() || self.late > 0.0 || game.bomb == Bomb::Held(me) || matches!(game.bomb, Bomb::Planted { .. }) && game.side(actor.team) == ATTACK {
            return;
        }
        let near = |smoke: &&grenade::Smoke| smoke.cover() > 0.9 && smoke.age > 0.8 && (SMOKE * 0.8..13.0).contains(&flat(smoke.at - at)) && (smoke.at.y - at.y).abs() < 2.5;
        let Some(smoke) = game.smokes.iter().find(near) else { return };
        // 煙のすぐ向こうに敵がいると聞いているときだけ
        let way = v3(smoke.at.x - at.x, 0.0, smoke.at.z - at.z).unit();
        let Some(enemy) = game.threat(actor.team, smoke.at).filter(|enemy| flat(*enemy - smoke.at) < 16.0 && (*enemy - smoke.at).dot(way) > 1.0) else { return };
        self.pierced = true;
        let out = v3(smoke.at.x, at.y, smoke.at.z) + way * (SMOKE + 1.2);
        let spot = game.nav.nearest(out).map(|i| game.nav.nodes[i as usize].at).filter(|spot| flat(*spot - out) < 1.5 && sees(scene, actor.player.eye(), *spot + v3(0.0, 1.2, 0.0)));
        if let Some(spot) = spot.filter(|_| self.chance(self.traits.drive)) {
            self.call(Say::Pierce);
            self.swing = 4.0;
            self.trade = Some(Trade { enemy, from: None, left: 5.0, spot: Some(spot), why: Chase::Pierce });
        }
    }

    fn attack(&mut self, me: usize, game: &Game, scene: &Scene, safe: bool, closest: impl Fn(Vec3) -> bool, seconds: f32) -> Want {
        let actor = &game.actors[me];
        let at = actor.player.at;
        let from = scene.defend.first().map_or(Vec3::default(), |spawn| spawn.at);
        match game.bomb {
            Bomb::Dropped(spot) if closest(spot) && game.handed.is_none() => {
                self.once(Say::Fetch);
                return Want::Go(spot);
            }
            Bomb::Planted { at: spot, .. } => {
                // 止められていたら、見に行く
                // 判断の良い人は、解除のふりかもしれないので少し待つ
                let defused = game.defusing() > between(0.0, 1.8, self.traits.judge);
                let hidden = !game.sees(scene, actor.player.eye(), spot + v3(0.0, 0.8, 0.0));
                return if defused && safe && hidden { Want::Go(spot) } else { self.guard(me, game, scene, 2000 + self.moves * 10000, spot, from) };
            }
            Bomb::Defused(_) | Bomb::Exploded(_) => return Want::Stay,
            _ => {}
        }
        let job = game.tactics.job(me % SIZE);
        if self.step != Some(job) {
            if let Job::Enter(_) = job {
                // 積極的な人から順に入り、爆弾は後ろから付いていく
                self.late = (1.0 - self.traits.drive) * 1.3 + if game.bomb == Bomb::Held(me) { 1.2 } else { 0.0 };
            } else {
                self.late = self.dice.part() * 0.8;
            }
            if let Job::Flank(_) = job {
                self.stop = 0;
                self.tell(Say::Flank);
            }
            self.step = Some(job);
        }
        match job {
            Job::Hold { site, lane } => {
                let gate = &game.tactics.gates[site][lane];
                Want::Guard(Post { at: gate.slots[me % SIZE % gate.slots.len()], watch: gate.watch })
            }
            Job::Flank(site) if game.bomb != Bomb::Held(me) => {
                let (route, spot) = (&game.tactics.flanks[site], game.spots[site]);
                while route.get(self.stop).is_some_and(|stop| flat(*stop - at) < 2.5) {
                    self.stop += 1;
                }
                let pushed = game.tactics.step == Step::Push && game.tactics.since > 2.5;
                match route.get(self.stop) {
                    Some(stop) if game.time > 18.0 => Want::Go(*stop),
                    // 着いたら、味方が入るのに合わせて背後から入る
                    _ if pushed && flat(spot - at) > 4.0 => Want::Go(spot),
                    _ => Want::Guard(Post { at, watch: spot }),
                }
            }
            Job::Enter(site) | Job::Flank(site) if game.bomb == Bomb::Held(me) => {
                let spot = game.spots[site];
                let cloaked = game.cloaked(at);
                let foes = game.left(1 - actor.team);
                // 置くふりをして離れ、止めに来る敵を待ち伏せる
                self.bait -= seconds;
                if self.bait > 0.0 && foes > 0 && game.time > 16.0 {
                    return self.guard(me, game, scene, 4000, spot, from);
                }
                if game.in_site(at).is_some() && flat(spot - at) < SITE_REACH {
                    if self.feint.is_none() && safe && !cloaked {
                        let few = game.left(actor.team) < 3 && foes > 0 && game.time > 30.0 && self.traits.craft > 0.4;
                        self.feint = Some(few && self.chance(self.traits.craft * 0.8));
                        if self.feint == Some(true) {
                            self.call(Say::Bluff);
                        }
                    }
                    if self.feint == Some(true) {
                        if actor.act > 0.7 {
                            (self.feint, self.bait) = (Some(false), 5.0);
                        }
                        return Want::Act;
                    }
                    // 判断の良い人は、味方が来るまで置かない
                    let covered = game.actors.iter().enumerate().any(|(i, other)| i != me && other.team == actor.team && other.alive() && flat(other.player.at - at) < 12.0);
                    let alone = !game.actors.iter().enumerate().any(|(i, other)| i != me && other.team == actor.team && other.alive());
                    if cloaked && self.traits.craft > 0.4 {
                        if !core::mem::replace(&mut self.told, true) {
                            self.call(Say::Cloak);
                        }
                        Want::Act
                    } else if safe && (covered || alone || self.traits.judge < 0.5 || game.time < 20.0) || actor.act > 2.2 {
                        self.once(Say::Plant);
                        Want::Act
                    } else {
                        Want::Stay
                    }
                } else {
                    Want::Go(spot)
                }
            }
            Job::Enter(site) | Job::Flank(site) => {
                let spot = if let Bomb::Dropped(spot) = game.bomb { spot } else { game.spots[site] };
                let key = if let Bomb::Dropped(_) = game.bomb { 1000 } else { site as u32 };
                self.guard(me, game, scene, key, spot, from)
            }
        }
    }

    fn defend(&mut self, me: usize, game: &Game, scene: &Scene, safe: bool, closest: impl Fn(Vec3) -> bool, seconds: f32) -> Want {
        let actor = &game.actors[me];
        let at = actor.player.at;
        let from = scene.attack[0].at;
        if let Bomb::Planted { at: spot, left } = game.bomb {
            // 合図があるまで、少し離れた所で集まる
            if !game.tactics.retake && !self.pressed(me, game) {
                return if flat(spot - at) > 15.0 { Want::Go(spot) } else { Want::Guard(Post { at, watch: spot }) };
            }
            let soon = left < DEFUSE + 4.0;
            self.bait -= seconds;
            let foes = game.left(1 - actor.team);
            return if self.bait > 0.0 && !soon && foes > 0 && self.traits.craft > 0.5 {
                // 離れて、止めに来る敵を物陰から待つ
                self.guard(me, game, scene, 3000, spot, from)
            } else if !closest(spot) {
                self.guard(me, game, scene, 2000, spot, from)
            } else if flat(spot - at) < 1.0 && (spot.y - at.y).abs() < 1.0 {
                // もう間に合わなくなるなら、敵がいても解除する
                let hurry = left < DEFUSE + 1.0 && left > DEFUSE - actor.act;
                let bluff = self.traits.judge * 0.9;
                if self.trick.is_none() && safe {
                    self.trick = Some(foes > 0 && left > DEFUSE + 10.0 && !game.cloaked(at) && self.chance(bluff));
                    if self.trick == Some(true) {
                        self.call(Say::Trick);
                    }
                }
                if self.bait > 0.0 && !hurry && foes > 0 {
                    // 手を離して、止めに来る敵を待つ
                    let watch = game.threat(actor.team, spot).or(self.noise.map(|(at, _)| at));
                    watch.map_or(Want::Stay, |watch| Want::Guard(Post { at, watch }))
                } else if self.trick == Some(true) && safe {
                    if actor.act > 0.9 {
                        (self.trick, self.bait) = (Some(false), if self.traits.craft > 0.5 { 4.5 } else { 2.8 });
                    }
                    Want::Act
                } else if safe || hurry || actor.act > 4.5 || game.cloaked(at) && self.traits.craft > 0.4 {
                    self.once(Say::Defuse);
                    Want::Act
                } else {
                    Want::Stay
                }
            } else {
                Want::Go(spot)
            };
        }
        let (base, site) = game.tactics.bases[me % SIZE];
        // 撃たれて敵を見失ったら、下がって待ち直す
        let shaken = self.sore > 0.0 && !self.back && actor.health < 70 && self.seen.is_empty() && self.enemy.as_ref().is_none_or(|enemy| enemy.lost > 0.3);
        if shaken {
            self.sore = 0.0;
            if self.chance(between(0.1, 1.0, self.traits.judge)) {
                self.fall_back();
            }
        }
        // 攻められている場所へ寄る。判断の良い人ほど動き出しが早く、1 人は残る
        match game.alarm.filter(|alarm| Some(*alarm) != site) {
            Some(alarm) if self.moved != Some(alarm) => {
                if self.alert <= 0.0 {
                    self.alert = between(3.5, 0.5, self.traits.judge) + if game.tactics.wary { 2.5 } else { 0.0 } + if site.is_some() && site == game.tactics.heavy && game.left(actor.team) > 1 { 4.0 } else { 0.0 };
                }
                self.alert -= seconds;
                if self.alert <= 0.0 && !game.anchor(me) {
                    self.moved = Some(alarm);
                    // 積極的な人は、攻めてきた敵の背後へ回ることがある
                    self.behind = Some(alarm).filter(|_| self.traits.drive > 0.55);
                    if self.behind.is_some() && self.chance(0.6) {
                        self.tell(Say::Flank);
                    } else {
                        self.behind = None;
                        self.tell(Say::Shift(alarm));
                    }
                }
            }
            None => self.moved = None,
            _ => {}
        }
        if let Some(gate) = self.behind.map(|site| game.tactics.gates[site][0].slots[0]) {
            if flat(gate - at) > 3.0 && game.alarm == self.behind {
                return Want::Go(gate);
            }
            self.behind = None;
        }
        let (key, center) = match (self.moved, self.back, site) {
            (Some(moved), ..) => (100 + moved as u32, game.spots[moved]),
            (None, true, Some(site)) => (200 + site as u32, game.spots[site]),
            _ => (300, base),
        };
        self.guard(me, game, scene, key + self.moves * 1000, center, from)
    }
}

// 今していること。デバッグの表示に使う
#[derive(Clone, Copy, PartialEq)]
pub enum Doing {
    Ready,             // 始まるのを待つ
    Fight,             // 撃ち合っている
    Blind,             // 閃光から目をそらしている
    Hide,              // 物陰に引いている
    Lost,              // 見失った敵が出てくるのを待つ
    Escort(usize),     // 味方に付いている
    Chase(Chase),      // 敵の方へ向かう
    Plant(bool),       // 爆弾を置く。true ならふり
    Defuse(bool),      // 爆弾を止める。true ならふり
    Bait,              // ふりの後、出てくる敵を待つ
    Flee,              // 爆発から離れる
    Fetch,             // 落ちた爆弾を拾いに行く
    Hold(usize, usize), // 場所と道。入口の手前で待つ
    Enter(usize),
    Carry(usize),      // 爆弾を持って向かう
    Flank(usize),
    Guard,             // 置いた爆弾を守る
    Gather,            // 取り返しの合図を待つ
    Retake,
    Base(Option<usize>), // 受け持ちの場所を守る
    Shift(usize),      // 攻められている場所へ寄る
    Behind(usize),     // 攻めてきた敵の背後へ回る
    Back(usize),       // 場所の中まで下がった
    Hunt,              // TDM で、手がかりの方へ向かう
    Roam,              // TDM で、歩き回って探す
    Stay,
}

// 見ている向きの理由
#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Enemy,  // 撃ち合っている敵
    Lost,   // 見失った敵
    Flash,  // 閃光からそらす
    Emerge, // 聞こえた敵が出てきそうな所
    Noise,  // 銃声や足音のした所
    Told,   // 味方が見た敵
    Corner, // 次に見えてくる角
    Post,   // 持ち場から見張る方
}

// BOT の頭の中。デバッグの表示に使う
pub struct Sight {
    pub doing: Doing,
    pub late: f32,                       // 歩き出すまでの秒数
    pub target: Option<(usize, Vec3, f32)>, // 狙っている敵、覚えている所、見失ってからの秒数
    pub react: f32,                      // 撃ち始めるまでの残りの秒数
    pub seen: Vec<(usize, Vec3)>,         // 見えている敵
    pub steps: Option<(usize, Vec3)>,     // 足音の聞こえた敵
    pub noise: Option<Vec3>,              // 銃声のした所
    pub look: Option<(Look, Vec3)>,       // 見ている所
    pub stare: Option<Vec3>,
    pub angle: Option<Vec3>,
    pub emerge: Option<Vec3>,
    pub avert: Option<Vec3>,
    pub path: Vec<Vec3>,                  // これから歩く道
    pub cover: Option<Vec3>,              // 隠れに行く所
    pub trade: Option<Vec3>,              // 狙いに行く敵
}

impl Brain {
    pub fn sight(&self, me: usize, game: &Game) -> Sight {
        let actor = &game.actors[me];
        let attacking = game.side(actor.team) == ATTACK;
        let enemy = self.enemy.as_ref();
        let seeing = enemy.is_some_and(|enemy| enemy.lost == 0.0);
        let kept = enemy.is_some_and(|enemy| enemy.lost < KEEP);
        let hiding = self.hide > 0.0 && self.cover.is_some();
        let doing = if game.phase == Phase::Ready {
            Doing::Ready
        } else if seeing && !matches!(self.wanted, Want::Act) {
            Doing::Fight
        } else if self.avert.is_some() {
            Doing::Blind
        } else if hiding && !matches!(self.wanted, Want::Act) {
            Doing::Hide
        } else if let Some(escort) = &self.escort {
            Doing::Escort(escort.who)
        } else if let Some(trade) = &self.trade {
            Doing::Chase(trade.why)
        } else if matches!(self.wanted, Want::Act) {
            if attacking { Doing::Plant(self.feint == Some(true)) } else { Doing::Defuse(self.trick == Some(true)) }
        } else if kept {
            Doing::Lost
        } else if self.bait > 0.0 && (game.bomb == Bomb::Held(me) || matches!(game.bomb, Bomb::Planted { .. })) {
            Doing::Bait
        } else if game.deathmatch() {
            if self.roam.is_some() { Doing::Roam } else { Doing::Hunt }
        } else {
            match game.bomb {
                Bomb::Planted { left, .. } if left < DEFUSE - 0.5 && game.defusing() <= 0.0 => Doing::Flee,
                Bomb::Planted { .. } if attacking => Doing::Guard,
                Bomb::Planted { .. } if game.tactics.retake => Doing::Retake,
                Bomb::Planted { .. } => Doing::Gather,
                Bomb::Defused(_) | Bomb::Exploded(_) => Doing::Stay,
                Bomb::Dropped(spot) if attacking && matches!(self.wanted, Want::Go(to) if flat(to - spot) < 0.5) => Doing::Fetch,
                _ if attacking => match self.step {
                    Some(Job::Hold { site, lane }) => Doing::Hold(site, lane),
                    Some(Job::Enter(site)) if game.bomb == Bomb::Held(me) => Doing::Carry(site),
                    Some(Job::Enter(site)) => Doing::Enter(site),
                    Some(Job::Flank(site)) => Doing::Flank(site),
                    None => Doing::Stay,
                },
                _ => match (self.behind, self.moved, self.back) {
                    (Some(site), ..) => Doing::Behind(site),
                    (None, Some(site), _) => Doing::Shift(site),
                    (None, None, true) => match game.tactics.bases[me % SIZE].1 {
                        Some(site) => Doing::Back(site),
                        None => Doing::Base(None),
                    },
                    _ => Doing::Base(game.tactics.bases[me % SIZE].1),
                },
            }
        };
        // think で見る向きを決める順に、理由を探す
        let rumor = game.rumor(me, actor.player.eye());
        let gaze = match self.wanted {
            Want::Guard(post) => Some(post.watch),
            _ => None,
        };
        let look = if let Some((from, _)) = self.avert {
            Some((Look::Flash, from))
        } else if let Some(enemy) = enemy.filter(|_| kept) {
            Some((if seeing { Look::Enemy } else { Look::Lost }, enemy.at))
        } else if let Some((_, at)) = self.emerge {
            Some((Look::Emerge, at))
        } else if let Some(at) = self.stare {
            let noisy = self.noise.is_some_and(|(spot, _)| flat(spot - at) < 0.01);
            Some((if noisy || rumor.is_none() { Look::Noise } else { Look::Told }, at))
        } else if let Some(at) = self.angle {
            Some((Look::Corner, at))
        } else {
            gaze.map(|at| (Look::Post, at))
        };
        Sight {
            doing,
            late: self.late.max(0.0),
            target: enemy.map(|enemy| (enemy.index, enemy.at, enemy.lost)),
            react: enemy.filter(|_| seeing).map_or(0.0, |enemy| (enemy.react - enemy.seen).max(0.0)),
            seen: self.seen.clone(),
            steps: self.steps,
            noise: self.noise.map(|(at, _)| at),
            look,
            stare: self.stare,
            angle: self.angle,
            emerge: self.emerge.map(|(_, at)| at),
            avert: self.avert.map(|(at, _)| at),
            path: self.path.get(self.next..).map_or(Vec::new(), |rest| rest.to_vec()),
            cover: self.cover.filter(|_| hiding),
            trade: self.trade.as_ref().map(|trade| trade.spot.unwrap_or(trade.enemy)),
        }
    }
}
