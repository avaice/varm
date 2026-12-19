// 文字のチャット。短い言葉だけを、たまに打つ。性格と、熱くなった度合いで口の悪さが変わる
use crate::app::Lang;
use crate::effects::Dice;
use crate::radio::Say;
use crate::roster::{Traits, between};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const KEEP: f32 = 11.0; // 表示しておく秒数
const RUDE: &[&str] = &["ez", "yowa", "noob", "nub", "gomi", "heta", "zako", "kasu", "trash", "kuso", "baka", "aho", "cope", "l2p", "kusa", "w"];
const LINES: usize = 40;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Topic {
    Hello,
    Kill,    // 倒した相手へ
    Died,    // 倒されて、味方へ
    Lost,    // ラウンドを落とした
    Slump,   // 負けが続いている。試合中でも gg と打つ
    Spree,   // 続けて倒した味方へ
    Clutch,  // 1 人で残って勝った人へ、味方から
    Robbed,  // 1 人で残った敵に負けた
    Victory,
    Defeat,
    Retort,  // 煽られた
    Mocked,  // 死体を撃たれたり、上でターンテーブルを鳴らされたりした
    Defend,  // 味方に責められた
    Typed,   // プレイヤーが味方に打った
    Shout,   // プレイヤーが全体に打った
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Kind,
    Plain,
    Rude,
}

// 英語話者と日本語話者の言葉。日本語話者も英語かローマ字で打つ
type Text = (&'static str, &'static str);

impl Topic {
    // 敵にも見えるか
    pub fn open(self) -> bool {
        matches!(self, Topic::Hello | Topic::Kill | Topic::Robbed | Topic::Victory | Topic::Defeat | Topic::Retort | Topic::Mocked | Topic::Shout)
    }

    fn texts(self, tone: Tone) -> &'static [Text] {
        use Tone::*;
        match (self, tone) {
            (Topic::Hello, Kind) => &[("glhf", "yoroshiku"), ("hi", "yoro"), ("gl", "glhf")],
            (Topic::Hello, Plain) => &[("hi", "hi"), ("hello", "yoro"), ("gl", "gl")],
            (Topic::Hello, Rude) => &[("ez", "ez"), ("hi", "hi")],

            (Topic::Kill, Rude) => &[("ez", "yowa w"), ("ez", "ez")],
            (Topic::Kill, _) => &[],

            (Topic::Died, Kind) => &[("mb", "gomen"), ("fk", "fk")],
            (Topic::Died, Plain) => &[("fk", "fk"), ("rip", "ah"), ("fk", "rip")],
            (Topic::Died, Rude) => &[("fk", "fk"), ("wtf", "ha?"), ("??", "??")],

            (Topic::Lost, Kind) => &[("nt", "nt"), ("nt", "iiyo"), ("np", "dm")],
            (Topic::Lost, Plain) => &[("nt", "nt"), ("hm", "nt")],
            (Topic::Lost, Rude) => &[("?", "?"), ("??", "ha?"), ("bruh", "e?")],

            (Topic::Slump, Kind) => &[("nt", "iiyo"), ("nt", "nt")],
            (Topic::Slump, Plain) => &[("ff", "ff"), ("hm", "muri")],
            (Topic::Slump, Rude) => &[("gg", "gg"), ("ff", "ff"), ("gg", "owari")],

            (Topic::Spree, Kind) => &[("nc", "nc"), ("nice", "tsuyo")],
            (Topic::Spree, _) => &[("nc", "nc")],

            (Topic::Clutch, Kind) => &[("nc", "nc"), ("nc!!", "umasugi"), ("holy", "yaba")],
            (Topic::Clutch, Plain) => &[("?", "?"), ("nc", "nc"), ("holy", "w")],
            (Topic::Clutch, Rude) => &[("?", "?"), ("lol", "kusa")],

            (Topic::Robbed, Kind) => &[("wp", "wp"), ("nc", "tsuyo")],
            (Topic::Robbed, Plain) => &[("?", "?"), ("wp", "wp")],
            (Topic::Robbed, Rude) => &[("?", "?"), ("??", "ha?"), ("lucky", "un w")],

            (Topic::Victory, Kind) => &[("gg", "gg"), ("ggwp", "ggwp"), ("gg wp", "otsu")],
            (Topic::Victory, Plain) => &[("gg", "gg"), ("ggs", "otsu")],
            (Topic::Victory, Rude) => &[("ez", "ez"), ("gg ez", "yowa w"), ("gg", "gg")],

            (Topic::Defeat, Kind) => &[("gg", "gg"), ("ggwp", "ggwp"), ("wp", "otsu")],
            (Topic::Defeat, Plain) => &[("gg", "gg")],
            (Topic::Defeat, Rude) => &[("gg", "gg"), ("?", "?")],

            (Topic::Retort, Kind) => &[("lol", "w"), ("ok", "ok")],
            (Topic::Retort, Plain) => &[("?", "?"), ("ok", "ha?")],
            (Topic::Retort, Rude) => &[("?", "ha?"), ("cope", "yowa w"), ("lol", "kusa")],

            (Topic::Mocked, Kind) => &[("...", "..."), ("wtf", "hidoi"), ("rude", "hidoi")],
            (Topic::Mocked, Plain) => &[("?", "?"), ("wtf", "wtf"), ("...", "...")],
            (Topic::Mocked, Rude) => &[("?", "?"), ("lol", "w"), ("lol wtf", "kusa"), ("fk", "fk"), ("wtf", "ha?")],

            (Topic::Defend, Kind) => &[("mb", "gomen"), ("ok", "ok")],
            (Topic::Defend, Plain) => &[("?", "?"), ("ok", "ha?")],
            (Topic::Defend, Rude) => &[("?", "ha?"), ("??", "??")],

            (Topic::Typed | Topic::Shout, _) => &[],
        }
    }
}

