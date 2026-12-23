// VARM とブラウザの間のつなぎ。www/game.js から呼ばれる
use varm::app::{App, Ask, Lang, Menu, Page, Typed};
use varm::game::Art;
use varm::grenade::Toss;
use varm::model::Models;
use varm::player::Input;
use varm::scene::Scene;
use varm::screen::Font;
use varm::sprite::Sprite;
use varm::weapon::WEAPONS;
use varm::{View, work::Alone};

// ./dev.sh が作った、手に持つ武器（Weapon の順）、兵士の形、字
static GUNS: [&[u8]; WEAPONS] = [
    include_bytes!("../../../build/fps/gun.bin"),
    include_bytes!("../../../build/fps/sniper.bin"),
    include_bytes!("../../../build/fps/pistol.bin"),
    include_bytes!("../../../build/fps/turntable.bin"),
];
static MODELS: &[u8] = include_bytes!("../../../build/fps/models.bin");
static FONT: &[u8] = include_bytes!("../../../build/fps/font.ttf");

// wasm に組み込むマップ。maps.txt の順
#[cfg(feature = "maps")]
static MAPS: [&[u8]; 2] = [include_bytes!("../../../build/fps/ruins.bin"), include_bytes!("../../../build/fps/station_v3.bin")];

const PICTURES: usize = 128 << 20; // 面の絵に使うメモリ（byte）
const TURN: f32 = 0.0025; // マウスが 1 動いたときに向きを変える角度（ラジアン）

// キーの番号。game.js の KEYS の順
const W: u32 = 0;
const S: u32 = 1;
const D: u32 = 2;
const A: u32 = 3;
const UP: u32 = 4;
const DOWN: u32 = 5;
const RIGHT: u32 = 6;
const LEFT: u32 = 7;
const SPACE: u32 = 8;
const R: u32 = 9;
const E: u32 = 10;
const Q: u32 = 11;
const F: u32 = 12;
const SHIFT: u32 = 13;
const ENTER: u32 = 14;
const ESC: u32 = 15;
const TAB: u32 = 16;
const Z: u32 = 17;
const X: u32 = 18;
const ONE: u32 = 19; // 数字は 1 から順に並ぶ
const LESS: u32 = 28; // [
const MORE: u32 = 29; // ]
const F3: u32 = 30;
const G: u32 = 31;

pub struct Web {
    app: App,
    typed: Typed, // 次の step で渡す、打った字
    screen: Vec<u32>,
    sound: Vec<i16>,
}

// maps は、改行で区切ったマップの名前。width × height は canvas の画素の数で、width は 4 の倍数
#[unsafe(no_mangle)]
pub unsafe extern "C" fn open(maps: *mut u8, len: usize, japanese: bool, width: usize, height: usize) -> *mut Web {
    let maps = unsafe { take(maps, len) };
    let maps = String::from_utf8_lossy(&maps).lines().map(String::from).collect();
    let scratch = Sprite::read(include_bytes!("../../../build/fps/scratch.bin")).expect("scratch.bin is broken");
    let art = Art::new(GUNS.map(|gun| Sprite::read(gun).expect("gun.bin is broken")), scratch, Models::read(MODELS).expect("models.bin is broken"));
    let lang = if japanese { Lang::Ja } else { Lang::En };
    let mut app = App::new(maps, art, Font::read(FONT).expect("font.ttf is broken"), lang, PICTURES, View::fit(width, height));
    app.opened(None, None); // オープニングは流さず、背景映像を流す
    Box::into_raw(Box::new(Web { app, typed: Typed::default(), screen: vec![0; width * height], sound: Vec::new() }))
}

