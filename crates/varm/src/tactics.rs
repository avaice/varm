// 陣営の作戦。まとめ役が無線で指示を出し、届いたら全員の役目が変わる
use crate::bot::{Brain, Escort, flat};
use crate::effects::Dice;
use crate::game::{ATTACK, Bomb, DEFEND, FIGHT, Game, Phase, SIZE};
use crate::grenade::{FUSE, Toss};
use crate::math::{Vec3, v3};
use crate::mind::{Setup, skill};
use crate::nav::{Nav, sees};
use crate::radio::{Area, Message, Say};
use crate::roster::between;
use crate::scene::Scene;
use alloc::vec::Vec;

const LATE: f32 = 32.0; // 残りがこれを切ったら、揃わなくても入る
const GATHER: f32 = 14.0; // 集まるのを待つ秒数
const FEINT: f32 = 3.0; // 引きつけ役が、中へ踏み込んでいる秒数
const LURE: f32 = 6.5; // 引きつけてから、本命が入るまで
const REGROUP: f32 = 9.0; // 取り返しの前に、味方を待つ秒数
const JOIN: f32 = 10.0; // 引きつけ役が、本命に向かうまで

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Plan {
    Probe, // 探ってから攻める
    Lure,  // 片方で引きつけて、逆を攻める
    Split, // 2 つの道から挟む
    Rush,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Spread,
    Gather,
    Push,
}

// 攻撃側の 1 人の役目
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job {
    Hold { site: usize, lane: usize }, // 入口の手前で待つ
    Enter(usize),
    Flank(usize), // 敵の背後へ回ってから入る
}

// 場所の入口の手前。ここから先は、場所の中から見える
#[derive(Default)]
pub struct Gate {
    pub slots: Vec<Vec3>, // 1 人ずつの立つ所
    pub watch: Vec3,
}

// 人が指示を出す前の作戦。「間違えた」で戻す
struct Past {
    plan: Plan,
    step: Step,
    site: usize,
    other: usize,
    since: f32,
    hold: f32,
    deaf: [Option<Job>; SIZE],
    alarm: Option<usize>,
    calm: f32,
}

pub struct Tactics {
    past: Option<Past>,
    pub(crate) planter: Option<usize>, // 設置を頼まれた人
    pub gates: Vec<[Gate; 2]>, // 場所ごとの、2 つの道
    pub cuts: Vec<Vec3>, // 場所ごとの、防御側が寄ってくる道
    pub plan: Plan,
    pub step: Step,
    pub site: usize,  // 本命
    pub other: usize, // 引きつける方
    pub call: Plan,   // 始まる前に決めた作戦
    pub heavy: Option<usize>, // 防御側が厚く守る場所
    pub wary: bool,   // 防御側が陽動を疑っている
    pub since: f32,   // 今の段階になってからの秒数
    pub(crate) hold: f32, // 人に待てと言われた残り
    turned: bool,     // 行き先を変えた
    quiet: f32,       // まとめ役が次に話すまで
    spread: [(usize, usize); SIZE], // 探るときの、場所と道
    lures: [bool; SIZE],
    lone: Option<usize>, // 1 人で裏に回る人
    pub flanks: Vec<Vec<Vec3>>, // 場所ごとの、背後へ回る道。なければ空
    pub lurks: [Vec<Vec3>; 2], // 攻撃側と防御側の、よくいる所
    pub bases: Vec<(Vec3, Option<usize>)>, // 防御側の、見張る中心と受け持ちの場所
    pub retake: bool, // 取り返しに入ってよい
    regroup: bool,
    deaf: [Option<Job>; SIZE], // 人の指示を断って、続けていること
}

fn length(path: &[Vec3]) -> f32 {
    path.windows(2).map(|pair| (pair[1] - pair[0]).length()).sum()
}

// 道を step ごとの点に分ける
fn points(path: &[Vec3], step: f32) -> Vec<Vec3> {
    let mut points = Vec::new();
    for pair in path.windows(2) {
        let way = pair[1] - pair[0];
        let count = (way.length() / step) as usize + 1;
        points.extend((0..count).map(|i| pair[0] + way * (i as f32 / count as f32)));
    }
    points.extend(path.last());
    points
}

// 道の、終わりから far の所
fn before(path: &[Vec3], far: f32) -> Option<Vec3> {
    let points = points(path, 1.0);
    let mut left = far;
    for pair in points.windows(2).rev() {
        left -= (pair[1] - pair[0]).length();
        if left <= 0.0 {
            return Some(pair[0]);
        }
    }
    points.first().copied()
}

