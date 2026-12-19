// 前のラウンドまでに見たことから、まとめ役が次の作戦を決める
use crate::effects::Dice;
use crate::game::{FIGHT, SIZE};
use crate::math::Vec3;
use crate::radio::Say;
use crate::roster::Traits;
use crate::tactics::Plan;
use alloc::vec::Vec;

const FAST: f32 = 22.0; // これより早く 2 人目を見たら、速攻
const STATIC: f32 = 7.0; // 初めて見てからこの間にいた人数を、元からの守りとみなす
const FADE: f32 = 0.7; // 1 ラウンドごとに、古い記憶が軽くなる割合
const PLANS: [Plan; 4] = [Plan::Probe, Plan::Lure, Plan::Split, Plan::Rush];

// このラウンドで、場所の近くに見た敵
#[derive(Clone, Copy, Default)]
struct Sign {
    first: Option<f32>,
    pair: Option<f32>, // 2 人目を見た時刻
    who: u32,          // 見た敵の全部
    early: u32,        // 元からいた敵
}

// 攻めてきた敵
struct Raid {
    site: usize,
    fast: bool,
    fake: bool, // 先に別の場所で引きつけた
}

// 攻撃側の作戦
#[derive(Clone, Copy)]
pub struct Call {
    pub plan: Plan,
    pub site: usize,
}

// 防御側の作戦
#[derive(Clone, Copy, Default)]
pub struct Setup {
    pub heavy: Option<usize>, // 厚く守る場所
    pub back: bool,           // 前に出ない
    pub wary: bool,           // 陽動を疑って、寄るのを遅らせる
}

// 1 陣営の記憶
pub struct Mind {
    pub haunts: Vec<Vec3>, // 撃ち合った敵のいた所
    pub captain: Option<usize>, // 試合を通して作戦を決める人
    signs: Vec<Sign>,
    raids: Vec<Option<Raid>>,
    guards: Vec<Vec<Option<f32>>>, // ラウンドごとの、場所にいた敵の数。行っていない所は None
    calls: Vec<Call>,
    setups: Vec<Option<usize>>,
    habit: Call,
    // 相手が来る（厚く守る）場所の予想。[相手の癖から、こちらに合わせてくるとみて]
    guess: [Option<usize>; 2],
    hits: [f32; 2], // 予想がどれだけ当たってきたか
    way: usize,     // 今使っている予想
    switched: bool,
}

// 判断の良さ。0 が苦手で、1 が名将
pub fn skill(traits: &Traits) -> f32 {
    ((traits.judge - 0.35) / 0.45).clamp(0.0, 1.0)
}

// 古いほど軽くした重み
fn weigh<T>(list: &[T]) -> impl Iterator<Item = (f32, &T)> {
    let mut next = 1.0;
    list.iter().rev().map(move |item| {
        let weight = next;
        next *= FADE;
        (weight, item)
    })
}

// 一番大きい値の場所と、2 番目との差
fn top(values: &[f32]) -> (usize, f32) {
    let best = (0..values.len()).max_by(|a, b| values[*a].total_cmp(&values[*b])).unwrap_or(0);
    let next = (0..values.len()).filter(|i| *i != best).map(|i| values[i]).fold(f32::MIN, f32::max);
    (best, values.get(best).map_or(0.0, |value| value - next))
}

// 差が doubt より大きいときだけ、一番大きい値の場所を選ぶ
fn pick(values: &[f32], doubt: f32) -> Option<usize> {
    let (best, gap) = top(values);
    (values.len() > 1 && gap > doubt).then_some(best)
}

// 行っていない所の人数を、残りの人数から見積もる。どこにも行っていなければ None
fn fill(guard: &[Option<f32>]) -> Option<Vec<f32>> {
    let known: f32 = guard.iter().flatten().sum();
    let blank = guard.iter().filter(|count| count.is_none()).count();
    (blank < guard.len()).then(|| guard.iter().map(|count| count.unwrap_or((4.5 - known).max(0.0) / blank.max(1) as f32)).collect())
}

