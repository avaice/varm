// 対戦の進行。5 対 5 で、爆弾を置く側と守る側に分かれてラウンドを重ねる。TDM では倒されても生き返り、倒した数を競う
use crate::around::Around;
use crate::actor::{Actor, FLASH};
use crate::body::{Body, Fit, Place, SKYLIGHT, lit, near, rough};
use crate::cast::{self, Appearance, CAST, Expression};
use crate::bot::{Brain, Post, flat};
use crate::chat::{Chat, Tone, Topic};
use crate::effects::{Dice, Effects};
use crate::flare::{Lamp, arriving};
use crate::fog::{layers, probe};
use crate::held::{Held, Shine};
use crate::grenade::{self, Grenade, SMOKE, Smoke, Toss, Tossed};
use crate::math::{Camera, Vec3, v3};
use crate::mind::Mind;
use crate::model::{Bone, Models, Part};
use crate::motes::{self, Mote, Motes};
use crate::nav::{Nav, covered, sees, walled};
use crate::player::{Input, Player, SPEED};
use crate::radio::{Area, Radio, Say};
use crate::render::{Draw, HALF_WIDTH};
use crate::roster::{LUCK, PEOPLE, between, draft};
use crate::scene::Scene;
use crate::shade::{Limb, Shade};
use crate::sound::{Noise, Sound};
use crate::sprite::Sprite;
use crate::sunlit::{Cast, Caster};
use crate::surface::Mark;
use crate::sweep::Sweep;
use crate::tactics::Tactics;
use crate::weapon::{WEAPONS, Weapon};
use crate::work::Workers;
use alloc::rc::Rc;
use alloc::string::String;
use crate::minimap::Minimap;
use alloc::vec::Vec;
use core::cell::Cell;

pub const ATTACK: usize = 0;
pub const DEFEND: usize = 1;
pub const SIZE: usize = 5; // 1 陣営の人数
pub const WIN: u32 = 7; // 先にこれだけ取れば勝ち
pub const HALF: u32 = 6; // このラウンド数で攻守を入れ替える
const READY: f32 = 3.0;
pub const FIGHT: f32 = 100.0;
const OVER: f32 = 4.5;
pub const FUSE: f32 = 40.0; // 置いてから爆発するまで
pub const PLANT: f32 = 3.2;
pub const DEFUSE: f32 = 6.0;
pub const SITE_REACH: f32 = 0.6;
const ARM: f32 = 1.3; // 爆弾に手の届く距離
const BLAST: f32 = 14.0;
const FIRE: Vec3 = v3(2.6, 1.6, 0.75); // 撃った瞬間の火が、まわりを照らす強さ
const LIFT: Vec3 = v3(0.0, 0.3, 0.0); // 爆発の始まる所の、爆弾の底からの高さ
const CORNER: f32 = HALF_WIDTH * 1.3; // 画面の角までの傾き
pub const HIT: f32 = 0.25; // 当たった印を出す秒数
pub const BADGE: f32 = 2.4; // キルバッジを出す秒数
const DYING: f32 = 2.0; // 倒れてから、味方の視点に移るまで
const STRIDE: f32 = 1.5; // 足音 1 つで進む距離
const QUIET: f32 = 0.6; // これより遅ければ、足音がしない
const GLOAT: f32 = 1.0; // 死体の上でターンテーブルの曲を流すと、この秒数ごとに煽る
const ABOVE: f32 = 1.5; // 死体の上にいるとみなす距離
const MOCKED: f32 = 6.0; // 煽られて反応したら、この秒数は続けて反応しない
const INSERT: f32 = 0.6; // 弾倉を替え終わる、これだけ前に弾倉を差す
const BOLT: f32 = 0.4; // スナイパーを撃ってから、次の弾を送る音が鳴るまで
const KILLS: u32 = 5; // 倒した音の段階の数
pub const GOAL: u32 = 50; // TDM で、先にこれだけ倒せば勝ち
const MATCH: f32 = 480.0; // TDM の試合の長さ
const REVIVE: f32 = 3.0; // TDM で、倒れてから生き返るまで

// 描くのに使う、前もって作った絵と形
pub struct Art {
    pub guns: [Held; WEAPONS], // Weapon の順
    pub scratch: Held,
    pub models: Models,
}

