// ランクマッチの順位。NPC（PEOPLE）と人の pt・内部レート・戦績を持ち、人が 1 試合するたびに、ほかの NPC も 1 試合ずつ進める
use crate::effects::Dice;
use crate::game::{SIZE, WIN};
use crate::roster::PEOPLE;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const YOU: usize = PEOPLE.len(); // 人の番号。NPC は PEOPLE の番号
pub const START: i32 = 150; // ブロンズ I の 50
pub(crate) const STEP: i32 = 100; // 1 段階の pt
const TIERS: [&str; 14] = [
    "Green", "Bronze I", "Bronze II", "Bronze III", "Silver I", "Silver II", "Silver III",
    "Gold I", "Gold II", "Gold III", "Platinum I", "Platinum II", "Platinum III", "Diamond",
];
// カスタムでメンバーを集めるランクの帯。TIERS の名前の頭
pub const BANDS: [&str; 6] = ["Diamond", "Platinum", "Gold", "Silver", "Bronze", "Green"];
pub const PRO: &str = "Professional"; // 1 位の人。ダイヤモンドに届いていること
pub(crate) const DIAMOND: i32 = (TIERS.len() as i32 - 1) * STEP;
const MIDDLE: f32 = 650.0; // 初めの pt の真ん中
const SPREAD: f32 = 280.0; // 初めの pt の散らばり（標準偏差）
const SCALE: f32 = 200.0; // 平均 pt の差がこれだけあると、勝つ見込みが 10 倍になる
const BASE: f32 = 20.0; // 勝ち負けで動く pt
const ODDS: f32 = 6.0; // 相手の強さで足し引きする pt の上限
const MARGIN: f32 = 4.0; // ラウンド差で足し引きする pt の上限
const LEAVE: i32 = 30; // 途中で抜けたときに減る pt
pub const NEAR: usize = 20; // 試合に呼ぶ人を選ぶ、レートの近い人の数
pub const WIDE: usize = 220; // Quick Match で選ぶ、レートの近い人の数。試合の中のレート差がランクの 5 倍ほどになる
const EDGE: f32 = 5.5; // NPC 同士の試合で、平均の強さ（power）の差 1 でラウンドを取る見込みが e^EDGE 倍になる
const FORM: f32 = 0.02; // 試合ごとの調子の揺れ（power）
// NPC の pt を、強さに見合った pt（初めの pt）へ 1 試合ごとに戻す割合。
// 平均 pt をそろえて組むと勝率はどこでも半々になり、放っておくと pt の散らばりが広がり続ける
const PULL: f32 = 0.04;
// 内部レート。pt と同じ目盛りで、勝ち負けの見込みとの差で動く。マッチングに使い、pt とずれすぎていたら昇格で飛び級させる
const QUICK: f32 = 60.0; // 人の初めの K（1 試合で動くレートの大きさ）
const SETTLE: f32 = 2.0; // 人の K が 1 試合ごとに減る量
const STEADY: f32 = 24.0; // 人の K の下限
const NPC_K: f32 = 16.0; // NPC の K。初めから強さに見合ったレートを持っている
const LEASH: i32 = 300; // 人の試合で、相手を探す中心を pt からレートへずらす上限
const SKIP: i32 = 2; // 1 度の昇格で余分に上がる段階の上限
const WON_KILLS: [u32; 3] = [3, 4, 5]; // NPC 同士の試合で、ラウンドを取った側が倒す人数の候補

// 人の pt の動き
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Outcome {
    pub before: i32,
    pub after: i32,
}

// 戦績
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Record {
    pub won: u32,
    pub lost: u32,
    pub kills: u32,
    pub deaths: u32,
}

impl Record {
    pub fn played(&self) -> u32 {
        self.won + self.lost
    }
}