impl Gate {
    fn new(nav: &Nav, scene: &Scene, path: &[Vec3], spot: Vec3) -> Gate {
        let eye = v3(0.0, 1.5, 0.0);
        let points = points(path, 1.0);
        let last = points.len().saturating_sub(1);
        // 終わりまで 8〜24 m のうち、初めて見える所の 2 m 手前
        let first = points.iter().position(|p| sees(scene, *p + eye, spot + v3(0.0, 1.0, 0.0))).unwrap_or(last);
        let index = first.saturating_sub(2).clamp(last.saturating_sub(24), last.saturating_sub(8));
        let Some(at) = points.get(index).copied() else { return Gate { slots: alloc::vec![spot], watch: spot } };
        let watch = points[(index + 5).min(last)];
        let mut slots: Vec<Vec3> = Vec::new();
        let mut near: Vec<Vec3> = nav.nodes.iter().map(|node| node.at).filter(|p| (p.y - at.y).abs() < 1.2 && flat(*p - at) < 5.0).collect();
        // 入口から見えない側に並ぶ
        let rank = |p: &Vec3| flat(*p - at) + if flat(*p - watch) < flat(at - watch) - 0.3 { 4.0 } else { 0.0 };
        near.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
        for p in near {
            if slots.len() < SIZE && slots.iter().all(|other| flat(*other - p) > 1.0) && sees(scene, at + eye, p + eye) {
                slots.push(p);
            }
        }
        if slots.is_empty() {
            slots.push(at);
        }
        Gate { slots, watch }
    }
}

impl Tactics {
    pub fn new() -> Tactics {
        Tactics {
            past: None,
            planter: None,
            gates: Vec::new(),
            cuts: Vec::new(),
            plan: Plan::Probe,
            step: Step::Spread,
            site: 0,
            other: 0,
            call: Plan::Probe,
            heavy: None,
            wary: false,
            since: 0.0,
            hold: 0.0,
            turned: false,
            quiet: 0.0,
            spread: [(0, 0); SIZE],
            lures: [false; SIZE],
            lone: None,
            flanks: Vec::new(),
            lurks: [Vec::new(), Vec::new()],
            bases: Vec::new(),
            retake: false,
            regroup: false,
            deaf: [None; SIZE],
        }
    }

    // 攻撃側の k 人目の役目
    pub fn job(&self, k: usize) -> Job {
        if let Some(job) = self.deaf[k].filter(|_| self.step != Step::Push || self.since < 8.0) {
            return job;
        }
        if self.lone == Some(k) && self.flanks.get(self.site).is_some_and(|flank| !flank.is_empty()) {
            return Job::Flank(self.site);
        }
        let lane = match self.plan {
            Plan::Split => k % 2,
            _ => (self.lone == Some(k)) as usize,
        };
        match self.step {
            Step::Spread => Job::Hold { site: self.spread[k].0, lane: self.spread[k].1 },
            Step::Gather if self.plan == Plan::Lure && self.lures[k] => Job::Hold { site: self.other, lane: 0 },
            Step::Gather => Job::Hold { site: self.site, lane },
            Step::Push if self.plan == Plan::Lure => {
                if self.lures[k] && self.since < FEINT {
                    Job::Enter(self.other)
                } else if self.lures[k] && self.since < JOIN {
                    // 見せたら、倒される前に入口へ引く
                    Job::Hold { site: self.other, lane: 0 }
                } else if !self.lures[k] && self.since < LURE {
                    Job::Hold { site: self.site, lane }
                } else {
                    Job::Enter(self.site)
                }
            }
            Step::Push => Job::Enter(self.site),
        }
    }

    // わざと音を立てる人か
    pub fn loud(&self, k: usize) -> bool {
        self.plan == Plan::Lure && self.lures[k] && self.step != Step::Spread
    }

    fn turn(&mut self, step: Step) {
        (self.step, self.since) = (step, 0.0);
    }
}