// 受け渡しに使うメモリ。渡した先の関数が返す
#[unsafe(no_mangle)]
pub extern "C" fn reserve(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

unsafe fn take(data: *mut u8, len: usize) -> Box<[u8]> {
    unsafe { Box::from_raw(core::ptr::slice_from_raw_parts_mut(data, len)) }
}

#[unsafe(no_mangle)]
pub extern "C" fn resize(web: &mut Web, width: usize, height: usize) {
    web.app.resize(View::fit(width, height));
    web.app.redraw();
    web.screen.resize(width * height, 0);
}

// 1 枚の進行と描画にかかった時間（ms）。重ければ、次の枚から少し小さく描いて広げる
#[unsafe(no_mangle)]
pub extern "C" fn spent(web: &mut Web, ms: f32) {
    web.app.spent(ms);
}

#[unsafe(no_mangle)]
pub extern "C" fn aiming(web: &Web) -> bool {
    web.app.aiming()
}

#[unsafe(no_mangle)]
pub extern "C" fn loading(web: &mut Web, percent: u32) {
    if !web.app.loading() {
        return;
    }
    web.app.note = Some(format!("Loading... {percent}%"));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loaded(web: &mut Web, index: usize, data: *mut u8, len: usize) {
    let data = unsafe { take(data, len) };
    web.app.unload();
    web.app.loaded(index, Scene::read(&data));
}

#[unsafe(no_mangle)]
pub extern "C" fn failed(web: &mut Web, index: usize) {
    web.app.loaded(index, None);
}

// 打った字。Backspace は 8
#[unsafe(no_mangle)]
pub extern "C" fn typed(web: &mut Web, byte: u8) {
    web.typed.push(byte);
}

// held と pressed は、キーの番号のビット。dx と dy は固定したマウスが動いた量、wheel はホイールを回した量（手前が正）、
// x と y は画面の画素での位置（外なら負）。読んでほしいマップの番号を返す。なければ -1
#[unsafe(no_mangle)]
pub extern "C" fn step(web: &mut Web, held: u32, pressed: u32, fire: bool, aim: bool, click: bool, locked: bool, dx: f32, dy: f32, wheel: i32, x: f32, y: f32, seconds: f32) -> i32 {
    let on = |key: u32| held >> key & 1 != 0;
    let hit = |key: u32| pressed >> key & 1 != 0;
    let axis = |plus: u32, minus: u32| on(plus) as i32 as f32 - on(minus) as i32 as f32;
    let input = Input {
        forward: axis(W, S),
        side: axis(D, A),
        turn: axis(RIGHT, LEFT) * seconds * 2.2 + dx * TURN,
        look: axis(UP, DOWN) * seconds * 1.6 - dy * TURN,
        jump: on(SPACE),
        fire,
        reload: on(R),
        act: on(E),
        drop: hit(G),
        toss: if on(Q) { Some((Toss::Smoke, None)) } else { on(F).then_some((Toss::Flash, None)) },
        walk: on(SHIFT),
        run: false,
        aim,
        weapon: None,
        wheel,
    };
    let menu = Menu {
        up: hit(UP),
        down: hit(DOWN),
        left: hit(LEFT),
        right: hit(RIGHT),
        enter: hit(ENTER),
        back: hit(ESC),
        board: on(TAB),
        debug: hit(F3),
        radio: if hit(Z) { Some(Page::Plan) } else { hit(X).then_some(Page::Talk) },
        number: (1..=9).find(|n| hit(ONE + n - 1)).map(|n| n as usize),
        click,
        pointer: (x >= 0.0 && y >= 0.0).then_some((x, y)),
        slower: hit(LESS),
        faster: hit(MORE),
        wheel: 0,
        typed: core::mem::take(&mut web.typed),
        shift: on(SHIFT),
    };
    match web.app.step(input, menu, locked, seconds) {
        #[cfg(feature = "maps")]
        Some(Ask::Load(index)) => {
            web.app.unload();
            web.app.loaded(index, Scene::read(MAPS[index]));
            -1
        }
        #[cfg(not(feature = "maps"))]
        Some(Ask::Load(index)) => index as i32,
        Some(Ask::Quit) | None => -1, // ページは自分では閉じられない
    }
}

// canvas の ImageData と同じ並びの画素を返す。前と同じ画面なら null
#[unsafe(no_mangle)]
pub extern "C" fn draw(web: &mut Web) -> *const u32 {
    let stride = web.app.view().out().0;
    if !web.app.draw(&mut web.screen, stride, &Alone) {
        return core::ptr::null();
    }
    for pixel in &mut web.screen {
        *pixel = 0xFF00_0000 | (*pixel & 0xFF) << 16 | *pixel & 0xFF00 | *pixel >> 16 & 0xFF;
    }
    web.screen.as_ptr()
}

// 次の frames 個分の音を、左右の順に並べて返す。鳴っている音がなければ null
#[unsafe(no_mangle)]
pub extern "C" fn sound(web: &mut Web, frames: usize) -> *const i16 {
    web.sound.resize(frames * 2, 0);
    if web.app.sound(&mut web.sound) { web.sound.as_ptr() } else { core::ptr::null() }
}
