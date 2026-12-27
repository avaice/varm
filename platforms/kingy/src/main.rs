// VARM。appdata/varm/ のマップで、BOT と 5 対 5 で戦う。1 枚にかかる時間の内訳と、CPU の周波数を右下に出す
//   左ボタンで撃つ。W A S D で歩く、矢印キーでも見回せる、スペースで跳ぶ、R で弾倉を替える、Shift で静かに歩く、Q で煙、F で閃光、E で爆弾を置く・止める、
//   1〜4 で武器（ライフル、AWM、Beretta 92、ターンテーブル）、ホイールを手前でターンテーブル・奥で元の銃、右ボタンで AWM のスコープ、ターンテーブルは右ボタンで回し、左も押すとレコードを少し戻して押さえ（マウスの上下でこする）、離すと元の位置へ送る、左だけで声、[ ] でマウスの感度、
//   Z（戦略）か X（会話）と数字で無線、Tab で成績、カスタムでは F3 で BOT の頭の中、倒れている間は E で早送り、Esc で一時停止、F11 で全画面
#![no_std]
#![no_main]

extern crate alloc;

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};
use varm::app::{App, Ask, ERASE, Lang, Menu, Page, Typed};
use varm::game::Art;
use varm::grenade::Toss;
use varm::math::{Vec3, v3};
use varm::model::Models;
use varm::player::Input;
use varm::scene::Scene;
use varm::screen::{Font, Screen, Side};
use varm::sprite::Sprite;
use varm::weapon::WEAPONS;
use varm::work::Alone;
use varm::{HEIGHT, View, WIDTH};
use kingy::ui::{Key, Keyboard};
use kingy::{Language, MouseButton, PointerKind};

kingy::app! {
    type: app,
    permissions: [Read, Write],
    min_size: (320, 240),
    name: { en: "VARM" },
    icon: "assets/icon.png",
    small_icon: "assets/small_icon.png",
}

// ./dev.sh が作った、手に持つ武器（Weapon の順）、兵士の形、字
static GUNS: [&[u8]; WEAPONS] = [
    include_bytes!("../../../build/fps/gun.bin"),
    include_bytes!("../../../build/fps/sniper.bin"),
    include_bytes!("../../../build/fps/pistol.bin"),
    include_bytes!("../../../build/fps/turntable.bin"),
];
static FONT: &[u8] = include_bytes!("../../../build/fps/font.ttf");

const MAPS: &str = "appdata/varm/"; // .kpkg からインストーラーが入れる
const MAP: &str = ".map"; // マップのファイルの拡張子
const LADDER: &str = "system/config/varm.txt"; // ランクマッチの順位と設定
const MODELS: &str = "models.bin"; // 兵士の形（./dev.sh が作る）
// 読み込みの間に流す曲（./dev.sh song が作る）。流すマップ（None はほかのマップ）、ファイル、最初の小節の頭（秒）、1 小節の長さ（秒）
const SONGS: [(Option<&str>, &str, f64, f64); 2] = [
    (None, "loading.pcm", 0.591, 4.0 * 60.0 / 127.315),
    (Some("christmas"), "loading-christmas.pcm", 0.414, 6.0 * 60.0 / 171.98),
];
const OPENING: &str = "opening.bin"; // タイトルで流すオープニング（./dev.sh opening が作る）
// 1 つのアプリが使えるメモリは、64 ビットの Kingy OS では 384MiB、32 ビットでは 256MiB まで。
// 32 ビットでは、人物の絵を小さくし、タイトルの背景と、読み込みの間の曲を省く
const SMALL: bool = cfg!(target_arch = "x86");
const PICTURES: usize = if SMALL { 20 << 20 } else { 32 << 20 }; // 面の絵に使うメモリ（byte）

const ESC: usize = 0x01;
const TAB: usize = 0x0F;
const Q: usize = 0x10;
const E: usize = 0x12;
const R: usize = 0x13;
const Z: usize = 0x2C;
const X: usize = 0x2D;
const ONE: usize = 0x02; // 数字は 1 から順に並ぶ
const LESS: usize = 0x1A; // [
const MORE: usize = 0x1B; // ]
const ENTER: usize = 0x1C;
const F3: usize = 0x3D;
const F11: usize = 0x57;
const W: usize = 0x11;
const A: usize = 0x1E;
const S: usize = 0x1F;
const D: usize = 0x20;
const F: usize = 0x21;
const G: usize = 0x22;
const SHIFT: usize = 0x2A;
const RIGHT_SHIFT: usize = 0x36;
const SPACE: usize = 0x39;
const EXTENDED: usize = 0x80; // 0xE0 の後に届くキーは、この分ずらして覚える
const UP: usize = EXTENDED + 0x48;
const LEFT: usize = EXTENDED + 0x4B;
const RIGHT: usize = EXTENDED + 0x4D;
const DOWN: usize = EXTENDED + 0x50;
const RATE: u64 = 60; // 1 秒に描く枚数の上限
const FRAME: usize = 4; // 音の 1 サンプル（16bit × 左右）の byte 数