impl Art {
    pub fn new(guns: [Sprite; WEAPONS], scratch: Sprite, models: Models) -> Art {
        Art { guns: guns.map(Held::new), scratch: Held::new(scratch), models }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Ready,
    Fight,
    Over, // ラウンドの決着がついた
    End,  // 試合が終わった
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bomb {
    Held(usize),
    Dropped(Vec3),
    Planted { at: Vec3, left: f32 },
    Defused(Vec3),
    Exploded(Vec3),
}

// ラウンドの決着
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why {
    Killed,
    Exploded,
    Defused,
    Time,
}

pub struct Kill {
    pub by: usize, // 爆発なら、倒れた本人
    pub who: usize,
    pub head: bool,
    pub age: f32,
}

// 目を借りている兵士が敵を倒した印
pub struct Badge {
    pub who: usize, // 倒れた人
    pub head: bool,
    pub count: u32, // このラウンドで何人目か
    pub age: f32,
}

// 敵を見つけた知らせ
#[derive(Clone, Copy)]
pub(crate) struct Rumor {
    pub at: Vec3,
    pub age: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Side(usize), // 人がこの側で始める
    Watch,       // BOT だけで戦う
    Walk,        // マップを歩く。出発点の前に 5 人が並ぶ
    Team(bool),  // TDM。true なら人も加わる
}

impl Mode {
    pub(crate) fn first_attacker(self) -> usize {
        usize::from(self == Mode::Side(DEFEND))
    }
}

// 自分の操作と、体に届いた衝撃。platforms/ios/VARM/varm.h と同じ並び
#[repr(C)]
#[derive(Default)]
pub struct Haptics {
    pub shot: u8, // 武器の番号。0 は発砲なし
    pub hit: bool,
    pub head: bool,
    pub kill: bool,
    pub ace: bool,
    pub blast: bool,
    pub flash: bool,
    pub magazine_out: bool,
    pub magazine_in: bool,
    pub bolt: bool,
    pub objective: bool,
    pub rank_tick: u8, // 1〜3 は上昇の強さ、4 は下降
    pub gained: bool,
    pub promoted: bool,
    pub lost: bool,
}

pub struct Game {
    pub haptics: Haptics,
    pub mode: Mode,
    art: Rc<Art>,
    pub nav: Nav,
    pub actors: Vec<Actor>,
    pub me: Option<usize>, // 人が動かす兵士。なければ BOT だけで戦う
    pub watched: usize,    // 今、目を借りている兵士
    pub phase: Phase,
    pub time: f32, // この段階の残り
    elapsed: f32, // 試合時計が止まっている間も表情は動く
    motes: Motes,
    casts: Vec<Cast>, // 兵士の、日なたに落ちる影
    drawn: usize, // 描いた枚数
    pub round: u32, // 0 から
    pub score: [u32; 2], // 陣営ごと
    pub won: (usize, Why), // 前のラウンドを取った陣営と、その理由
    pub bomb: Bomb,
    pub handed: Option<(usize, f32)>, // 爆弾を渡している相手と、ほかの人が拾わずに待つ残りの秒数
    shed: Option<usize>, // 爆弾を落とした人。一度離れるまでは拾わない
    pub sites: Vec<(Vec3, Vec3)>,
    pub spots: Vec<Vec3>, // 場所ごとの、爆弾を置く所
    pub alarm: Option<usize>, // 攻められている場所
    pub(crate) calm: f32, // alarm を解くまでの秒数
    pub(crate) rumors: [[Option<Rumor>; SIZE * 2]; 2], // 陣営ごとの、敵を最後に見た所
    pub(crate) attacker: usize, // 攻撃している陣営
    pub feed: Vec<Kill>,
    pub(crate) effects: Effects,
    pub radio: Radio,
    pub chat: Chat,
    spree: Vec<u32>, // 兵士ごとの、このラウンドで倒した数
    lone: [Option<(usize, usize)>; 2], // 陣営ごとの、1 人で残った兵士と、そのときの敵の数
    slump: [u32; 2], // 陣営ごとの、続けて負けた数
    pub tactics: Tactics,
    pub sweep: Sweep, // 陣営ごとの、最近見た所
    pub minds: [Mind; 2], // 陣営ごと
    pub grenades: Vec<Grenade>,
    pub smokes: Vec<Smoke>,
    pub tossed: Vec<Tossed>, // 最近投げた物の行き先
    pub badge: Option<Badge>,
    marks: Vec<(usize, Mark)>, // まだ壁に付けていない弾痕
    plans: Cell<u32>, // この周で、あと何回道を探してよいか
    pub revive: Vec<f32>, // TDM の、兵士ごとの生き返るまでの残り
    pub hit: f32,
    pub lethal: bool, // 当たって倒した、または頭に当てた
    pub(crate) report: [(i32, i32); SIZE * 2], // 相手ごとの与ダメージと被ダメージ
    pub hurt: Vec<(Vec3, f32)>, // 撃たれた方向と、残りの秒数
    pub blast: f32, // 爆発の光と揺れ
    pub view: f32, // 設定の視野角による、見えている大きさの倍率。標準の 103 度で 1
    dead: f32, // 倒れてからの秒数
    flash_turn: f32,
    sway: (f32, f32), // 見回すのに遅れて付いてくる、銃のずれ
    holding: Weapon, // 目を借りている兵士が持っていた武器
    pub swapped: f32, // その武器に持ち替えてからの秒数
    stride: f32,
    light: Vec3,
    around: Around, // 手に持った物に映る、まわりの明るさ
    fired: bool,
    pub noises: Vec<Noise>, // この周で鳴った音
    pub scratch: f32, // 盤を押さえた位置からの移動量（8 分音符単位）
    pub record: f32, // 見ている人のターンテーブルの、レコードが回った角度（周、0〜1）
    walked: Vec<f32>, // 兵士ごとの、前の足音から歩いた距離
    gloated: Vec<f32>, // 兵士ごとの、死体の上で曲を流した秒数
    treads: usize, // 鳴らした足音の数
    beeping: bool,
    pub minimap: Option<Rc<Minimap>>, // 手書きのミニマップ
    pub tags: Vec<&'static str>, // 兵士ごとの、成績表で名前の横に出すランク
}

// 端でなめらかに止まる 0〜1
fn ease(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

impl Game {
    pub fn new(scene: &Scene, art: Rc<Art>, mode: Mode, seed: u32) -> Game {
        let mut dice = Dice(seed.wrapping_mul(2_654_435_761) | 1);
        let teams = draft(&mut dice);
        let teams = teams.map(|team| core::array::from_fn(|i| team[i]));
        Game::build(scene, art, mode, seed, dice, teams)
    }

    // teams は陣営ごとの PEOPLE の番号。人が加わるなら、陣営 0 の先頭は使わない
    pub fn with(scene: &Scene, art: Rc<Art>, mode: Mode, seed: u32, teams: [[usize; SIZE]; 2]) -> Game {
        Game::build(scene, art, mode, seed, Dice(seed.wrapping_mul(2_654_435_761) | 1), teams)
    }

    fn build(scene: &Scene, art: Rc<Art>, mode: Mode, seed: u32, mut dice: Dice, teams: [[usize; SIZE]; 2]) -> Game {
        let nav = Nav::new(scene);
        let human = !matches!(mode, Mode::Watch | Mode::Team(false));
        let mut sites = scene.sites.clone();
        if sites.is_empty() {
            let at = scene.defend.first().unwrap_or(&scene.attack[0]).at;
            sites.push((at - v3(2.0, 0.5, 2.0), at + v3(2.0, 2.0, 2.0)));
        }
        let actors: Vec<Actor> = (0..SIZE * 2).map(|i| {
            if human && i == 0 {
                return Actor::new(scene, "YOU", 0, None);
            }
            let person = &PEOPLE[teams[i / SIZE][i % SIZE]];
            Actor::new(scene, person.name, i / SIZE, Some(Brain::new(dice.next(), person.traits, person.lang)))
        }).collect();
        let mut actors = actors;
        for team in 0..2 {
            let mut luck = LUCK;
            for i in (1..SIZE).rev() {
                luck.swap(i, dice.below(i + 1));
            }
            for (actor, luck) in actors[team * SIZE..].iter_mut().zip(luck) {
                if let Some(brain) = &mut actor.brain {
                    brain.luck = luck;
                    brain.stir(0.0);
                }
            }
        }
        let minds = core::array::from_fn(|team| {
            let lead = |i: usize| actors[i].brain.as_ref().map(|brain| (i, brain.base));
            let captain = (team * SIZE..(team + 1) * SIZE).filter_map(lead).max_by(|a, b| a.1.lead().total_cmp(&b.1.lead()));
            let mut mind = Mind::new(sites.len(), captain.map(|(i, _)| i));
            if let Some((_, traits)) = captain {
                mind.settle(&traits, &mut dice);
            }
            mind
        });
        let mut game = Game {
            mode,
            art,
            nav,
            actors,
            me: human.then_some(0),
            watched: 0,
            phase: Phase::Ready,
            time: READY,
            elapsed: 0.0,
            motes: Motes::new(),
            casts: Vec::new(),
            drawn: 0,
            round: 0,
            score: [0, 0],
            won: (0, Why::Time),
            bomb: Bomb::Held(0),
            handed: None,
            shed: None,
            spots: sites.iter().map(|(min, max)| v3((min.x + max.x) * 0.5, min.y, (min.z + max.z) * 0.5)).collect(),
            sites,
            alarm: None,
            calm: 0.0,
            rumors: [[None; SIZE * 2]; 2],
            attacker: mode.first_attacker(),
            feed: Vec::new(),
            effects: Effects::new(seed),
            radio: Radio::default(),
            chat: Chat::new(seed),
            spree: alloc::vec![0; SIZE * 2],
            lone: [None; 2],
            slump: [0; 2],
            tactics: Tactics::new(),
            sweep: Sweep::default(),
            minds,
            grenades: Vec::new(),
            smokes: Vec::new(),
            tossed: Vec::new(),
            badge: None,
            marks: Vec::new(),
            plans: Cell::new(0),
            revive: alloc::vec![0.0; SIZE * 2],
            hit: 0.0,
            lethal: false,
            report: [(0, 0); SIZE * 2],
            hurt: Vec::new(),
            blast: 0.0,
            view: 1.0,
            dead: 0.0,
            flash_turn: 0.0,
            sway: (0.0, 0.0),
            holding: Weapon::Rifle,
            swapped: f32::MAX,
            stride: 0.0,
            light: v3(0.5, 0.5, 0.5),
            around: Around::default(),
            fired: false,
            noises: Vec::new(),
            haptics: Haptics::default(),
            record: 0.0,
            scratch: 0.0,
            walked: alloc::vec![0.0; SIZE * 2],
            gloated: alloc::vec![0.0; SIZE * 2],
            treads: 0,
            beeping: false,
            minimap: scene.minimap.clone().map(Rc::new),
            tags: Vec::new(),
        };
        game.sweep = Sweep::new(&game, scene);
        game.start(scene);
        if game.deathmatch() {
            game.bomb = Bomb::Exploded(Vec3::default());
        }
        if mode == Mode::Walk {
            game.phase = Phase::Fight;
            game.bomb = Bomb::Exploded(Vec3::default());
            game.actors.iter_mut().skip(1).for_each(|actor| actor.health = 0);
            // 出発点の前に 5 人を横一列に並べる（見比べる用）
            let (start, yaw) = (game.actors[0].player.at, game.actors[0].player.yaw);
            let view = Camera::new(start, yaw, 0.0);
            for k in 0..SIZE {
                let at = start + view.forward * 7.0 + view.right * ((k as f32 - 2.0) * 1.25);
                let player = Player::new(at, yaw + core::f32::consts::PI);
                let actor = &mut game.actors[SIZE + k];
                actor.body = Body::new(scene, &player);
                (actor.player, actor.health) = (player, 100);
            }
            if scene.sites.is_empty() {
                game.sites.clear();
            }
        }
        game
    }

    pub fn deathmatch(&self) -> bool {
        matches!(self.mode, Mode::Team(_))
    }

    // 勝つのに要る点
    pub fn goal(&self) -> u32 {
        if self.deathmatch() { GOAL } else { WIN }
    }

    // となりのマップから、歩いてきた続きにする
    pub fn arrive(&mut self, scene: &Scene, player: Player) {
        self.actors[0].body = Body::new(scene, &player);
        self.actors[0].player = player;
        self.light = scene.light_at(self.actors[0].chest());
    }

    // 陣営が、今攻撃側か防御側か
    pub fn side(&self, team: usize) -> usize {
        if team == self.attacker { ATTACK } else { DEFEND }
    }

    // 見ている人の陣営
    pub fn team(&self) -> usize {
        self.actors[self.me.unwrap_or(self.watched)].team
    }

    fn start(&mut self, scene: &Scene) {
        (self.phase, self.time) = (Phase::Ready, READY);
        self.rumors = [[None; SIZE * 2]; 2];
        (self.alarm, self.calm, self.blast, self.dead) = (None, 0.0, 0.0, 0.0);
        self.report.fill((0, 0));
        self.hurt.clear();
        self.feed.clear();
        self.badge = None;
        self.grenades.clear();
        self.smokes.clear();
        self.effects.clear();
        self.tossed.clear();
        self.sweep.reset();

        // 爆弾を置く所を、場所の中から選ぶ
        for (spot, (min, max)) in self.spots.iter_mut().zip(&self.sites) {
            let inside: Vec<Vec3> = self.nav.nodes.iter().filter(|node| !node.edge() && within(node.at, *min, *max)).map(|node| node.at).collect();
            if !inside.is_empty() {
                *spot = inside[self.effects.dice.below(inside.len())];
            }
        }
        for team in 0..2 {
            let side = self.side(team);
            let spawns = if side == ATTACK || scene.defend.is_empty() { &scene.attack } else { &scene.defend };
            let mut used: Vec<Vec3> = Vec::new();
            for i in team * SIZE..(team + 1) * SIZE {
                let spawn = &spawns[i % SIZE % spawns.len()];
                let at = if used.iter().all(|other| flat(*other - spawn.at) > 0.6) { spawn.at } else { self.beside(spawn.at, &used) };
                used.push(at);
                self.actors[i].spawn(scene, at, spawn.yaw);
                if let Some(brain) = &mut self.actors[i].brain {
                    brain.reset();
                }
            }
        }
        // 攻め側に人がいれば、その人が最初に持つ
        let random = self.attacker * SIZE + self.effects.dice.below(SIZE);
        self.bomb = Bomb::Held(self.me.filter(|me| self.actors[*me].team == self.attacker).unwrap_or(random));
        (self.handed, self.shed) = (None, None);
        self.radio.clear();
        self.prepare(scene);
        self.spree.fill(0);
        self.lone = [None; 2];
        self.greet();
        self.watched = self.me.unwrap_or(self.watched);
        self.light = scene.light_at(self.actors[self.watched].chest());
        self.around = Around::default();
    }

    // TDM で生き返らせる。敵から見えず、なるべく遠い所に出す
    fn respawn(&mut self, scene: &Scene, i: usize) {
        let team = self.actors[i].team;
        let enemies: Vec<Vec3> = self.actors.iter().filter(|other| other.team != team && other.alive()).map(|other| other.player.eye()).collect();
        let high = v3(0.0, 1.5, 0.0);
        let own = if self.side(team) == ATTACK || scene.defend.is_empty() { &scene.attack } else { &scene.defend };
        let mut places: Vec<Vec3> = own.iter().map(|spawn| spawn.at).collect();
        let nodes = self.nav.nodes.len();
        for _ in 0..if nodes > 0 { 40 } else { 0 } {
            let node = &self.nav.nodes[self.effects.dice.below(nodes)];
            if !node.edge() {
                places.push(node.at);
            }
        }
        let score = |at: Vec3| {
            let far = enemies.iter().map(|eye| flat(*eye - at)).fold(40.0f32, f32::min);
            let seen = enemies.iter().any(|eye| flat(*eye - at) < 45.0 && sees(scene, *eye, at + high));
            far - if seen { 100.0 } else { 0.0 }
        };
        let Some(at) = places.into_iter().max_by(|a, b| score(*a).total_cmp(&score(*b))) else { return };
        let used: Vec<Vec3> = self.actors.iter().filter(|other| other.alive()).map(|other| other.player.at).collect();
        let at = if used.iter().all(|other| flat(*other - at) > 0.6) { at } else { self.beside(at, &used) };
        // 歩ける所の真ん中を向く
        let middle = self.nav.nodes.iter().fold(Vec3::default(), |sum, node| sum + node.at) * (1.0 / nodes.max(1) as f32);
        let yaw = libm::atan2f(middle.x - at.x, middle.z - at.z);
        self.actors[i].spawn(scene, at, yaw);
        if self.me == Some(i) {
            self.report.fill((0, 0));
        }
        if let Some(brain) = &mut self.actors[i].brain {
            brain.reset();
        }
        self.walked[i] = 0.0;
        if i == self.watched {
            (self.dead, self.badge) = (0.0, None);
            self.hurt.clear();
            self.light = scene.light_at(self.actors[i].chest());
            self.around = Around::default();
        }
    }

    // at の近くの、まだ誰もいない所
    fn beside(&self, at: Vec3, used: &[Vec3]) -> Vec3 {
        let gap = |p: Vec3| flat(p - at);
        self.nav.nodes.iter().map(|node| node.at)
            .filter(|p| (p.y - at.y).abs() < 1.0 && used.iter().all(|other| flat(*other - *p) > 0.9))
            .min_by(|a, b| gap(*a).total_cmp(&gap(*b))).unwrap_or(at)
    }

    pub fn in_site(&self, p: Vec3) -> Option<usize> {
        self.sites.iter().position(|(min, max)| within(p, *min, *max))
    }

    // 陣営の、生きている人数
    pub fn left(&self, team: usize) -> usize {
        self.actors.iter().filter(|actor| actor.team == team && actor.alive()).count()
    }

    // 解除を続けている秒数
    pub fn defusing(&self) -> f32 {
        self.actors.iter().filter(|actor| self.side(actor.team) == DEFEND).map(|actor| actor.act).fold(0.0, f32::max)
    }

    // 道を探すのは重いので、1 周に少しずつにする
    pub fn may_plan(&self) -> bool {
        let left = self.plans.get();
        self.plans.set(left.saturating_sub(1));
        left > 0
    }

    // center の近くで、敵が from から来る道を見張れる所
    // craft は経験。多いほど多くの所を比べ、味方と射線を交わらせ、敵に知られた所を避ける
    pub fn post(&self, scene: &Scene, dice: &mut Dice, me: usize, craft: f32, center: Vec3, from: Vec3) -> Post {
        let near: Vec<u32> = (0..self.nav.nodes.len() as u32).filter(|i| {
            let d = self.nav.nodes[*i as usize].at - center;
            d.y.abs() < 3.0 && (1.5..11.0).contains(&flat(d))
        }).collect();
        let path = self.nav.path(center, from, dice.next() % 4).unwrap_or_default();
        // 道を 1.5 m ごとに区切り、近い方から見えるかを調べる
        let mut points = Vec::new();
        for pair in path.windows(2) {
            let way = pair[1] - pair[0];
            let count = (way.length() / 1.5) as usize + 1;
            points.extend((0..count).map(|i| pair[0] + way * (i as f32 / count as f32)));
        }
        points.truncate(24);
        let mut best = (f32::MIN, Post { at: center, watch: points.last().copied().unwrap_or(from) });
        if near.is_empty() {
            return best.1;
        }
        let high = v3(0.0, 1.5, 0.0);
        let team = self.actors[me].team;
        let known = &self.minds[1 - team].haunts;
        for _ in 0..8 + (craft * 110.0) as usize {
            let node = &self.nav.nodes[near[dice.below(near.len())] as usize];
            if dice.part() < craft * 1.4 && !walled(scene, node.at) {
                continue;
            }
            let eye = node.at + high;
            let Some(watch) = points.iter().rev().step_by(2).find(|p| sees(scene, eye, **p + high)) else { continue };
            let far = flat(*watch - node.at);
            let crowd = self.actors.iter().enumerate().filter(|(i, other)| *i != me && other.team == self.actors[me].team && other.alive() && flat(other.player.at - node.at) < 2.5).count();
            let cross = self.actors.iter().enumerate().any(|(i, other)| {
                let way = v3(other.player.at.x - watch.x, 0.0, other.player.at.z - watch.z);
                let mine = v3(node.at.x - watch.x, 0.0, node.at.z - watch.z);
                i != me && other.team == team && other.alive() && flat(way) < 22.0 && way.unit().dot(mine.unit()).abs() < 0.75
            });
            let stale = known.iter().any(|p| flat(*p - node.at) < 2.5);
            let cover = covered(scene, node.at, *watch);
            let score = -(far - 13.0).abs() * 0.5 + cover as i32 as f32 * craft * 12.0 + (cross as i32 - stale as i32) as f32 * craft * 4.0 - crowd as f32 * 4.0 + sees(scene, eye, center + v3(0.0, 0.6, 0.0)) as i32 as f32 * if self.side(team) == ATTACK { 9.0 } else { 3.0 } + dice.part() * 5.0;
            if score > best.0 {
                best = (score, Post { at: node.at, watch: *watch });
            }
        }
        best.1
    }

    // 味方が最近見た敵のうち、ここから狙えそうな近い所
    pub fn rumor(&self, me: usize, eye: Vec3) -> Option<Vec3> {
        self.rumors[self.actors[me].team].iter().flatten().filter(|rumor| rumor.age < 2.5).map(|rumor| rumor.at).filter(|at| (*at - eye).length() < 18.0).min_by(|a, b| (*a - eye).length().total_cmp(&(*b - eye).length()))
    }

    // enemy を、from にいる味方とは別の角度から撃てる、me から近い所
    pub fn angle(&self, scene: &Scene, who: usize, craft: f32, enemy: Vec3, from: Vec3) -> Option<Vec3> {
        let me = self.actors[who].player.at;
        let face = v3(from.x - enemy.x, 0.0, from.z - enemy.z).unit();
        let mut near: Vec<(f32, Vec3)> = self.nav.nodes.iter().filter(|node| !node.edge()).map(|node| node.at).filter(|p| {
            let way = v3(p.x - enemy.x, 0.0, p.z - enemy.z);
            let far = way.length();
            (4.0..12.0).contains(&far) && (p.y - enemy.y).abs() < 2.5 && way.dot(face) < far * 0.35 && flat(*p - me) < 20.0
        }).map(|p| (flat(p - me), p)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let step = near.len() / 30 + 1;
        let mut open = near.into_iter().step_by(step).map(|(_, p)| p).filter(|p| !self.crowded(who, *p, 1.6) && sees(scene, *p + v3(0.0, 1.5, 0.0), enemy + v3(0.0, 1.3, 0.0))).peekable();
        // 上手い人は、物陰のある所まで選ぶ
        let first = open.peek().copied();
        open.find(|p| craft < 0.35 || covered(scene, *p, enemy)).or(first)
    }

    // at のそばに、ほかの味方がいるか
    pub fn crowded(&self, me: usize, at: Vec3, far: f32) -> bool {
        self.actors.iter().enumerate().any(|(i, other)| i != me && other.team == self.actors[me].team && other.alive() && flat(other.player.at - at) < far)
    }

    // at の近くにいると知らされている敵
    pub fn threat(&self, team: usize, at: Vec3) -> Option<Vec3> {
        self.rumors[team].iter().flatten().filter(|rumor| rumor.age < 4.0).map(|rumor| rumor.at).filter(|p| (*p - at).length() < 30.0).min_by(|a, b| (*a - at).length().total_cmp(&(*b - at).length()))
    }

    // 陣営の誰かが、最近見た敵の場所
    pub fn seen(&self, team: usize) -> impl Iterator<Item = Vec3> + '_ {
        self.rumors[team].iter().flatten().filter(|rumor| rumor.age < 2.0).map(|rumor| rumor.at)
    }

    // i がいる所の呼び名
    pub fn place(&self, i: usize) -> Area {
        self.area(self.actors[i].player.at)
    }

    // 弾の通り道に味方がいるか
    pub fn blocked(&self, me: usize, eye: Vec3, to: Vec3) -> bool {
        let far = (to - eye).length();
        let dir = (to - eye) * (1.0 / far.max(0.01));
        self.actors.iter().enumerate().any(|(i, other)| {
            let gap = other.chest() - eye;
            let along = gap.dot(dir);
            i != me && other.team == self.actors[me].team && other.alive() && (0.0..far).contains(&along) && flat(gap - dir * along) < 0.35
        })
    }

    // 2 点の間に、立体も煙もないか
    pub fn sees(&self, scene: &Scene, from: Vec3, to: Vec3) -> bool {
        !self.smokes.iter().any(|smoke| smoke.hides(from, to)) && sees(scene, from, to)
    }

    // 自分の照準の真ん中が、見えている敵の体に重なっているか。目がくらんでいる間と、銃でないときは重ならない
    pub fn aimed(&self, scene: &Scene) -> bool {
        let Some(me) = self.me.filter(|me| self.actors[*me].alive()) else { return false };
        let actor = &self.actors[me];
        if !actor.weapon.gun() || actor.blind > 0.0 {
            return false;
        }
        let camera = actor.camera();
        let range = actor.weapon.spec().range;
        let limit = scene.trace(camera.eye, camera.forward, range).map_or(range, |hit| hit.far);
        self.actors.iter().enumerate().filter(|(_, other)| other.team != actor.team && other.alive()).any(|(i, other)| {
            other.body.trace(camera.eye, camera.forward, &self.art.models, CAST[i % SIZE]).is_some_and(|shot| {
                shot.far < limit && !self.smokes.iter().any(|smoke| smoke.hides(camera.eye, camera.eye + camera.forward * shot.far))
            })
        })
    }

    fn toss(&mut self, scene: &Scene, i: usize, kind: Toss, speed: Option<Vec3>) {
        let actor = &mut self.actors[i];
        let count = if kind == Toss::Smoke { &mut actor.smokes } else { &mut actor.flashes };
        if *count == 0 || actor.health <= 0 || self.phase != Phase::Fight {
            return;
        }
        *count -= 1;
        actor.wait = actor.wait.max(0.5);
        let (at, team) = (actor.player.eye(), actor.team);
        let speed = speed.unwrap_or_else(|| grenade::ahead(actor.camera().forward));
        let to = grenade::land(scene, at, speed);
        self.tossed.push(Tossed { kind, team, to, age: 0.0 });
        self.grenades.push(Grenade { kind, team, at, speed, age: 0.0 });
    }

    // 投げ物を進め、時間が来たら開く
    fn burst(&mut self, scene: &Scene, seconds: f32) {
        grenade::age(&mut self.tossed, seconds);
        self.smokes.iter_mut().for_each(|smoke| smoke.age += seconds);
        self.smokes.retain(|smoke| !smoke.over());
        for mut grenade in core::mem::take(&mut self.grenades) {
            grenade::fly(scene, &mut grenade.at, &mut grenade.speed, seconds);
            grenade.age += seconds;
            if grenade.age < grenade::FUSE {
                self.grenades.push(grenade);
                continue;
            }
            let at = grenade.at;
            let smoke = grenade.kind == Toss::Smoke;
            self.suspect(1 - grenade.team, at);
            self.noises.push(Noise { sound: Sound::Pop, at: Some(at), level: if smoke { 0.3 } else { 1.0 } });
            if smoke {
                let at = at + v3(0.0, 1.2, 0.0);
                self.smokes.push(Smoke { at, age: 0.0, light: probe(scene, at, SMOKE) });
                continue;
            }
            self.effects.burst(at, v3(0.0, 1.0, 0.0), v3(0.8, 0.8, 0.8), 14);
            for i in 0..self.actors.len() {
                let actor = &self.actors[i];
                let (eye, way) = (actor.player.eye(), at - actor.player.eye());
                let far = way.length();
                if !actor.alive() || far > 28.0 || !self.sees(scene, eye, at + v3(0.0, 0.1, 0.0)) {
                    continue;
                }
                // 正面で見るほど長い。味方は声を聞いて目をそらす
                let face = ((actor.camera().forward.dot(way) / far.max(0.1) + 0.3) / 1.1).clamp(0.12, 1.0);
                let own = if actor.team == grenade.team { 0.25 } else { 1.0 };
                let blind = 1.7 * face * own * (1.15 - far / 28.0).min(1.0);
                self.haptics.flash |= self.me == Some(i);
                self.actors[i].blind = self.actors[i].blind.max(blind);
            }
        }
    }

    // 音を鳴らす。目を借りている兵士の音は、耳元で鳴る
    fn noise(&mut self, sound: Sound, who: usize, level: f32) {
        let at = (who != self.watched).then(|| self.actors[who].chest());
        self.noises.push(Noise { sound, at, level });
    }

    // 大きな音を、敵が聞く
    fn loud(&mut self, who: usize, at: Vec3) {
        let team = self.actors[who].team;
        for other in self.actors.iter_mut().filter(|other| other.team != team && other.alive()) {
            let far = flat(other.player.at - at);
            if let Some(brain) = &mut other.brain {
                brain.hear(at, far);
            }
        }
    }

    // 歩いた分の足音
    fn tread(&mut self, i: usize, seconds: f32) {
        let player = &self.actors[i].player;
        if !self.actors[i].alive() || !player.grounded() {
            return;
        }
        let pace = player.pace();
        self.walked[i] += pace * SPEED * seconds;
        if self.walked[i] >= STRIDE {
            self.walked[i] = 0.0;
            self.treads += 1;
            // ゆっくり歩けば、足音はしない
            if self.actors[i].quiet || pace < QUIET {
                return;
            }
            self.noise(Sound::Step(self.treads), i, pace.min(1.0));
            let (team, at) = (self.actors[i].team, self.actors[i].player.at);
            for other in self.actors.iter_mut().filter(|other| other.team != team && other.alive()) {
                let far = flat(other.player.at - at) + (other.player.at.y - at.y).abs() * 2.0;
                if let Some(brain) = &mut other.brain {
                    brain.tread(i, at, far);
                }
            }
        }
    }

    pub fn step(&mut self, scene: &Scene, input: Input, seconds: f32) {
        self.noises.clear();
        self.elapsed += seconds;
        if self.mode == Mode::Walk {
            let input = Input { fire: false, reload: false, act: false, aim: false, weapon: None, wheel: 0, ..input };
            self.actors[0].step(scene, input, seconds, false);
            self.tread(0, seconds);
            self.view(scene, input, input, seconds);
            return;
        }
        self.plans.set(2);
        self.phase_step(scene, seconds);

        let mut mine = Input::default();
        for i in 0..self.actors.len() {
            let mut input = if self.me == Some(i) {
                input
            } else if let Some(mut brain) = self.actors[i].brain.take() {
                let input = if self.actors[i].alive() && self.phase != Phase::End { brain.think(i, self, scene, seconds) } else { Input::default() };
                for (say, enemies) in brain.out.drain(..) {
                    self.speak(i, say, enemies);
                }
                self.actors[i].brain = Some(brain);
                input
            } else {
                Input::default()
            };
            if self.phase == Phase::Ready {
                input = Input { turn: input.turn, look: input.look, reload: input.reload, aim: input.aim, weapon: input.weapon, wheel: input.wheel, drop: input.drop, ..Input::default() };
            } else if self.phase == Phase::End {
                input = Input::default();
            }
            if let Some((kind, speed)) = input.toss {
                self.toss(scene, i, kind, speed);
            }
            if input.drop && self.bomb == Bomb::Held(i) {
                self.shed_bomb(scene, i);
            }
            let acting = self.act(i, input.act, seconds);
            if acting {
                (input.forward, input.side, input.jump, input.fire) = (0.0, 0.0, false, false);
            }
            let defusing = match self.bomb {
                Bomb::Planted { at, .. } if acting && self.side(self.actors[i].team) == DEFEND => Some(at),
                _ => None,
            };
            self.actors[i].body.defuse(defusing);
            // 手が届くところまで、足音を立てずに寄る
            if let Some(at) = defusing {
                let player = &self.actors[i].player;
                let gap = v3(at.x - player.at.x, 0.0, at.z - player.at.z);
                if gap.length() > 0.6 {
                    let (way, facing) = (gap.unit() * 0.8, Camera::new(Vec3::default(), player.yaw, 0.0));
                    (input.forward, input.side, input.walk) = (way.dot(facing.forward), way.dot(facing.right), true);
                }
            }
            if i == self.watched {
                mine = input;
            }
            let (before, bolt, weapon) = (self.actors[i].reload, self.actors[i].bolt, self.actors[i].weapon);
            for _ in 0..self.actors[i].step(scene, input, seconds, self.phase == Phase::Ready) {
                self.shoot(scene, i);
            }
            let after = self.actors[i].reload;
            if after > before {
                self.noise(Sound::MagazineOut, i, 1.0);
                self.haptics.magazine_out |= self.me == Some(i);
            } else if before > INSERT && after <= INSERT && self.actors[i].weapon == weapon {
                self.noise(Sound::MagazineIn, i, 1.0);
                self.haptics.magazine_in |= self.me == Some(i);
            }
            if bolt > 0.0 && self.actors[i].bolt <= 0.0 && self.actors[i].weapon == weapon {
                self.noise(Sound::Bolt, i, 1.0);
                self.haptics.bolt |= self.me == Some(i);
            }
            self.tread(i, seconds);
            // 回しているターンテーブルの曲は、銃声のように敵に届く。死体の上で流すと煽りになる
            if self.actors[i].alive() && self.actors[i].music {
                self.loud(i, self.actors[i].camera().eye);
                self.gloated[i] += seconds;
                if self.gloated[i] >= GLOAT {
                    self.gloated[i] = 0.0;
                    self.gloat(scene, i);
                }
            } else {
                self.gloated[i] = 0.0;
            }
        }
        self.survey(scene, seconds);
        let beeping = matches!(self.bomb, Bomb::Planted { left, .. } if beep(left));
        if let (Bomb::Planted { at, .. }, true) = (self.bomb, beeping && !self.beeping) {
            self.noises.push(Noise { sound: Sound::Beep, at: Some(at), level: 1.0 });
        }
        self.beeping = beeping;
        self.part(seconds);
        self.burst(scene, seconds);
        self.carry(seconds);
        self.rumors.iter_mut().flatten().flatten().for_each(|rumor| rumor.age += seconds);
        self.calm -= seconds;
        if self.calm <= 0.0 {
            self.alarm = None;
        }
        if !self.deathmatch() {
            self.lead(seconds);
        }
        self.listen(seconds);
        self.gossip(seconds);
        self.effects.step(seconds);
        self.view(scene, input, mine, seconds);
    }

    fn phase_step(&mut self, scene: &Scene, seconds: f32) {
        if self.phase == Phase::End {
            return;
        }
        if self.deathmatch() {
            self.time -= seconds;
            if self.phase == Phase::Ready && self.time <= 0.0 {
                (self.phase, self.time) = (Phase::Fight, MATCH);
            } else if self.phase == Phase::Fight {
                for i in 0..self.actors.len() {
                    self.revive[i] -= seconds;
                    if !self.actors[i].alive() && self.revive[i] <= 0.0 {
                        self.respawn(scene, i);
                    }
                }
                if self.time <= 0.0 || self.score.iter().any(|score| *score >= GOAL) {
                    self.phase = Phase::End;
                    self.farewell();
                }
            }
            return;
        }
        let mut seconds = seconds;
        if let (Phase::Fight, Bomb::Planted { at, left }) = (self.phase, self.bomb) {
            self.bomb = Bomb::Planted { at, left: left - seconds };
            self.effects.prepare(scene, at + LIFT, 16);
            if left <= seconds {
                self.explode(scene, at);
            }
            seconds = 0.0; // 置いた後は、爆弾の時間だけが進む
        }
        self.time -= seconds;
        if self.phase == Phase::Fight {
            let left = |side: usize| self.actors.iter().filter(|a| self.side(a.team) == side && a.alive()).count();
            let planted = matches!(self.bomb, Bomb::Planted { .. });
            if left(ATTACK) == 0 && !planted {
                self.settle(DEFEND, Why::Killed);
            } else if left(DEFEND) == 0 {
                self.settle(ATTACK, Why::Killed);
            } else if self.time <= 0.0 && !planted {
                self.settle(DEFEND, Why::Time);
            }
        }
        if self.time > 0.0 {
            return;
        }
        match self.phase {
            Phase::Ready => (self.phase, self.time) = (Phase::Fight, FIGHT),
            Phase::Over => {
                self.round += 1;
                if self.score.iter().any(|score| *score >= WIN) {
                    self.phase = Phase::End;
                    self.farewell();
                    return;
                }
                if self.round == HALF {
                    self.attacker = 1 - self.attacker;
                    self.minds.iter_mut().for_each(Mind::swap);
                }
                self.start(scene);
            }
            _ => {}
        }
    }

    fn settle(&mut self, side: usize, why: Why) {
        if self.phase != Phase::Fight {
            return;
        }
        let team = if side == ATTACK { self.attacker } else { 1 - self.attacker };
        self.score[team] += 1;
        for actor in &mut self.actors {
            if let Some(brain) = &mut actor.brain {
                brain.stir(if actor.team == team { 0.05 } else { -0.05 });
            }
        }
        self.recall();
        self.won = (team, why);
        self.review(team);
        (self.phase, self.time) = (Phase::Over, OVER);
    }

    // i が、part の割合でチャットに書く。無口な人ほど書かない
    fn chatter(&mut self, i: usize, topic: Topic, to: Option<usize>, part: f32) {
        self.retort(i, topic, to, part, 0);
    }

    fn retort(&mut self, i: usize, topic: Topic, to: Option<usize>, part: f32, depth: u32) {
        let Some(brain) = &self.actors[i].brain else { return };
        // 撃ち合っている間は、打つ暇がない
        if self.actors[i].alive() && self.phase == Phase::Fight && brain.fights() {
            return;
        }
        if self.chat.dice.part() < part * between(0.25, 1.3, brain.base.talk) {
            self.chat.write(i, &brain.base, brain.lang, brain.heat, topic, to, depth);
        }
    }

    // 陣営の中の 1 人。except は除く
    fn mate(&mut self, team: usize, except: usize) -> usize {
        let i = team * SIZE + self.chat.dice.below(SIZE);
        if i == except { team * SIZE + (i + 1) % SIZE } else { i }
    }

    // ラウンドの始まり。挨拶は最初だけ
    fn greet(&mut self) {
        if self.round == 0 {
            for i in 0..self.actors.len() {
                self.chatter(i, Topic::Hello, None, 0.3);
            }
        }
    }

    // 倒した人と倒された人
    fn trash(&mut self, by: usize, who: usize) {
        self.spree[by] += 1;
        let team = self.actors[by].team;
        if self.spree[by] == 3 {
            let mate = self.mate(team, by);
            self.chatter(mate, Topic::Spree, Some(by), 0.25);
        }
        self.chatter(who, Topic::Died, Some(by), 0.15);
        self.chatter(by, Topic::Kill, Some(who), 0.1);
        // 1 人で残った
        for team in 0..2 {
            let left = |team: usize| self.actors.iter().enumerate().filter(move |(_, a)| a.team == team && a.alive());
            if self.lone[team].is_none() && left(team).count() == 1 {
                self.lone[team] = left(team).next().map(|(i, _)| (i, left(1 - team).count()));
            }
        }
    }

    // ラウンドの決着
    fn review(&mut self, winner: usize) {
        let loser = 1 - winner;
        (self.slump[winner], self.slump[loser]) = (0, self.slump[loser] + 1);
        if let Some((hero, _)) = self.lone[winner].filter(|(_, enemies)| *enemies > 1) {
            let (mate, enemy) = (self.mate(winner, hero), self.mate(loser, hero));
            self.chatter(mate, Topic::Clutch, Some(hero), 0.6);
            self.chatter(enemy, Topic::Robbed, Some(hero), 0.25);
        }
        let i = self.mate(loser, SIZE * 2);
        let mate = self.mate(loser, i);
        self.chatter(i, if self.slump[loser] >= 3 { Topic::Slump } else { Topic::Lost }, Some(mate), 0.35);
    }

    fn farewell(&mut self) {
        for i in 0..self.actors.len() {
            let team = self.actors[i].team;
            let topic = if self.score[team] > self.score[1 - team] { Topic::Victory } else { Topic::Defeat };
            self.chatter(i, topic, None, 0.9);
        }
    }

    // 届いたチャットに、心が動いたり、言い返したりする
    fn gossip(&mut self, seconds: f32) {
        for line in self.chat.step(seconds) {
            if line.tone != Tone::Rude {
                continue;
            }
            let team = self.actors[line.who].team;
            let other = if line.topic.open() { 1 - team } else { team };
            let to = line.to.filter(|to| self.actors[*to].team == other);
            for (i, actor) in self.actors.iter_mut().enumerate().filter(|(i, actor)| *i != line.who && actor.team == other) {
                if let Some(brain) = &mut actor.brain {
                    brain.stir(if to == Some(i) { 0.07 } else { 0.015 });
                }
            }
            // 言い返すのは、たまに 1 回だけ
            if line.depth >= 1 {
                continue;
            }
            let target = to.unwrap_or_else(|| self.mate(other, line.who));
            let topic = if line.topic.open() { Topic::Retort } else { Topic::Defend };
            let part = if self.me == Some(line.who) { 0.6 } else { 0.2 }; // 人に煽られると、言い返したくなる
            self.retort(target, topic, Some(line.who), part, line.depth + 1);
        }
    }

    // 爆弾を置く、止める。操作中なら true
    fn act(&mut self, i: usize, act: bool, seconds: f32) -> bool {
        let actor = &self.actors[i];
        let (at, side) = (actor.player.at, self.side(actor.team));
        let ready = act && self.phase == Phase::Fight && actor.alive() && actor.player.grounded();
        let (can, long) = match self.bomb {
            Bomb::Held(index) => (index == i && self.in_site(at).is_some(), PLANT),
            Bomb::Planted { at: spot, .. } => (side == DEFEND && (spot - at).length() < ARM, DEFUSE),
            _ => (false, 1.0),
        };
        if !ready || !can {
            self.actors[i].act = 0.0;
            return false;
        }
        let before = self.actors[i].act;
        self.actors[i].act += seconds;
        // 爆弾に触った音
        if before < 0.4 && self.actors[i].act >= 0.4 {
            self.noise(Sound::MagazineIn, i, 0.8);
            self.touched(i, at);
        }
        if self.actors[i].act >= long {
            self.haptics.objective |= self.me == Some(i);
            self.actors[i].act = 0.0;
            match self.bomb {
                Bomb::Held(_) => self.bomb = Bomb::Planted { at: at + self.ahead(i) * 0.45, left: FUSE },
                Bomb::Planted { at, .. } => {
                    self.bomb = Bomb::Defused(at);
                    self.settle(DEFEND, Why::Defused);
                }
                _ => {}
            }
        }
        true
    }

    // 爆弾に触った音を、近くの敵が聞く。置く音なら、守りが寄る
    fn touched(&mut self, i: usize, at: Vec3) {
        let team = self.actors[i].team;
        let mut heard = false;
        for other in self.actors.iter_mut().filter(|other| other.team != team && other.alive() && flat(other.player.at - at) < 26.0) {
            heard = true;
            if let Some(brain) = &mut other.brain {
                brain.hear(at, 0.0);
            }
        }
        let site = self.in_site(at).filter(|_| heard && self.side(team) == ATTACK && self.tactics.hold <= 0.0);
        if site.is_some() {
            (self.alarm, self.calm) = (site, 8.0);
        }
    }

    // 煙の中で、外から見えないか
    pub fn cloaked(&self, at: Vec3) -> bool {
        self.smokes.iter().any(|smoke| smoke.wraps(at))
    }

    // 敵が置いている最中の秒数
    pub fn planting(&self) -> f32 {
        self.actors.iter().filter(|actor| self.side(actor.team) == ATTACK).map(|actor| actor.act).fold(0.0, f32::max)
    }

    fn ahead(&self, i: usize) -> Vec3 {
        Camera::new(Vec3::default(), self.actors[i].player.yaw, 0.0).forward
    }

    // 爆弾で今できること。できるなら、かかる秒数を返す
    pub fn chance(&self, i: usize) -> Option<f32> {
        let actor = &self.actors[i];
        if !actor.alive() || self.phase != Phase::Fight {
            return None;
        }
        match self.bomb {
            Bomb::Held(index) if index == i && self.in_site(actor.player.at).is_some() => Some(PLANT),
            Bomb::Planted { at, .. } if self.side(actor.team) == DEFEND && (at - actor.player.at).length() < ARM => Some(DEFUSE),
            _ => None,
        }
    }

    // 持っている爆弾を、向いている方へ少し投げて落とす
    fn shed_bomb(&mut self, scene: &Scene, i: usize) {
        const THROW: f32 = 1.6;
        let player = &self.actors[i].player;
        let from = player.at + v3(0.0, 1.0, 0.0);
        let way = Camera::new(Vec3::default(), player.yaw, 0.0).forward;
        let far = scene.trace(from, way, THROW).map_or(THROW, |hit| (hit.far - 0.3).max(0.0));
        let at = from + way * far;
        let down = scene.trace(at, v3(0.0, -1.0, 0.0), 20.0).map_or(1.0, |hit| hit.far);
        (self.bomb, self.shed) = (Bomb::Dropped(at - v3(0.0, down, 0.0)), Some(i));
    }

    // 落ちている爆弾を拾う。渡している間は、渡した相手だけが拾える
    fn carry(&mut self, seconds: f32) {
        self.handed = self.handed.map(|(who, left)| (who, left - seconds)).filter(|(who, left)| *left > 0.0 && self.actors[*who].alive() && matches!(self.bomb, Bomb::Dropped(_)));
        if let Bomb::Dropped(spot) = self.bomb {
            let near = |a: &Actor| (a.player.at - spot).length() < 0.9;
            self.shed = self.shed.filter(|i| near(&self.actors[*i]));
            let found = self.actors.iter().enumerate().position(|(i, a)| a.alive() && self.side(a.team) == ATTACK && near(a) && self.shed != Some(i) && self.handed.is_none_or(|(who, _)| who == i));
            if let Some(i) = found {
                self.bomb = Bomb::Held(i);
            }
        }
    }

    // 重なった兵士どうしを離す
    fn part(&mut self, seconds: f32) {
        for i in 0..self.actors.len() {
            for j in 0..i {
                let gap = self.actors[i].player.at - self.actors[j].player.at;
                let far = flat(gap);
                if far > 0.55 || gap.y.abs() > 1.5 || !self.actors[i].alive() || !self.actors[j].alive() {
                    continue;
                }
                let way = if far > 0.01 { v3(gap.x, 0.0, gap.z) * (1.0 / far) } else { v3(1.0, 0.0, 0.0) };
                let push = way * ((0.55 - far) * 0.5 * (seconds * 10.0).min(1.0));
                self.actors[i].player.at = self.actors[i].player.at + push;
                self.actors[j].player.at = self.actors[j].player.at - push;
            }
        }
    }

    // 撃ち始めるまでの時間と、最初の狙いのずれに掛ける値。
    // 攻められると読んで構えた場所では小さく、手薄にした場所では虚を突かれて大きい
    pub fn poise(&self, me: usize) -> f32 {
        let actor = &self.actors[me];
        let Some(heavy) = self.tactics.heavy.filter(|_| self.side(actor.team) == DEFEND && matches!(self.bomb, Bomb::Held(_) | Bomb::Dropped(_))) else { return 1.0 };
        match (0..self.spots.len()).find(|i| flat(self.spots[*i] - actor.player.at) < 18.0) {
            Some(site) if site == heavy => 0.65,
            Some(_) => 2.3,
            None => 1.0,
        }
    }

    // 持ち場に残る人か。同じ場所を守る中で、積極的でない方から 1 人。厚く守る場所なら 2 人
    pub fn anchor(&self, me: usize) -> bool {
        let site = self.tactics.bases[me % SIZE].1;
        let drive = |i: usize| self.actors[i].brain.as_ref().map_or(1.0, |brain| brain.traits.drive);
        let team = self.actors[me].team;
        let calmer = (team * SIZE..(team + 1) * SIZE).filter(|i| *i != me && self.actors[*i].alive() && self.tactics.bases[*i % SIZE].1 == site && drive(*i) < drive(me)).count();
        // 向こうの守りがいなくなったか、敵が大勢で来ているなら、残る意味がない
        if let Some(alarm) = self.alarm.filter(|alarm| Some(*alarm) != site) {
            let guarded = (team * SIZE..(team + 1) * SIZE).any(|i| self.actors[i].alive() && flat(self.actors[i].player.at - self.spots[alarm]) < 22.0);
            // 厚く守る場所では、ここに来ると信じているので、確かな知らせがあるまで残る
            let known = self.known(team, alarm, 6.0);
            let sure = if site == self.tactics.heavy { known >= 3 } else { !guarded || known >= 3 };
            if sure || self.left(team) == 1 {
                return false;
            }
        }
        site.is_some() && calmer < if site == self.tactics.heavy { 2 } else { 1 }
    }

    // 人が無線で言う。敵の発見は、今画面に見えている敵を伝える
    pub fn order(&mut self, scene: &Scene, say: Say) {
        self.tell(scene, say, true);
    }

    // プレイヤーが打った文。味方へなら、words のうちの近い言葉を無線でも伝える。open なら全体に出すだけ
    pub fn write(&mut self, scene: &Scene, text: String, words: &[Say], open: bool) {
        let Some(me) = self.me else { return };
        let say = crate::radio::guess(&text, words).filter(|_| !open).and_then(|say| self.tell(scene, say, false));
        self.chat.post(me, text, say, open);
    }

    // 言えたら、言った言葉を返す。見えている敵がいなければ、敵の報告は言えない。倒れた後は ghost の言葉だけ
    fn tell(&mut self, scene: &Scene, say: Say, shown: bool) -> Option<Say> {
        let me = self.me.filter(|me| self.actors[*me].alive() || say.ghost())?;
        let (eye, facing) = (self.actors[me].player.eye(), self.camera().forward);
        let team = self.actors[me].team;
        let (mut say, mut enemies) = (say, Vec::new());
        if let Say::Seen(_, 0) | Say::Help(_) = say {
            enemies = self.actors.iter().enumerate().filter(|(_, other)| other.team != team && other.alive()).filter(|(_, other)| {
                let way = (other.chest() - eye).unit();
                way.dot(facing) > 0.6 && (self.sees(scene, eye, other.chest()) || self.sees(scene, eye, other.head()))
            }).map(|(i, other)| (i, other.player.at)).collect();
            say = match (say, enemies.first()) {
                (Say::Help(_), _) => Say::Help(self.area(self.actors[me].player.at)),
                (_, Some((_, at))) => Say::Seen(self.area(*at), enemies.len()),
                _ => return None,
            };
        }
        self.send(me, say, enemies, shown);
        Some(say)
    }

    fn shoot(&mut self, scene: &Scene, who: usize) {
        let weapon = self.actors[who].weapon;
        if weapon == Weapon::Turntable {
            self.loud(who, self.actors[who].camera().eye);
            self.gloat(scene, who);
            self.noise(Sound::Vocal, who, 1.0);
            return;
        }
        if self.me == Some(who) {
            self.haptics.shot = weapon as u8 + 1;
        }
        let range = weapon.spec().range;
        let camera = self.actors[who].camera();
        let spread = self.actors[who].spread();
        let (dx, dy) = loop {
            let (x, y) = (self.effects.dice.side(), self.effects.dice.side());
            if x * x + y * y <= 1.0 {
                break (x * spread, y * spread);
            }
        };
        let dir = (camera.forward + camera.right * dx + camera.up * dy).unit();

        let wall = scene.trace(camera.eye, dir, range);
        let limit = wall.as_ref().map_or(range, |hit| hit.far);
        let team = self.actors[who].team;
        let near = self.actors.iter().enumerate().filter(|(_, other)| other.team != team && other.alive())
            .filter_map(|(i, other)| Some((i, other.body.trace(camera.eye, dir, &self.art.models, CAST[i % SIZE])?)))
            .filter(|(_, shot)| shot.far < limit)
            .min_by(|a, b| a.1.far.total_cmp(&b.1.far));
        let corpse = self.actors.iter().enumerate().filter(|(_, other)| other.team != team && !other.alive())
            .filter_map(|(i, other)| Some((i, other.body.corpse(camera.eye, dir)?)))
            .filter(|(_, far)| *far < limit)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let end = if let Some((i, shot)) = near {
            let at = camera.eye + dir * shot.far;
            self.effects.burst(at, -dir, v3(0.30, 0.025, 0.015) * self.level(), 0);
            if weapon.gun() {
                if who == self.watched {
                    self.noise(Sound::Hit, who, 1.0);
                } else if i == self.watched {
                    self.noise(Sound::Hurt, i, 1.0);
                }
            }
            self.wound(scene, i, who, weapon.damage(shot.place), shot.place == Place::Head, dir);
            at
        } else if let Some((i, far)) = corpse {
            let at = camera.eye + dir * far;
            self.effects.burst(at, -dir, v3(0.30, 0.025, 0.015) * self.level(), 0);
            self.insult(scene, i, who);
            at
        } else if let Some(hit) = wall.filter(|_| weapon.gun()) {
            let at = camera.eye + dir * hit.far;
            let light = scene.light_at(at + hit.normal * 0.1);
            self.effects.burst(at, hit.normal, v3(0.50, 0.46, 0.40) * (light.x + light.y + light.z).clamp(0.1, 3.0) * 0.33, 5);
            if let Some((face, s, t)) = scene.face_at(at, hit.normal) {
                let dice = &mut self.effects.dice;
                let mark = Mark { s, t, size: 0.030 * (1.0 + dice.side() * 0.2), turn: dice.side() * 3.1 };
                self.marks.push((face, mark));
            }
            at
        } else {
            camera.eye + dir * range
        };
        let eyes = who == self.watched;
        let muzzle = if eyes { camera.eye + camera.forward * 0.9 + camera.right * 0.11 - camera.up * 0.09 } else { self.actors[who].body.muzzle().0 };
        self.effects.tracer(muzzle, end);
        if eyes {
            // スナイパーの薬莢は、次の弾を送るまで出ない
            if weapon != Weapon::Sniper {
                self.effects.shell(&camera, self.level());
            }
            self.flash_turn = self.effects.dice.side() * 3.0;
        }
        self.loud(who, camera.eye);
        let (side, rise) = (self.effects.dice.side(), self.effects.dice.side());
        self.actors[who].recoil(side, rise);
        let sound = match weapon {
            Weapon::Sniper => Sound::Sniper,
            Weapon::Pistol => Sound::Pistol,
            _ => Sound::Rifle,
        };
        self.noise(sound, who, 1.0);
        if weapon == Weapon::Sniper {
            self.actors[who].bolt = BOLT;
        }
    }

    // 足元の敵の死体を煽る
    fn gloat(&mut self, scene: &Scene, who: usize) {
        let (team, at) = (self.actors[who].team, self.actors[who].player.at);
        let under: Vec<usize> = (0..self.actors.len()).filter(|i| {
            let other = &self.actors[*i];
            other.team != team && !other.alive() && flat(other.player.at - at) < ABOVE && (other.player.at.y - at.y).abs() < ABOVE
        }).collect();
        for i in under {
            self.insult(scene, i, who);
        }
    }

    // 倒れた体が by に煽られた。本人と、見ていた味方が熱くなる。本人は、たまに全体チャットで反応する。煽った人は気分が良くなる
    fn insult(&mut self, scene: &Scene, who: usize, by: usize) {
        if let Some(brain) = &mut self.actors[by].brain {
            brain.gloated();
        }
        let recent = self.chat.log.iter().any(|line| line.who == who && line.topic == Topic::Mocked && line.age < MOCKED);
        if !recent {
            self.chatter(who, Topic::Mocked, None, 0.5);
        }
        let (team, at) = (self.actors[who].team, self.actors[who].player.at + v3(0.0, 0.5, 0.0));
        for (i, other) in self.actors.iter_mut().enumerate().filter(|(_, other)| other.team == team) {
            let saw = i != who && other.alive() && flat(other.player.at - at) < 30.0 && sees(scene, other.player.eye(), at);
            if let Some(brain) = other.brain.as_mut().filter(|_| saw || i == who) {
                brain.stir(if saw { 0.04 } else { 0.09 });
            }
        }
    }

    fn wound(&mut self, scene: &Scene, who: usize, by: usize, damage: i32, head: bool, dir: Vec3) {
        let from = self.actors[by].player.eye();
        let actor = &mut self.actors[who];
        if who != by {
            let lost = damage.min(actor.health);
            if self.me == Some(by) {
                self.report[who].0 += lost;
            } else if self.me == Some(who) {
                self.report[by].1 += lost;
            }
        }
        actor.health -= damage;
        actor.flinch = 0.32;
        if let Some(brain) = &mut actor.brain {
            brain.hurt(from, by);
        }
        let dead = !actor.alive();
        if dead {
            actor.health = 0;
            actor.deaths += 1;
            self.revive[who] = REVIVE;
            actor.act = 0.0;
            actor.body.die(scene, dir);
            if let Some(brain) = &mut actor.brain {
                brain.fell();
            }
            let at = actor.player.at;
            let team = self.actors[who].team;
            self.rumors[1 - team][who] = None;
            if self.deathmatch() && by != who {
                self.score[1 - team] += 1;
            }
            if by != who {
                self.actors[by].kills += 1;
                // 倒された人も、ラウンドの後で話す
                self.witness(1 - team, who, at);
                self.witness(team, by, self.actors[by].player.at);
                let (area, defending) = (self.area(at), self.side(self.actors[by].team) == DEFEND);
                let last = self.left(1 - team) == 1;
                if let Some(brain) = &mut self.actors[by].brain {
                    brain.scored(Say::Killed(area), defending, last);
                    brain.mock(who);
                }
                self.praise(by);
                self.trash(by, who);
                let enemy = self.actors[by].player.at;
                self.minds[team].haunt(enemy);
                self.minds[1 - team].haunt(at);
                // 守っていた人が倒されたら、そこへ来ている
                let fallen = (0..self.spots.len()).find(|i| flat(self.spots[*i] - at) < 22.0);
                if let Some(site) = fallen.filter(|_| !defending && self.tactics.hold <= 0.0 && !matches!(self.bomb, Bomb::Planted { .. })) {
                    (self.alarm, self.calm) = (Some(site), 20.0);
                }
                for other in self.actors.iter_mut().filter(|other| other.team == team && other.alive() && flat(other.player.at - at) < 12.0) {
                    if let Some(brain) = &mut other.brain {
                        brain.avenge(enemy, at);
                    }
                }
            }
            if self.bomb == Bomb::Held(who) {
                // 宙で倒れても、床に落とす
                let drop = scene.trace(at + v3(0.0, 0.5, 0.0), v3(0.0, -1.0, 0.0), 20.0).map_or(0.0, |hit| hit.far - 0.5);
                self.bomb = Bomb::Dropped(at - v3(0.0, drop, 0.0));
            }
            self.feed.push(Kill { by, who, head, age: 0.0 });
            // TDM では、続けて倒した数は倒されるまで数える
            if self.deathmatch() {
                self.spree[who] = 0;
            }
            if self.feed.len() > 5 {
                self.feed.remove(0);
            }
        }
        if self.me == Some(by) && by != who {
            self.haptics.hit = true;
            self.haptics.head |= head;
            self.haptics.kill |= dead;
            self.haptics.ace |= dead && self.spree[by] >= 5;
        }
        if by == self.watched && by != who {
            (self.hit, self.lethal) = (HIT, head || dead);
            if dead {
                self.badge = Some(Badge { who, head, count: self.spree[by], age: 0.0 });
                // 倒した数が増えるほど、派手に鳴る
                self.noises.push(Noise { sound: Sound::Kill(self.spree[by].clamp(1, KILLS)), at: None, level: 1.0 });
            }
        }
        if who == self.watched {
            self.hurt.push((from, 1.2));
            self.dead = 0.0;
        }
    }

    fn explode(&mut self, scene: &Scene, at: Vec3) {
        self.bomb = Bomb::Exploded(at);
        self.haptics.blast = self.me.is_some();
        self.blast = 1.0;
        self.effects.explode(scene, at + LIFT);
        for sound in [Sound::Blast, Sound::Rumble] {
            self.noises.push(Noise { sound, at: Some(at), level: 1.0 });
        }
        for i in 0..self.actors.len() {
            let gap = self.actors[i].chest() - at;
            let far = gap.length();
            if far < BLAST && self.actors[i].alive() {
                let damage = (220.0 * (1.0 - far / BLAST)) as i32;
                self.wound(scene, i, i, damage, false, gap * (1.0 / far.max(0.1)));
            }
        }
        self.settle(ATTACK, Why::Exploded);
    }

    // 目を借りている兵士の、画面の揺れや印を進める
    fn view(&mut self, scene: &Scene, raw: Input, input: Input, seconds: f32) {
        self.hit = (self.hit - seconds).max(0.0);
        self.blast = (self.blast - seconds * 0.7).max(0.0);
        self.hurt.iter_mut().for_each(|(_, left)| *left -= seconds);
        self.hurt.retain(|(_, left)| *left > 0.0);
        self.badge.iter_mut().for_each(|badge| badge.age += seconds);
        self.badge.take_if(|badge| badge.age > BADGE);
        self.feed.iter_mut().for_each(|kill| kill.age += seconds);
        self.feed.retain(|kill| kill.age < 6.0);

        let pressed = raw.fire && !self.fired;
        self.fired = raw.fire;
        if !self.actors[self.watched].alive() {
            self.dead += seconds;
            // TDM では、生き返るまで自分の目のまま待つ
            let waits = self.deathmatch() && self.me == Some(self.watched);
            if !waits && (self.dead > DYING || pressed && self.dead > 0.5) {
                self.next();
            }
        } else if pressed && self.me != Some(self.watched) {
            self.next();
        }

        let actor = &self.actors[self.watched];
        self.swapped = if core::mem::replace(&mut self.holding, actor.weapon) == actor.weapon { self.swapped + seconds } else { 0.0 };
        let follow = (seconds * 9.0).min(1.0);
        let goal = if actor.hand { (0.0, 0.0) } else { ((-input.turn / seconds.max(1e-3) * 0.010).clamp(-0.05, 0.05), (input.look / seconds.max(1e-3) * 0.010).clamp(-0.05, 0.05)) };
        self.sway = (self.sway.0 + (goal.0 - self.sway.0) * follow, self.sway.1 + (goal.1 - self.sway.1) * follow);
        self.stride += actor.player.pace() * seconds * 8.5;
        let light = scene.light_at(actor.player.at + v3(0.0, 1.0, 0.0));
        self.light = self.light + (light - self.light) * (seconds * 6.0).min(1.0);
        self.around.update(scene, actor.player.eye(), seconds);
    }

    // 次の味方の目に移る
    fn next(&mut self) {
        let team = self.team();
        let count = self.actors.len();
        let found = (1..=count).map(|i| (self.watched + i) % count).find(|i| self.actors[*i].alive() && (self.actors[*i].team == team || self.me.is_none()));
        if let Some(i) = found {
            (self.watched, self.dead, self.badge) = (i, 0.0, None);
        }
    }

    // 目を借りている兵士の、見えている大きさの倍率。視野角の設定も含む
    pub fn zoom(&self) -> f32 {
        self.actors[self.watched].zoom() * self.view
    }

    // まわりの明るさ
    fn level(&self) -> f32 {
        ((self.light.x + self.light.y + self.light.z) / 3.0).clamp(0.15, 1.5)
    }

    pub fn camera(&self) -> Camera {
        let actor = &self.actors[self.watched];
        let mut camera = actor.camera();
        if !actor.alive() {
            // 倒れると、目の高さが床まで下がる
            let down = ease(self.dead * 1.6);
            let player = &actor.player;
            camera = Camera::new(player.eye() - v3(0.0, down * (1.35 - player.duck), 0.0), player.yaw, player.pitch * (1.0 - down) + down * 0.25);
        }
        if self.blast > 0.0 {
            let shake = self.blast * self.blast * 0.05;
            let wave = |fast: f32| libm::sinf(self.blast * fast) * shake;
            camera = Camera::new(camera.eye, libm::atan2f(camera.forward.x, camera.forward.z) + wave(70.0), libm::asinf(camera.forward.y.clamp(-1.0, 1.0)) + wave(93.0));
        }
        camera
    }

    fn appearance(&self, i: usize) -> Appearance {
        let actor = &self.actors[i];
        let expression = if !actor.alive() {
            Expression::Down
        } else if actor.flinch > 0.0 || actor.blind > 0.2 {
            Expression::Hurt
        } else if matches!(self.phase, Phase::Over | Phase::End) && actor.team == self.won.0 {
            Expression::Happy
        } else if actor.heat > 0.0 || actor.act > 0.0 || actor.brain.as_ref().is_some_and(Brain::fights) {
            Expression::Focus
        } else if (self.elapsed + (i + 1) as f32 * 0.67) % (3.2 + i as f32 * 0.09) < 0.12 {
            Expression::Blink
        } else {
            Expression::Rest
        };
        Appearance { who: CAST[i % SIZE], side: self.side(actor.team), expression }
    }

    pub fn draw(&mut self, renderer: &mut impl Draw, scene: &Scene, workers: &impl Workers) {
        for (face, mark) in self.marks.drain(..) {
            renderer.mark(face, mark);
        }
        let (camera, art) = (self.camera(), self.art.clone());
        let hold = self.hold();
        if let Some((gun, shift, zoom)) = hold {
            renderer.covered(&art.guns[gun], shift, zoom);
        }
        for smoke in &self.smokes {
            renderer.shroud(&smoke.fog(scene, &[]).core());
        }
        let mut lamps = self.lamps(scene, &camera);
        // 自分の銃の火が銃と手に当てる光は、銃の絵の方に焼いてある
        let near = arriving(&lamps, camera.eye);
        let fire = self.actors[self.watched].flash / FLASH;
        if fire > 0.0 && hold.is_some() {
            lamps.push(Lamp { at: camera.eye + camera.forward * 0.9 + camera.right * 0.11, power: FIRE * fire, size: 0.5, dark: None });
        }
        let glows: Vec<(Vec3, Vec3)> = lamps.iter().map(|lamp| (lamp.at, lamp.power)).collect();
        renderer.lamps(lamps);
        renderer.clock(self.elapsed);
        renderer.begin(scene, &camera, self.zoom(), workers);
        if self.mode == Mode::Walk {
            let others = (1..self.actors.len()).filter(|i| self.actors[*i].alive());
            others.clone().for_each(|i| self.actors[i].body.shade(renderer, &camera, scene, &art.models, self.appearance(i), false));
            others.for_each(|i| self.actors[i].body.draw(renderer, &camera, &art.models, self.appearance(i)));
            if let Some(below) = renderer.mirror(&camera) {
                renderer.turn();
                renderer.motes(&below, self.motes.bulbs(&scene.air, &below, CORNER / self.zoom(), self.elapsed));
                renderer.turn();
            }
            renderer.meshes(&camera, workers);
            let drift = self.drift(scene, &camera);
            Game::float(renderer, &camera, &drift, &|_| true);
            return;
        }
        self.effects.stain(renderer, &camera);
        self.bomb_draw(renderer, scene, &camera);

        // 近い順に描くと、隠れる画素を塗らずに済む
        let mut order: Vec<usize> = (0..self.actors.len()).filter(|i| *i != self.watched || !self.actors[*i].alive() && self.dead > 0.9).collect();
        let gap = |i: usize| (self.actors[i].player.at - camera.eye).length();
        order.sort_by(|a, b| gap(*a).total_cmp(&gap(*b)));
        // 自分の影も落とす。体は見えない。影の形は、半分ずつ交互に作り直す
        let mut casts = core::mem::take(&mut self.casts);
        casts.resize_with(self.actors.len(), Cast::default);
        self.drawn += 1;
        for ((i, actor), cast) in self.actors.iter().enumerate().zip(&mut casts) {
            let own = i == self.watched && !order.contains(&i);
            if !own || actor.alive() {
                actor.body.shade_posed(renderer, &camera, scene, &art.models, self.appearance(i), None, own, (cast, (i + self.drawn) % 2 == 0));
            }
        }
        self.casts = casts;
        for i in &order {
            self.actors[*i].body.draw(renderer, &camera, &art.models, self.appearance(*i));
        }
        // 床に映る電球と人物
        if let Some(below) = renderer.mirror(&camera) {
            renderer.turn();
            renderer.motes(&below, self.motes.bulbs(&scene.air, &below, CORNER / self.zoom(), self.elapsed));
            for i in &order {
                self.actors[*i].body.draw(renderer, &below, &art.models, self.appearance(*i));
            }
            renderer.turn();
        }
        renderer.meshes(&camera, workers);
        let drift = self.drift(scene, &camera);
        layers(renderer, &camera, self.smokes.iter().map(|smoke| smoke.fog(scene, &glows)).collect(), |renderer, here| {
            for (i, actor) in self.actors.iter().enumerate().filter(|(i, actor)| *i != self.watched && actor.flash > 0.0) {
                // 炎の形は、撃つたびに変える
                let ((at, way), turn) = (actor.body.muzzle(), (actor.ammo as usize + i) as f32 * 2.4);
                if here(at) {
                    renderer.blaze(&camera, at, way, 0.32, turn, actor.flash / FLASH);
                }
            }
            if let Some(lamp) = self.beacon().filter(|lamp| here(*lamp)) {
                renderer.disc(&camera, lamp, 0.22, v3(3.8, 0.35, 0.12), 0.9, true);
            }
            Game::float(renderer, &camera, &drift, here);
            self.effects.draw(renderer, &camera, 0.0, here);
            for grenade in self.grenades.iter().filter(|grenade| here(grenade.at)) {
                renderer.disc(&camera, grenade.at, 0.07, v3(0.05, 0.06, 0.05), 1.0, false);
            }
        });

        let Some((gun, shift, zoom)) = hold else { return };
        let (gun, actor) = (&art.guns[gun], &self.actors[self.watched]);
        let flash = actor.flash / FLASH;
        if flash > 0.0 {
            let (unit, muzzle) = (gun.sprite.unit, gun.sprite.muzzle);
            renderer.flash((muzzle.0 / unit * zoom + shift.0, muzzle.1 / unit * zoom + shift.1), 0.115, self.flash_turn, flash);
        }
        let light = v3(self.light.x.clamp(0.16, 1.5), self.light.y.clamp(0.16, 1.5), self.light.z.clamp(0.16, 1.5)) + near * 0.4;
        // 銃の明かりは、撃った瞬間の火。ターンテーブルの明かりは、点いたままのランプ
        let fire = v3(1.5, 0.95, 0.45) * flash;
        let lamp = if actor.weapon.gun() { fire * 6.0 } else { v3(1.0, 1.0, 1.0) };
        let shine = Shine { all: light + fire * 0.2, lobes: self.around.lobes(&camera, scene.sun), lamp };
        let turn = (self.record * 256.0) as i32 as u8;
        renderer.held(gun, shift, zoom, &shine, turn);
        if actor.weapon == Weapon::Turntable {
            // 盤の左手前で、回転の接線に沿って手を動かす
            let offset = 0.090 * self.scratch.clamp(-1.5, 1.5);
            let hand = (shift.0 - offset, shift.1 - offset * 0.65);
            renderer.held(&art.scratch, hand, zoom, &shine, 0);
        }
    }

    // 爆弾の明かりが今点いていれば、その場所。残りが少ないほど、速く光る
    fn beacon(&self) -> Option<Vec3> {
        let Bomb::Planted { at, left } = self.bomb else { return None };
        beep(left).then(|| bomb_bone(at).place(v3(0.125, 0.175, 0.078)))
    }

    // この絵の間だけ点く明かり。自分の銃の火は入れない
    fn lamps(&self, scene: &Scene, camera: &Camera) -> Vec<Lamp> {
        let mut lamps = self.effects.lamps(0.0);
        // 壁や煙の向こうの明かりが、まわりの明るさで分からないようにする
        let seen = |at: Vec3| {
            let way = at - camera.eye;
            scene.trace(camera.eye, way.unit(), way.length()).is_none() && !self.smokes.iter().any(|smoke| smoke.hides(camera.eye, at))
        };
        for (_, actor) in self.actors.iter().enumerate().filter(|(i, actor)| *i != self.watched && actor.flash > 0.0) {
            let (muzzle, _) = actor.body.muzzle();
            if seen(muzzle) {
                lamps.push(Lamp { at: muzzle, power: FIRE * (actor.flash / FLASH), size: 0.4, dark: None });
            }
        }
        if let Some(lamp) = self.beacon().filter(|lamp| seen(*lamp)) {
            lamps.push(Lamp { at: lamp + v3(0.0, 0.1, 0.0), power: v3(0.16, 0.012, 0.005), size: 0.3, dark: None });
        }
        lamps
    }

    // 飾りの電球、湯気、雪と埃
    fn drift(&mut self, scene: &Scene, camera: &Camera) -> [Vec<Mote>; 3] {
        let wide = CORNER / self.zoom();
        let bulbs = self.motes.bulbs(&scene.air, camera, wide, self.elapsed).to_vec();
        [bulbs, motes::steam(&scene.air, camera, self.elapsed), self.motes.gather(&scene.air, camera, wide, self.elapsed).to_vec()]
    }

    // そのうち、here が true を返す場所の物を描く
    fn float(renderer: &mut impl Draw, camera: &Camera, [bulbs, steam, motes]: &[Vec<Mote>; 3], here: &dyn Fn(Vec3) -> bool) {
        let some = |list: &[Mote]| list.iter().copied().filter(|mote| here(mote.at)).collect::<Vec<_>>();
        renderer.motes(camera, &some(bulbs));
        for puff in steam.iter().filter(|puff| here(puff.at)) {
            renderer.disc(camera, puff.at, puff.radius, puff.color, puff.cover, false);
        }
        renderer.motes(camera, &some(motes));
    }

    // 手に持った武器の番号と、画面の上でのずれと、大きさ。見えていなければ None
    fn hold(&self) -> Option<(usize, (f32, f32), f32)> {
        let actor = &self.actors[self.watched];
        if self.mode == Mode::Walk || !actor.alive() || actor.scoped {
            return None;
        }
        let spec = actor.weapon.spec();
        // 歩くと揺れ、撃つと手前に跳ね、弾倉を替える間や爆弾を触る間は下がる。持ち替えると下から出てくる
        let pace = actor.player.pace().min(1.0);
        let walk = (libm::sinf(self.stride) * 0.010 * pace, (1.0 - libm::fabsf(libm::cosf(self.stride))) * 0.012 * pace);
        let down = if actor.reload > 0.0 { ease((spec.reload - actor.reload) * 3.5).min(ease(actor.reload * 3.0)) } else { ease(actor.act * 4.0) * 1.2 };
        let down = down.max(ease(actor.raise / spec.raise) * 1.6);
        let (kick, zoom) = if actor.weapon.gun() { ((actor.kick * 0.006, actor.kick * 0.010), 1.0 + actor.kick * 0.045) } else { ((0.0, 0.0), 1.0) };
        Some((actor.weapon as usize, (walk.0 + self.sway.0 + kick.0 + down * 0.05, walk.1 + self.sway.1 + kick.1 + down * 0.40), zoom))
    }

    fn bomb_draw(&self, renderer: &mut impl Draw, scene: &Scene, camera: &Camera) {
        let (Bomb::Dropped(at) | Bomb::Defused(at) | Bomb::Planted { at, .. }) = self.bomb else { return };
        if renderer.size_at(camera, at, 0.4).is_none() {
            return;
        }
        let (glow, _) = lit(scene, at + v3(0.0, 0.4, 0.0));
        let bone = bomb_bone(at);
        let bomb = &self.art.models.0[cast::BOMB];
        bomb_shade(renderer, scene, camera, bomb, &bone);
        renderer.mesh(camera, &bomb[Fit::new(renderer, camera).level(&bomb[0], &bone)], &bone, &cast::colors(CAST[0], ATTACK), &glow);
    }
}

fn bomb_bone(at: Vec3) -> Bone {
    Bone::new(at, 0.6, 0.0)
}

// 床に置いた爆弾の影
pub fn bomb_shade(renderer: &mut impl Draw, scene: &Scene, camera: &Camera, bomb: &Part, bone: &Bone) {
    let (at, wide) = (bone.at, v3(0.25, 0.0, 0.25));
    if let Some(mut caster) = Caster::new(scene, renderer, camera, at, at - wide, at + wide + v3(0.0, 0.3, 0.0)) {
        caster.add(&bomb[rough(caster.slack())], bone, None);
        let mut shades = Vec::new();
        caster.cast(&mut shades);
        shades.iter().for_each(|shade| renderer.shade(camera, shade));
    }
    let floors = scene.floors(at, 0.4);
    let power = scene.sunlit.dim(scene, &floors, at);
    if power > 0.0 {
        let across = |y: f32, z: f32| Limb { from: bone.place(v3(-0.13, y, z)), to: bone.place(v3(0.13, y, z)), thick: (0.06, 0.06) };
        renderer.shade(camera, &Shade::new(&[across(0.05, -0.05), across(0.05, 0.05), across(0.15, -0.04), across(0.15, 0.04)], at.y, SKYLIGHT, power, floors, near(renderer, camera, at)));
    }
}

// 爆弾が光っている間か。残りが少ないほど間隔が短い
pub fn beep(left: f32) -> bool {
    let gap = 0.15 + left.max(0.0) / FUSE * 0.85;
    libm::fmodf(left.max(0.0), gap) > gap - 0.08
}

fn within(p: Vec3, min: Vec3, max: Vec3) -> bool {
    p.x >= min.x && p.x <= max.x && p.z >= min.z && p.z <= max.z && p.y > min.y - 0.6 && p.y < max.y
}
