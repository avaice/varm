// 無線。言ったことだけが、少し遅れて味方に伝わる
use crate::app::Lang;
use crate::math::Vec3;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const KEEP: f32 = 7.0; // 表示しておく秒数
pub const LINES: usize = 5;

// 呼び名で表した場所
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Area {
    Site(usize),
    Toward(usize), // その場所寄り
    Middle,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Say {
    // 報告
    Seen(Area, usize), // 見えた人数
    Carrier(Area),
    Killed(Area),
    Steps(Area), // 足音がした
    Smoke,
    Flash,
    // 指示
    Probe,
    Rush(usize),
    Split(usize),
    Lure(usize), // 本命でない方
    Go(usize),
    Wait,
    Push,
    Regroup,
    Help(Area),
    Gather,
    PlantNow, // 爆弾を持つ味方に設置を頼む
    Drop, // 爆弾を落としてもらう
    // まとめ役が話す、作戦の理由
    Thick(usize),
    Expect(usize), // 敵が備えていそうな場所
    Again(usize),
    Next(usize),
    Fast,
    Fake,
    Change, // 読まれたので変える
    Same,
    Stack(usize), // 厚く守る
    // 自分の動き
    Flank,
    Shift(usize),
    Back,
    Fetch,
    Plant,
    Defuse,
    Trick, // 解除するふりをして、敵を誘い出す
    Bluff, // 置くふりをして、敵を誘い出す
    Cloak, // 煙に隠れて置く
    Vanish, // 煙を張って、別の所から狙い直す
    Pierce, // 煙を抜けて飛び出す
    Yes,
    Cover,
    No,
    // 会話
    Nice,
    Try,   // ナイストライ
    Lit,   // ナイスフラッシュ
    Thanks,
    Sorry,
    Mistake, // 前の指示を取り消す
    Taunt,   // 敵にも聞こえて、場所が知られる
}

pub fn letter(site: usize) -> char {
    (b'A' + site.min(25) as u8) as char
}

impl Area {
    pub(crate) fn text(self, lang: Lang) -> String {
        match self {
            Area::Site(i) if lang == Lang::Ja => format!("{} ", letter(i)),
            Area::Site(i) => format!("{}", letter(i)),
            Area::Toward(i) => match lang {
                Lang::En => format!("near {}", letter(i)),
                Lang::Ja => format!("{} 寄り", letter(i)),
            },
            Area::Middle => lang.tr("middle", "中央").into(),
        }
    }
}

impl Say {
    // まとめ役が全員に出す指示か
    pub fn order(self) -> bool {
        matches!(self, Say::Probe | Say::Rush(_) | Say::Split(_) | Say::Lure(_) | Say::Go(_) | Say::Wait | Say::Push | Say::Regroup)
    }

    // 倒れた後も言えるか。場所を添えた報告と、指示と、会話
    pub fn ghost(self) -> bool {
        self.order() || matches!(self, Say::Seen(_, 1..) | Say::Carrier(_) | Say::Steps(_)
            | Say::PlantNow | Say::Yes | Say::No | Say::Nice | Say::Try | Say::Lit | Say::Thanks | Say::Sorry | Say::Mistake)
    }

    pub fn text(self, lang: Lang) -> String {
        let ja = lang == Lang::Ja;
        match self {
            Say::Seen(area, count) if ja => format!("{}に {count} 人", area.text(lang)),
            Say::Seen(area, count) => format!("{count} {}", area.text(lang)),
            Say::Carrier(area) if ja => format!("爆弾持ち、{}", area.text(lang)),
            Say::Carrier(area) => format!("Bomb {}", area.text(lang)),
            Say::Killed(area) if ja => format!("1 人倒した、{}", area.text(lang)),
            Say::Killed(area) => format!("One down, {}", area.text(lang)),
            Say::Steps(area) if ja => format!("足音、{}", area.text(lang)),
            Say::Steps(area) => format!("Steps, {}", area.text(lang)),
            Say::Smoke => lang.tr("Smoke out", "スモーク").into(),
            Say::Flash => lang.tr("Flash out", "フラッシュ").into(),
            Say::Probe => lang.tr("Spread out", "分かれて様子を見よう").into(),
            Say::Rush(i) if ja => format!("{} にラッシュ", letter(i)),
            Say::Rush(i) => format!("Rush {}", letter(i)),
            Say::Split(i) if ja => format!("{} を挟もう", letter(i)),
            Say::Split(i) => format!("Split {}", letter(i)),
            Say::Lure(i) if ja => format!("{} で引きつける", letter(i)),
            Say::Lure(i) => format!("Fake {}", letter(i)),
            Say::Go(i) if ja => format!("{} に行こう", letter(i)),
            Say::Go(i) => format!("Go {}", letter(i)),
            Say::Wait => lang.tr("Hold", "待て").into(),
            Say::Push => lang.tr("Go, go", "今だ、入れ").into(),
            Say::Regroup => lang.tr("Regroup first", "集まってから入ろう").into(),
            Say::Help(area) if ja => format!("援護して、{}", area.text(lang)),
            Say::Help(area) => format!("Help, {}", area.text(lang)),
            Say::Thick(i) if ja => format!("{} が厚い", letter(i)),
            Say::Thick(i) => format!("They stack {}", letter(i)),
            Say::Expect(i) if ja => format!("{} は警戒されてる", letter(i)),
            Say::Expect(i) => format!("They expect {}", letter(i)),
            Say::Again(i) if ja => format!("また {} に来る", letter(i)),
            Say::Again(i) => format!("{} again", letter(i)),
            Say::Next(i) if ja => format!("次は {} に来る", letter(i)),
            Say::Next(i) => format!("They go {} next", letter(i)),
            Say::Fast => lang.tr("Rush again, stay back", "また速攻だ、前に出るな").into(),
            Say::Fake => lang.tr("Watch for a fake", "陽動に気をつけろ").into(),
            Say::Change => lang.tr("They read us, change it", "読まれてる、変えよう").into(),
            Say::Same => lang.tr("Same again", "もう一度同じでいく").into(),
            Say::Stack(i) if ja => format!("{} を厚くする", letter(i)),
            Say::Stack(i) => format!("Stack {}", letter(i)),
            Say::Flank => lang.tr("Going around", "裏から回る").into(),
            Say::Shift(i) if ja => format!("{} に寄る", letter(i)),
            Say::Shift(i) => format!("Rotating {}", letter(i)),
            Say::Back => lang.tr("Falling back", "下がる").into(),
            Say::Fetch => lang.tr("Getting the bomb", "爆弾を拾う").into(),
            Say::Plant => lang.tr("Planting", "置くぞ").into(),
            Say::Defuse => lang.tr("Defusing", "解除する").into(),
            Say::Trick => lang.tr("Faking the defuse", "解除するふりをする").into(),
            Say::Bluff => lang.tr("Faking the plant", "置くふりをする").into(),
            Say::Cloak => lang.tr("Planting in smoke", "煙の中で置く").into(),
            Say::Vanish => lang.tr("Losing them in smoke", "煙に巻く").into(),
            Say::Pierce => lang.tr("Going through smoke", "煙を抜ける").into(),
            Say::Yes => lang.tr("Roger", "了解").into(),
            Say::Cover => lang.tr("On my way", "向かう").into(),
            Say::No => lang.tr("No way", "嫌だ").into(),
            Say::Gather => lang.tr("On me", "こっちに集まれ").into(),
            Say::Nice => lang.tr("Nice", "ナイス").into(),
            Say::Try => lang.tr("Nice try", "ナイストライ").into(),
            Say::Lit => lang.tr("Nice flash", "ナイスフラッシュ").into(),
            Say::PlantNow => lang.tr("Plant the bomb", "設置して").into(),
            Say::Drop => lang.tr("Drop the bomb", "爆弾ちょうだい").into(),
            Say::Thanks => lang.tr("Thanks", "ありがとう").into(),
            Say::Sorry => lang.tr("Sorry", "ごめん").into(),
            Say::Mistake => lang.tr("My mistake", "間違えた").into(),
            Say::Taunt => lang.tr("Come at me", "かかってこい").into(),
        }
    }

    // 打った文で、この言葉を表す語。英語とローマ字
    fn keys(self) -> &'static [&'static str] {
        match self {
            Say::Go(_) => &["go", "iko", "iku", "muka"],
            Say::Rush(_) => &["rush", "rasshu", "totsu", "tsukkom", "seme", "attack"],
            Say::Probe => &["spread", "probe", "wakare", "bunsan", "yousu", "sanpa"],
            Say::Wait => &["wait", "hold", "matte", "tomare", "stop", "machi"],
            Say::Push => &["push", "go", "now", "ima", "ike", "haire"],
            Say::Gather => &["gather", "onme", "regroup", "atsuma", "shuugou", "kocchi"],
            Say::Help(_) => &["help", "tasuke", "engo", "kite", "cover"],
            Say::Seen(..) => &["teki", "enemy", "spot", "mieta", "mita", "iru", "nin", "hitori", "futari", "1", "2", "3", "4", "5"],
            Say::Yes => &["yes", "ok", "oke", "okay", "roger", "ryoukai", "hai", "un", "wakatta", "copy"],
            Say::No => &["no", "nope", "iya", "dame", "muri", "nai"],
            Say::Nice => &["nice", "nc", "ns", "naisu", "umai", "sugo", "tsuyo"],
            Say::Try => &["nt", "nice", "naisu", "try", "torai", "donmai", "dm"],
            Say::Lit => &["nf", "nice", "naisu", "flash", "furasshu"],
            Say::Drop => &["spike", "bomb", "bakudan", "c4", "drop", "otoshi", "choudai", "kure", "plz", "pls"],
            Say::Flank => &["ura", "flank", "mawaru", "mawari", "around"],
            Say::Thanks => &["thanks", "thx", "ty", "arigatou", "sanku", "tasukatta"],
            Say::Sorry => &["sorry", "mb", "gomen", "suman", "sumimasen", "warui"],
            Say::Mistake => &["mistake", "machigae", "cancel", "torikeshi", "yappa"],
            Say::Taunt => &["come", "kakatte", "koiyo", "ez", "yowa"],
            _ => &[],
        }
    }
}

