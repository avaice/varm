// タイトル、対戦、結果の画面の流れ。OS からは、入力と画素の置き場所だけを受け取る
use crate::emblem::{Emblems, Kills, Logo};
use crate::game::{ATTACK, Art, DEFEND, Game, Mode, Phase, SIZE};
use crate::math::{Camera, Vec3};
use crate::nav::{Nav, sees};
use crate::opening::{self, Opening, Show};
use crate::sound::{Mixer, RATE, Sound};
use crate::hud::{self, Chart, GRAY, WHITE};
use crate::inspect;
use crate::ladder::{self, BANDS, Ladder, YOU};
use crate::player::{Input, Player};
use crate::post::Post;
use crate::radio::{Area, Say};
use crate::render::{Draw, HALF_WIDTH, Renderer};
use crate::scene::Scene;
use crate::screen::{Font, Screen, Side};
use crate::simd::mix;
use crate::weapon::{ALL, Weapon};
use crate::wire::Wire;
use crate::{View, work::Workers};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq)]
pub enum Lang {
    En,
    Ja,
}

impl Lang {
    pub fn tr(self, en: &'static str, ja: &'static str) -> &'static str {
        if self == Lang::Ja { ja } else { en }
    }
}

// 無線の一覧
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Plan, // 戦略
    Talk, // 会話
}

// 画面の操作。board のほかは、押した瞬間だけ true
#[derive(Clone, Copy, Default)]
pub struct Menu {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub enter: bool,
    pub back: bool,
    pub board: bool, // 成績表を出すキーを押している
    pub debug: bool, // デバッグの表示を切り替える
    pub radio: Option<Page>, // 無線の一覧を出す、しまう
    pub number: Option<usize>, // 押した数字
    pub click: bool,
    pub pointer: Option<(f32, f32)>, // 出す画面の画素での位置
    pub slower: bool, // マウスの感度を下げる
    pub faster: bool,
    pub wheel: i32, // ホイールを回した量。手前が正
    pub typed: Typed,
    pub shift: bool, // Shift を押している。Shift+Enter のチャットは全体に出し、Shift+[ ] は感度を細かく変える
}

pub const ERASE: u8 = 0x08; // Typed に入れる Backspace
const TYPED: usize = 48; // チャットに打てる字数

// 前の枚から打った字。ASCII の字と ERASE
#[derive(Clone, Copy, Default)]
pub struct Typed {
    bytes: [u8; 16],
    len: usize,
}

impl Typed {
    pub fn push(&mut self, byte: u8) {
        if self.len < self.bytes.len() {
            self.bytes[self.len] = byte;
            self.len += 1;
        }
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

// OS の側に頼むこと
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    Load(usize), // maps の番号のマップを読んで、loaded を呼ぶ
    Quit,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Title,
    Play,
    Pause,
}

struct World {
    index: usize,
    teams: [[usize; SIZE]; 2], // 陣営ごとの PEOPLE の番号。人は ladder::YOU
    scene: Rc<Scene>,
    renderer: Option<Renderer>,
    game: Game,
    chart: Chart,
}

// タイトルの左に並ぶ遊び方
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Quick,  // 爆破。マップと側はランダム
    Team,   // TDM。TDM 用のマップからランダム
    Ranked, // 爆破。マップと側はランダムで、勝ち負けで pt が動く
    Custom, // マップとルールを選ぶ
}
const KINDS: [Kind; 4] = [Kind::Quick, Kind::Team, Kind::Ranked, Kind::Custom];
// TDM 専用のマップ。タイトルではマップを読まないので、名前で分ける
const TEAM_MAPS: [&str; 2] = ["atrium", "depot"];
// クイックとランクマッチでは選ばないマップ。カスタムでは選べる
const CUSTOM_MAPS: [&str; 1] = ["warehouse"];

// カスタムで選ぶ行
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Map,
    Rule,
    Member, // 試合に出る人と、集めるランク
    Side,
}
// カスタムのルール
#[derive(Clone, Copy, PartialEq)]
enum Rule {
    Bomb,
    Team,
    Walk, // 誰もいないマップを歩く
}
const RULES: [Rule; 3] = [Rule::Bomb, Rule::Team, Rule::Walk];
// 歩いて行き来する 5 つのマップでできた病院。一覧には 1 つだけ出し、玄関のあるマップから始める
const HOSPITAL: &str = "hospital";
const PART: &str = "hospital_";
const GATE: &str = "hospital_opd";
const FILLS: usize = 60; // 移った直後に、面の絵が揃うのを待って描く回数の上限
const EDGE: f32 = 56.0; // タイトル画面の、端からの空き
const ROW: f32 = 26.0; // 押せる所の字の大きさ
const BIG: f32 = 40.0; // 開始と再開の字の大きさ
const KIND: f32 = 30.0; // 遊び方の字の大きさ
const FINGER: f32 = 42.0; // touch のときのタイトルの遊び方と設定の字の大きさ
const PANEL: f32 = 400.0; // タイトルの右下の欄の幅
const VALUE: f32 = 124.0; // カスタムの行の、見出しから値までの幅
const SETTING: f32 = 224.0; // 設定の行の、見出しから値までの幅
const CHOICE: f32 = 20.0; // カスタムの行に並ぶ選択肢の間
const HEIGHT: f32 = 42.0; // カスタムの 1 行の高さ
const NAME: f32 = 24.0; // メンバーの名前の 1 行の高さ
const COLUMN: f32 = 215.0; // メンバーの陣営の列の幅
const ITEM: f32 = 34.0; // マップの一覧の 1 行の高さ
const PAD: f32 = 10.0; // マップの枠と字の間
const SELECT: f32 = 150.0; // メンバーのランクの枠の幅
const MIXED: &str = "Mixed"; // メンバーをランクを問わず集める
const LINE: f32 = 28.0; // 順位表の 1 行の高さ
const TABLE: f32 = 620.0; // 順位表の幅
const SWITCH: f32 = 48.0; // 順位表の上の、ランクを切り替える行の高さ
const BAND: f32 = 150.0; // ランクを切り替える行の、真ん中から左右の印までの幅
const SPIN: f32 = 1.4; // カーソルが一回りする秒数
const LINEUP_TIME: f32 = 5.0; // 試合前に両チームを見せる最低秒数
const FADE: f32 = 1.2; // タイトル、読み込み画面、ゲームの画面が入れ替わる秒数
// 画質の項目。App::quality の番号
const FINE: usize = 0; // 細かく描く。近くの人物は、さらに 2 倍で描く
const SMOOTH: usize = 1; // 模様を周りの 4 点を混ぜて塗り、拡大するときは画素の間をなめらかにつなぐ
const GLOW: usize = 2; // にじみと粒子を足す

#[derive(Clone, Copy, PartialEq)]
enum Tab { Display, Sound, Interface }

impl Tab {
    // 項目と上端。PC は従来どおり 1 画面に並べる
    fn rows(self, touch: bool) -> &'static [(Button, f32)] {
        use Button::*;
        if !touch {
            return &[(Quality(FINE), 190.0), (Quality(SMOOTH), 236.0), (Quality(GLOW), 282.0),
                     (Bgm, 420.0), (Fov, 546.0), (Stats, 592.0)];
        }
        match self {
            Self::Display => &[(Quality(FINE), 264.0), (Quality(SMOOTH), 344.0), (Quality(GLOW), 424.0), (Fov, 520.0)],
            Self::Sound => &[(Bgm, 264.0), (Haptics, 344.0)],
            Self::Interface => &[(Stats, 264.0), (Layout, 344.0)],
        }
    }
}

const FOVS: core::ops::RangeInclusive<i32> = 80..=120; // 選べる横の視野角（度）
const FIELD: i32 = 103; // 標準の横の視野角（度）。render::HALF_WIDTH と同じ
const SENSITIVITY: (&str, &str) = ("Sensitivity", "感度"); // 一時停止の、感度の行の見出し
const METER: f32 = 0.5; // Show Statistics の値を出し直す秒数
const SLIDER: f32 = 220.0; // 音量のつまみが動く幅
const QUALITY: (&str, &str) = ("Quality", "画質"); // 画質の行の見出し
const FAST: usize = 5; // 倒れている間か散歩か観戦で E を押すと、この倍の速さで進める
const GAP: f32 = 28.0; // 横に並ぶ項目の間
const SENSES: core::ops::RangeInclusive<i32> = 1..=1000; // 選べる感度の 100 倍
const SHOWN: f32 = 1.5; // 変えた感度を出しておく秒数
const SENSE: i32 = 200; // 標準の感度の 100 倍
// マウスが 1 動いたときに、標準の感度で向きを変える角度（ラジアン）。感度 1 で 0.07° は VALORANT と同じ
pub const TURN: f32 = 0.07 * core::f32::consts::PI / 180.0 * SENSE as f32 * 0.01;
const IDLE: f32 = 30.0; // タイトルで触らずにいると、この秒数で項目を消してオープニングだけにする
const VEIL: f32 = 0.45; // 項目を出している間、オープニングを暗くする割合

// 出している画面
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Title,
    Loading(usize), // 待っているマップ。maps の番号
    Game,
}

// 読み込みの間に流す曲
struct Song {
    map: Option<&'static str>, // このマップのときだけ流す。None はほかのマップ
    data: Rc<[i16]>,
    first: f64, // 最初の小節の頭（組の数）
    bar: f64,   // 1 小節の長さ（組の数）
}

// 前の画面から、今の画面へのクロスフェード
struct Fade {
    time: f32,
    pixels: Vec<u32>,       // 前の画面
    loading: Option<usize>, // 前の画面が読み込み画面なら、そのマップ。消えるまで回し続ける
}

// タイトルの後ろで流すオープニング
enum Backdrop {
    Waiting, // OS の側が読むのを待っている
    Ready { index: usize, scene: Rc<Scene>, opening: Opening }, // index は maps の番号
    Missing, // 読めなかった。無地の背景にする
}

// 押せる所
#[derive(Clone, Copy, PartialEq)]
enum Button {
    Kind(usize), // KINDS の番号
    Line(Line), // カスタムの行。押せるのはマップとランクの枠。押すと一覧を開く
    Rule(Rule),
    Side(usize), // sides の番号
    Remake, // メンバーを組み直す
    Row(usize), // マップの一覧の行。rows の番号
    Tier(usize), // ランクの一覧の行。0 は Mixed、ほかは ladder::BANDS の番号 + 1
    Tab(Tab),
    Haptics,
    Quality(usize),
    Bgm, // BGM の音量
    Fov, // 視野角
    Stats, // Show Statistics
    Layout, // ボタンの配置を変える
    Sense(bool), // 一時停止の画面で、感度を上げる（true）か下げる
    Start,
    Resume,
    Leave,
    Ranking,  // 順位表を開く
    Settings, // 設定を開く
    Back,     // 順位表か設定を閉じる
    Band(bool), // 順位表で 1 つ下（true）か上のランクへ移る
}

// 一覧の 1 行
struct Row {
    name: String,
    map: usize, // 始めるマップ。maps の番号
}