pub struct Ladder {
    points: Vec<i32>, // PEOPLE の番号ごとと、最後に人
    rate: Vec<f32>, // 内部レート。points と同じ並び
    records: Vec<Record>, // 戦績。points と同じ並び
    fair: Vec<i32>, // PEOPLE の番号ごとの、強さに見合った pt
    seed: u32,
    pub open: Option<[[usize; SIZE]; 2]>, // 始めて、まだ終わっていない人の試合。抜けたら負けにする
}

// 段階の名前
pub fn tier(points: i32) -> &'static str {
    TIERS[(points / STEP).clamp(0, TIERS.len() as i32 - 1) as usize]
}

// 段階の中での pt。ダイヤモンドは、入ってから増えた分
pub fn inside(points: i32) -> i32 {
    points - (points / STEP).clamp(0, TIERS.len() as i32 - 1) * STEP
}

// 標準正規分布で、下からの割合が p になる値
fn probit(p: f32) -> f32 {
    let q = p.min(1.0 - p);
    let t = libm::sqrtf(-2.0 * libm::logf(q));
    let z = t - (2.515517 + 0.802853 * t + 0.010328 * t * t) / (1.0 + 1.432788 * t + 0.189269 * t * t + 0.001308 * t * t * t);
    if p < 0.5 { -z } else { z }
}

// 勝った側が得る pt。負けた側は同じだけ減る。scores は勝った側、負けた側の順
pub fn change(winner: f32, loser: f32, scores: [u32; 2]) -> i32 {
    let expect = 1.0 / (1.0 + libm::powf(10.0, (loser - winner) / SCALE));
    let margin = (scores[0] as f32 - scores[1] as f32 - 1.0).max(0.0) / (WIN - 1) as f32;
    let gain = BASE + ODDS * (1.0 - 2.0 * expect) + MARGIN * margin;
    (libm::roundf(gain) as i32).clamp(1, 30)
}

impl Ladder {
    // 初めの pt は、強さの順に、正規分布に沿って配る
    pub fn new() -> Ladder {
        let mut order: Vec<usize> = (0..PEOPLE.len()).collect();
        order.sort_by(|a, b| PEOPLE[*a].traits.power().total_cmp(&PEOPLE[*b].traits.power()));
        let mut points = alloc::vec![0; PEOPLE.len() + 1];
        for (rank, who) in order.into_iter().enumerate() {
            let z = probit((rank as f32 + 0.5) / PEOPLE.len() as f32);
            points[who] = (libm::roundf(MIDDLE + SPREAD * z) as i32).max(0);
        }
        let fair = points[..PEOPLE.len()].to_vec();
        points[YOU] = START;
        let rate = points.iter().map(|points| *points as f32).collect();
        Ladder { points, rate, records: alloc::vec![Record::default(); PEOPLE.len() + 1], fair, seed: 0x5EED_1234, open: None }
    }

    pub fn points(&self, who: usize) -> i32 {
        self.points[who]
    }

    pub fn rate(&self, who: usize) -> i32 {
        libm::roundf(self.rate[who]) as i32
    }

    pub fn record(&self, who: usize) -> Record {
        self.records[who]
    }