// 打った文に近い言葉。words のうち、当たった語の長さの和がいちばん大きいもの。場所が要る言葉は、打った場所と合うときだけ。
// 敵の報告は、場所を打てばその場所と人数（なければ 1 人）、打たなければ人数 0 にして、見えている敵から決めてもらう
pub fn guess(text: &str, words: &[Say]) -> Option<Say> {
    let tokens: Vec<String> = split(text).map(spell).collect();
    // pls / plz は爆弾の受け渡しにも使う。設置の依頼を先に判定する。
    if tokens.iter().any(|word| word == "plant") {
        let request = tokens.iter().all(|word| matches!(word.as_str(), "plant" | "plz" | "pls" | "please" | "now" | "the" | "bomb" | "spike"));
        return (request && words.contains(&Say::PlantNow)).then_some(Say::PlantNow);
    }
    let area = tokens.iter().find_map(|token| area(token));
    let site = match area {
        Some(Area::Site(i)) => Some(i),
        _ => None,
    };
    let count = tokens.iter().find_map(|token| token.parse::<usize>().ok().filter(|n| (1..=5).contains(n)));
    let mut best = None;
    let mut most = 0;
    for &say in words {
        if matches!(say, Say::Go(i) | Say::Rush(i) if site != Some(i)) {
            continue;
        }
        let keys: Vec<String> = say.keys().iter().map(|key| spell(key)).collect();
        let score: usize = tokens.iter().map(|token| keys.iter().filter(|key| hits(token, key)).map(String::len).max().unwrap_or(0)).sum();
        if score > most {
            (best, most) = (Some(say), score);
        }
    }
    best.map(|say| match (say, area) {
        (Say::Seen(..), Some(area)) => Say::Seen(area, count.unwrap_or(1)),
        (Say::Seen(..), None) => Say::Seen(Area::Middle, 0),
        _ => say,
    })
}