impl Game {
    // ラウンドの始まりに、道と受け持ちを決める
    pub(crate) fn prepare(&mut self, scene: &Scene) {
        let attack = scene.attack[0].at;
        let mut tactics = Tactics::new();
        for spot in &self.spots {
            let mut gates: Vec<Gate> = Vec::new();
            for seed in [0, 3, 11, 29, 41] {
                let Some(path) = self.nav.path(attack, *spot, seed) else { continue };
                gates.push(Gate::new(&self.nav, scene, &path, *spot));
            }
            // 1 つ目から一番離れた入口を、もう 1 つの道にする
            let main = if gates.is_empty() { Gate { slots: alloc::vec![*spot], watch: *spot } } else { gates.remove(0) };
            let gap = |gate: &Gate| flat(gate.slots[0] - main.slots[0]);
            let side = gates.into_iter().max_by(|a, b| gap(a).total_cmp(&gap(b)));
            let side = side.filter(|gate| gap(gate) > 5.0).unwrap_or_else(|| Gate { slots: main.slots.iter().rev().copied().collect(), watch: main.watch });
            tactics.gates.push([main, side]);
            let from = scene.defend.first().and_then(|spawn| self.nav.path(spawn.at, *spot, 0));
            tactics.cuts.push(from.and_then(|path| before(&path, 8.0)).unwrap_or(*spot));
        }

        // 背後へ回る道は、重いので最初に 1 度だけ探す
        tactics.flanks = core::mem::take(&mut self.tactics.flanks);
        if tactics.flanks.is_empty() {
            tactics.flanks = (0..self.spots.len()).map(|site| self.around(attack, site, tactics.cuts[site])).collect();
        }

        tactics.lurks = core::mem::take(&mut self.tactics.lurks);
        if tactics.lurks[ATTACK].is_empty() {
            tactics.lurks = self.haunts(scene, attack, &tactics.gates);
        }

        let sites = self.spots.len();
        let dice = &mut self.effects.dice;
        let (teams, mut words) = ([self.attacker, 1 - self.attacker], Vec::new());
        let captain = |side: usize| {
            let i = self.minds[teams[side]].captain?;
            let brain = self.actors[i].brain.as_ref()?;
            Some((i, brain.traits, brain.heat))
        };
        let (attacker, defender) = (captain(ATTACK), captain(DEFEND));
        tactics.site = dice.below(sites);
        if let Some((i, traits, heat)) = attacker {
            let (call, reason) = self.minds[teams[ATTACK]].attack(&traits, heat, dice);
            (tactics.call, tactics.site) = (call.plan, call.site);
            words.extend(reason.map(|say| (i, say)));
        }
        tactics.other = if sites > 1 { (tactics.site + 1 + dice.below(sites - 1)) % sites } else { 0 };
        let mut guard = Setup::default();
        if let Some((i, traits, heat)) = defender {
            let reason;
            (guard, reason) = self.minds[teams[DEFEND]].defend(&traits, heat, dice);
            words.extend(reason.map(|say| (i, say)));
            words.extend(guard.heavy.map(|site| (i, Say::Stack(site))));
        }
        (tactics.heavy, tactics.wary) = (guard.heavy, guard.wary);
        // 探るときは、2 人、2 人、1 人に分かれる
        let turn = dice.below(SIZE);
        for k in 0..SIZE {
            let place = (k + turn) % SIZE;
            tactics.spread[k] = if sites > 1 { [(0, 0), (0, 1), (1, 0), (1, 1), (dice.below(2), 1)][place] } else { (0, place % 2) };
        }
        let attackers = self.attacker * SIZE;
        let traits = |k: usize| self.actors[attackers + k].brain.as_ref().map(|brain| brain.traits);
        let carrier = match self.bomb { Bomb::Held(i) => i.wrapping_sub(attackers), _ => SIZE };
        // 1 人で動くのが好きで、判断の良い人ほど裏に回る。速攻では間に合わないので、回らない
        let mut loners: Vec<(usize, f32)> = (0..SIZE).filter(|k| *k != carrier).filter_map(|k| traits(k).map(|traits| (k, (1.0 - traits.team) * 0.5 + traits.judge * 0.3 + traits.drive * 0.2))).collect();
        loners.iter_mut().for_each(|(_, rank)| *rank += dice.part() * 0.3);
        tactics.lone = loners.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).filter(|_| !matches!(tactics.call, Plan::Rush | Plan::Lure) && dice.part() < 0.65).map(|(k, _)| k);
        let mut keen: Vec<(usize, f32)> = (0..SIZE).filter(|k| *k != carrier).filter_map(|k| Some((k, traits(k)?.drive))).collect();
        keen.sort_by(|a, b| b.1.total_cmp(&a.1));
        keen.iter().take(1).for_each(|(k, _)| tactics.lures[*k] = true);