struct Keys {
    held: [bool; 256],
    pressed: [bool; 256], // 前に used を呼んでから押された
    extended: bool,
    keyboard: Keyboard, // 字にする
    typed: Typed,
}

impl Keys {
    fn read(&mut self) {
        while let Some(code) = kingy::get_key_code() {
            match self.keyboard.process(code) {
                Some(Key::Character(byte)) => self.typed.push(byte),
                Some(Key::Backspace) => self.typed.push(ERASE),
                _ => {}
            }
            if code == 0xE0 {
                self.extended = true;
                continue;
            }
            let shift = if core::mem::take(&mut self.extended) { EXTENDED } else { 0 };
            let key = (code & 0x7F) as usize + shift;
            let down = code & 0x80 == 0;
            self.pressed[key] |= down && !self.held[key];
            self.held[key] = down;
        }
        if !kingy::focused() {
            self.held.fill(false); // 裏にいる間は、離したことが届かない
        }
    }

    fn used(&mut self) {
        self.pressed.fill(false);
        self.typed = Typed::default();
    }

    fn axis(&self, plus: usize, minus: usize) -> f32 {
        self.held[plus] as i32 as f32 - self.held[minus] as i32 as f32
    }
}

// appdata/varm/ にあるマップの名前
fn maps() -> Vec<String> {
    let mut buf = vec![0; 16 * 1024];
    let mut names: Vec<String> = match kingy::read_dir(MAPS.trim_end_matches('/'), &mut buf) {
        Some(entries) => entries.filter(|e| !e.dir).filter_map(|e| e.name.strip_suffix(MAP).map(String::from)).collect(),
        None => Vec::new(),
    };
    names.sort();
    names
}

// 読んでいる途中のマップ。読む間はほかのアプリが止まるので、1 周に少しずつ読み、その間も画面を描く
struct Reading {
    index: usize,
    path: String,
    data: Vec<u8>,
    done: usize,
}

// ファイルを全部読む
fn whole(path: &str) -> Option<Vec<u8>> {
    let mut data = vec![0; kingy::read_file(path, &mut [])?];
    kingy::read_file(path, &mut data)?;
    Some(data)
}

impl Reading {
    fn new(index: usize, name: &str) -> Option<Reading> {
        Reading::file(index, format!("{MAPS}{name}{MAP}"))
    }

    fn file(index: usize, path: String) -> Option<Reading> {
        let data = vec![0; kingy::read_file(&path, &mut [])?];
        Some(Reading { index, path, data, done: 0 })
    }

    // 続きを読む。読み終えたら true
    fn more(&mut self) -> Option<bool> {
        const CHUNK: usize = 1 << 20;
        let end = (self.done + CHUNK).min(self.data.len());
        if self.done < end {
            self.done += kingy::read_file_at(&self.path, self.done, &mut self.data[self.done..end]).filter(|len| *len > 0)?;
        }
        Some(self.done >= self.data.len())
    }

    fn percent(&self) -> usize {
        self.done * 100 / self.data.len().max(1)
    }
}

// タイトルで流すオープニングに読む、マップとデータ
struct Prologue {
    map: Reading,
    data: Reading,
}

impl Prologue {
    fn new(index: usize, name: &str) -> Option<Prologue> {
        Some(Prologue { map: Reading::new(index, name)?, data: Reading::file(index, format!("{MAPS}{OPENING}"))? })
    }

    // 続きを読む。読み終えたら true
    fn more(&mut self) -> Option<bool> {
        if !self.map.more()? {
            return Some(false);
        }
        self.data.more()
    }

    fn percent(&self) -> usize {
        (self.map.done + self.data.done) * 100 / (self.map.data.len() + self.data.data.len()).max(1)
    }
}

// 読み込み画面で回す線（./dev.sh が作る <マップ>.wire）。x y z を 2 点ずつ
fn wire(name: &str) -> Option<Vec<[Vec3; 2]>> {
    let data = whole(&format!("{MAPS}{name}.wire"))?;
    let number = |at: usize| f32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    Some((0..data.len() / 24).map(|i| [0, 1].map(|end| v3(number(i * 24 + end * 12), number(i * 24 + end * 12 + 4), number(i * 24 + end * 12 + 8)))).collect())
}