// 打った文に、keys のどれかがあるか
pub fn said(text: &str, keys: &[&str]) -> bool {
    split(text).map(spell).any(|token| keys.iter().any(|key| hits(&token, &spell(key))))
}

// 2 字までの語は全部、3 字からは頭が合えばよい（iko で ikou も）
fn hits(token: &str, key: &str) -> bool {
    if key.len() <= 2 { token == key } else { token.starts_with(key) }
}

// 字と数字の並びに分ける。2nin は 2 と nin
fn split(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    core::iter::from_fn(move || {
        rest = rest.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
        let first = rest.chars().next()?;
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric() || c.is_ascii_digit() != first.is_ascii_digit()).unwrap_or(rest.len());
        let (token, after) = rest.split_at(end);
        rest = after;
        Some(token)
    })
}

// ローマ字の書き方の揺れをそろえる。重ねた字は 1 つに、si は shi、ti は chi、tu は tsu、zi は ji、hu は fu、ou は o
fn spell(word: &str) -> String {
    let mut out: Vec<u8> = Vec::new();
    for b in word.bytes().map(|b| b.to_ascii_lowercase()) {
        let last = out.last().copied();
        let before = out.len().checked_sub(2).map(|i| out[i]);
        match (last, b) {
            (Some(last), b) if last == b => {}
            (Some(b'o'), b'u') => {}
            (Some(b's'), b'i') => out.extend(b"hi"),
            (Some(b'z'), b'i') => {
                out.pop();
                out.extend(b"ji");
            }
            (Some(b't'), b'i') => {
                out.pop();
                out.extend(b"chi");
            }
            (Some(b't'), b'u') => out.extend(b"su"),
            (Some(b'h'), b'u') if !matches!(before, Some(b's' | b'c')) => {
                out.pop();
                out.extend(b"fu");
            }
            _ => out.push(b),
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

// a、b、a ni、bsaito、mid のような、場所を指す語
fn area(token: &str) -> Option<Area> {
    if ["mid", "middle", "naka", "chuo"].contains(&token) {
        return Some(Area::Middle);
    }
    let first = *token.as_bytes().first()?;
    let rest = &token[1..];
    let ends = ["", "ni", "he", "de", "ga", "wo", "saito", "shite"];
    ((b'a'..=b'b').contains(&first) && ends.contains(&rest)).then(|| Area::Site((first - b'a') as usize))
}

// 送っている途中の言葉。届く前に倒されると、伝わらない
pub struct Message {
    pub who: usize,
    pub say: Say,
    pub enemies: Vec<(usize, Vec3)>, // 一緒に伝わる、敵の場所
    pub left: f32,
    pub shown: bool, // 届いたら、無線の欄に出す。打った文から伝える言葉は、チャットの方に出してある
}

pub struct Line {
    pub who: usize,
    pub say: Say,
    pub age: f32,
}

#[derive(Default)]
pub struct Radio {
    pending: Vec<Message>,
    pub log: [Vec<Line>; 2], // 陣営ごとの、届いた言葉
}

impl Radio {
    pub fn clear(&mut self) {
        self.pending.clear();
        self.log.iter_mut().for_each(Vec::clear);
    }

    pub fn send(&mut self, message: Message) {
        // 同じ人の言葉は、重ならないように後ろへずらす
        let busy = self.pending.iter().filter(|m| m.who == message.who).map(|m| m.left + 0.5).fold(0.0, f32::max);
        self.pending.push(Message { left: message.left.max(busy), ..message });
    }

    // 時間を進めて、今届いた言葉を返す
    pub fn step(&mut self, seconds: f32, alive: impl Fn(usize) -> bool) -> Vec<Message> {
        for log in &mut self.log {
            log.iter_mut().for_each(|line| line.age += seconds);
            log.retain(|line| line.age < KEEP);
        }
        self.pending.iter_mut().for_each(|message| message.left -= seconds);
        self.pending.retain(|message| alive(message.who));
        let (done, pending) = core::mem::take(&mut self.pending).into_iter().partition(|message| message.left <= 0.0);
        self.pending = pending;
        done
    }

    pub fn note(&mut self, team: usize, who: usize, say: Say) {
        if self.log[team].len() == LINES {
            self.log[team].remove(0);
        }
        self.log[team].push(Line { who, say, age: 0.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plant_requests_do_not_drop_the_bomb() {
        let words = [Say::Drop, Say::Push, Say::PlantNow];
        for text in ["plant", "plant plz", "plant pls", "plant please", "Please PLANT!", "plant the bomb now"] {
            assert_eq!(guess(text, &words), Some(Say::PlantNow), "{text}");
        }
        assert_eq!(guess("drop pls", &words), Some(Say::Drop));
        assert_eq!(guess("don't plant", &words), None);
        assert_eq!(guess("plant pls", &[Say::Drop]), None);
    }
}