struct Spot {
    button: Button,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

pub struct App {
    pub maps: Vec<String>,
    pub note: Option<String>, // 読み込みの途中や失敗の知らせ
    radio_lang: Lang,
    art: Rc<Art>,
    font: Font,
    emblems: Emblems, // ランクの印
    kills: Kills, // 倒した印
    logo: Logo,
    limit: usize, // 面の絵に使うメモリ（byte）
    view: View,
    safe: (usize, usize), // 文字やボタンを置かない、左右の帯の画素
    hole: Option<[f32; 4]>, // 画面の端のカメラの穴の [左, 上, 右, 下]。出す画面の画素
    quality: [bool; 3], // 画質の項目ごとの、入っているか。外すと軽い
    stage: Stage,
    rows: Vec<Row>,
    kind: usize, // KINDS の番号
    focus: Button, // キーで動く、選んでいる所
    picked: usize, // カスタムのマップ。rows の番号
    rule: Rule, // カスタムで選んだルール。マップによっては使えない
    open: Option<(Line, usize)>, // マップかランクの一覧を開いていれば、その行と、指している行の番号
    side: usize, // カスタムの側。sides の番号
    lineup: Option<[[usize; SIZE]; 2]>, // 読み込みの開始時に決めたチーム
    ready: Option<Rc<Scene>>, // 一覧を見せている間に読み終わったマップ
    members: Option<([[usize; SIZE]; 2], bool)>, // カスタムで組んだメンバーと、人が入っているか
    tier: usize, // カスタムのメンバーを集めるランク。Button::Tier の番号
    target: usize, // 始めるマップ。maps の番号
    playing: Mode, // 始めるときに決めたモード
    asked: Option<usize>, // 読み込みを頼んだマップ
    preview: Option<(usize, Chart)>,
    preview_since: f32, // ワイヤーと地図を一緒に出し始めた時刻
    wire: Option<(usize, Wire)>, // 読み込み画面で回す、マップのワイヤーフレームと、maps の番号
    waited: f32, // 読み込み画面を出してからの秒数
    last: Option<Shown>, // 前に描いた画面
    songs: Vec<Song>,
    waiting: Option<usize>, // 読み終えるのを待ちながら鳴らしている曲。songs の番号
    fade: Option<Fade>,
    starting: bool, // 開始を押して、マップを読み終えるのを待っている
    walker: Option<Player>, // となりのマップへ移る人
    fresh: bool, // 移ってから、まだ描いていない
    world: Option<World>,
    post: Post,
    locked: bool,
    hover: Option<Button>,
    seconds: f32, // 前に描いてからの秒数
    spin: f32, // カーソルを回し始めてからの秒数
    seed: u32,
    board: bool,
    radio: Option<Page>, // 出している無線の一覧
    typing: Option<(String, bool)>, // 打っているチャットの文と、全体に出すか
    still: Option<Option<Button>>, // 一時停止の画面を描いたときの hover。描いていなければ None
    mixer: Mixer,
    sense: i32, // マウスの感度の 100 倍
    sensed: f32, // 感度を変えてからの秒数
    pub haptics: bool,
    stats: bool, // 1 秒あたりの枚数と、1 枚にかかった時間を隅に出す
    fov: i32, // 横の視野角（度）
    pub touch: bool, // 画面のボタンで遊ぶ。設定にボタンの配置の行を出し、カスタムは出さない。OS の側が入れる
    arranging: bool, // ボタンの配置を変えたいと押された
    meter: (f32, u32, f32, u32), // 数え始めてからの秒数と枚数、spent で受け取った時間（ms）の和と回数
    rated: Option<(f32, Option<f32>)>, // 出している 1 秒あたりの枚数と、1 枚にかかった時間（ms）
    backdrop: Backdrop,
    show: Option<Show>,
    shown: bool, // タイトルの項目を出している
    idle: f32, // タイトルで最後に触ってからの秒数
    pointed: Option<(f32, f32)>, // 前の step の指している位置
    pulled: bool, // 前の step から、sound で音を渡したか
    pub latency: f32, // 渡した音が鳴るまでの秒数。OS の側が入れる
    pub progress: Option<usize>, // オープニングを読んだ割合（%）。OS の側が入れる
    pub clock: fn() -> u64, // 今の時刻。drawn を計るのに使う
    pub drawn: u64, // 最後の draw のうち、仕上げの前までにかかった時間（clock の単位）
    pub ladder: Ladder,
    ranked: bool, // 始める、または遊んでいる試合がランクマッチ
    custom: bool, // 始める、または遊んでいる試合がカスタム
    inspect: Option<inspect::Page>, // カスタムで出す、デバッグの表示
    outcome: Option<crate::result::Reveal>, // 終わったランクマッチでの pt の動き
    changed: bool, // ladder か設定を書き残していない
    ranking: Option<usize>, // 順位表を開いていれば、一番上の行の順位（0 から）
    tab: Tab,
    settings: Option<usize>, // 開いているページの選択行
}

// 無線で言えること。数字の 1 から順に
fn human(mode: Mode) -> bool {
    !matches!(mode, Mode::Watch | Mode::Team(false))
}

fn words(game: &Game, page: Page) -> Vec<Say> {
    if page == Page::Talk {
        return alloc::vec![Say::Yes, Say::No, Say::Seen(Area::Middle, 0), Say::Nice, Say::Thanks, Say::Sorry, Say::Mistake, Say::Taunt];
    }
    // TDM には場所がない
    let sites = 0..if game.deathmatch() { 0 } else { game.sites.len().min(2) };
    let mut words: Vec<Say> = sites.clone().map(Say::Go).collect();
    if game.side(game.team()) == ATTACK {
        words.extend(sites.map(Say::Rush));
        words.push(Say::Probe);
    }
    words.extend([Say::Wait, Say::Push, Say::Gather, Say::Help(Area::Middle)]);
    words
}

impl App {
    pub fn new(maps: Vec<String>, art: Art, font: Font, radio_lang: Lang, limit: usize, view: View) -> App {
        let shown = |name: &String| !name.starts_with(PART) || name == GATE;
        let rows = maps.iter().enumerate().filter(|(_, name)| shown(name)).map(|(map, name)| {
            Row { name: if name == GATE { HOSPITAL.into() } else { name.clone() }, map }
        }).collect();
        let backdrop = if maps.iter().any(|name| name == opening::MAP) { Backdrop::Waiting } else { Backdrop::Missing };
        App {
            shown: matches!(backdrop, Backdrop::Missing),
            backdrop,
            show: None,
            idle: 0.0,
            pointed: None,
            pulled: false,
            latency: 0.0,
            progress: None,
            maps,
            rows,
            note: None,
            radio_lang,
            art: Rc::new(art),
            font,
            emblems: Emblems::new(),
            kills: Kills::new(),
            logo: Logo::new(),
            limit,
            view,
            safe: (0, 0),
            hole: None,
            quality: [true; 3],
            stage: Stage::Title,
            kind: 0,
            focus: Button::Kind(0),
            picked: 0,
            rule: Rule::Bomb,
            open: None,
            side: 0,
            lineup: None,
            ready: None,
            members: None,
            tier: 0,
            target: 0,
            playing: Mode::Watch,
            asked: None,
            preview: None,
            preview_since: 0.0,
            wire: None,
            waited: 0.0,
            last: None,
            songs: Vec::new(),
            waiting: None,
            fade: None,
            starting: false,
            walker: None,
            fresh: false,
            world: None,
            post: Post::new(),
            locked: false,
            hover: None,
            seconds: 0.0,
            spin: 0.0,
            seed: 1,
            board: false,
            radio: None,
            typing: None,
            still: None,
            mixer: Mixer::default(),
            sense: SENSE,
            sensed: SHOWN,
            haptics: true,
            stats: false,
            fov: FIELD,
            touch: false,
            arranging: false,
            meter: (0.0, 0, 0.0, 0),
            rated: None,
            clock: || 0,
            drawn: 0,
            ladder: Ladder::new(),
            ranked: false,
            custom: false,
            inspect: None,
            outcome: None,
            changed: false,
            ranking: None,
            tab: Tab::Display,
            settings: None,
        }
    }

    // 読み込みの間に流す曲を足す。map があれば、そのマップのときだけ流す。
    // data は左右の順に並ぶ 48kHz の音、first は最初の小節の頭、bar は 1 小節の長さ（秒）
    pub fn song(&mut self, map: Option<&'static str>, data: Rc<[i16]>, first: f64, bar: f64) {
        self.songs.push(Song { map, data, first: first * RATE as f64, bar: bar * RATE as f64 });
    }

    // ワイヤーの生成中は、先に読めたミニマップも待たせる。
    pub fn wait_for_wire(&mut self) {
        self.preview_since = self.waited;
    }

    // maps の番号のマップを待つ間、読み込み画面で回す線
    pub fn wire(&mut self, map: usize, edges: Vec<[Vec3; 2]>) {
        self.preview_since = self.waited;
        self.wire = Some((map, Wire::new(edges)));
    }

    // 光を焼いている間は、先に読めた地形を使う。
    pub fn preview_nav(&mut self, map: usize, nav: &Nav) {
        if self.preview.as_ref().is_none_or(|(of, _)| *of != map) {
            self.preview = Some((map, Chart::from_nav(nav)));
        }
    }

    // maps の番号のマップを選ぶ。病院の途中のマップなら、そこから始める
    pub fn pick(&mut self, map: usize) {
        let part = self.maps.get(map).is_some_and(|name| name.starts_with(PART));
        if let Some(row) = self.rows.iter().position(|row| row.map == map || part && row.name == HOSPITAL) {
            self.rows[row].map = map;
            self.picked = row;
        }
    }

    // カスタムで選んだマップで、rule を使えるか。病院は歩くだけ、TDM 専用のマップに爆破はない
    fn allowed(&self, rule: Rule) -> bool {
        match self.rows.get(self.picked).map(|row| row.name.as_str()) {
            Some(HOSPITAL) => rule == Rule::Walk,
            Some(name) if TEAM_MAPS.contains(&name) => rule != Rule::Bomb,
            _ => true,
        }
    }

    // カスタムで使うルール。選んだルールが使えなければ、使えるものに代える
    fn rule(&self) -> Rule {
        if self.allowed(self.rule) {
            self.rule
        } else if self.allowed(Rule::Team) {
            Rule::Team
        } else {
            Rule::Walk
        }
    }

    fn walking(&self) -> bool {
        self.rule() == Rule::Walk
    }

    fn teamed(&self) -> bool {
        self.rule() == Rule::Team
    }

    // カスタムで選べる側
    fn sides(&self) -> &'static [&'static str] {
        if self.teamed() { &["Play", "Watch"] } else { &["Attack", "Defend", "Watch"] }
    }