impl Mind {
    pub fn new(sites: usize, captain: Option<usize>) -> Mind {
        Mind {
            haunts: Vec::new(),
            captain,
            signs: alloc::vec![Sign::default(); sites],
            raids: Vec::new(),
            guards: Vec::new(),
            calls: Vec::new(),
            setups: Vec::new(),
            habit: Call { plan: Plan::Probe, site: 0 },
            guess: [None; 2],
            hits: [0.0; 2],
            way: 0,
            switched: false,
        }
    }

    // 得意な作戦を決める
    pub fn settle(&mut self, traits: &Traits, dice: &mut Dice) {
        let plan = if traits.drive > 0.62 { Plan::Rush } else if traits.team > 0.6 { Plan::Split } else if traits.care > 0.5 { Plan::Probe } else { Plan::Lure };
        self.habit = Call { plan, site: dice.below(self.signs.len()) };
    }

    // 攻守が替わった。相手の役目も変わるので、読み直す
    pub fn swap(&mut self) {
        self.haunts.clear();
        (self.guess, self.hits, self.way, self.switched) = ([None; 2], [0.0; 2], 0, false);
    }

    // 撃ち合った敵のいた所を覚える
    pub fn haunt(&mut self, at: Vec3) {
        if self.haunts.len() == 16 {
            self.haunts.remove(0);
        }
        self.haunts.push(at);
    }

    // 場所の近くに敵を見た。passed は、戦い始めてからの秒数
    pub fn note(&mut self, site: usize, enemy: usize, passed: f32) {
        let sign = &mut self.signs[site];
        let first = *sign.first.get_or_insert(passed);
        sign.who |= 1 << (enemy % SIZE);
        if passed - first < STATIC {
            sign.early = sign.who;
        }
        if sign.who.count_ones() > 1 {
            sign.pair.get_or_insert(passed);
        }
    }

    // ラウンドの終わりに、見たことを覚える。planted は爆弾の置かれた場所
    pub fn recall(&mut self, attacking: bool, planted: Option<usize>, traits: Option<&Traits>) {
        let sites = self.signs.len();
        let signs = core::mem::replace(&mut self.signs, alloc::vec![Sign::default(); sites]);
        let real = if attacking {
            let guard: Vec<Option<f32>> = signs.iter().map(|sign| sign.first.map(|_| sign.early.count_ones() as f32)).collect();
            let thick = fill(&guard).map(|counts| top(&counts)).filter(|(_, gap)| *gap > 0.9).map(|(site, _)| site);
            self.guards.push(guard);
            thick
        } else {
            let most = (0..sites).filter(|i| signs[*i].pair.is_some()).max_by_key(|i| signs[*i].who.count_ones());
            self.raids.push(planted.or(most).map(|site| {
                let pair = signs[site].pair.unwrap_or(FIGHT);
                let fake = signs.iter().enumerate().any(|(i, sign)| i != site && sign.pair.is_some_and(|other| other < pair));
                Raid { site, fast: pair < FAST, fake }
            }));
            planted.or(most)
        };

        self.switched = false;
        let (Some(skill), Some(real)) = (traits.map(skill), real) else { return };
        for (hits, guess) in self.hits.iter_mut().zip(self.guess) {
            *hits = *hits * FADE + guess.map_or(0.0, |site| if site == real { 1.0 } else { -1.0 });
        }
        // 名将は当たる方をすぐ選び、普通の人は外し続けてから変える
        let other = 1 - self.way;
        let slack = if skill > 0.66 { 0.0 } else { 1.2 };
        if skill > 0.25 && self.hits[self.way] < -slack && self.hits[other] > self.hits[self.way] {
            (self.way, self.switched) = (other, true);
        }
    }

    // 使う予想と、その場所。読まない人や、熱くなっている間は None
    fn read(&self, traits: &Traits, heat: f32) -> Option<(usize, usize)> {
        if heat > 0.6 || skill(traits) < 0.25 || self.signs.len() < 2 {
            return None;
        }
        Some((self.way, self.guess[self.way]?))
    }

    // 癖だと決めるのに要る差。判断が良い人ほど、少ない記憶で決める
    fn doubt(traits: &Traits) -> f32 {
        1.6 - skill(traits) * 1.0
    }