// 性格と熱さから、言い方を決める。熱くなるほど、落ち着いた人でも口が悪くなる
fn tone(traits: &Traits, heat: f32, dice: &mut Dice) -> Tone {
    let mouth = (1.0 - traits.calm) * 0.55 + (1.0 - traits.team) * 0.45 + heat.max(0.0) * 0.45 + dice.side() * 0.12;
    if mouth > 0.73 { Tone::Rude } else if mouth < 0.42 { Tone::Kind } else { Tone::Plain }
}

#[derive(Clone)]
pub struct Line {
    pub who: usize,
    pub to: Option<usize>, // 話している相手
    pub topic: Topic,
    pub tone: Tone,
    pub depth: u32, // 何回目の言い返しか
    lang: Lang,     // 打った人の言葉
    pub age: f32,   // 負なら、まだ打っている途中
    text: Text,
    typed: Option<(String, Option<Say>)>, // プレイヤーが打った文と、伝えた無線の言葉
}

impl Line {
    // 打った文には、伝えた言葉をかっこで添える
    pub fn text(&self, lang: Lang) -> String {
        self.render(self.lang, lang)
    }

    pub(crate) fn display_text(&self, lang: Lang) -> String {
        self.render(lang, lang)
    }

    fn render(&self, speaker: Lang, lang: Lang) -> String {
        match &self.typed {
            Some((text, Some(say))) => format!("{text} ({})", say.text(lang)),
            Some((text, None)) => text.clone(),
            None => speaker.tr(self.text.0, self.text.1).into(),
        }
    }
}

pub struct Chat {
    pub dice: Dice,
    pub log: Vec<Line>,
    pending: Vec<Line>,
}

impl Chat {
    pub fn new(seed: u32) -> Chat {
        Chat { dice: Dice(seed.wrapping_mul(0x9E37_79B9) | 1), log: Vec::new(), pending: Vec::new() }
    }

    // who が打ち始める
    pub fn write(&mut self, who: usize, traits: &Traits, lang: Lang, heat: f32, topic: Topic, to: Option<usize>, depth: u32) {
        if self.pending.iter().any(|line| line.who == who) {
            return;
        }
        let tone = tone(traits, heat, &mut self.dice);
        let texts = topic.texts(tone);
        if texts.is_empty() {
            return;
        }
        let text = texts[self.dice.below(texts.len())];
        let wait = 0.5 + self.dice.part() * between(1.6, 0.6, traits.talk);
        self.pending.push(Line { who, to, topic, tone, depth, lang, age: -wait, text, typed: None });
    }

    // プレイヤーが打った文。次の step で出す。open なら敵にも見え、口が悪ければ敵が言い返す
    pub fn post(&mut self, who: usize, text: String, say: Option<Say>, open: bool) {
        let topic = if open { Topic::Shout } else { Topic::Typed };
        let tone = if crate::radio::said(&text, RUDE) { Tone::Rude } else { Tone::Plain };
        self.pending.push(Line { who, to: None, topic, tone, depth: 0, lang: Lang::En, age: 0.0, text: ("", ""), typed: Some((text, say)) });
    }

    // 時間を進めて、今送られた言葉を返す
    pub fn step(&mut self, seconds: f32) -> Vec<Line> {
        self.log.iter_mut().chain(&mut self.pending).for_each(|line| line.age += seconds);
        self.log.retain(|line| line.age < KEEP);
        let (done, pending): (Vec<Line>, Vec<Line>) = core::mem::take(&mut self.pending).into_iter().partition(|line| line.age >= 0.0);
        self.pending = pending;
        self.log.extend(done.iter().cloned());
        let extra = self.log.len().saturating_sub(LINES);
        self.log.drain(..extra);
        done
    }
}