    // pt の多い順。同じなら番号の小さい順
    pub fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.points.len()).collect();
        order.sort_by_key(|who| (-self.points[*who], *who));
        order
    }

    // 1 から数えた順位
    pub fn place(&self, who: usize) -> usize {
        let key = |i: usize| (-self.points[i], i);
        1 + (0..self.points.len()).filter(|i| key(*i) < key(who)).count()
    }

    // ランクの名前。1 位でダイヤモンドに届いていれば Professional
    pub fn rank(&self, who: usize) -> &'static str {
        let points = self.points[who];
        if points >= DIAMOND && self.place(who) == 1 { PRO } else { tier(points) }
    }

    // 順位表で at 行目から 1 つ下（down）か上のランクへ移ったときの、そのランクの 1 人目の行
    pub fn band(&self, at: usize, down: bool) -> usize {
        let ranks: Vec<&str> = self.order().into_iter().map(|who| self.rank(who)).collect();
        let head = |i: usize| ranks[..i].iter().rposition(|rank| *rank != ranks[i]).map_or(0, |j| j + 1);
        if down {
            (at + 1..ranks.len()).find(|i| ranks[*i] != ranks[at]).unwrap_or(at)
        } else {
            head(head(at).saturating_sub(1))
        }
    }

    fn dice(&mut self) -> Dice {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Dice(self.seed | 1)
    }

    // 人の試合で相手を探す中心。pt から、内部レートの方へずらす
    pub fn center(&self) -> i32 {
        let points = self.points[YOU];
        points + (self.rate(YOU) - points).clamp(-LEASH, LEASH)
    }

    // 内部レートが center に近い count 人から 5 対 5 を組む。human なら、陣営 0 の先頭に人を入れる。両陣営の平均レートはそろえる
    pub fn pick(&mut self, center: i32, count: usize, human: bool) -> [[usize; SIZE]; 2] {
        let mut dice = self.dice();
        let need = SIZE * 2 - human as usize;
        let mut near: Vec<(i32, usize)> = (0..PEOPLE.len()).map(|i| ((self.rate(i) - center).abs() + dice.below(40) as i32, i)).collect();
        near.sort();
        let mut pool: Vec<usize> = near.iter().take(count).map(|(_, i)| *i).collect();
        for i in (1..pool.len()).rev() {
            pool.swap(i, dice.below(i + 1));
        }
        pool.truncate(need);
        self.balance(pool, human, &mut dice)
    }

    // pt が BANDS の band 番目の帯にある人で 5 対 5 を組む。足りなければ、帯に近い人で埋める。human なら、陣営 0 の先頭に人を入れる
    pub fn within(&mut self, band: usize, human: bool) -> [[usize; SIZE]; 2] {
        let mut dice = self.dice();
        let tiers = || TIERS.iter().enumerate().filter(|(_, name)| name.starts_with(BANDS[band])).map(|(i, _)| i as i32);
        let low = tiers().min().unwrap_or(0) * STEP;
        let high = if band == 0 { i32::MAX } else { (tiers().max().unwrap_or(0) + 1) * STEP };
        let mut near: Vec<(i32, u32, usize)> = (0..PEOPLE.len()).map(|i| {
            let points = self.points[i];
            ((low - points).max(points - high + 1).max(0), dice.below(1 << 16) as u32, i)
        }).collect();
        near.sort();
        let pool = near.iter().take(SIZE * 2 - human as usize).map(|(_, _, i)| *i).collect();
        self.balance(pool, human, &mut dice)
    }

    // pool の人を、両陣営の平均レートがそろうように分ける。human なら、陣営 0 の先頭に人を入れる
    fn balance(&self, mut pool: Vec<usize>, human: bool, dice: &mut Dice) -> [[usize; SIZE]; 2] {
        if human {
            pool.insert(0, YOU);
        }
        // 人と同じ陣営になる組を全部比べ、平均レートの差が小さい組から選ぶ
        let sum = |mask: u32| (0..pool.len()).filter(|i| mask >> i & 1 == 1).map(|i| self.rate(pool[i])).sum::<i32>();
        let all = sum((1 << pool.len()) - 1);
        let splits: Vec<(i32, u32)> = (0..1u32 << pool.len()).filter(|mask| mask & 1 == 1 && mask.count_ones() as usize == SIZE).map(|mask| ((2 * sum(mask) - all).abs(), mask)).collect();
        let best = splits.iter().map(|(gap, _)| *gap).min().unwrap_or(0);
        let fair: Vec<u32> = splits.iter().filter(|(gap, _)| *gap <= best + 40 * SIZE as i32).map(|(_, mask)| *mask).collect();
        let mask = fair[dice.below(fair.len())];
        let mut teams = [Vec::new(), Vec::new()];
        for (i, who) in pool.into_iter().enumerate() {
            teams[(mask >> i & 1 == 0) as usize].push(who);
        }
        // 人のほかは、開始位置の順をばらす
        for team in &mut teams {
            let from = (team.first() == Some(&YOU)) as usize;
            for i in (from + 1..team.len()).rev() {
                let j = from + dice.below(i - from + 1);
                team.swap(i, j);
            }
        }
        teams.map(|team| core::array::from_fn(|i| team[i]))
    }

    // レートを見ずに、全員から 5 対 5 を組む。human なら、陣営 0 の先頭に人を入れる
    pub fn scramble(&mut self, human: bool) -> [[usize; SIZE]; 2] {
        let mut dice = self.dice();
        let mut pool: Vec<usize> = (0..PEOPLE.len()).collect();
        for i in (1..pool.len()).rev() {
            pool.swap(i, dice.below(i + 1));
        }
        pool.truncate(SIZE * 2 - human as usize);
        if human {
            pool.insert(0, YOU);
        }
        [core::array::from_fn(|i| pool[i]), core::array::from_fn(|i| pool[SIZE + i])]
    }

    fn average(values: &[f32], team: &[usize; SIZE]) -> f32 {
        team.iter().map(|who| values[*who]).sum::<f32>() / SIZE as f32
    }

    // 1 試合で内部レートが動く大きさ
    fn k(&self, who: usize) -> f32 {
        if who == YOU { (QUICK - SETTLE * self.records[YOU].played() as f32).max(STEADY) } else { NPC_K }
    }

    // 試合の結果で pt・内部レート・戦績を動かし、ほかの NPC の試合も進める。scores は陣営ごとのラウンド数。
    // lines は陣営 0 の 5 人、陣営 1 の 5 人の順の、倒した数と倒された数。人が出ていれば、その pt の動き
    pub fn settle(&mut self, teams: [[usize; SIZE]; 2], scores: [u32; 2], lines: &[[u32; 2]; SIZE * 2]) -> Option<Outcome> {
        let before = self.points[YOU];
        self.result(&teams, scores, lines);
        let human = teams.iter().any(|team| team.contains(&YOU));
        self.open = None;
        self.world(&teams);
        human.then(|| Outcome { before, after: self.points[YOU] })
    }

    fn result(&mut self, teams: &[[usize; SIZE]; 2], scores: [u32; 2], lines: &[[u32; 2]; SIZE * 2]) {
        let winner = (scores[1] > scores[0]) as usize;
        let points: Vec<f32> = self.points.iter().map(|points| *points as f32).collect();
        let gain = change(Ladder::average(&points, &teams[winner]), Ladder::average(&points, &teams[1 - winner]), [scores[winner], scores[1 - winner]]);
        let rates = teams.map(|team| Ladder::average(&self.rate, &team));
        for (team, by) in [(winner, gain), (1 - winner, -gain)] {
            let expect = 1.0 / (1.0 + libm::powf(10.0, (rates[1 - team] - rates[team]) / SCALE));
            let actual = (team == winner) as u32 as f32;
            for (i, who) in teams[team].into_iter().enumerate() {
                self.rate[who] += self.k(who) * (actual - expect);
                let record = &mut self.records[who];
                record.won += (team == winner) as u32;
                record.lost += (team != winner) as u32;
                record.kills += lines[team * SIZE + i][0];
                record.deaths += lines[team * SIZE + i][1];
                let pull = self.fair.get(who).map_or(0.0, |fair| (fair - self.points[who]) as f32 * PULL);
                let after = (self.points[who] + by + libm::roundf(pull) as i32).max(0);
                self.points[who] = self.skip(who, after);
            }
        }
    }

    // 昇格したとき、内部レートが pt より 2 段階以上高ければ、離れている分だけ飛び級させる
    fn skip(&self, who: usize, after: i32) -> i32 {
        let top = TIERS.len() as i32 - 1;
        let (from, to) = ((self.points[who] / STEP).min(top), (after / STEP).min(top));
        if to <= from {
            return after;
        }
        let extra = ((self.rate(who) - after) / STEP - 1).clamp(0, SKIP);
        (to + extra).min(top) * STEP + inside(after).min(STEP - 1)
    }

    // 人が試合の途中で抜けた。負けにする
    pub fn abandon(&mut self) -> Outcome {
        let before = self.points[YOU];
        self.points[YOU] = (before - LEAVE).max(0);
        self.records[YOU].lost += 1;
        self.open = None;
        self.world(&[]);
        Outcome { before, after: self.points[YOU] }
    }

    // busy に入っていない NPC を、pt の近い 10 人ずつ組んで戦わせる
    fn world(&mut self, busy: &[[usize; SIZE]]) {
        let mut dice = self.dice();
        let mut free: Vec<(i32, usize)> = (0..PEOPLE.len()).filter(|i| !busy.iter().any(|team| team.contains(i)))
            .map(|i| (self.rate(i) + dice.below(80) as i32, i)).collect();
        free.sort();
        for group in free.chunks_exact(SIZE * 2) {
            // 1 番目と 4 番目と 5 番目… が同じ陣営になるように分けると、平均がそろう
            let mut teams = [[0; SIZE]; 2];
            let mut count = [0; 2];
            for (i, (_, who)) in group.iter().enumerate() {
                let team = [0, 1, 1, 0][i % 4];
                teams[team][count[team]] = *who;
                count[team] += 1;
            }
            let (scores, lines) = contest(&teams, &mut dice);
            self.result(&teams, scores, &lines);
        }
    }

    pub fn write(&self) -> String {
        let you = self.records[YOU];
        let mut text = format!("VARM ranked 1\nyou {} {} {} {}\n", self.points[YOU], you.played(), you.won, self.seed);
        if let Some(teams) = self.open {
            text += "open";
            teams.iter().flatten().for_each(|who| text += &format!(" {who}"));
            text += "\n";
        }
        text += "points";
        self.points[..PEOPLE.len()].iter().for_each(|points| text += &format!(" {points}"));
        text += "\nrate";
        (0..=YOU).for_each(|who| text += &format!(" {}", self.rate(who)));
        text += "\nrecords";
        self.records.iter().for_each(|r| text += &format!(" {} {} {} {}", r.won, r.lost, r.kills, r.deaths));
        text + "\n"
    }

    // 書いたものと人数が違えば None
    pub fn read(text: &str) -> Option<Ladder> {
        let mut ladder = Ladder::new();
        let (mut found, mut rated) = (false, false);
        for line in text.lines() {
            let mut words = line.split_ascii_whitespace();
            let head = words.next();
            let Some(numbers) = words.map(|word| word.parse().ok()).collect::<Option<Vec<i64>>>() else { continue };
            match head {
                Some("you") if numbers.len() == 4 => {
                    ladder.points[YOU] = numbers[0].max(0) as i32;
                    let (played, won) = (numbers[1] as u32, numbers[2] as u32);
                    ladder.records[YOU] = Record { won, lost: played.saturating_sub(won), ..Record::default() };
                    ladder.seed = numbers[3] as u32;
                }
                Some("open") if numbers.len() == SIZE * 2 && numbers.iter().all(|who| (0..=YOU as i64).contains(who)) => {
                    ladder.open = Some(core::array::from_fn(|team| core::array::from_fn(|i| numbers[team * SIZE + i] as usize)));
                }
                Some("points") if numbers.len() == PEOPLE.len() => {
                    numbers.iter().enumerate().for_each(|(i, points)| ladder.points[i] = (*points).max(0) as i32);
                    found = true;
                }
                Some("rate") if numbers.len() == YOU + 1 => {
                    numbers.iter().enumerate().for_each(|(i, rate)| ladder.rate[i] = *rate as f32);
                    rated = true;
                }
                Some("records") if numbers.len() == (YOU + 1) * 4 && numbers.iter().all(|n| *n >= 0) => {
                    for (record, n) in ladder.records.iter_mut().zip(numbers.chunks_exact(4)) {
                        *record = Record { won: n[0] as u32, lost: n[1] as u32, kills: n[2] as u32, deaths: n[3] as u32 };
                    }
                }
                _ => {}
            }
        }
        // レートと戦績がない前の書き方なら、人のレートは pt から始め、NPC の戦績は 0 から数える
        if !rated {
            ladder.rate[YOU] = ladder.points[YOU] as f32;
        }
        found.then_some(ladder)
    }
}

