// BOT になる人（people.rs）の値。経験の多い人ほど上手い
use crate::app::Lang;
use crate::effects::Dice;
use alloc::vec::Vec;
pub use crate::people::PEOPLE;

pub struct Person {
    pub name: &'static str,
    pub traits: Traits,
    pub lang: Lang,             // チャットで使う言葉
    pub profile: &'static str, // どんな人か
}

// 0〜1。0.5 が普通
#[derive(Clone, Copy)]
pub struct Traits {
    // 腕前
    pub aim: f32,    // 狙いの正確さと、頭に当てる割合
    pub react: f32,  // 見えてから撃つまでの速さ
    pub recoil: f32, // 連射のまとまり
    pub sense: f32,  // 視野の広さと、銃声に気づく距離
    pub judge: f32,  // 引き際や、知らせを受けてからの動き出し
    pub craft: f32,  // 経験。先に狙いを置く、良い所に立つ、投げ物で裏をかく
    // 性格
    pub drive: f32, // 積極性。高いと自分から仕掛ける
    pub care: f32,  // 慎重さ。高いと角ごとに止まる
    pub team: f32,  // 協調性。高いと味方に付いて動く
    pub calm: f32,  // 冷静さ。低いと、追い込まれたときに狙いが乱れる
    pub talk: f32,  // おしゃべり。高いとこまめに早く知らせる
}

pub const PLAIN: Traits = Traits { aim: 0.5, react: 0.5, recoil: 0.5, sense: 0.5, judge: 0.5, craft: 0.5, drive: 0.5, care: 0.5, team: 0.5, calm: 0.5, talk: 0.5 };

// 低いときの値と高いときの値の間
pub const BEST: f32 = 0.45; // 一番調子が出る熱さ

pub fn between(low: f32, high: f32, part: f32) -> f32 {
    low + (high - low) * part
}

impl Traits {
    // 熱くなった度合いを加えた値。heat は -1（落ち込み）〜1（かっとなっている）
    // 少し熱いと調子が出て、熱くなりすぎると狙いも判断も荒れる。luck はその日の好不調
    pub fn heated(&self, heat: f32, luck: f32) -> Traits {
        let over = ((heat - BEST) / (1.0 - BEST)).max(0.0);
        let form = if heat < 0.0 { heat * 0.20 } else { heat.min(BEST) / BEST * 0.12 - over * 0.45 } + luck;
        let mut traits = *self;
        for (part, by) in [
            (&mut traits.aim, form),
            (&mut traits.recoil, form),
            (&mut traits.react, heat * 0.12 + luck),
            (&mut traits.judge, heat.min(0.0) * 0.15 - over * 0.5),
            (&mut traits.drive, heat * 0.45),
            (&mut traits.care, -heat * 0.40),
            (&mut traits.team, -over * 0.4),
            (&mut traits.talk, heat * 0.20),
        ] {
            *part = (*part + by).clamp(0.02, 1.0);
        }
        traits
    }

    pub fn parts(&mut self) -> [(&'static str, &mut f32); 11] {
        let Traits { aim, react, recoil, sense, judge, craft, drive, care, team, calm, talk } = self;
        [("aim", aim), ("react", react), ("recoil", recoil), ("sense", sense), ("judge", judge), ("craft", craft), ("drive", drive), ("care", care), ("team", team), ("calm", calm), ("talk", talk)]
    }

    // 試合での強さ。腕前の値を、勝ち負けへの効き方で重みを付けて足したもの（sim で合わせた）
    pub fn power(&self) -> f32 {
        self.aim * 0.12 + self.react * 0.14 + self.recoil * 0.26 + self.sense * 0.13 + self.judge * 0.09 + self.craft * 0.26
    }

    // まとめ役に向いている度合い
    pub fn lead(&self) -> f32 {
        self.judge + self.talk * 0.8
    }
}

const GRADE: f32 = 0.36; // 経験が、ほかの腕前に効く大きさ

pub(crate) const fn person(name: &'static str, craft: u8, skill: [u8; 5], nature: [u8; 5], lang: Lang, profile: &'static str) -> Person {
    const fn part(v: u8) -> f32 {
        v as f32 / 100.0
    }
    const fn grown(v: u8, craft: u8) -> f32 {
        (part(v) + (part(craft) - 0.5) * GRADE).clamp(0.02, 1.0)
    }
    let [aim, react, recoil, sense, judge] = [grown(skill[0], craft), grown(skill[1], craft), grown(skill[2], craft), grown(skill[3], craft), grown(skill[4], craft)];
    let [drive, care, team, calm, talk] = [part(nature[0]), part(nature[1]), part(nature[2]), part(nature[3]), part(nature[4])];
    Person { name, traits: Traits { aim, react, recoil, sense, judge, craft: part(craft), drive, care, team, calm, talk }, lang, profile }
}

// その日の好不調。どちらのチームにも、同じ組み合わせで配る
pub const LUCK: [f32; 5] = [0.26, 0.08, 0.0, -0.12, -0.20];

// 1 チーム 5 人を 2 つ選ぶ。積極性も経験も違う人が混ざり、どちらにもまとめ役に向いた人が入る
pub fn draft(dice: &mut Dice) -> [Vec<usize>; 2] {
    const BANDS: usize = 5;
    let mut teams = [Vec::new(), Vec::new()];
    for team in 0..2 {
        for _ in 0..100 {
            let turn = dice.below(BANDS);
            let step = 1 + dice.below(BANDS - 1);
            let pick: Vec<usize> = (0..BANDS).map(|band| loop {
                let i = dice.below(PEOPLE.len());
                let place = |part: f32| ((part * BANDS as f32) as usize).min(BANDS - 1);
                let Traits { drive, craft, .. } = PEOPLE[i].traits;
                if place(drive) == band && place(craft) == (band * step + turn) % BANDS && !teams[0].contains(&i) {
                    break i;
                }
            }).collect();
            let ready = pick.iter().filter(|i| PEOPLE[**i].traits.lead() > 0.95).count() >= 2;
            teams[team] = pick;
            if ready {
                break;
            }
        }
        // 開始位置や順番が、積極性の順にならないようにする
        for i in (1..BANDS).rev() {
            teams[team].swap(i, dice.below(i + 1));
        }
    }
    teams
}