#[unsafe(no_mangle)]
fn main() {
    // 枠の分を足して、中身を標準の大きさにする
    let (width, height) = kingy::screen_size();
    let scale = kingy::display().1 as u64;
    if let Some((outer_width, outer_height)) = kingy::window_size() {
        let logical = |pixels: usize| (pixels as u64 * 100).div_ceil(scale.max(1));
        kingy::resize_window(logical(WIDTH) + outer_width - width, logical(HEIGHT) + outer_height - height);
    }
    let mut size = kingy::screen_size();
    let mut surface = kingy::surface().expect("no memory for the screen");
    let scratch = Sprite::read(include_bytes!("../../../build/fps/scratch.bin")).expect("scratch.bin is broken");
    let models = {
        let data = whole(&format!("{MAPS}{MODELS}")).expect("appdata/varm/models.bin is missing");
        if SMALL { Models::small(&data) } else { Models::read(&data) }.expect("models.bin is broken")
    };
    let art = Art::new(GUNS.map(|gun| Sprite::read(gun).expect("gun.bin is broken")), scratch, models);
    let lang = if kingy::language() == Language::Japanese { Lang::Ja } else { Lang::En };
    let mut app = App::new(maps(), art, Font::read(FONT).expect("font.ttf is broken"), lang, PICTURES, View::fit(surface.width, surface.height));
    if let Some(text) = whole(LADDER).and_then(|data| String::from_utf8(data).ok()) {
        app.restore(&text);
    }
    app.clock = kingy::ticks;
    app.frugal = true;

    let mut keys = Keys { held: [false; 256], pressed: [false; 256], extended: false, keyboard: Keyboard::new(), typed: Typed::default() };
    let mut reading: Option<Reading> = None;
    let mut prologue: Option<Prologue> = None;
    let mut pointer = None;
    let mut locked = false;
    let mut ready = false; // マウスを固定したクリックを離すまでは撃たない
    let second = kingy::ticks_per_second().max(1) as f32;
    let opened = kingy::ticks();
    let mut last = opened;
    let mut meter = Meter::new(last, second);
    let mut sound: Vec<i16> = Vec::new();
    let mut songs: Option<Reading> = None; // 読んでいる曲
    let mut next_song = if SMALL { SONGS.len() } else { 0 }; // 次に読む曲。SONGS の番号
    let mut wired = None; // 線を渡したマップ
    loop {
        // オープニングは、試合のマップを読んでいない間に読む。始めたら取りやめる
        match app.opening() {
            None => prologue = None,
            Some(index) if reading.is_none() => {
                if prologue.is_none() {
                    prologue = if SMALL { None } else { Prologue::new(index, &app.maps[index]) };
                    if prologue.is_none() {
                        app.opened(None, None);
                    }
                }
                if let Some(work) = &mut prologue {
                    match work.more() {
                        Some(false) => app.progress = Some(work.percent()),
                        done => {
                            let scene = done.and_then(|_| Scene::read(&work.map.data));
                            let data = done.map(|_| core::mem::take(&mut work.data.data));
                            prologue = None;
                            app.opened(scene, data.as_deref());
                            last = kingy::ticks();
                        }
                    }
                }
            }
            Some(_) => {}
        }
        // 曲は、何も読んでいない間に少しずつ読む。試合の間は持たないので、タイトルに戻ったら、また読む
        if app.hushed() {
            next_song = 0;
        }
        if app.game().is_some() {
            songs = None;
        } else if reading.is_none() && prologue.is_none() && next_song < SONGS.len() {
            if songs.is_none() {
                songs = Reading::file(0, format!("{MAPS}{}", SONGS[next_song].1));
                next_song += songs.is_none() as usize;
            }
            match songs.as_mut().map(Reading::more) {
                Some(Some(false)) | None => {}
                Some(done) => {
                    let work = songs.take().unwrap();
                    let (map, _, first, bar) = SONGS[next_song];
                    if done.is_some() {
                        app.song(map, work.data.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect::<Rc<[i16]>>(), first, bar);
                    }
                    next_song += 1;
                }
            }
        }
        let loading = app.loading_map();
        if loading != wired {
            wired = loading;
            if let Some((index, edges)) = loading.and_then(|index| Some((index, wire(&app.maps[index])?))) {
                app.wire(index, edges);
            }
        }
        reading.take_if(|_| !app.loading());
        if let Some(work) = &mut reading {
            match work.more() {
                Some(false) => app.note = Some(format!("Loading... {}%", work.percent())),
                done => {
                    let scene = done.and_then(|_| Scene::read(&work.data));
                    let index = work.index;
                    reading = None;
                    app.loaded(index, scene);
                    kingy::poll_motion(); // 読む間にマウスが動いた分は捨てる
                    last = kingy::ticks();
                }
            }
        }
        keys.read();
        if keys.pressed[F11] {
            kingy::set_fullscreen(!kingy::fullscreen());
        }
        if kingy::screen_size() != size {
            let Some(new) = kingy::surface() else { continue };
            (size, surface) = (kingy::screen_size(), new);
            app.resize(View::fit(surface.width, surface.height));
            app.redraw();
        }
        let (width, height) = app.view().out();
        let (x, y) = ((surface.width - width) / 2, (surface.height - height) / 2);
        let now = kingy::ticks();
        let elapsed = (now - last) as f32 / second;
        let seconds = elapsed.min(0.1);
        last = now;

        let mut input = Input {
            forward: keys.axis(W, S),
            side: keys.axis(D, A),
            turn: keys.axis(RIGHT, LEFT) * seconds * 2.2,
            look: keys.axis(UP, DOWN) * seconds * 1.6,
            jump: keys.held[SPACE],
            fire: false,
            reload: keys.held[R],
            act: keys.held[E],
            drop: keys.pressed[G],
            toss: if keys.held[Q] { Some((Toss::Smoke, None)) } else { keys.held[F].then_some((Toss::Flash, None)) },
            walk: keys.held[SHIFT] || keys.held[RIGHT_SHIFT],
            run: false,
            aim: false,
            weapon: None,
            wheel: 0,
        };
        let (mut click, mut wheel) = (false, 0);
        while let Some(event) = kingy::poll_pointer() {
            if let PointerKind::Wheel(by) = event.kind {
                wheel += by as i32;
            }
            let place = |at: i64, edge: usize| at as f32 * surface.scale as f32 / 100.0 - edge as f32;
            pointer = (event.kind != PointerKind::Leave).then(|| (place(event.x, x), place(event.y, y)));
            click |= event.kind == PointerKind::Down(MouseButton::Left);
        }
        if app.aiming() != locked {
            if locked {
                kingy::unlock_pointer();
                locked = false;
            } else {
                locked = kingy::lock_pointer();
                ready = false;
            }
        }
        if locked {
            if let Some(motion) = kingy::poll_motion() {
                input.turn += motion.dx as f32 * varm::app::TURN;
                input.look -= motion.dy as f32 * varm::app::TURN;
                input.fire = ready && (motion.left || motion.left_pressed);
                input.aim = motion.right || motion.right_pressed;
                input.wheel = motion.wheel;
                ready |= !motion.left;
            } else {
                locked = false; // 別のウィンドウに移った
            }
        }
        let menu = Menu {
            up: keys.pressed[UP],
            down: keys.pressed[DOWN],
            left: keys.pressed[LEFT],
            right: keys.pressed[RIGHT],
            // このアプリを起動した Enter が届いても、始めない
            enter: keys.pressed[ENTER] && now - opened > second as u64 / 2,
            back: keys.pressed[ESC],
            board: keys.held[TAB],
            debug: keys.pressed[F3],
            radio: if keys.pressed[Z] { Some(Page::Plan) } else { keys.pressed[X].then_some(Page::Talk) },
            number: (1..=9).find(|n| keys.pressed[ONE + n - 1]),
            click,
            pointer,
            slower: keys.pressed[LESS],
            faster: keys.pressed[MORE],
            wheel,
            typed: keys.typed,
            shift: keys.held[SHIFT] || keys.held[RIGHT_SHIFT],
        };

        let start = kingy::ticks();
        match app.step(input, menu, locked, seconds) {
            Some(Ask::Quit) => return,
            Some(Ask::Load(index)) => {
                // 前のマップの分のメモリを空けてから読む
                reading = None;
                app.unload();
                app.note = Some("Loading...".into());
                match Reading::new(index, &app.maps[index]) {
                    Some(work) => reading = Some(work),
                    None => app.loaded(index, None),
                }
            }
            None => {}
        }
        if let Some(text) = app.saved() {
            if kingy::write_file(LADDER, text.as_bytes()).is_none() {
                app.note = Some("Can't save".into());
            }
        }
        keys.used();
        // 次の枚までに途切れない分の音を、先に渡しておく
        if let Some(queued) = kingy::audio_queued() {
            // 1 枚が遅くても曲が途切れないよう、実際にかかった時間から決める
            // HDA と AC97 のバッファは約 0.68 秒。書き切れない分まで曲を進めない。
            let seconds_ahead = app.audio_ahead(elapsed.min(1.0) * 2.0 + 0.03).min(0.64);
            let ahead = (seconds_ahead * kingy::AUDIO_RATE as f32) as usize * FRAME;
            sound.resize(ahead.saturating_sub(queued) / FRAME * 2, 0);
            if app.sound(&mut sound) {
                // x86 は little endian なので、そのまま byte の並びとして渡せる
                kingy::audio_write(unsafe { core::slice::from_raw_parts(sound.as_ptr() as *const u8, sound.len() * 2) });
            }
            app.latency = (queued + sound.len() * 2) as f32 / FRAME as f32 / kingy::AUDIO_RATE as f32;
        }
        let stride = surface.stride;
        let stepped = kingy::ticks();
        if app.draw(&mut surface.pixels()[y * stride + x..], stride, &Alone) {
            let finished = kingy::ticks();
            if meter.frames > 0.0 {
                let [step, draw, post, out] = meter.spent;
                let text = format!("{:.1} fps  step {step:.1}  draw {draw:.1}  post {post:.1}  out {out:.1} ms  {:.2} GHz", meter.frames, meter.clock / 1e9);
                let unit = surface.scale as f32 / 100.0;
                let mut screen = Screen::new(&mut surface.pixels()[y * stride + x..], width, height, stride, &app.font);
                let (right, top) = (width as f32 - 4.0 * unit, height as f32 - 18.0 * unit);
                let wide = app.font.width(&text, 12.0 * unit) + 8.0 * unit;
                screen.fill(width as f32 - wide, top - 2.0 * unit, wide, 20.0 * unit, 0, 1.0);
                screen.text(&text, (right, top), 12.0 * unit, 0xffffff, 1.0, Side::Right);
            }
            surface.present(x, y, width, height); // 大きさが変わっていたら、次の周で借り直す
            let shown = kingy::ticks();
            meter.add([stepped - start, app.drawn, finished - stepped - app.drawn, shown - finished], shown, second);
            app.spent((shown - start) as f32 / second * 1000.0);
        }
        // 次の枚の時刻まで、ほかのタスクに順番を譲る（キーが無ければ、読むたびに譲る）
        while kingy::ticks() - now < second as u64 / RATE {
            keys.read();
        }
    }
}