    // 攻める場所と、その理由
    pub fn attack(&mut self, traits: &Traits, heat: f32, dice: &mut Dice) -> (Call, Option<Say>) {
        let sites = self.signs.len();
        let other = |site: usize| if sites > 1 { (site + 1) % sites } else { site };
        // 見た守りの厚さと、自分がよく攻めた所
        let mut sums = alloc::vec![0.0; sites];
        for (weight, guard) in weigh(&self.guards) {
            if let Some(counts) = fill(guard) {
                sums.iter_mut().zip(counts).for_each(|(sum, count)| *sum += count * weight);
            }
        }
        let mut often = alloc::vec![0.0; sites];
        weigh(&self.calls).for_each(|(weight, call)| often[call.site] += weight);
        self.guess = [pick(&sums, Mind::doubt(traits)), pick(&often, 0.4)];

        let (mut call, mut reason) = (self.habit, None);
        if let Some((way, thick)) = self.read(traits, heat) {
            call.site = other(thick);
            if way == 0 {
                reason = Some(Say::Thick(thick));
                call.plan = [Plan::Rush, Plan::Split, Plan::Probe, self.habit.plan][dice.below(4)];
            } else {
                reason = Some(Say::Expect(thick));
                // 見せかけるか、そのまま速く入る
                call.plan = [Plan::Lure, Plan::Rush, Plan::Split][dice.below(3)];
            }
        } else if let Some(last) = self.calls.last().filter(|_| heat > 0.6) {
            // 熱くなると、前と同じ作戦に固執する
            (call, reason) = (*last, Some(Say::Same));
        }
        if self.switched && reason.is_some() {
            reason = Some(Say::Change);
        }
        // 読み切られないように、どの作戦と場所も 1 割は残す。落ち込むと、もっとばらつく
        let loose = if heat < -0.35 { 2.0 } else { 1.0 };
        if sites > 1 && dice.part() < 0.2 * loose {
            let site = dice.below(sites);
            if site != call.site {
                (call.site, reason) = (site, None);
            }
        }
        if dice.part() < 0.4 * loose {
            call.plan = PLANS[dice.below(PLANS.len())];
        }
        if sites < 2 && call.plan == Plan::Lure {
            call.plan = Plan::Split;
        }
        self.calls.push(call);
        (call, reason)
    }

    // 守りの配置と、その理由
    pub fn defend(&mut self, traits: &Traits, heat: f32, dice: &mut Dice) -> (Setup, Option<Say>) {
        let sites = self.signs.len();
        let (mut sums, mut fast, mut fake) = (alloc::vec![0.0; sites], 0.0, 0.0);
        for (weight, raid) in weigh(&self.raids).filter_map(|(weight, raid)| Some((weight, raid.as_ref()?))) {
            sums[raid.site] += weight;
            for (sum, is) in [(&mut fast, raid.fast), (&mut fake, raid.fake)] {
                *sum += if is { weight } else { -weight };
            }
        }
        // 厚くした所は、避けてくる
        let mut often = alloc::vec![0.0; sites];
        weigh(&self.setups).for_each(|(weight, heavy)| heavy.iter().for_each(|site| often[*site] += weight));
        let doubt = Mind::doubt(traits);
        self.guess = [pick(&sums, doubt), pick(&often, 0.4).map(|site| (site + 1) % sites)];

        let (mut setup, mut reason) = (Setup::default(), None);
        if skill(traits) > 0.25 && heat < 0.6 {
            (setup.back, setup.wary) = (fast > doubt, sites > 1 && fake > doubt);
            reason = if setup.back { Some(Say::Fast) } else { setup.wary.then_some(Say::Fake) };
            if let Some((way, site)) = self.read(traits, heat) {
                (setup.heavy, reason) = (Some(site), Some(if way == 0 { Say::Again(site) } else { Say::Next(site) }));
            }
        } else if sites > 1 && dice.part() < 0.85 {
            setup.heavy = Some(self.habit.site);
        }
        if self.switched && reason.is_some() {
            reason = Some(Say::Change);
        }
        let loose = if heat < -0.35 { 2.0 } else { 1.0 };
        if sites > 1 && dice.part() < 0.25 * loose {
            let heavy = [None, Some(0), Some(1)][dice.below(3)];
            if heavy != setup.heavy {
                (setup.heavy, reason) = (heavy, None);
            }
        }
        self.setups.push(setup.heavy);
        (setup, reason)
    }
}