    // カスタムで出す行
    fn lines(&self) -> &'static [Line] {
        if self.walking() { &[Line::Map, Line::Rule] } else { &[Line::Map, Line::Rule, Line::Member, Line::Side] }
    }

    // カスタムで選んだモード
    fn custom(&self) -> Mode {
        let side = self.side.min(self.sides().len() - 1);
        if self.walking() {
            Mode::Walk
        } else if self.teamed() {
            Mode::Team(side == 0)
        } else {
            [Mode::Side(ATTACK), Mode::Side(DEFEND), Mode::Watch][side]
        }
    }

    // カスタムで、モードを選んでおく
    pub fn choose(&mut self, mode: Mode) {
        self.kind = KINDS.iter().position(|kind| *kind == Kind::Custom).unwrap_or(0);
        (self.rule, self.side) = match mode {
            Mode::Side(side) => (Rule::Bomb, (side != ATTACK) as usize),
            Mode::Watch => (Rule::Bomb, 2),
            Mode::Team(join) => (Rule::Team, !join as usize),
            Mode::Walk => (Rule::Walk, self.side),
        };
    }

    // 上下のキーで止まる所
    fn stops(&self) -> Vec<Button> {
        (0..self.kinds().len()).map(Button::Kind).chain([Button::Settings]).collect()
    }

    // タイトルに出す遊び方。touch ではカスタム（KINDS の最後）を出さない
    fn kinds(&self) -> &'static [Kind] {
        if self.touch { &KINDS[..KINDS.len() - 1] } else { &KINDS }
    }

    // rows のうち、TDM 専用か team と同じマップから 1 つ選ぶ。病院とカスタム専用のマップは選ばない
    fn random(&self, team: bool) -> Option<usize> {
        let maps: Vec<usize> = self.rows.iter().filter(|row| row.name != HOSPITAL && !CUSTOM_MAPS.contains(&row.name.as_str()) && TEAM_MAPS.contains(&row.name.as_str()) == team).map(|row| row.map).collect();
        (!maps.is_empty()).then(|| maps[(self.seed >> 8) as usize % maps.len()])
    }

    pub fn view(&self) -> View {
        self.view
    }

    // 描く大きさ。出す画面は view より小さいことがあり、そのときは view の真ん中に出す
    fn drawn(&self) -> View {
        if self.quality[FINE] { self.view } else { self.view.coarse() }
    }

    // 画質の項目を全部外す（保存した設定がなければ、この状態で始まる）
    pub fn quality_off(&mut self) {
        for item in 0..self.quality.len() {
            if self.quality[item] {
                self.toggle(item);
            }
        }
    }

    fn toggle(&mut self, item: usize) {
        self.quality[item] ^= true;
        (self.post.smooth, self.post.glow) = (self.quality[SMOOTH], self.quality[GLOW]);
        self.still = None;
        let view = self.drawn();
        if let Some(renderer) = self.world.as_mut().and_then(|w| w.renderer.as_mut()) {
            (renderer.filter, renderer.sharp) = (self.quality[SMOOTH], self.quality[FINE]);
            if item == FINE {
                renderer.resize(view.width, view.height);
            }
        }
        if let Some(show) = &mut self.show {
            show.resize(view.width, view.height);
        }
    }

    // ボタンの配置を変えたいと押されたか。OS の側が配置を変える画面を出す
    pub fn arrange(&mut self) -> bool {
        core::mem::take(&mut self.arranging)
    }

    // 1 枚の進行と描画にかかった時間（ms）。OS の側が毎枚入れると、Show Statistics に出る
    pub fn spent(&mut self, ms: f32) {
        self.meter.2 += ms;
        self.meter.3 += 1;
    }

    // 書き残す ladder と設定。前に書いてから変わっていなければ None
    pub fn saved(&mut self) -> Option<String> {
        let quality = self.quality.map(|on| on as u8);
        core::mem::take(&mut self.changed)
            .then(|| format!("{}sense {}\nquality {} {} {}\nbgm {}\nfov {}\nstats {}\nhaptics {}\n", self.ladder.write(), self.sense, quality[0], quality[1], quality[2], self.mixer.bgm, self.fov, self.stats as u8, self.haptics as u8))
    }

    // 書き残してあった ladder と設定を使う。前に抜けたランクマッチがあれば、負けにする
    pub fn restore(&mut self, text: &str) {
        if let Some(mut ladder) = Ladder::read(text) {
            if ladder.open.is_some() {
                ladder.abandon();
                self.changed = true;
            }
            self.ladder = ladder;
        }
        for line in text.lines() {
            let mut words = line.split_ascii_whitespace();
            let head = words.next();
            let Some(numbers) = words.map(|word| word.parse().ok()).collect::<Option<Vec<i32>>>() else { continue };
            match (head, numbers.as_slice()) {
                (Some("sense"), [sense]) if SENSES.contains(sense) => self.sense = *sense,
                (Some("bgm"), [bgm @ 0..=10]) => self.mixer.bgm = *bgm,
                (Some("haptics"), [on @ 0..=1]) => self.haptics = *on == 1,
                (Some("stats"), [on @ 0..=1]) => self.stats = *on == 1,
                (Some("fov"), [fov]) if FOVS.contains(fov) => self.fov = *fov,
                (Some("quality"), on) if on.len() == self.quality.len() => {
                    for (item, on) in on.iter().enumerate() {
                        if self.quality[item] != (*on != 0) {
                            self.toggle(item);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // 順位表の 1 画面の行数
    fn page(&self) -> usize {
        ((self.view.out().1 as f32 / self.unit() - 2.0 * EDGE - 120.0 - SWITCH) / LINE) as usize
    }

    // 次の draw で、必ず描き直す
    pub fn redraw(&mut self) {
        self.still = None;
    }

    // 3D は画面いっぱいに描き、文字やボタンは左右の帯の内側に置いて、穴をよける。どちらも出す画面の画素
    pub fn safe(&mut self, left: usize, right: usize, hole: Option<[f32; 4]>) {
        if (self.safe, self.hole) != ((left, right), hole) {
            self.still = None;
            (self.safe, self.hole) = ((left, right), hole);
        }
    }

    // 帯と穴を入れた、画面全体の面
    fn screen<'a>(&'a self, out: &'a mut [u32], stride: usize) -> Screen<'a> {
        let (width, height) = self.view.out();
        let mut screen = Screen::new(out, width, height, stride, &self.font);
        screen.hole = self.hole;
        screen
    }

    // 文字やボタンを置く範囲の大きさ
    fn area(&self) -> (usize, usize) {
        let (width, height) = self.view.out();
        (width.saturating_sub(self.safe.0 + self.safe.1).max(1), height)
    }

    pub fn resize(&mut self, view: View) {
        if self.view != view {
            self.still = None;
            self.view = view;
            let view = self.drawn();
            if let Some(renderer) = self.world.as_mut().and_then(|w| w.renderer.as_mut()) {
                renderer.resize(view.width, view.height);
            }
            if let Some(show) = &mut self.show {
                show.resize(view.width, view.height);
            }
        }
    }

    // マウスを固定して遊ぶ場面か
    pub fn aiming(&self) -> bool {
        self.stage == Stage::Play && !self.ended()
    }

    pub fn revealing_rank(&self) -> bool {
        self.outcome.as_ref().is_some_and(|reveal| reveal.active())
    }

    fn ended(&self) -> bool {
        self.world.as_ref().is_some_and(|world| world.game.phase == Phase::End)
    }

    pub fn game(&mut self) -> Option<(&Scene, &mut Game)> {
        self.world.as_mut().map(|world| (&*world.scene, &mut world.game))
    }

    // 頼んだマップを、まだ待っているか。取りやめたら false
    pub fn loading(&self) -> bool {
        self.starting || self.stage != Stage::Title && self.world.is_none()
    }

    // 読み込み画面に出す、待っているマップ。maps の番号
    pub fn loading_map(&self) -> Option<usize> {
        let waiting = self.loading() && self.world.is_none() && self.stage != Stage::Pause;
        if !waiting {
            None
        } else if self.starting {
            Some(self.target)
        } else {
            self.asked
        }
    }

    pub fn settled(&self) -> bool {
        self.world.as_ref().and_then(|w| w.renderer.as_ref()).is_none_or(Renderer::settled)
    }

    // 5 対 5 を組む。人がいれば人の内部レートの近く、BOT だけならどこかのレートの人を集める
    fn team_up(&mut self, human: bool) -> [[usize; SIZE]; 2] {
        let center = if human { self.ladder.center() } else { 50 + (self.seed >> 8) as i32 % 1450 };
        let count = if KINDS[self.kind] == Kind::Quick { ladder::WIDE } else { ladder::NEAR };
        self.ladder.pick(center, count, human)
    }

    // カスタムのメンバーを組み直す
    fn remake(&mut self) {
        let human = human(self.custom());
        let teams = match self.tier.checked_sub(1) {
            Some(band) => self.ladder.within(band, human),
            None => self.ladder.scramble(human),
        };
        self.members = Some((teams, human));
    }

    // 次のマップを読む前に、今のマップの分のメモリを空ける。歩いて移るなら、歩く人を残す
    pub fn unload(&mut self) {
        if let Some(mut world) = self.world.take().filter(|world| world.game.mode == Mode::Walk) {
            self.walker = Some(world.game.actors.swap_remove(0).player);
        }
    }

    // 頼んだマップを読み終えた。読めなければ None
    pub fn loaded(&mut self, index: usize, scene: Option<Scene>) {
        // 読む間に、タイトルで取りやめた
        if self.stage == Stage::Title && !self.starting || self.world.as_ref().is_some_and(|world| world.index == index) {
            return;
        }
        let Some(scene) = scene else {
            self.note = Some(format!("{}: can't be read", self.maps[index]));
            self.leave();
            return;
        };
        // 撮影ツールは Ask::Load を経ず、直接シーンを渡す。
        if self.starting && self.asked == Some(index) && self.waited < LINEUP_TIME {
            if scene.minimap.is_some() || self.preview.is_none() {
                self.preview = Some((index, Chart::preview(&scene)));
            }
            self.ready = Some(Rc::new(scene));
        } else {
            self.enter(index, Rc::new(scene));
        }
    }

    fn enter(&mut self, index: usize, scene: Rc<Scene>) {
        self.note = None;
        self.unload();
        let teams = self.lineup.unwrap_or_else(|| self.team_up(human(self.playing)));
        let mut game = Game::with(&scene, self.art.clone(), self.playing, self.seed, teams);
        game.tags = teams.iter().flatten().map(|who| self.ladder.rank(*who)).collect();
        if self.ranked {
            self.ladder.open = Some(teams);
            self.changed = true;
        }
        if let Some(walker) = self.walker.take() {
            game.arrive(&scene, walker);
            self.fresh = true;
        }
        // デスクトップの撮影ツールだけは CPU 描画を使うので、その場合は最初の draw まで作成を遅らせる。
        let renderer = (!cfg!(feature = "overlay")).then(|| Renderer::new(&scene, self.drawn().width, self.drawn().height, self.limit));
        self.world = Some(World { index, scene, renderer, teams, chart: Chart::new(&game), game });
        (self.starting, self.stage) = (false, Stage::Play);
    }

    // オープニングに読んでほしいマップ。maps の番号。読んだら opened を呼ぶ
    pub fn opening(&self) -> Option<usize> {
        let index = self.maps.iter().position(|name| name == opening::MAP)?;
        (matches!(self.backdrop, Backdrop::Waiting) && self.stage == Stage::Title && !self.starting).then_some(index)
    }

    // オープニングのマップと、データ（opening.bin）を読み終えた。どちらかが読めなければ None
    pub fn opened(&mut self, scene: Option<Scene>, data: Option<&[u8]>) {
        let (Some(index), Some(scene), Some(opening)) = (self.opening(), scene, data.and_then(Opening::read)) else {
            (self.backdrop, self.shown) = (Backdrop::Missing, true);
            return;
        };
        self.backdrop = Backdrop::Ready { index, scene: Rc::new(scene), opening };
        self.progress = None;
    }

    // 選んだ遊び方のマップを読んで始める
    pub fn start(&mut self) {
        let side = if self.seed >> 20 & 1 == 0 { ATTACK } else { DEFEND };
        let chosen = match KINDS[self.kind] {
            Kind::Quick => self.random(false).map(|map| (map, Mode::Side(side))),
            // TDM 用のマップがなければ、爆破のマップで遊ぶ
            Kind::Team => self.random(true).or_else(|| self.random(false)).map(|map| (map, Mode::Team(true))),
            Kind::Ranked => self.random(false).map(|map| (map, Mode::Side(side))),
            Kind::Custom => self.rows.get(self.picked).map(|row| (row.map, self.custom())),
        };
        self.ranked = KINDS[self.kind] == Kind::Ranked;
        self.custom = KINDS[self.kind] == Kind::Custom;
        self.note = chosen.is_none().then(|| "No maps".into());
        if let Some((map, mode)) = chosen {
            (self.target, self.playing, self.starting) = (map, mode, true);
            self.preview = match &self.backdrop {
                Backdrop::Ready { index, scene, .. } if *index == map => Some((map, Chart::preview(scene))),
                _ => None,
            };
            self.waited = 0.0;
            self.preview_since = 0.0;
            self.seconds = 0.0;
            let human = human(mode);
            self.lineup = (mode != Mode::Walk).then(|| match self.members.filter(|(_, with)| self.custom && *with == human) {
                Some((teams, _)) => teams,
                None => self.team_up(human),
            });
        }
    }

    fn leave(&mut self) {
        // ランクマッチを途中で抜けたら負け
        if self.ranked && self.world.is_some() && self.ladder.open.is_some() {
            self.ladder.abandon();
            self.changed = true;
        }
        (self.lineup, self.ready) = (None, None);
        (self.ranked, self.outcome) = (false, None);
        (self.stage, self.starting, self.asked, self.walker) = (Stage::Title, false, None, None);
        (self.shown, self.idle) = (true, 0.0);
        self.mixer.clear();
        self.world = None;
    }

    // locked は、今マウスを固定しているか
    pub fn step(&mut self, input: Input, menu: Menu, locked: bool, seconds: f32) -> Option<Ask> {
        self.seconds += seconds;
        let menu = Menu { pointer: menu.pointer.map(|(x, y)| (x - self.safe.0 as f32, y)), ..menu };
        let moved = menu.pointer.is_some() && core::mem::replace(&mut self.pointed, menu.pointer) != menu.pointer;
        let menu = self.wake(&input, menu, seconds, moved);
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223 + menu.click as u32);
        self.board = menu.board;
        if menu.debug && self.custom && self.world.is_some() {
            (self.inspect, self.still) = (inspect::Page::next(self.inspect), None);
        }
        self.sensed += seconds;
        self.meter.0 += seconds;
        self.meter.1 += 1;
        if self.meter.0 >= METER {
            let (time, frames, sum, count) = self.meter;
            self.rated = Some((frames as f32 / time, (count > 0).then(|| sum / count as f32)));
            self.meter = (0.0, 0, 0.0, 0);
        }
        if self.stage != Stage::Title && (menu.faster || menu.slower) {
            // Shift を押していれば 0.01、いなければ 0.1 ずつ
            let step = if menu.shift { 1 } else { 10 };
            self.sense = (self.sense + (menu.faster as i32 - menu.slower as i32) * step).clamp(*SENSES.start(), *SENSES.end());
            (self.sensed, self.still, self.changed) = (0.0, None, true);
        }
        if let Some(world) = &mut self.world {
            // 標準の視野角より広げると小さく、狭めると大きく見える
            world.game.view = HALF_WIDTH / libm::tanf(self.fov as f32 * 0.5 * core::f32::consts::PI / 180.0);
        }
        let turn = self.sense as f32 / SENSE as f32;
        let input = Input { turn: input.turn * turn, look: input.look * turn, ..input };
        let lost = core::mem::replace(&mut self.locked, locked) && !locked;
        let (mut input, menu) = self.type_in(input, menu, lost);
        let title = self.stage == Stage::Title && self.shown;
        let mut cue = menu.back.then_some(Sound::Back);
        if menu.back && self.open.is_some() {
            self.open = None;
        } else if menu.back && self.ranking.is_some() {
            self.ranking = None;
        } else if menu.back && self.settings.is_some() {
            self.settings = None;
        } else if self.stage == Stage::Play && !self.ended() && (menu.back || lost) {
            self.stage = Stage::Pause;
        } else if menu.back {
            match self.stage {
                Stage::Title if self.starting => {
                    self.leave();
                    self.note = None;
                }
                Stage::Title => return Some(Ask::Quit),
                Stage::Pause => self.stage = Stage::Play,
                Stage::Play => self.leave(),
            }
        }

        let mut pressed = None;
        let before = self.hover.take();
        let selection = (self.focus, self.open, self.settings, self.ranking);
        if !self.aiming() {
            let spots = self.spots();
            if let Some((x, y)) = menu.pointer {
                // 一覧を開いている間は、一覧のほかは押せない
                self.hover = spots.iter().filter(|s| self.open.is_none() || matches!(s.button, Button::Row(_) | Button::Tier(_)))
                    .find(|s| {
                        let pad = if self.touch && self.settings.is_some() { 20.0 * self.unit() } else { 0.0 };
                        x >= s.left - pad && x < s.left + s.width + pad && y >= s.top - pad && y < s.top + s.height + pad
                    }).map(|s| s.button);
            }
            if let Some((list, at)) = self.open {
                // 一覧の外を押したら、閉じるだけ
                if menu.click || menu.enter {
                    let row = if menu.click { if let Some(Button::Row(row) | Button::Tier(row)) = self.hover { Some(row) } else { None } } else { Some(at) };
                    self.open = None;
                    cue = Some(if row.is_some() { Sound::Menu } else { Sound::Back });
                    match (list, row) {
                        (Line::Map, Some(row)) => self.picked = row,
                        (_, Some(row)) if row != self.tier => {
                            self.tier = row;
                            self.remake();
                        }
                        _ => {}
                    }
                } else if menu.up || menu.down {
                    self.open = Some((list, if menu.down { (at + 1).min(self.listed(list) - 1) } else { at.saturating_sub(1) }));
                } else if let Some(Button::Row(row) | Button::Tier(row)) = self.hover.filter(|hover| before != Some(*hover)) {
                    self.open = Some((list, row));
                }
            } else if let Some(top) = self.ranking {
                // 順位表は、上下のキーでページ、左右でランク、ホイールで 3 行ずつ動かす。ランクへ飛んだ後は、最後のページより下も一番上になれる
                let (page, rows) = (self.page(), YOU + 1);
                let mut to = top;
                if menu.down && top + page < rows {
                    to = top + page;
                }
                if menu.up {
                    to = to.saturating_sub(page);
                }
                let band = match self.hover.filter(|_| menu.click) {
                    Some(Button::Band(down)) => Some(down),
                    _ => (menu.left || menu.right).then_some(menu.right),
                };
                if let Some(down) = band {
                    let next = self.ladder.band(to, down);
                    if next != to {
                        cue = Some(Sound::Scratch(down));
                    }
                    to = next;
                }
                if menu.wheel != 0 {
                    to = (to as isize + menu.wheel as isize * 3).clamp(0, rows.saturating_sub(page).max(to) as isize) as usize;
                }
                self.ranking = Some(to);
                if menu.click && self.hover == Some(Button::Back) || menu.enter {
                    self.ranking = None;
                    cue = Some(Sound::Back);
                }
            } else if let Some(at) = self.settings {
                let rows = self.tab.rows(self.touch);
                let at = self.hover.filter(|hover| before != Some(*hover))
                    .and_then(|hover| rows.iter().position(|&(button, _)| button == hover))
                    .unwrap_or_else(|| (at + menu.down as usize).saturating_sub(menu.up as usize).min(rows.len() - 1));
                self.settings = Some(at);
                let (mut bgm, mut fov) = (self.mixer.bgm, self.fov);
                if menu.click {
                    pressed = self.hover;
                    if let (Some(button @ (Button::Bgm | Button::Fov)), Some((x, _))) = (pressed, menu.pointer) {
                        // つまみに一番近い値にする
                        let t = ((x / self.unit() - EDGE - SETTING - 20.0) / SLIDER).clamp(0.0, 1.0);
                        if button == Button::Bgm {
                            bgm = libm::roundf(t * 10.0) as i32;
                        } else {
                            fov = FOVS.start() + libm::roundf(t * (FOVS.end() - FOVS.start()) as f32) as i32;
                        }
                    }
                } else if rows[at].0 == Button::Bgm {
                    bgm = (bgm + menu.right as i32 - menu.left as i32).clamp(0, 10);
                } else if rows[at].0 == Button::Fov {
                    fov = (fov + menu.right as i32 - menu.left as i32).clamp(*FOVS.start(), *FOVS.end());
                } else if menu.enter || menu.left || menu.right {
                    pressed = Some(rows[at].0);
                }
                if bgm != self.mixer.bgm {
                    (self.mixer.bgm, self.changed) = (bgm, true);
                    cue = Some(Sound::Menu);
                }
                if fov != self.fov {
                    (self.fov, self.changed) = (fov, true);
                    cue = Some(Sound::Menu);
                }
            } else if menu.click {
                pressed = self.hover;
            } else if menu.enter {
                pressed = Some(match self.stage {
                    Stage::Title if matches!(self.focus, Button::Ranking | Button::Settings) => self.focus,
                    Stage::Title => Button::Start,
                    Stage::Pause => Button::Resume,
                    Stage::Play => Button::Leave,
                });
            }
            let listing = self.stage == Stage::Title && !self.starting && self.open.is_none() && self.ranking.is_none() && self.settings.is_none();
            // ランクマッチは、左右で開始と順位表を切り替える
            if listing && KINDS[self.kind] == Kind::Ranked && self.focus != Button::Settings && (menu.left || menu.right) {
                self.focus = if menu.right { Button::Ranking } else { Button::Kind(self.kind) };
            }
            if listing && (menu.up || menu.down) {
                let stops = self.stops();
                let from = if self.focus == Button::Ranking { Button::Kind(self.kind) } else { self.focus };
                let at = stops.iter().position(|stop| *stop == from).unwrap_or(0);
                let at = if menu.down { (at + 1).min(stops.len() - 1) } else { at.saturating_sub(1) };
                self.focus = stops[at];
                if let Button::Kind(kind) = self.focus {
                    self.kind = kind;
                }
            }
        }
        let ready = title && !self.starting;
        match pressed {
            Some(Button::Kind(_) | Button::Line(_) | Button::Rule(_) | Button::Side(_) | Button::Remake | Button::Start) if self.starting => {}
            Some(Button::Kind(kind)) => (self.kind, self.focus) = (kind, Button::Kind(kind)),
            Some(Button::Line(Line::Map)) => self.open = (!self.rows.is_empty()).then_some((Line::Map, self.picked)),
            Some(Button::Line(line)) => self.open = Some((line, self.tier)),
            Some(Button::Rule(rule)) => {
                if self.allowed(rule) {
                    self.rule = rule;
                }
            }
            Some(Button::Side(side)) => self.side = side,
            Some(Button::Remake) => self.remake(),
            Some(Button::Row(_) | Button::Tier(_) | Button::Band(_) | Button::Bgm | Button::Fov) => {}
            Some(Button::Tab(tab)) => {
                self.tab = tab;
                self.settings = Some(0);
            }
            Some(Button::Haptics) => (self.haptics, self.changed) = (!self.haptics, true),
            Some(Button::Stats) => (self.stats, self.changed) = (!self.stats, true),
            Some(Button::Layout) => self.arranging = true,
            // [ と ] と同じく 0.1 ずつ
            Some(Button::Sense(up)) => {
                self.sense = (self.sense + if up { 10 } else { -10 }).clamp(*SENSES.start(), *SENSES.end());
                (self.still, self.changed) = (None, true);
            }
            Some(Button::Quality(item)) => {
                self.toggle(item);
                self.changed = true;
            }
            Some(Button::Start) => self.start(),
            Some(Button::Resume) => self.stage = Stage::Play,
            Some(Button::Leave) => self.leave(),
            Some(Button::Ranking) => {
                self.focus = Button::Ranking;
                let page = self.page();
                self.ranking = Some((self.ladder.place(YOU) - 1).saturating_sub(page / 2).min(YOU + 1 - page));
            }
            Some(Button::Settings) => {
                if self.stage == Stage::Title {
                    self.focus = Button::Settings;
                }
                self.settings = Some(0);
            }
            Some(Button::Back) => (self.ranking, self.settings) = (None, None),
            None => {}
        }

        // 一時停止の画面は止めてあるので、項目が変わったら描き直す
        if pressed.is_some() || cue.is_some() || selection != (self.focus, self.open, self.settings, self.ranking) {
            self.still = None;
        }

        // ホバーでは鳴らさず、同じ画面での選択と画面を開いたときで音を分ける
        if ready {
            let navigated = (menu.up || menu.down || menu.left || menu.right)
                && selection != (self.focus, self.open, self.settings, self.ranking);
            let sound = match pressed {
                Some(Button::Back) => Some(Sound::Back),
                Some(Button::Bgm) => cue,
                Some(Button::Start) => self.starting.then_some(Sound::Confirm),
                Some(Button::Rule(rule)) if !self.allowed(rule) => None,
                Some(Button::Line(_)) if self.open.is_none() => None,
                Some(_) => Some(Sound::Menu),
                None => cue.or(navigated.then_some(Sound::Menu)),
            };
            if let Some(sound) = sound {
                self.mixer.menu(sound);
            }
        }

        // 観戦に変えたときなど、人が入るかが変わったら組み直す
        if self.stage == Stage::Title && KINDS[self.kind] == Kind::Custom && !self.walking() && self.members.is_none_or(|(_, with)| with != human(self.custom())) {
            self.remake();
        }

        let game = self.world.as_mut().filter(|world| self.stage == Stage::Play && world.game.mode != Mode::Walk && world.game.me.is_some_and(|me| world.game.actors[me].alive()));
        if let Some(world) = game.filter(|world| world.game.phase != Phase::End) {
            if menu.radio.is_some() {
                self.radio = menu.radio.filter(|page| self.radio != Some(*page));
            }
            if let (Some(page), Some(number)) = (self.radio, menu.number) {
                self.radio = None;
                if let Some(say) = number.checked_sub(1).and_then(|i| words(&world.game, page).get(i).copied()) {
                    world.game.order(&world.scene, say);
                }
            } else {
                // 無線の一覧を出していなければ、数字は武器
                input.weapon = menu.number.and_then(|number| ALL.get(number.wrapping_sub(1)).copied());
            }
        } else {
            self.radio = None;
        }

        if let Some(world) = self.world.as_mut().filter(|_| self.stage == Stage::Play) {
            // 倒れている間と散歩と観戦では、E を押していれば早送りする
            let down = world.game.me.is_none_or(|me| !world.game.actors[me].alive());
            let fast = (down || world.game.mode == Mode::Walk) && input.act;
            // 早送りの途中で起きた爆発も、画面を渡すまで残す
            world.game.haptics = Default::default();
            for _ in 0..if fast { FAST } else { 1 } {
                world.game.step(&world.scene, input, seconds);
                let camera = world.game.camera();
                for noise in &world.game.noises {
                    let hidden = noise.at.is_some_and(|at| !sees(&world.scene, camera.eye, at));
                    self.mixer.hear(noise, &camera, hidden);
                }
            }
        }
        // ランクマッチが終わったら pt を動かす
        if let Some(world) = self.world.as_ref().filter(|world| self.ranked && world.game.phase == Phase::End && self.ladder.open.is_some()) {
            let lines = core::array::from_fn(|i| [world.game.actors[i].kills, world.game.actors[i].deaths]);
            let old = self.ladder.rank(YOU);
            self.outcome = self.ladder.settle(world.teams, world.game.score, &lines)
                .map(|change| crate::result::Reveal::new(change, old, self.ladder.rank(YOU)));
            self.changed = true;
        }
        if let (Some(reveal), Some(world)) = (&mut self.outcome, &mut self.world) {
            reveal.step(seconds, &mut self.mixer, &mut world.game.haptics);
        }
        self.music(seconds);
        let wanted = match &self.world {
            _ if self.starting => Some(self.target),
            Some(world) if world.game.mode == Mode::Walk => self.next(world),
            _ => None,
        };
        if self.starting && self.waited >= LINEUP_TIME {
            if let Some(scene) = self.ready.take() {
                self.enter(self.target, scene);
                return None;
            }
        }
        // オープニングのマップで遊ぶなら、読み直さずに使う
        if let (true, Some(want), Backdrop::Ready { index, scene, .. }) = (self.starting, wanted, &self.backdrop) {
            if want == *index {
                if self.waited >= LINEUP_TIME {
                    self.enter(want, scene.clone());
                }
                return None;
            }
        }
        if wanted.is_some() && self.asked != wanted {
            self.asked = wanted;
            return wanted.map(Ask::Load);
        }
        None
    }

    // チャットの入力欄。Enter で開き、打っている間はキーを字にする。Enter で送り、Esc でやめる
    fn type_in(&mut self, input: Input, menu: Menu, lost: bool) -> (Input, Menu) {
        let open = self.stage == Stage::Play && !self.ended() && !lost
            && self.world.as_ref().is_some_and(|world| world.game.mode != Mode::Walk && world.game.me.is_some());
        if !open {
            self.typing = None;
            return (input, menu);
        }
        let Some((text, _)) = &mut self.typing else {
            if menu.enter {
                (self.typing, self.radio) = (Some((String::new(), menu.shift)), None);
                return (input, Menu { enter: false, ..menu });
            }
            return (input, menu);
        };
        for &byte in menu.typed.bytes() {
            match byte {
                ERASE => _ = text.pop(),
                b' '..=b'~' if text.len() < TYPED => text.push(byte as char),
                _ => {}
            }
        }
        if menu.enter {
            let (text, open) = self.typing.take().unwrap_or_default();
            if let Some(world) = self.world.as_mut().filter(|_| !text.trim().is_empty()) {
                // 一覧にない言葉も、打てば伝わる
                let mut words: Vec<Say> = [Page::Plan, Page::Talk].into_iter().flat_map(|page| words(&world.game, page)).collect();
                words.extend([Say::Try, Say::Lit, Say::Flank]);
                if world.game.side(world.game.team()) == ATTACK && !world.game.deathmatch() {
                    words.extend([Say::PlantNow, Say::Drop]);
                }
                world.game.write(&world.scene, text, &words, open || menu.shift);
            }
        } else if menu.back {
            self.typing = None;
        }
        // 打っている間は、マウスのほかは効かない
        let input = Input { turn: input.turn, look: input.look, fire: input.fire, aim: input.aim, wheel: input.wheel, ..Input::default() };
        (input, Menu { pointer: menu.pointer, click: menu.click, board: menu.board, ..Menu::default() })
    }

    // タイトルの項目は、クリックかキーで出し、IDLE 秒触らなければ消す。出すための入力では何も押さない
    fn wake(&mut self, input: &Input, menu: Menu, seconds: f32, moved: bool) -> Menu {
        if self.stage != Stage::Title || self.starting || matches!(self.backdrop, Backdrop::Missing) {
            (self.shown, self.idle) = (true, 0.0);
            return menu;
        }
        let touched = menu.click || menu.enter || menu.back || menu.up || menu.down || menu.left || menu.right || menu.board
            || menu.number.is_some() || menu.radio.is_some() || menu.slower || menu.faster
            || input.forward != 0.0 || input.side != 0.0 || input.jump || input.reload || input.act || input.walk || input.toss.is_some();
        if !self.shown {
            if touched {
                (self.shown, self.idle) = (true, 0.0);
            }
            return Menu { pointer: menu.pointer, ..Menu::default() };
        }
        self.idle = if touched || moved { 0.0 } else { self.idle + seconds };
        if self.idle >= IDLE {
            (self.shown, self.open, self.hover) = (false, None, None);
        }
        menu
    }

    // タイトルの間だけオープニングの曲を流し、見ている人のターンテーブルを回す。音を出せないときは、時間だけ進める
    fn music(&mut self, seconds: f32) {
        let playing = self.stage == Stage::Title && !self.starting;
        let waiting = self.loading_map().and_then(|map| {
            let name = self.maps[map].as_str();
            self.songs.iter().position(|song| song.map == Some(name)).or_else(|| self.songs.iter().position(|song| song.map.is_none()))
        });
        match (self.waiting, waiting) {
            (before, Some(song)) if before != waiting => self.mixer.cue(self.songs[song].data.clone()),
            (Some(song), None) if self.world.is_some() => self.mixer.finish(self.songs[song].first, self.songs[song].bar, (self.latency * RATE as f32) as usize),
            (Some(_), None) => self.mixer.cut(),
            (None, None) if playing => self.mixer.cut(),
            _ => {}
        }
        self.waiting = waiting;
        if let Backdrop::Ready { opening, .. } = &self.backdrop {
            if playing != self.mixer.played().is_some() {
                self.mixer.music(playing.then(|| opening.music.clone()));
            }
        }
        if !playing {
            self.show = None;
        }
        if !self.world.as_ref().is_some_and(|world| self.stage == Stage::Play && world.game.actors[world.game.watched].singing()) {
            self.mixer.hush();
        }
        let deck = self.world.as_mut().filter(|_| self.stage == Stage::Play).map(|world| {
            let watched = world.game.watched;
            let actor = &mut world.game.actors[watched];
            let held = actor.alive() && actor.weapon == Weapon::Turntable;
            (held && actor.music, held && actor.hand, core::mem::take(&mut actor.push))
        });
        let (motor, hand, push) = deck.unwrap_or_default();
        self.mixer.spin(motor, hand, push);
        // ほかの兵士のターンテーブルは、その場所から聞こえる
        if let Some(world) = self.world.as_ref().filter(|_| self.stage == Stage::Play) {
            let camera = world.game.camera();
            let playing: Vec<(usize, Vec3, bool)> = world.game.actors.iter().enumerate()
                .filter(|(i, actor)| *i != world.game.watched && actor.alive() && actor.music && actor.weapon == Weapon::Turntable)
                .map(|(i, actor)| (i, actor.chest(), !sees(&world.scene, camera.eye, actor.chest())))
                .collect();
            self.mixer.remote(&playing, &camera);
        } else {
            self.mixer.remote(&[], &Camera::new(Vec3::default(), 0.0, 0.0));
        }
        if !core::mem::take(&mut self.pulled) {
            self.mixer.skip((seconds * RATE as f32) as usize);
        }
        if let Some(world) = &mut self.world {
            world.game.record = self.mixer.turned();
            world.game.scratch = self.mixer.scratch();
        }
    }

    // 歩いて入った、となりのマップ
    fn next(&self, world: &World) -> Option<usize> {
        let to = world.scene.next(world.game.actors[0].player.at)?;
        self.maps.iter().position(|name| name == to)
    }

    // マップの初期化と最初の描画の間は音を補充できない。直前から余分に用意する。
    pub fn audio_ahead(&self, normal: f32) -> f32 {
        let entering = self.loading() && self.waited >= LINEUP_TIME - 0.5;
        let first_frame = self.world.is_some() && matches!(self.last, Some(Shown::Loading(_)));
        if entering {
            normal.max(0.85)
        } else if first_frame {
            normal.max(0.15)
        } else {
            normal
        }
    }

    // out を、左右の順に並ぶ 48kHz の音で埋める。鳴っている音がなければ false
    pub fn sound(&mut self, out: &mut [i16]) -> bool {
        self.pulled = true;
        self.mixer.mix(out)
    }

    fn unit(&self) -> f32 {
        (self.view.out().1 as f32 / 768.0).max(0.45)
    }

    fn label(&self, button: Button) -> &str {
        let lang = Lang::En;
        match button {
            Button::Kind(index) => match KINDS[index] {
                Kind::Quick => "Quick Bomb",
                Kind::Team => "Team Deathmatch",
                Kind::Ranked => "Ranked",
                Kind::Custom => "Custom",
            },
            Button::Line(Line::Map) => self.rows.get(self.picked).map_or("", |row| row.name.as_str()),
            Button::Line(Line::Member) => self.label(Button::Tier(self.tier)),
            Button::Line(_) => "",
            Button::Rule(Rule::Bomb) => "Bomb",
            Button::Rule(Rule::Team) => "TDM",
            Button::Rule(Rule::Walk) => "Walk",
            Button::Side(side) => self.sides()[side],
            Button::Remake => "Remake",
            Button::Tier(tier) => tier.checked_sub(1).map_or(MIXED, |band| BANDS[band]),
            Button::Row(row) => self.rows[row].name.as_str(),
            Button::Quality(FINE) => lang.tr("Fine", "高解像度"),
            Button::Quality(SMOOTH) => lang.tr("Smooth", "なめらか"),
            Button::Quality(_) => lang.tr("Glow", "にじみ"),
            Button::Tab(Tab::Display) => "Display",
            Button::Tab(Tab::Sound) => "Sound & Effects",
            Button::Tab(Tab::Interface) => "Interface",
            Button::Haptics => "Haptics",
            Button::Bgm => "BGM Vol",
            Button::Fov => "Field of View",
            Button::Stats => "Show Statistics",
            Button::Layout => "Button Layout",
            Button::Sense(up) => if up { "+" } else { "-" },
            Button::Start => lang.tr("Start", "開始"),
            Button::Resume => lang.tr("Resume", "再開"),
            Button::Leave => lang.tr("Title", "タイトルへ"),
            Button::Ranking => "Ranking",
            Button::Settings => "Settings",
            Button::Back => "Back",
            Button::Band(down) => if down { ">" } else { "<" },
        }
    }

    // タイトルの i 番目の遊び方の上端。縦の真ん中に並べる
    fn kind_top(&self, i: usize) -> f32 {
        self.view.out().1 as f32 * 0.5 + (i as f32 - self.kinds().len() as f32 * 0.5) * (self.menu() + 16.0) * self.unit()
    }

    // タイトルの遊び方と設定の字の大きさ
    fn menu(&self) -> f32 {
        if self.touch { FINGER } else { KIND }
    }

    // タイトルの右下の欄の左端と、開始の上端
    fn panel(&self) -> (f32, f32) {
        let (width, height) = self.area();
        // 右下に穴があれば、端からと同じだけ穴から離す
        let shift = self.hole.map_or(0.0, |[l, _, r, _]| {
            let (l, r) = (l - self.safe.0 as f32, r - self.safe.0 as f32);
            if r >= width as f32 { width as f32 - l } else { 0.0 }
        });
        (width as f32 - (EDGE + PANEL) * self.unit() - shift, height as f32 - (EDGE + 68.0) * self.unit())
    }

    // 一覧の行の数。list はマップかメンバーの行
    fn listed(&self, list: Line) -> usize {
        if list == Line::Map { self.rows.len() } else { BANDS.len() + 1 }
    }

    // カスタムの i 番目の行の上端。開始の上に積む
    fn line_top(&self, i: usize) -> f32 {
        let below: f32 = self.lines()[i..].iter().map(|line| if *line == Line::Member { SIZE as f32 * NAME + HEIGHT + 8.0 } else { HEIGHT }).sum();
        self.panel().1 - (20.0 + below) * self.unit()
    }

    fn spots(&self) -> Vec<Spot> {
        let unit = self.unit();
        let (width, height) = self.area();
        let (width, height) = (width as f32, height as f32);
        // 大きい字の項目は、押せる所も高い
        let spot = |button, left: f32, top: f32, size: f32| {
            let tall = if size == BIG { 48.0 } else if size >= KIND { size + 10.0 } else { 34.0 };
            Spot { button, left, top, width: self.font.width(self.label(button), size * unit), height: tall * unit }
        };
        let middle = |button, top: f32, size: f32| {
            let spot = spot(button, 0.0, top, size);
            Spot { left: (width - spot.width) * 0.5, ..spot }
        };
        // 項目を左から並べる
        let line = |buttons: &[Button], left: f32, top: f32, gap: f32| {
            let mut at = left;
            buttons.iter().map(|button| {
                let spot = spot(*button, at, top, ROW);
                at += spot.width + gap * unit;
                spot
            }).collect::<Vec<Spot>>()
        };
        let mut spots = Vec::new();
        if self.loading_map().is_some() {
            return spots;
        }
        if self.settings.is_some() || self.stage == Stage::Title && self.ranking.is_some() {
            spots.push(spot(Button::Back, EDGE * unit, height - (EDGE + ROW) * unit, ROW));
            if self.ranking.is_some() {
                let top = (EDGE + 60.0) * unit;
                let up = spot(Button::Band(false), 0.0, top, ROW);
                spots.push(Spot { left: width * 0.5 - BAND * unit - up.width, ..up });
                spots.push(spot(Button::Band(true), width * 0.5 + BAND * unit, top, ROW));
            }
            if self.settings.is_some() {
                if self.touch {
                    let mut left = EDGE * unit;
                    for tab in [Tab::Display, Tab::Sound, Tab::Interface] {
                        let item = spot(Button::Tab(tab), left, 120.0 * unit, KIND);
                        left += item.width + 60.0 * unit;
                        spots.push(item);
                    }
                }
                for &(button, top) in self.tab.rows(self.touch) {
                    let width = SETTING + if matches!(button, Button::Bgm | Button::Fov) { 20.0 + SLIDER + 12.0 } else { 80.0 };
                    spots.push(Spot { button, left: EDGE * unit, top: top * unit, width: width * unit, height: 34.0 * unit });
                }
            }
        } else if self.stage == Stage::Title {
            // 左に遊び方と設定、右下に開始とカスタムの行
            let left = EDGE * unit;
            for i in 0..self.kinds().len() {
                spots.push(spot(Button::Kind(i), left, self.kind_top(i), self.menu()));
            }
            spots.push(spot(Button::Settings, left, self.kind_top(self.kinds().len()), self.menu()));
            let listed = self.focus != Button::Settings;
            let (panel, start) = self.panel();
            if listed {
                let go = spot(Button::Start, panel, start, BIG);
                if KINDS[self.kind] == Kind::Ranked {
                    spots.push(spot(Button::Ranking, go.left + go.width + GAP * 2.0 * unit, start, BIG));
                }
                spots.push(go);
            }
            if listed && KINDS[self.kind] == Kind::Custom {
                let (value, wide) = (panel + VALUE * unit, (PANEL - VALUE) * unit);
                for (i, kind) in self.lines().iter().enumerate() {
                    let top = self.line_top(i);
                    match kind {
                        // マップは枠で囲んだ選択肢。押すと一覧を開く
                        Line::Map => spots.push(Spot { button: Button::Line(Line::Map), left: value - PAD * unit, top: top - 3.0 * unit, width: wide + PAD * unit, height: ITEM * unit }),
                        Line::Rule => spots.extend(line(&RULES.map(Button::Rule), value, top, CHOICE)),
                        // ランクの枠と、その右に組み直す
                        Line::Member => {
                            let select = Spot { button: Button::Line(Line::Member), left: value - PAD * unit, top: top - 3.0 * unit, width: (SELECT + PAD) * unit, height: ITEM * unit };
                            spots.extend(line(&[Button::Remake], select.left + select.width + CHOICE * unit, top, GAP));
                            spots.push(select);
                        }
                        Line::Side => spots.extend(line(&(0..self.sides().len()).map(Button::Side).collect::<Vec<_>>(), value, top, CHOICE)),
                    }
                }
                // 開いた一覧は枠の下に出す。下に収まらなければ上にずらす
                if let Some((list, _)) = self.open {
                    let at = self.lines().iter().position(|line| *line == list).unwrap_or(0);
                    let (left, below, count) = (value - PAD * unit, self.line_top(at) - 3.0 * unit + ITEM * unit, self.listed(list));
                    let top = below.min(height - (8.0 + ITEM * count as f32) * unit).max(8.0 * unit);
                    let width = if list == Line::Map { wide + PAD * unit } else { (SELECT + PAD) * unit };
                    for i in 0..count {
                        let button = if list == Line::Map { Button::Row(i) } else { Button::Tier(i) };
                        spots.push(Spot { button, left, top: top + i as f32 * ITEM * unit, width, height: ITEM * unit });
                    }
                }
            }
        } else if self.ended() {
            spots.push(middle(Button::Leave, height - 80.0 * unit, ROW));
        } else if self.stage == Stage::Pause {
            spots.push(middle(Button::Resume, height * 0.5 - 70.0 * unit, BIG));
            spots.push(middle(Button::Settings, height * 0.5 + 16.0 * unit, ROW));
            spots.push(middle(Button::Leave, height * 0.5 + 62.0 * unit, ROW));
            // 感度の行。見出し、-、値、+ を真ん中に並べる。指でも押せるよう、- と + は広く取る
            let (top, wide) = (height * 0.5 + 122.0 * unit, 44.0 * unit);
            let head = self.font.width(Lang::En.tr(SENSITIVITY.0, SENSITIVITY.1), ROW * unit) + GAP * unit;
            let value = self.font.width("10.00", ROW * unit) + GAP * unit;
            let left = (width - head - 2.0 * wide - value) * 0.5 + head;
            spots.push(Spot { button: Button::Sense(false), left, top, width: wide, height: 34.0 * unit });
            spots.push(Spot { button: Button::Sense(true), left: left + wide + value, top, width: wide, height: 34.0 * unit });
        }
        spots
    }

    fn loading_screen(&self, map: usize, out: &mut [u32], stride: usize) {
        let (width, height) = self.view.out();
        let background = |y: usize| mix(0x0001_101B, 0x0000_74AB, (y * 256 / height) as u32);
        for (y, line) in out.chunks_mut(stride).take(height).enumerate() {
            line[..width].fill(background(y));
        }
        let unit = self.unit();
        let tall = height as f32;
        let name = self.maps[map].as_str();
        let t = ((self.waited - self.preview_since) / 0.8).clamp(0.0, 1.0);
        let opacity = (t * t * (3.0 - 2.0 * t) * 256.0) as u32;
        if opacity > 0 {
            // 線画は画面いっぱいに広げ、真ん中は文字を置く範囲に合わせる
            let mut screen = self.screen(&mut *out, stride);
            let wide = self.area().0 as f32;
            if let Some((_, wire)) = self.wire.as_ref().filter(|(of, _)| *of == map) {
                wire.draw(&mut screen, self.waited, (self.safe.0 as f32 + wide * 0.5, tall * 0.49), tall * 1.02, (unit * 1.15).max(0.85));
            }
            let mut screen = screen.inset(self.safe.0, self.safe.1);
            if let Some((_, chart)) = self.preview.as_ref().filter(|(of, _)| *of == map) {
                chart.overview(&mut screen, (tall * 0.52).min(wide * 0.39));
            }
        }
        let screen = self.screen(out, stride);
        // タイトルと両チームの文字の下は街並みを暗くする。
        let band = width / 3;
        for (y, row) in screen.pixels.chunks_mut(stride).take(height).enumerate() {
            if opacity > 0 && opacity < 256 {
                let base = background(y);
                for pixel in &mut row[..width] {
                    *pixel = mix(base, *pixel, opacity);
                }
            }
            let top = (1.0 - y as f32 / (180.0 * unit)).max(0.0);
            if top > 0.0 {
                for pixel in &mut row[..width] {
                    *pixel = mix(*pixel, 0x0003_111E, (top * 190.0) as u32);
                }
            }
            for x in 0..band {
                let t = x as f32 / band as f32;
                let shade = (235.0 * (1.0 - t * t * t)) as u32;
                for i in [x, width - 1 - x] {
                    row[i] = mix(row[i], 0x0003_111E, shade);
                }
            }
        }
        let mut screen = screen.inset(self.safe.0, self.safe.1);
        let wide = screen.width as f32;
        let label = if name.starts_with(PART) { HOSPITAL } else { name };
        let left = screen.from_left(EDGE * unit, 32.0 * unit, 140.0 * unit);
        screen.text(&label.to_uppercase(), (left, 32.0 * unit), 96.0 * unit, WHITE, 1.0, Side::Left);
        if let Some(teams) = &self.lineup {
            let u = unit.min(wide / 960.0);
            let margin = EDGE * u;
            let top = tall * 0.54 - 202.0 * u;
            for (side, title, color, x, align) in [
                (ATTACK, "Attack", 0x00FF_947F, margin, Side::Left),
                (DEFEND, "Defense", 0x007F_D8F0, wide - margin, Side::Right),
            ] {
                screen.text(title, (x, top), 34.0 * u, color, 1.0, align);
                let left = if side == ATTACK { x } else { x - 172.0 * u };
                screen.fill(left, top + 45.0 * u, 172.0 * u, 2.0 * u, color, 0.65);
                let team = side ^ self.playing.first_attacker();
                for (i, &who) in teams[team].iter().enumerate() {
                    let name = if who == YOU { "YOU" } else { crate::roster::PEOPLE[who].name };
                    let y = top + (62.0 + i as f32 * 70.0) * u;
                    let size = 24.0 * u;
                    let fit = (172.0 * u / self.font.width(name, size)).min(1.0);
                    screen.text(name, (x, y), size * fit, if who == YOU { 0x00FF_D94A } else { WHITE }, 1.0, align);
                    let rank = self.ladder.rank(who);
                    let badge = if side == ATTACK { x } else { x - 22.0 * u };
                    let label = if side == ATTACK { x + 28.0 * u } else { x - 28.0 * u };
                    self.emblems.draw(&mut screen, rank, badge, y + 28.0 * u, 22.0 * u);
                    screen.text(rank, (label, y + 29.0 * u), 17.0 * u, 0x00B5_C0CC, 1.0, align);
                }
            }
        }
        if let Some(note) = &self.note {
            screen.text(note, (wide * 0.5, tall - (EDGE + 8.0) * unit), 20.0 * unit, GRAY, 1.0, Side::Middle);
        }
    }

    // 画面を作る。out は、view の out の大きさ。前と同じ画面なら、何もせずに false を返す
    pub fn draw(&mut self, out: &mut [u32], stride: usize, workers: &impl Workers) -> bool {
        self.draw_with(out, stride, workers, None::<&mut Renderer>)
    }

    pub fn draw_with(&mut self, out: &mut [u32], stride: usize, workers: &impl Workers, backend: Option<&mut impl Draw>) -> bool {
        let (width, height) = self.view.out();
        let seconds = self.seconds;
        let now = match self.loading_map() {
            Some(map) => Shown::Loading(map),
            None if self.world.is_some() => Shown::Game,
            None => Shown::Title,
        };
        let before = self.last.replace(now);
        match (before, now) {
            (Some(Shown::Title), Shown::Loading(_) | Shown::Game) | (Some(Shown::Loading(_)), Shown::Game) => {
                // out には、前に描いた画面が残っている
                let pixels = out.chunks(stride).take(height).flat_map(|line| &line[..width]).copied().collect();
                let loading = match before {
                    Some(Shown::Loading(map)) if self.fade.is_none() => Some(map),
                    _ => None,
                };
                self.fade = Some(Fade { time: 0.0, pixels, loading });
            }
            _ if before != Some(now) => self.fade = None,
            _ => {
                if let Some(fade) = &mut self.fade {
                    fade.time += seconds;
                }
            }
        }
        self.fade.take_if(|fade| fade.time >= FADE || fade.pixels.len() != width * height);
        let drawn = self.compose(out, stride, workers, backend);
        if let Some(mut fade) = self.fade.take() {
            if let Some(map) = fade.loading {
                self.loading_screen(map, &mut fade.pixels, width);
                self.waited += seconds;
            }
            let t = fade.time / FADE;
            let left = ((1.0 - t * t * (3.0 - 2.0 * t)) * 256.0) as u32;
            for (line, old) in out.chunks_mut(stride).zip(fade.pixels.chunks_exact(width)) {
                line[..width].iter_mut().zip(old).for_each(|(p, old)| *p = crate::screen::mix(*p, *old, left));
            }
            self.fade = Some(fade);
        }
        drawn
    }

    fn compose(&mut self, out: &mut [u32], stride: usize, workers: &impl Workers, backend: Option<&mut impl Draw>) -> bool {
        // 一時停止の間は、押せる所の色のほかは変わらない。面の絵が揃うまでは描く
        let paused = self.stage == Stage::Pause && !self.ended();
        if paused && self.fade.is_none() && self.still == Some(self.hover) && self.settled() {
            return false;
        }
        self.still = paused.then_some(self.hover);
        let (width, height) = self.view.out();
        let seconds = core::mem::take(&mut self.seconds);
        self.spin = (self.spin + seconds) % SPIN;
        let drawn = self.drawn();
        self.drawn = 0;
        if let Some(map) = self.loading_map() {
            self.loading_screen(map, out, stride);
            self.waited += seconds;
            return true;
        }
        if self.fade.as_ref().is_none_or(|fade| fade.loading.is_none()) {
            (self.waited, self.wire, self.preview) = (0.0, None, None);
        }
        let opening = self.stage == Stage::Title && !self.starting;
        if let Some(r) = backend.filter(|_| self.world.is_some() || opening && matches!(self.backdrop, Backdrop::Ready { .. })) {
            out.chunks_mut(stride).take(height).for_each(|row| row[..width].fill(0xff00_0000));
            r.quality(self.quality[SMOOTH], self.quality[FINE], self.quality[GLOW]);
            if let Some(world) = &mut self.world {
                let start = (self.clock)();
                world.game.draw(r, &world.scene, workers);
                self.drawn = (self.clock)() - start;
            } else if let Backdrop::Ready { scene, opening, .. } = &self.backdrop {
                let t = opening.time(self.mixer.played().unwrap_or(0), self.latency);
                let grade = Show::render(r, opening, scene, &self.art, t, false, workers);
                r.grade(grade);
            }
        } else if let Some(world) = &mut self.world {
            let renderer = world.renderer.get_or_insert_with(|| Renderer::new(&world.scene, drawn.width, drawn.height, self.limit));
            (renderer.filter, renderer.sharp) = (self.quality[SMOOTH], self.quality[FINE]);
            // 描く大きさが出す画面より小さければ、真ん中に出して、まわりを黒くする
            let (inner, tall) = drawn.out();
            let (left, top) = ((width - inner) / 2, (height - tall) / 2);
            for (y, line) in out.chunks_mut(stride).take(height).enumerate() {
                let inside = if (top..top + tall).contains(&y) { left..left + inner } else { 0..0 };
                line[..inside.start].fill(0);
                line[inside.end..width].fill(0);
            }
            let out = &mut out[top * stride + left..];
            let (post, clock) = (&mut self.post, self.clock);
            let (fresh, spent) = (core::mem::take(&mut self.fresh), &mut self.drawn);
            let mut paint = |renderer: &mut Renderer| {
                let start = clock();
                world.game.draw(renderer, &world.scene, workers);
                // 移った直後は、粗い絵を見せない
                for _ in 0..if fresh { FILLS } else { 0 } {
                    if renderer.settled() {
                        break;
                    }
                    world.game.draw(renderer, &world.scene, workers);
                }
                *spent = clock() - start;
                post.develop(renderer, seconds, workers);
            };
            // 実寸なら、出す画面にそのまま描く
            if drawn.scale == 1 && renderer.fits(out, stride) {
                renderer.on(out, stride, paint);
            } else {
                paint(renderer);
                self.post.enlarge(renderer, out, stride, drawn.scale, workers);
            }
        } else if let (Backdrop::Ready { scene, opening, .. }, true) = (&self.backdrop, self.stage == Stage::Title && !self.starting) {
            let show = self.show.get_or_insert_with(|| Show::new(scene, drawn.width, drawn.height, self.limit));
            show.quality(self.quality[SMOOTH], self.quality[FINE], self.quality[GLOW]);
            let (inner, tall) = drawn.out();
            let (left, top) = ((width - inner) / 2, (height - tall) / 2);
            for (y, line) in out.chunks_mut(stride).take(height).enumerate() {
                let inside = if (top..top + tall).contains(&y) { left..left + inner } else { 0..0 };
                line[..inside.start].fill(0);
                line[inside.end..width].fill(0);
            }
            let t = opening.time(self.mixer.played().unwrap_or(0), self.latency);
            show.draw(opening, scene, &self.art, t, seconds, &mut out[top * stride + left..], stride, drawn.scale, workers);
        } else {
            out.chunks_mut(stride).take(height).for_each(|line| line[..width].fill(0x000C_0F14));
        }

        let spots = self.spots();
        let (unit, lang) = (self.unit(), Lang::En);
        let mut screen = self.screen(out, stride).inset(self.safe.0, self.safe.1);
        let (wide, tall) = (screen.width as f32, height as f32);
        let title = self.stage == Stage::Title;
        if title && matches!(self.backdrop, Backdrop::Waiting) {
            if let Some(percent) = self.progress {
                screen.text(&format!("Loading {percent}%"), (wide * 0.5, tall - (EDGE + 8.0) * unit), 20.0 * unit, GRAY, 1.0, Side::Middle);
            }
        }
        if title && !self.shown {
            return true;
        }
        if let Some(world) = &self.world {
            if world.game.phase == Phase::End {
                screen.veil(0x0006_080B, 0.6);
                let game = &world.game;
                let (own, other) = (game.score[game.team()], game.score[1 - game.team()]);
                let text = if game.me.is_none() {
                    lang.tr("Match over", "試合終了")
                } else if own == other {
                    lang.tr("Draw", "引き分け")
                } else if own > other {
                    lang.tr("Victory", "勝利")
                } else {
                    lang.tr("Defeat", "敗北")
                };
                if !self.outcome.as_ref().is_some_and(|r| r.spotlight(&mut screen, &self.emblems, unit)) {
                    let ranked = self.outcome.is_some();
                    screen.text(text, (wide * 0.5, if ranked { 18.0 } else { 60.0 } * unit), 76.0 * unit, WHITE, 1.0, Side::Middle);
                    if let Some(reveal) = &self.outcome {
                        reveal.draw(&mut screen, &self.emblems, unit);
                    }
                    hud::board(game, &mut screen, 200.0 * unit, lang, &self.emblems);
                    hud::chat(game, &mut screen, tall - 24.0 * unit, 5, lang);
                }
            } else {
                let page = self.inspect.filter(|_| self.custom && world.game.mode != Mode::Walk);
                hud::draw(&world.game, &world.chart, &self.kills, &world.game.camera(), &mut screen, self.radio_lang, page.is_some(), !self.touch);
                if let Some(page) = page {
                    inspect::draw(&world.game, &world.chart, &mut screen, page, lang);
                }
                if let Some(page) = self.radio {
                    hud::words(&words(&world.game, page), &mut screen, self.radio_lang);
                }
                if let Some((text, open)) = &self.typing {
                    hud::typing(text, *open, &mut screen, lang);
                }
                if self.board && self.stage == Stage::Play && world.game.mode != Mode::Walk {
                    hud::board(&world.game, &mut screen, 170.0 * unit, lang, &self.emblems);
                }
                if self.stage == Stage::Pause {
                    screen.veil(0x0006_080B, 0.6);
                }
            }
        }
        if self.sensed < SHOWN && self.stage == Stage::Play {
            let text = format!("{} {}.{:02}", lang.tr("Sensitivity", "感度"), self.sense / 100, self.sense % 100);
            screen.text(&text, (wide * 0.5, tall * 0.5 + 150.0 * unit), 22.0 * unit, WHITE, 1.0, Side::Middle);
        }
        if title {
            if self.show.is_some() {
                screen.veil(0, VEIL);
            } else {
                screen.veil(0, 0.5);
            }
            if let Some(top) = self.ranking {
                screen.veil(0x0006_080B, 0.8);
                let left = screen.from_left(EDGE * unit, 40.0 * unit, (40.0 + KIND) * unit);
                screen.text("Ranking", (left, 40.0 * unit), KIND * unit, WHITE, 1.0, Side::Left);
                // 順位、名前、ランク、pt の列
                let left = (wide - TABLE * unit) * 0.5;
                let columns = [left + 70.0 * unit, left + 96.0 * unit, left + 330.0 * unit, left + TABLE * unit];
                let order = self.ladder.order();
                // 表の上に、一番上の行のランク
                if let Some(who) = order.get(top) {
                    let rank = self.ladder.rank(*who);
                    let size = 28.0 * unit;
                    let shown = size + 8.0 * unit + self.font.width(rank, ROW * unit);
                    let (at, y) = ((wide - shown) * 0.5, (EDGE + 60.0) * unit);
                    self.emblems.draw(&mut screen, rank, at, y + (ROW * unit - size) * 0.5, size);
                    screen.text(rank, (at + size + 8.0 * unit, y), ROW * unit, WHITE, 1.0, Side::Left);
                }
                let first = (EDGE + 60.0 + SWITCH) * unit;
                for (i, who) in order.iter().enumerate().skip(top).take(self.page()) {
                    let y = first + (i - top) as f32 * LINE * unit;
                    let points = self.ladder.points(*who);
                    let me = *who == YOU;
                    if me {
                        screen.fill(left - 12.0 * unit, y - 3.0 * unit, (TABLE + 24.0) * unit, LINE * unit, WHITE, 0.14);
                    }
                    let (color, size) = (if me { WHITE } else { GRAY }, 20.0 * unit);
                    let name = if me { "YOU" } else { crate::roster::PEOPLE[*who].name };
                    screen.text(&format!("{}", i + 1), (columns[0], y), size, color, 1.0, Side::Right);
                    screen.text(name, (columns[1], y), size, if me { WHITE } else { 0x00D8_DCE0 }, 1.0, Side::Left);
                    self.emblems.draw(&mut screen, self.ladder.rank(*who), columns[2], y - 1.0 * unit, 24.0 * unit);
                    screen.text(self.ladder.rank(*who), (columns[2] + 32.0 * unit, y), size, color, 1.0, Side::Left);
                    screen.text(&format!("{points}"), (columns[3], y), size, color, 1.0, Side::Right);
                }
            } else if self.settings.is_none() {
                let left = screen.from_left(EDGE * unit, 40.0 * unit, 200.0 * unit);
                self.logo.draw(&mut screen, left, 40.0 * unit, 160.0 * unit);
                screen.text("(C)2026 avaice", (EDGE * unit, tall - (EDGE + 8.0) * unit), 16.0 * unit, GRAY, 1.0, Side::Left);
                // 右下の欄の、遊び方の名前と説明
                let kind = KINDS[self.kind];
                let (panel, start) = self.panel();
                let custom = kind == Kind::Custom;
                let mut top = if custom { self.line_top(0) } else { start - 20.0 * unit };
                let about = match kind {
                    Kind::Quick => Some("Random map and side"),
                    Kind::Team => Some("First to 50 kills, random map"),
                    Kind::Ranked => None,
                    Kind::Custom => None,
                };
                if let Some(about) = about.filter(|_| self.focus != Button::Settings) {
                    top -= 34.0 * unit;
                    screen.text(about, (panel, top), 20.0 * unit, GRAY, 1.0, Side::Left);
                }
                // ランクマッチは、今のランクと順位
                if kind == Kind::Ranked && self.focus != Button::Settings {
                    let points = self.ladder.points(YOU);
                    top -= 34.0 * unit;
                    let record = self.ladder.record(YOU);
                    let kd = record.kills as f32 / record.deaths.max(1) as f32;
                    let line = format!("#{} / KD{kd:.2} / {}W {}L", self.ladder.place(YOU), record.won, record.lost);
                    screen.text(&line, (panel, top), 20.0 * unit, GRAY, 1.0, Side::Left);
                    top -= 50.0 * unit;
                    let rank = self.ladder.rank(YOU);
                    let size = 48.0 * unit;
                    self.emblems.draw(&mut screen, rank, panel, top + ROW * 0.5 * unit - size * 0.5, size);
                    let at = panel + size + 12.0 * unit;
                    screen.text(rank, (at, top), ROW * unit, WHITE, 1.0, Side::Left);
                    let left = at + self.font.width(rank, ROW * unit) + 12.0 * unit;
                    screen.text(&format!("{} pt", ladder::inside(points)), (left, top), ROW * unit, GRAY, 1.0, Side::Left);
                }
                let listed = self.focus != Button::Settings;
                if listed {
                    screen.text(self.label(Button::Kind(self.kind)), (panel, top - 44.0 * unit), KIND * unit, WHITE, 1.0, Side::Left);
                }
                if custom && listed {
                    for (i, line) in self.lines().iter().enumerate() {
                        let head = match line {
                            Line::Map => "Map",
                            Line::Rule => "Rule",
                            Line::Member => "Member",
                            Line::Side => "Side",
                        };
                        screen.text(head, (panel, self.line_top(i)), ROW * unit, GRAY, 1.0, Side::Left);
                    }
                    // 見出しの下に、陣営ごとに 1 列。名前の左にランクの印
                    if let (Some(at), Some((teams, _))) = (self.lines().iter().position(|line| *line == Line::Member), self.members) {
                        let (top, size) = (self.line_top(at) + HEIGHT * unit, 18.0 * unit);
                        for (column, team) in teams.iter().enumerate() {
                            let left = panel + column as f32 * COLUMN * unit;
                            for (i, who) in team.iter().enumerate() {
                                let y = top + i as f32 * NAME * unit;
                                let name = if *who == YOU { "YOU" } else { crate::roster::PEOPLE[*who].name };
                                self.emblems.draw(&mut screen, self.ladder.rank(*who), left, y, size);
                                screen.text(name, (left + size + 6.0 * unit, y), size, if *who == YOU { WHITE } else { 0x00D8_DCE0 }, 1.0, Side::Left);
                            }
                        }
                    }
                }
            }
        }
        if self.settings.is_some() {
            screen.veil(0x0006_080B, 0.6);
            let left = screen.from_left(EDGE * unit, 40.0 * unit, (40.0 + KIND) * unit);
            screen.text("Settings", (left, 40.0 * unit), KIND * unit, WHITE, 1.0, Side::Left);
            if !self.touch || self.tab == Tab::Display {
                let top = if self.touch { 208.0 } else { 140.0 };
                screen.text(QUALITY.0, (EDGE * unit, top * unit), 20.0 * unit, GRAY, 1.0, Side::Left);
            }
            if !self.touch {
                screen.text("Sound", (EDGE * unit, 370.0 * unit), 20.0 * unit, GRAY, 1.0, Side::Left);
                screen.text("Display", (EDGE * unit, 500.0 * unit), 20.0 * unit, GRAY, 1.0, Side::Left);
            }
        }
        // カーソルは横の軸のまわりに回る。一回りごとに正面で止まりかけ、間で速くなる
        let u = self.spin / SPIN * core::f32::consts::TAU;
        let turn = u - libm::sinf(u);
        let selected = self.settings.map(|i| self.tab.rows(self.touch)[i].0);
        for spot in &spots {
            let hover = self.hover == Some(spot.button);
            let (size, on) = match spot.button {
                Button::Start => (BIG, !title || self.focus != Button::Ranking),
                Button::Resume => (BIG, true),
                Button::Kind(index) => (self.menu(), index == self.kind && self.focus != Button::Settings),
                Button::Settings if title => (self.menu(), self.focus == Button::Settings),
                Button::Settings => (ROW, false),
                Button::Line(_) => (ROW, false),
                Button::Rule(rule) => (ROW, self.rule() == rule),
                Button::Side(side) => (ROW, self.side.min(self.sides().len() - 1) == side),
                Button::Remake => (ROW, false),
                Button::Row(row) => (ROW, self.picked == row),
                Button::Tier(tier) => (ROW, self.tier == tier),
                Button::Quality(item) => (ROW, self.quality[item]),
                Button::Tab(tab) => (KIND, self.tab == tab),
                Button::Haptics => (ROW, self.haptics),
                Button::Bgm | Button::Fov => (ROW, selected == Some(spot.button)),
                Button::Stats => (ROW, self.stats),
                Button::Layout => (ROW, false),
                Button::Sense(_) => (ROW, false),
                Button::Leave => (ROW, self.ended()),
                Button::Ranking => (BIG, self.focus == Button::Ranking),
                Button::Back => (ROW, true),
                Button::Band(_) => (ROW, false),
            };
            let mut cover = if on { 1.0 } else if hover { 0.8 } else { 0.6 };
            let marked = if self.focus == Button::Settings { Button::Settings } else { Button::Kind(self.kind) };
            if title && spot.button == marked {
                screen.turned(">", (spot.left - (size - 6.0) * unit, spot.top), size * unit, WHITE, 1.0, turn);
            }
            let mut at = (spot.left, spot.top);
            // 設定の項目は、名前の右に入っているかを書く
            if matches!(spot.button, Button::Quality(_) | Button::Stats | Button::Layout | Button::Haptics) {
                let focused = selected == Some(spot.button);
                if focused {
                    screen.turned(">", (spot.left - 24.0 * unit, spot.top), size * unit, WHITE, 1.0, turn);
                }
                screen.text(self.label(spot.button), at, size * unit, WHITE, if focused { 1.0 } else { 0.6 }, Side::Left);
                let (value, lit) = if spot.button == Button::Layout { ("Edit", focused) } else { (if on { "On" } else { "Off" }, on) };
                screen.text(value, (spot.left + (SETTING + 20.0) * unit, spot.top), size * unit, WHITE, if lit { 1.0 } else { 0.5 }, Side::Left);
                continue;
            }
            // 感度の - と +。- の左に見出し、右に値を書く
            if let Button::Sense(up) = spot.button {
                let middle = spot.left + spot.width * 0.5;
                screen.text(self.label(spot.button), (middle, spot.top), size * unit, WHITE, if hover { 1.0 } else { 0.6 }, Side::Middle);
                if !up {
                    let value = format!("{}.{:02}", self.sense / 100, self.sense % 100);
                    let (left, gap) = (spot.left + spot.width, self.font.width("10.00", size * unit) + GAP * unit);
                    screen.text(&value, (left + gap * 0.5, spot.top), size * unit, WHITE, 1.0, Side::Middle);
                    screen.text(lang.tr(SENSITIVITY.0, SENSITIVITY.1), (spot.left - GAP * unit, spot.top), size * unit, GRAY, 1.0, Side::Right);
                }
                continue;
            }
            if matches!(spot.button, Button::Bgm | Button::Fov) {
                let (part, value) = if spot.button == Button::Bgm {
                    (self.mixer.bgm as f32 / 10.0, self.mixer.bgm)
                } else {
                    ((self.fov - FOVS.start()) as f32 / (FOVS.end() - FOVS.start()) as f32, self.fov)
                };
                if on {
                    screen.turned(">", (spot.left - 24.0 * unit, spot.top), size * unit, WHITE, 1.0, turn);
                }
                screen.text(self.label(spot.button), at, size * unit, WHITE, if on { 1.0 } else { 0.6 }, Side::Left);
                let (left, middle) = (spot.left + (SETTING + 20.0) * unit, spot.top + 16.0 * unit);
                let (long, stroke) = (SLIDER * unit, (2.0 * unit).max(1.0));
                screen.fill(left, middle - stroke * 0.5, long, stroke, WHITE, 0.5);
                for end in [left, left + long - stroke] {
                    screen.fill(end, middle - 7.0 * unit, stroke, 14.0 * unit, WHITE, 0.5);
                }
                let knob = left + long * part;
                screen.fill(knob - 3.0 * unit, middle - 12.0 * unit, 6.0 * unit, 24.0 * unit, WHITE, 1.0);
                screen.text(&format!("{value}"), (left + long + 24.0 * unit, spot.top), size * unit, WHITE, if on { 1.0 } else { 0.6 }, Side::Left);
                continue;
            }
            match spot.button {
                // 選んでいる方に下線を引く。使えないルールは薄くする
                Button::Tab(_) | Button::Rule(_) | Button::Side(_) => {
                    if on {
                        screen.fill(spot.left, spot.top + (size + 4.0) * unit, spot.width, 2.0 * unit, WHITE, 1.0);
                    }
                    if matches!(spot.button, Button::Rule(rule) if !self.allowed(rule)) {
                        cover = 0.25;
                    }
                }
                // 移る先のないランクの印は薄くする
                Button::Band(down) => {
                    if self.ranking.is_some_and(|top| self.ladder.band(top, down) == top) {
                        cover = 0.25;
                    }
                }
                Button::Line(line) => {
                    let stroke = unit.max(1.0);
                    let edge = if hover || on || self.open.is_some_and(|(list, _)| list == line) { 0.8 } else { 0.4 };
                    screen.fill(spot.left, spot.top, spot.width, spot.height, 0, 0.35);
                    screen.fill(spot.left, spot.top, spot.width, stroke, WHITE, edge);
                    screen.fill(spot.left, spot.top + spot.height - stroke, spot.width, stroke, WHITE, edge);
                    screen.fill(spot.left, spot.top, stroke, spot.height, WHITE, edge);
                    screen.fill(spot.left + spot.width - stroke, spot.top, stroke, spot.height, WHITE, edge);
                    // 右端の下向きの印
                    let (x, y, half) = (spot.left + spot.width - 18.0 * unit, spot.top + spot.height * 0.5 + 1.0 * unit, 6.0 * unit);
                    screen.line((x - half, y - half * 0.5), (x, y + half * 0.5), stroke * 0.8, WHITE, 0.9);
                    screen.line((x, y + half * 0.5), (x + half, y - half * 0.5), stroke * 0.8, WHITE, 0.9);
                    (at, cover) = ((spot.left + PAD * unit, spot.top + 3.0 * unit), 1.0);
                }
                Button::Row(row) | Button::Tier(row) => {
                    // 一覧の背景は、最初の行の前に塗る
                    if row == 0 {
                        let height = spot.height * self.open.map_or(0, |(list, _)| self.listed(list)) as f32;
                        screen.fill(spot.left, spot.top, spot.width, height, 0x0010_141A, 0.96);
                        let stroke = unit.max(1.0);
                        screen.fill(spot.left, spot.top, spot.width, stroke, WHITE, 0.8);
                        screen.fill(spot.left, spot.top + height - stroke, spot.width, stroke, WHITE, 0.8);
                        screen.fill(spot.left, spot.top, stroke, height, WHITE, 0.8);
                        screen.fill(spot.left + spot.width - stroke, spot.top, stroke, height, WHITE, 0.8);
                    }
                    if self.open.is_some_and(|(_, at)| at == row) {
                        screen.fill(spot.left, spot.top, spot.width, spot.height, WHITE, 0.15);
                    }
                    (at, cover) = ((spot.left + PAD * unit, spot.top + 3.0 * unit), if on { 1.0 } else { 0.75 });
                }
                _ => {}
            }
            screen.text(self.label(spot.button), at, size * unit, WHITE, cover, Side::Left);
            // 開始と順位表は、選んでいる方に下線を引く
            if title && on && matches!(spot.button, Button::Start | Button::Ranking) && KINDS[self.kind] == Kind::Ranked {
                screen.fill(spot.left, spot.top + 48.0 * unit, spot.width, 2.0 * unit, WHITE, 1.0);
            }
        }
        if title || self.world.is_none() {
            let note = match &self.note {
                Some(note) => Some(note.as_str()),
                None if self.rows.is_empty() => Some("No maps"),
                None => None,
            };
            if let Some(note) = note {
                screen.text(note, (self.panel().0, tall - (EDGE + 8.0) * unit), 20.0 * unit, GRAY, 1.0, Side::Left);
            }
        }
        if let Some((rate, ms)) = self.rated.filter(|_| self.stats) {
            let text = ms.map_or(format!("{rate:.0}fps"), |ms| format!("{rate:.0}fps {ms:.0}ms"));
            // 角の丸い画面でも欠けないよう、右上の角から離す
            screen.text(&text, (wide - 64.0 * unit, 4.0 * unit), 16.0 * unit, WHITE, 0.8, Side::Right);
        }
        true
    }
}