// 1 秒ごとの、1 枚にかかった時間の平均
struct Meter {
    from: u64,
    count: u32,
    sums: [u64; 4],
    frames: f32,
    spent: [f32; 4], // 進行と音、描画、仕上げ、画面に出す（ms）
    clock: f32,      // CPU が動いている周波数（Hz）
}

impl Meter {
    fn new(now: u64, second: f32) -> Meter {
        Meter { from: now, count: 0, sums: [0; 4], frames: 0.0, spent: [0.0; 4], clock: clock(second) }
    }

    fn add(&mut self, spent: [u64; 4], now: u64, second: f32) {
        self.count += 1;
        for (sum, spent) in self.sums.iter_mut().zip(spent) {
            *sum += spent;
        }
        let seconds = (now - self.from) as f32 / second;
        if seconds >= 1.0 {
            self.frames = self.count as f32 / seconds;
            self.spent = self.sums.map(|sum| sum as f32 / second * 1000.0 / self.count as f32);
            self.clock = clock(second);
            (self.from, self.count, self.sums) = (kingy::ticks(), 0, [0; 4]);
        }
    }
}

// CPU が今動いている周波数（Hz）。省電力で下がっていても、ticks の進み方は変わらないので、そこからは分からない。
// 前の結果を使う足し算（1 つが 1 クロック）を決まった数だけ行い、かかった時間で割る。割り込みが入らなかった回を取る
fn clock(second: f32) -> f32 {
    const ROUNDS: u32 = 20_000;
    const ADDS: u32 = 16;
    let once = || {
        let start = kingy::ticks();
        unsafe {
            core::arch::asm!(
                "2:",
                ".rept 16", // ADDS
                "add {sum:e}, {one:e}",
                ".endr",
                "dec {left:e}",
                "jnz 2b",
                sum = inout(reg) 0u32 => _,
                one = in(reg) 1u32,
                left = inout(reg) ROUNDS => _,
                options(nomem, nostack),
            );
        }
        kingy::ticks() - start
    };
    let best = (0..3).map(|_| once()).min().unwrap_or(1).max(1);
    (ROUNDS * ADDS) as f32 * second / best as f32
}