impl Default for Ladder {
    fn default() -> Ladder {
        Ladder::new()
    }
}

// NPC だけの試合を、強さから計算で決める。陣営ごとのラウンド数と、1 人ずつの倒した数・倒された数
pub fn contest(teams: &[[usize; SIZE]; 2], dice: &mut Dice) -> ([u32; 2], [[u32; 2]; SIZE * 2]) {
    fight(teams.map(|team| team.map(|who| PEOPLE[who].traits.power())), dice)
}

// 強さ（power）の並びで試合を決める
pub fn fight(powers: [[f32; SIZE]; 2], dice: &mut Dice) -> ([u32; 2], [[u32; 2]; SIZE * 2]) {
    let strength = |team: &[f32; SIZE], dice: &mut Dice| team.iter().sum::<f32>() / SIZE as f32 + (dice.side() + dice.side()) * FORM;
    let gap = strength(&powers[0], dice) - strength(&powers[1], dice);
    let chance = 1.0 / (1.0 + libm::expf(-EDGE * gap));
    let mut scores = [0; 2];
    let mut lines = [[0; 2]; SIZE * 2];
    while scores[0] < WIN && scores[1] < WIN {
        let won = (dice.part() >= chance) as usize;
        scores[won] += 1;
        // 取った側は 3〜5 人、落とした側は 0〜4 人を倒す。倒す人は強いほど、倒される人は弱いほど選ばれやすい
        let count = [WON_KILLS[dice.below(WON_KILLS.len())], dice.below(SIZE) as u32];
        let mut alive = [[true; SIZE]; 2]; // 倒されていない人。倒した人は、その前に倒れていてもよい
        for (team, count) in [(won, count[0]), (1 - won, count[1])] {
            for _ in 0..count {
                let killer = choose(&powers[team], &[true; SIZE], 1.0, dice);
                let victim = choose(&powers[1 - team], &alive[1 - team], -1.0, dice);
                lines[team * SIZE + killer][0] += 1;
                lines[(1 - team) * SIZE + victim][1] += 1;
                alive[1 - team][victim] = false;
            }
        }
    }
    (scores, lines)
}