        // 防御側: 2 か所と、その間。読みがあれば、片方へ厚く寄せる
        let middle = (sites > 1).then(|| self.nav.path(self.spots[0], self.spots[1], 0).and_then(|path| before(&path, length(&path) * 0.5))).flatten();
        let setup: [Option<usize>; SIZE] = match guard.heavy {
            _ if sites == 1 => [Some(0); SIZE],
            Some(heavy) => [Some(heavy), Some(heavy), Some(heavy), Some(heavy), Some((heavy + 1) % sites)],
            None => [Some(0), Some(1), None, Some(0), Some(1)],
        };
        let defenders = (1 - self.attacker) * SIZE;
        let turn = dice.below(SIZE);
        for k in 0..SIZE {
            let site = setup[(k + turn) % SIZE];
            let center = match site {
                None => middle.unwrap_or(self.spots[0]),
                // 積極的な人ほど、敵の来る方へ出て待つ
                Some(site) => {
                    let drive = self.actors[defenders + k].brain.as_ref().map_or(0.0, |brain| brain.traits.drive);
                    let path = self.nav.path(attack, self.spots[site], dice.next() % 5).unwrap_or_default();
                    before(&path, if guard.back || guard.heavy == Some(site) { 0.0 } else { (drive - 0.3).max(0.0) * 18.0 }).unwrap_or(self.spots[site])
                }
            };
            tactics.bases.push((center, site));
        }
        self.tactics = tactics;
        words.into_iter().for_each(|(i, say)| self.speak(i, say, Vec::new()));
    }

    // 攻撃側と防御側が、よく立つ所と通る所。どの人も同じ選び方をするので、試しに選べば分かる
    fn haunts(&self, scene: &Scene, attack: Vec3, gates: &[[Gate; 2]]) -> [Vec<Vec3>; 2] {
        let mut dice = Dice(77);
        let defend = scene.defend.first().map_or(attack, |spawn| spawn.at);
        let mut lists = [Vec::new(), Vec::new()];
        for (spot, gates) in self.spots.iter().zip(gates) {
            for (list, from, enemy) in [(0, attack, defend), (1, defend, attack)] {
                lists[list].extend((0..24).map(|_| self.post(scene, &mut dice, list * SIZE, 0.6, *spot, enemy).at));
                for seed in [0, 3, 11] {
                    let path = self.nav.path(from, *spot, seed).unwrap_or_default();
                    lists[list].extend(points(&path, 2.0).into_iter().filter(|p| flat(*p - *spot) < 32.0));
                }
            }
            lists[ATTACK].extend(gates.iter().flat_map(|gate| gate.slots.iter().copied()));
        }
        lists
    }

    // from から、場所の近くを通らずに、防御側の来る道 cut へ回る道。遠すぎるか、なければ空
    fn around(&self, from: Vec3, site: usize, cut: Vec3) -> Vec<Vec3> {
        let spot = self.spots[site];
        let direct = self.nav.path(from, spot, 0).map_or(0.0, |path| length(&path));
        let middle = (self.spots.len() > 1).then(|| self.nav.path(self.spots[0], self.spots[1], 0).and_then(|path| before(&path, length(&path) * 0.5))).flatten();
        let others = self.spots.iter().enumerate().filter(|(i, _)| *i != site).map(|(_, spot)| *spot);
        let mut best: (f32, Vec<Vec3>) = (direct * 2.2 + 20.0, Vec::new());
        for via in others.chain(middle) {
            for seed in [0, 7, 19] {
                let (Some(first), Some(second)) = (self.nav.path(from, via, seed), self.nav.path(via, cut, seed)) else { continue };
                let mut path = points(&first, 1.0);
                path.extend(points(&second, 1.0));
                let long = path.len();
                let near = path.iter().take(long.saturating_sub(10)).any(|p| flat(*p - spot) < 13.0);
                let far = length(&path);
                if !near && far < best.0 {
                    let mut stops: Vec<Vec3> = path.iter().copied().skip(9).step_by(9).collect();
                    stops.push(cut);
                    best = (far, stops);
                }
            }
        }
        best.1
    }

    // 陣営の誰かが、場所の近くで敵を見た
    pub(crate) fn witness(&mut self, team: usize, enemy: usize, at: Vec3) {
        if self.phase != Phase::Fight || matches!(self.bomb, Bomb::Planted { .. }) {
            return;
        }
        let passed = FIGHT - self.time;
        if let Some(site) = (0..self.spots.len()).find(|i| flat(self.spots[*i] - at) < 18.0) {
            self.minds[team].note(site, enemy, passed);
        }
    }

    // ラウンドの終わりに、両方の陣営が見たことを覚える
    pub(crate) fn recall(&mut self) {
        let planted = match self.bomb {
            Bomb::Planted { at, .. } | Bomb::Defused(at) | Bomb::Exploded(at) => {
                let far = |i: &usize| flat(self.spots[*i] - at);
                (0..self.spots.len()).min_by(|a, b| far(a).total_cmp(&far(b)))
            }
            _ => None,
        };
        for team in 0..2 {
            let attacking = self.side(team) == ATTACK;
            let traits = self.minds[team].captain.and_then(|i| self.actors[i].brain.as_ref()).map(|brain| brain.traits);
            self.minds[team].recall(attacking, planted, traits.as_ref());
        }
    }

    // 陣営のまとめ役。倒れていれば、生きている中で一番向いた BOT
    fn leader(&self, side: usize) -> Option<usize> {
        let team = if side == ATTACK { self.attacker } else { 1 - self.attacker };
        if let Some(captain) = self.minds[team].captain.filter(|i| self.actors[*i].alive()) {
            return Some(captain);
        }
        self.brains(side).max_by(|a, b| a.1.traits.lead().total_cmp(&b.1.traits.lead())).map(|(i, _)| i)
    }

    fn brains(&self, side: usize) -> impl Iterator<Item = (usize, &Brain)> {
        self.actors.iter().enumerate().filter(move |(_, actor)| self.side(actor.team) == side && actor.alive()).filter_map(|(i, actor)| Some((i, actor.brain.as_ref()?)))
    }

    // 場所の近くにいると知らされている敵の数
    pub(crate) fn known(&self, team: usize, site: usize, age: f32) -> usize {
        self.rumors[team].iter().flatten().filter(|rumor| rumor.age < age && flat(rumor.at - self.spots[site]) < 18.0).count()
    }

    // まとめ役が状況を見て、次の指示を出す
    pub(crate) fn lead(&mut self, seconds: f32) {
        self.tactics.since += seconds;
        self.tactics.hold = (self.tactics.hold - seconds).max(0.0);
        self.tactics.quiet -= seconds;
        if let Bomb::Planted { at, left } = self.bomb {
            self.lead_retake(at, left);
            return;
        }
        if self.phase != Phase::Ready && self.phase != Phase::Fight {
            return;
        }
        let passed = FIGHT - self.time;
        if self.phase == Phase::Fight && self.time < LATE && self.tactics.step != Step::Push {
            self.tactics.turn(Step::Push);
        }
        if self.tactics.quiet > 0.0 || self.phase == Phase::Ready && self.time > 2.2 {
            return;
        }
        let Some(leader) = self.leader(ATTACK) else { return };
        let traits = self.actors[leader].brain.as_ref().map_or(crate::roster::PLAIN, |brain| brain.traits);
        let alive = self.brains(ATTACK).count();
        let (site, other, sites) = (self.tactics.site, self.tactics.other, self.spots.len());
        let order = match self.tactics.step {
            _ if self.phase == Phase::Ready => {
                Some(match self.tactics.call {
                    Plan::Rush => Say::Rush(site),
                    Plan::Split => Say::Split(site),
                    Plan::Lure => Say::Lure(other),
                    Plan::Probe => Say::Probe,
                })
            }
            Step::Spread => {
                let down = self.actors.iter().filter(|actor| !actor.alive()).count();
                let patience = between(34.0, 16.0, traits.drive);
                (passed > patience || down > 0 && passed > 6.0).then(|| {
                    // 敵が少なく、味方が近い方を選ぶ
                    let best = (0..sites).map(|i| {
                        let near = self.brains(ATTACK).filter(|(k, _)| flat(self.actors[*k].player.at - self.spots[i]) < 26.0).count();
                        let noise = self.effects.dice.part();
                        (i, near as f32 * 0.35 - self.known(self.attacker, i, 12.0) as f32 * between(0.3, 1.2, traits.judge) + noise + if i == site { 0.6 } else { 0.0 })
                    }).collect::<Vec<_>>();
                    let site = best.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |(i, _)| i);
                    match self.effects.dice.below(100) {
                        0..=24 if alive >= 4 => Say::Split(site),
                        25..=44 if alive >= 4 && sites > 1 => Say::Lure((site + 1) % sites),
                        _ => Say::Go(site),
                    }
                })
            }
            // 名将は、入る前に守りが厚いと分かれば、行き先を変える
            Step::Gather if self.turns(leader, site) => {
                self.tactics.turned = true;
                self.speak(leader, Say::Thick(site), Vec::new());
                Some(Say::Go((site + 1) % sites))
            }
            Step::Gather => {
                let placed = self.brains(ATTACK).filter(|(i, _)| match self.tactics.job(i % SIZE) {
                    Job::Hold { site, lane } => self.tactics.gates[site][lane].slots.iter().any(|slot| flat(*slot - self.actors[*i].player.at) < 2.5),
                    // 裏に回る人が着くのも待つ
                    Job::Flank(site) => self.tactics.flanks[site].last().is_none_or(|last| flat(*last - self.actors[*i].player.at) < 4.0),
                    Job::Enter(_) => true,
                }).count();
                // 人が爆弾を持っていれば、近くに来るまで待つ
                let carried = match (self.bomb, self.me) {
                    (Bomb::Held(i), Some(me)) if i == me => flat(self.actors[me].player.at - self.tactics.gates[site][0].slots[0]) < 10.0,
                    _ => true,
                };
                let full = placed >= alive && carried && self.tactics.since > 1.5;
                (self.tactics.hold <= 0.0 && (full || self.tactics.since > GATHER)).then_some(Say::Push)
            }
            Step::Push => None,
        };
        if let Some(say) = order {
            self.tactics.quiet = 3.0;
            self.speak(leader, say, Vec::new());
        }
    }

    // 攻める場所を変えるか。1 ラウンドに 1 回だけ
    fn turns(&self, leader: usize, site: usize) -> bool {
        let sharp = self.minds[self.attacker].captain == Some(leader) && self.actors[leader].brain.as_ref().is_some_and(|brain| skill(&brain.traits) > 0.66);
        // 人が指示を出したラウンドでは、それに従う
        let free = !self.tactics.turned && self.tactics.past.is_none() && self.tactics.hold <= 0.0 && self.spots.len() > 1 && self.time > LATE + GATHER;
        sharp && free && self.known(self.attacker, site, 8.0) >= 2 && self.known(self.attacker, (site + 1) % self.spots.len(), 8.0) == 0
    }

    // 置かれた後。集まってから取り返しに入る
    fn lead_retake(&mut self, at: Vec3, left: f32) {
        if self.tactics.retake || self.tactics.hold > 0.0 && left > 15.0 {
            return;
        }
        let count = self.brains(DEFEND).count();
        let near = self.brains(DEFEND).filter(|(i, _)| flat(self.actors[*i].player.at - at) < 17.0).count();
        let Some(leader) = self.leader(DEFEND).filter(|_| count > 1 && left > 18.0 && self.left(self.attacker) > 0) else {
            self.tactics.retake = true;
            return;
        };
        if !self.tactics.regroup {
            (self.tactics.regroup, self.tactics.since, self.tactics.quiet) = (true, 0.0, 3.0);
            self.speak(leader, Say::Regroup, Vec::new());
        } else if self.tactics.quiet <= 0.0 && (near >= count || self.tactics.since > REGROUP) {
            self.tactics.quiet = 3.0;
            self.speak(leader, Say::Push, Vec::new());
        }
    }

    // 言葉を送る。おしゃべりな人ほど早く届く
    pub(crate) fn speak(&mut self, who: usize, say: Say, enemies: Vec<(usize, Vec3)>) {
        self.send(who, say, enemies, true);
    }

    pub(crate) fn send(&mut self, who: usize, say: Say, enemies: Vec<(usize, Vec3)>, shown: bool) {
        for (enemy, at) in &enemies {
            self.witness(self.actors[who].team, *enemy, *at);
        }
        let talk = self.actors[who].brain.as_ref().map_or(1.0, |brain| brain.traits.talk);
        let left = if self.me == Some(who) { 0.1 } else { between(1.3, 0.45, talk) * (0.8 + self.effects.dice.part() * 0.4) };
        self.radio.send(Message { who, say, enemies, left, shown });
    }

    pub(crate) fn area(&self, p: Vec3) -> Area {
        let far = |i: usize| flat(self.spots[i] - p);
        let Some(near) = (0..self.spots.len()).min_by(|a, b| far(*a).total_cmp(&far(*b))) else { return Area::Middle };
        if far(near) < 12.0 {
            return Area::Site(near);
        }
        let next = (0..self.spots.len()).filter(|i| *i != near).map(far).fold(f32::MAX, f32::min);
        if next < far(near) * 1.5 { Area::Middle } else { Area::Toward(near) }
    }

    // 届いた言葉を、陣営の知識と作戦に反映する
    pub(crate) fn listen(&mut self, seconds: f32) {
        self.tactics.planter.take_if(|i| self.bomb != Bomb::Held(*i));
        let mut radio = core::mem::take(&mut self.radio);
        // 人の言葉は、倒れた後のものも届く
        let done = radio.step(seconds, |i| self.actors[i].alive() || self.me == Some(i));
        for message in done.iter().filter(|message| message.shown) {
            let team = self.actors[message.who].team;
            radio.note(team, message.who, message.say);
            if message.say == Say::Taunt {
                radio.note(1 - team, message.who, message.say);
            }
        }
        self.radio = radio;
        for message in done {
            let team = self.actors[message.who].team;
            for (enemy, at) in &message.enemies {
                if self.actors[*enemy].alive() {
                    self.rumors[team][*enemy] = Some(crate::game::Rumor { at: *at, age: 0.0 });
                }
            }
            let human = self.me == Some(message.who);
            if human && (message.say.order() || matches!(message.say, Say::Help(_) | Say::Gather)) {
                let Tactics { plan, step, site, other, since, hold, deaf, .. } = self.tactics;
                self.tactics.past = Some(Past { plan, step, site, other, since, hold, deaf, alarm: self.alarm, calm: self.calm });
            }
            if human && (message.say.order() || message.say == Say::Mistake) {
                self.dismiss(message.who);
            }
            if self.side(team) == ATTACK { self.follow(message.who, message.say) } else { self.defend(message.who, message.say) }
            if let (Say::Seen(..) | Say::Carrier(_), Some((_, enemy))) = (message.say, message.enemies.first()) {
                let from = self.actors[message.who].player.at;
                let pushing = self.side(team) == DEFEND || self.tactics.step == Step::Push;
                for (_, other) in self.actors.iter_mut().enumerate().filter(|(i, other)| pushing && *i != message.who && other.team == team && other.alive() && flat(other.player.at - *enemy) < 18.0) {
                    if let Some(brain) = &mut other.brain {
                        brain.pinch(*enemy, from);
                    }
                }
            }
            self.chat(message.who, message.say);
            self.reply(message.who, message.say);
        }
    }

    fn follow(&mut self, who: usize, say: Say) {
        let sites = self.spots.len();
        if say.order() {
            // 人の指示には、協調性の低い人が従わないことがある
            let deaf = core::array::from_fn(|k| {
                let brain = self.actors[self.attacker * SIZE + k].brain.as_ref()?;
                let ignores = self.me == Some(who) && self.effects.dice.part() > brain.traits.team * 2.0 + 0.2;
                ignores.then(|| self.tactics.job(k))
            });
            self.tactics.deaf = deaf;
        }
        let tactics = &mut self.tactics;
        match say {
            Say::Probe => (tactics.plan, tactics.step) = (Plan::Probe, Step::Spread),
            Say::Rush(site) => {
                (tactics.plan, tactics.site) = (Plan::Rush, site);
                tactics.turn(Step::Push);
            }
            Say::Go(site) | Say::Split(site) => {
                tactics.plan = if matches!(say, Say::Go(_)) { Plan::Probe } else { Plan::Split };
                tactics.site = site;
                tactics.turn(Step::Gather);
            }
            Say::Lure(other) => {
                (tactics.plan, tactics.other, tactics.site) = (Plan::Lure, other, (other + 1) % sites);
                tactics.turn(Step::Gather);
            }
            Say::Push => tactics.turn(Step::Push),
            Say::Wait => {
                tactics.hold = 12.0;
                if tactics.step == Step::Push {
                    tactics.turn(Step::Gather);
                }
            }
            _ => {}
        }
        if self.me == Some(who) {
            self.tactics.quiet = self.tactics.quiet.max(3.0);
        }
    }

    fn defend(&mut self, who: usize, say: Say) {
        let team = self.actors[who].team;
        let site = match say {
            Say::Push => {
                self.tactics.retake |= matches!(self.bomb, Bomb::Planted { .. });
                None
            }
            // 持ち場に戻って待つ
            Say::Wait => {
                (self.tactics.hold, self.tactics.retake, self.alarm) = (12.0, false, None);
                None
            }
            Say::Go(site) => Some(site),
            Say::Carrier(Area::Site(site) | Area::Toward(site)) => Some(site),
            // 人は、場所と人数を打って知らせられる
            Say::Seen(Area::Site(site), count) if count >= 2 && self.me == Some(who) => Some(site),
            Say::Seen(..) | Say::Steps(_) => (0..self.spots.len()).find(|site| self.known(team, *site, 5.0) >= 2),
            _ => None,
        };
        if matches!(say, Say::Go(_)) {
            self.tactics.hold = 0.0;
        }
        if let Some(site) = site.filter(|_| self.tactics.hold <= 0.0) {
            (self.alarm, self.calm) = (Some(site), 12.0);
        }
    }

    // 敵の投げ物が、場所の近くで開いた。陽動を疑っていなければ、そこへ来ると思う
    pub(crate) fn suspect(&mut self, team: usize, at: Vec3) {
        let site = (0..self.spots.len()).find(|i| flat(self.spots[*i] - at) < 14.0);
        let open = !self.tactics.wary && self.tactics.hold <= 0.0 && self.alarm.is_none() && self.phase == Phase::Fight && matches!(self.bomb, Bomb::Held(_) | Bomb::Dropped(_));
        let heard = self.actors.iter().any(|actor| actor.team == team && actor.alive() && flat(actor.player.at - at) < 35.0);
        if let Some(site) = site.filter(|_| open && heard && self.side(team) == DEFEND) {
            (self.alarm, self.calm) = (Some(site), 8.0);
        }
    }

    // 人に付いている味方を、持ち場へ戻す
    fn dismiss(&mut self, who: usize) {
        for brain in self.actors.iter_mut().filter_map(|actor| actor.brain.as_mut()) {
            brain.escort.take_if(|escort| escort.who == who);
        }
    }

    fn chat(&mut self, who: usize, say: Say) {
        let (team, at) = (self.actors[who].team, self.actors[who].player.at);
        let human = self.me == Some(who);
        match say {
            Say::Help(_) => self.assist(who, if human { 2 } else { 1 }, if human { 14.0 } else { 5.0 }),
            Say::Gather => self.assist(who, SIZE, 20.0),
            // 近くの味方は、開くのに合わせて飛び出す
            Say::Flash => {
                let Some((to, age)) = self.tossed.iter().rev().find(|old| old.team == team && old.kind == Toss::Flash).map(|old| (old.to, old.age)) else { return };
                for (_, other) in self.actors.iter_mut().enumerate().filter(|(i, other)| *i != who && other.team == team && other.alive() && flat(other.player.at - at) < 10.0) {
                    if let Some(brain) = &mut other.brain {
                        brain.follow(to, (FUSE - age).max(0.0));
                    }
                }
            }
            Say::Mistake if human => {
                self.tactics.planter = None;
                if let Some(past) = self.tactics.past.take() {
                    let Past { plan, step, site, other, since, hold, deaf, alarm, calm } = past;
                    self.tactics = Tactics { plan, step, site, other, since, hold, deaf, ..core::mem::replace(&mut self.tactics, Tactics::new()) };
                    (self.alarm, self.calm) = (alarm, calm);
                }
            }
            Say::Taunt => {
                self.rumors[1 - team][who] = Some(crate::game::Rumor { at, age: 0.0 });
                for other in self.actors.iter_mut().filter(|other| other.team != team && other.alive()) {
                    let far = flat(other.player.at - at);
                    if let Some(brain) = &mut other.brain {
                        brain.taunted(at, far);
                    }
                }
            }
            Say::PlantNow if human => {
                let Bomb::Held(carrier) = self.bomb else { return };
                if self.actors[carrier].team == team && self.actors[carrier].brain.is_some() {
                    self.tactics.planter = Some(carrier);
                    self.speak(carrier, Say::Yes, Vec::new());
                }
            }
            // 持っている味方が、足元に落として渡す
            Say::Drop => {
                let Bomb::Held(carrier) = self.bomb else { return };
                if carrier == who || self.actors[carrier].team != team || self.actors[carrier].brain.is_none() {
                    return;
                }
                let at = self.actors[carrier].player.at;
                (self.bomb, self.handed) = (Bomb::Dropped(at), Some((who, 15.0)));
                self.speak(carrier, Say::Yes, Vec::new());
            }
            // ほめられると乗り、礼やわびを聞くと落ち着く
            Say::Nice | Say::Lit | Say::Try | Say::Thanks | Say::Sorry => {
                for (_, other) in self.actors.iter_mut().enumerate().filter(|(i, other)| *i != who && other.team == team) {
                    match &mut other.brain {
                        Some(brain) if !matches!(say, Say::Nice | Say::Lit) => brain.soothe(0.2),
                        Some(brain) if brain.heat < 0.4 => brain.stir(0.08),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    // 味方が敵を倒したのを、たまにほめる
    pub(crate) fn praise(&mut self, who: usize) {
        let team = self.actors[who].team;
        let part = if self.me == Some(who) { 0.35 } else { 0.10 };
        let mate = team * SIZE + self.effects.dice.below(SIZE);
        let ready = mate != who && self.actors[mate].alive() && self.actors[mate].brain.is_some();
        if ready && self.effects.dice.part() < part {
            self.answer(mate, Say::Nice);
        }
    }

    // 近くの、協調性のある味方が、count 人まで助けに行く
    fn assist(&mut self, who: usize, count: usize, time: f32) {
        let (team, at, human) = (self.actors[who].team, self.actors[who].player.at, self.me == Some(who));
        let all = count == SIZE;
        let mut near: Vec<(usize, f32)> = self.actors.iter().enumerate().filter(|(i, actor)| *i != who && actor.team == team && actor.alive()).filter(|(i, actor)| all || self.bomb != Bomb::Held(*i) && actor.act <= 0.0).filter_map(|(i, actor)| {
            let traits = actor.brain.as_ref()?.traits;
            let far = flat(actor.player.at - at);
            (all || far < if human { 45.0 } else { 22.0 } && (human || traits.team > 0.45)).then_some((i, far - traits.team * 10.0))
        }).collect();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut said = [false; 2]; // 「向かう」と「嫌だ」は、1 人ずつ言う
        for (i, _) in near.into_iter().take(count) {
            let part = self.effects.dice.part();
            let Some(brain) = &mut self.actors[i].brain else { continue };
            let comes = !all || part < brain.traits.team * 2.0 + 0.2;
            if comes {
                brain.escort = Some(Escort::new(who, time));
            }
            if !core::mem::replace(&mut said[comes as usize], true) {
                self.answer(i, if comes { Say::Cover } else { Say::No });
            }
        }
    }

    // 指示への返事は 1 人だけ
    fn reply(&mut self, who: usize, say: Say) {
        if !say.order() {
            return;
        }
        let team = self.actors[who].team;
        let mates: Vec<usize> = (0..self.actors.len()).filter(|i| *i != who && self.actors[*i].team == team && self.actors[*i].alive() && self.actors[*i].brain.is_some()).collect();
        if mates.is_empty() {
            return;
        }
        let i = mates[self.effects.dice.below(mates.len())];
        let deaf = self.side(team) == ATTACK && self.tactics.deaf[i % SIZE].is_some();
        // 今は意味のない指示
        let planted = matches!(self.bomb, Bomb::Planted { .. });
        let moot = match say {
            Say::Wait => planted && self.side(team) == ATTACK,
            Say::Push => planted == (self.side(team) == ATTACK),
            _ => planted && say != Say::Regroup,
        };
        self.answer(i, if deaf || moot { Say::No } else { Say::Yes });
    }

    fn answer(&mut self, i: usize, say: Say) {
        let talk = self.actors[i].brain.as_ref().map_or(0.0, |brain| brain.traits.talk);
        if self.effects.dice.part() < between(0.15, 0.95, talk) {
            self.speak(i, say, Vec::new());
        }
    }
}