const SHARE: f32 = 3.0; // power の差 0.1 で、倒す・倒される側に選ばれる見込みが e^0.3 倍になる

// alive の人から 1 人選ぶ。sign が正なら強い人、負なら弱い人ほど選ばれやすい
fn choose(powers: &[f32; SIZE], alive: &[bool; SIZE], sign: f32, dice: &mut Dice) -> usize {
    let weight = |i: usize| if alive[i] { libm::expf(sign * SHARE * powers[i]) } else { 0.0 };
    let total: f32 = (0..SIZE).map(weight).sum();
    let mut pick = dice.part() * total;
    for i in 0..SIZE {
        pick -= weight(i);
        if pick < 0.0 && alive[i] {
            return i;
        }
    }
    (0..SIZE).rev().find(|i| alive[*i]).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    // power の人が、ランクマッチを count 試合したときの pt の流れ
    fn climb(power: f32, count: usize) -> (Ladder, Vec<i32>) {
        let mut ladder = Ladder::new();
        let mut dice = Dice(0x1234_5679);
        let mut trail = Vec::new();
        for _ in 0..count {
            let teams = ladder.pick(ladder.center(), NEAR, true);
            let powers = teams.map(|team| team.map(|who| if who == YOU { power } else { PEOPLE[who].traits.power() }));
            let (scores, lines) = fight(powers, &mut dice);
            ladder.settle(teams, scores, &lines);
            trail.push(ladder.points(YOU));
        }
        (ladder, trail)
    }

    // 強さが同じくらいの NPC の、初めの pt
    fn fair(power: f32) -> i32 {
        let ladder = Ladder::new();
        let who = (0..PEOPLE.len()).min_by(|a, b| (PEOPLE[*a].traits.power() - power).abs().total_cmp(&(PEOPLE[*b].traits.power() - power).abs())).unwrap();
        ladder.points(who)
    }

    #[test]
    #[ignore]
    fn report() {
        let mut powers: Vec<f32> = PEOPLE.iter().map(|person| person.traits.power()).collect();
        powers.sort_by(f32::total_cmp);
        for share in [0.1, 0.3, 0.5, 0.7, 0.9, 0.99] {
            let power = powers[(share * powers.len() as f32) as usize];
            let goal = fair(power);
            let (ladder, trail) = climb(power, 120);
            let reach = trail.iter().position(|points| *points >= goal - STEP).map_or(-1, |i| i as i32 + 1);
            let late = &trail[60..];
            let mean = late.iter().sum::<i32>() / late.len() as i32;
            let record = ladder.record(YOU);
            let leaps = trail.windows(2).filter(|w| w[1] / STEP - w[0] / STEP >= 2).count();
            std::println!("上位 {:>3.0}%: 目安 {goal:>4} pt、着くまで {reach:>3} 試合、60 試合目からの平均 {mean:>4} pt、レート {:>4}、飛び級 {leaps} 回、{}勝 {}敗 K/D {:.2}",
                (1.0 - share) * 100.0, ladder.rate(YOU), record.won, record.lost, record.kills as f32 / record.deaths.max(1) as f32);
        }
        let ladder = climb(powers[500], 200).0;
        let mut kd: Vec<(f32, f32)> = (0..PEOPLE.len()).map(|who| {
            let record = ladder.record(who);
            (PEOPLE[who].traits.power(), record.kills as f32 / record.deaths.max(1) as f32)
        }).collect();
        kd.sort_by(|a, b| a.0.total_cmp(&b.0));
        for share in [0.0, 0.1, 0.5, 0.9, 0.999] {
            let (power, kd) = kd[(share * (kd.len() - 1) as f32) as usize];
            std::println!("NPC 強さ {power:.3}: K/D {kd:.2}");
        }
        let drift = (0..PEOPLE.len()).map(|who| (ladder.rate(who) - ladder.fair[who]).abs()).sum::<i32>() / PEOPLE.len() as i32;
        std::println!("NPC のレートと初めの pt のずれ（平均）: {drift}");
    }

    #[test]
    fn keeps() {
        let (ladder, _) = climb(0.5, 5);
        let back = Ladder::read(&ladder.write()).unwrap();
        assert_eq!(back.write(), ladder.write());
        assert_eq!(back.record(YOU).played(), 5);
    }

    #[test]
    fn bands() {
        let ladder = Ladder::new();
        let ranks: Vec<&str> = ladder.order().into_iter().map(|who| ladder.rank(who)).collect();
        let heads: Vec<usize> = (0..ranks.len()).filter(|i| *i == 0 || ranks[i - 1] != ranks[*i]).collect();
        for pair in heads.windows(2) {
            assert_eq!(ladder.band(pair[0], true), pair[1]);
            assert_eq!(ladder.band(pair[1] - 1, true), pair[1]);
            assert_eq!(ladder.band(pair[1], false), pair[0]);
        }
        let last = *heads.last().unwrap();
        assert_eq!(ladder.band(last, true), last);
        assert_eq!(ladder.band(0, false), 0);
    }

    #[test]
    fn skips() {
        let mut ladder = Ladder::new();
        ladder.points[YOU] = 290;
        ladder.rate[YOU] = 700.0;
        assert_eq!(ladder.skip(YOU, 310), 510); // ブロンズ III からシルバー I に上がるとき、2 段階余分に上がる
        ladder.rate[YOU] = 520.0;
        assert_eq!(ladder.skip(YOU, 310), 410);
        ladder.rate[YOU] = 450.0;
        assert_eq!(ladder.skip(YOU, 310), 310);
        assert_eq!(ladder.skip(YOU, 280), 280);
    }
}
