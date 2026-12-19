// VARM と iOS の間のつなぎ。ios/VARM/Game.swift から呼ばれる
use varm::app::{App, Ask, Lang, Menu, TURN};
use varm::game::{ATTACK, Art, Mode, PLANT};
use varm::grenade::Toss;
use varm::model::Models;
use varm::player::Input;
use varm::scene::Scene;
use varm::screen::Font;
use varm::sprite::Sprite;
use varm::weapon::ALL;
use varm::View;
use varm_tools::gpu::{Display, SurfaceTargetUnsafe};
use varm_tools::speaker::Speaker;
use varm_tools::threads::Threads;
use varm_tools::wire;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::rc::Rc;
use std::thread::JoinHandle;

const MEMORY: usize = 128 << 20; // 面の絵に使う量
const LOOK: f32 = TURN * 0.8; // 指が 1 画素動いたときに向きを変える角度
// 読み込みの間に流す曲。流すマップ（None はほかのマップ）、ファイル、最初の小節の頭（秒）、1 小節の長さ（秒）
const SONGS: [(Option<&str>, &str, f64, f64); 2] = [
    (None, "loading.wav", 0.591, 4.0 * 60.0 / 127.315),
    (Some("christmas"), "loading-christmas.wav", 0.414, 6.0 * 60.0 / 171.98),
];
const GUNS: [&str; 4] = ["gun", "sniper", "pistol", "turntable"]; // Weapon の順

// Swift が 1 枚ごとに渡す操作。位置と動きは画面の画素
#[repr(C)]
pub struct Touch {
    pub move_x: f32, // 右が正。-1〜1
    pub move_y: f32, // 前が正
    pub look_x: f32, // 前の枚から指が動いた量。右と下が正
    pub look_y: f32,
    pub fire: bool,
    pub aim: bool,
    pub jump: bool,
    pub reload: bool,
    pub act: bool,
    pub walk: bool,
    pub run: bool,
    pub smoke: bool,
    pub flash: bool,
    pub board: bool,
    pub drop: bool,  // この枚で押した
    pub pause: bool, // この枚で押した
    pub weapon: i32, // この枚で押した武器の番号 1〜4。なければ 0
    pub active: bool, // アプリが前面にある
    pub pointing: bool, // メニューで指が触れている
    pub x: f32,
    pub y: f32,
    pub tap: bool, // メニューをこの枚で押した
    pub wheel: i32,
}

pub struct Ios {
    app: App,
    root: PathBuf,
    save: PathBuf,
    display: Display,
    workers: Threads,
    screen: Vec<u32>,
    speaker: Option<Speaker>,
    sound: Vec<i16>,
    reading: Option<(usize, JoinHandle<Option<Scene>>)>,
    wiring: Option<(usize, Option<JoinHandle<Result<wire::Preview, String>>>)>,
}

static mut ERROR: Option<CString> = None;

fn read<T>(path: PathBuf, parse: impl Fn(&[u8]) -> Option<T>) -> Result<T, String> {
    let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&data).ok_or(format!("{}: 読めません", path.display()))
}

// 48kHz・16bit・2ch の WAV の中の音
fn song(data: &[u8]) -> Option<Rc<[i16]>> {
    let mut at = 12;
    while at + 8 <= data.len() {
        let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().ok()?) as usize;
        if &data[at..at + 4] == b"data" {
            return Some(data.get(at + 8..at + 8 + size)?.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect());
        }
        at += 8 + size + size % 2;
    }
    None
}

// 速いコアの数。遅いコアが混じると、その終わりを待つことになる
fn fast_cores() -> usize {
    unsafe extern "C" {
        fn sysctlbyname(name: *const c_char, out: *mut c_void, size: *mut usize, new: *const c_void, new_size: usize) -> i32;
    }
    let (mut count, mut size) = (0i32, size_of::<i32>());
    let ok = unsafe { sysctlbyname(c"hw.perflevel0.logicalcpu".as_ptr(), (&raw mut count).cast(), &mut size, std::ptr::null(), 0) } == 0;
    if ok && count > 0 { count as usize } else { std::thread::available_parallelism().map_or(1, |n| n.get()) }.clamp(1, 8)
}

fn open(root: PathBuf, save: PathBuf, layer: *mut c_void, width: usize, height: usize, japanese: bool) -> Result<Ios, String> {
    let guns: Vec<Sprite> = GUNS.iter().map(|name| read(root.join(format!("{name}.bin")), Sprite::read)).collect::<Result<_, _>>()?;
    let art = Art::new(guns.try_into().ok().unwrap(), read(root.join("scratch.bin"), Sprite::read)?, read(root.join("models.bin"), Models::read)?);
    let font = read(root.join("font.ttf"), |data| Font::read(data.to_vec()))?;
    let mut maps: Vec<String> = std::fs::read_dir(root.join("maps")).map_err(|e| e.to_string())?
        .filter_map(|entry| Some(entry.ok()?.file_name().to_str()?.strip_suffix(".bin")?.to_string())).collect();
    maps.sort();
    let (width, height) = (width / 4 * 4, height / 4 * 4);
    let lang = if japanese { Lang::Ja } else { Lang::En };
    let mut app = App::new(maps, art, font, lang, MEMORY, View { width, height, scale: 1 });
    app.touch = true;
    for (map, file, first, bar) in SONGS {
        app.song(map, read(root.join(file), song)?, first, bar);
    }
    if let Ok(text) = std::fs::read_to_string(&save) {
        app.restore(&text);
    }
    let mut display = unsafe { Display::open(SurfaceTargetUnsafe::CoreAnimationLayer(layer), width, height)? };
    display.vsync(true);
    Ok(Ios {
        app,
        root,
        save,
        display,
        workers: Threads(fast_cores()),
        screen: Vec::new(),
        speaker: Speaker::open(),
        sound: Vec::new(),
        reading: None,
        wiring: None,
    })
}

unsafe fn path(text: *const c_char) -> PathBuf {
    PathBuf::from(unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned())
}

// root は素材のフォルダ、save はランクマッチの順位を書くファイル、layer は CAMetalLayer。失敗したら null
#[unsafe(no_mangle)]
pub unsafe extern "C" fn varm_open(root: *const c_char, save: *const c_char, layer: *mut c_void, width: u32, height: u32, japanese: bool) -> *mut Ios {
    let (root, save) = unsafe { (path(root), path(save)) };
    match open(root, save, layer, width as usize, height as usize, japanese) {
        Ok(ios) => Box::into_raw(Box::new(ios)),
        Err(error) => {
            eprintln!("VARM: {error}");
            unsafe { ERROR = CString::new(error).ok() };
            std::ptr::null_mut()
        }
    }
}

// varm_open が失敗したわけ
#[unsafe(no_mangle)]
pub extern "C" fn varm_error() -> *const c_char {
    #[allow(static_mut_refs)]
    unsafe { ERROR.as_ref().map_or(std::ptr::null(), |text| text.as_ptr()) }
}

// 遊んでいる間。Swift は操作のボタンを出す
#[unsafe(no_mangle)]
pub extern "C" fn varm_aiming(ios: &Ios) -> bool {
    ios.app.aiming()
}

#[unsafe(no_mangle)]
pub extern "C" fn varm_haptics_enabled(ios: &Ios) -> bool {
    ios.app.haptics && (ios.app.aiming() || ios.app.revealing_rank())
}

// 同じ振動をポーズやメニューで繰り返さないよう、読み出したら消す
#[unsafe(no_mangle)]
pub extern "C" fn varm_haptics(ios: &mut Ios) -> varm::game::Haptics {
    ios.app.game().map(|(_, game)| std::mem::take(&mut game.haptics)).unwrap_or_default()
}

// 自分が持っている武器の番号 1〜4。倒れているか遊んでいなければ 0
#[unsafe(no_mangle)]
pub extern "C" fn varm_weapon(ios: &mut Ios) -> i32 {
    let Some((_, game)) = ios.app.game() else { return 0 };
    let Some(actor) = game.me.map(|me| &game.actors[me]).filter(|actor| actor.alive()) else { return 0 };
    ALL.iter().position(|weapon| *weapon == actor.weapon).map_or(0, |i| i as i32 + 1)
}

// 自分が速く走っているか
#[unsafe(no_mangle)]
pub extern "C" fn varm_running(ios: &mut Ios) -> bool {
    let Some((_, game)) = ios.app.game() else { return false };
    game.me.map(|me| &game.actors[me]).is_some_and(|actor| actor.alive() && actor.fast)
}

// act ボタンでできること。1 設置、2 解除、3 早送り。今はできない設置と解除は負
#[unsafe(no_mangle)]
pub extern "C" fn varm_act(ios: &mut Ios) -> i32 {
    let Some((_, game)) = ios.app.game() else { return 0 };
    let Some(me) = game.me.filter(|&me| game.actors[me].alive() && game.mode != Mode::Walk) else { return 3 };
    match game.chance(me) {
        Some(long) if long == PLANT => 1,
        Some(_) => 2,
        None if game.side(game.actors[me].team) == ATTACK => -1,
        None => -2,
    }
}

// 設定でボタンの配置を変えたいと押されたか
#[unsafe(no_mangle)]
pub extern "C" fn varm_arrange(ios: &mut Ios) -> bool {
    ios.app.arrange()
}

#[unsafe(no_mangle)]
// left・right は文字やボタンを置かない帯、hole はカメラの穴（右が 0 なら穴なし）。どれも画素
#[allow(clippy::too_many_arguments)]
pub extern "C" fn varm_frame(ios: &mut Ios, touch: &Touch, width: u32, height: u32, left: u32, right: u32, hole_left: f32, hole_top: f32, hole_right: f32, hole_bottom: f32, seconds: f32) {
    let start = std::time::Instant::now();
    let seconds = seconds.clamp(0.0, 0.1);
    // iOS では、照準の真ん中が見えている敵に重なったら撃つ
    let aimed = ios.app.aiming() && ios.app.game().is_some_and(|(scene, game)| game.aimed(scene));
    let toss = if touch.smoke { Some((Toss::Smoke, None)) } else { touch.flash.then_some((Toss::Flash, None)) };
    let input = Input {
        forward: touch.move_y,
        side: touch.move_x,
        turn: touch.look_x * LOOK,
        look: -touch.look_y * LOOK,
        jump: touch.jump,
        fire: touch.fire || aimed,
        reload: touch.reload,
        act: touch.act,
        drop: touch.drop,
        toss,
        walk: touch.walk,
        run: touch.run,
        aim: touch.aim,
        weapon: None,
        wheel: 0,
    };
    let menu = Menu {
        back: touch.pause,
        board: touch.board,
        number: (1..=4).contains(&touch.weapon).then_some(touch.weapon as usize),
        click: touch.tap,
        pointer: touch.pointing.then_some((touch.x, touch.y)),
        wheel: touch.wheel,
        ..Menu::default()
    };
    let app = &mut ios.app;
    let (width, height) = ((width as usize).max(64) / 4 * 4, (height as usize).max(64) / 4 * 4);
    app.resize(View { width, height, scale: 1 });
    app.safe(left as usize, right as usize, (hole_right > 0.0).then_some([hole_left, hole_top, hole_right, hole_bottom]));
    ios.screen.resize(width * height, 0);

    if app.opening().is_some() {
        let scene = read(ios.root.join("maps").join(format!("{}.bin", varm::opening::MAP)), Scene::read).ok();
        app.opened(scene, std::fs::read(ios.root.join("opening.bin")).ok().as_deref());
    }
    let locked = touch.active && app.aiming();
    if let Some(Ask::Load(index)) = app.step(input, menu, locked, seconds) {
        let file = ios.root.join("maps").join(format!("{}.bin", app.maps[index]));
        ios.reading = Some((index, std::thread::spawn(move || read(file, Scene::read).ok())));
        app.note = Some("Loading...".into());
    }
    if let Some(text) = app.saved() {
        if let Err(error) = std::fs::write(&ios.save, text) {
            eprintln!("VARM: {}: {error}", ios.save.display());
        }
    }
    if let Some(speaker) = &ios.speaker {
        // 次の枚までに途切れない分を、先に渡しておく
        ios.sound.resize(speaker.wanted(app.audio_ahead(seconds * 2.0 + 0.02)), 0);
        app.sound(&mut ios.sound);
        speaker.push(&ios.sound);
        app.latency = speaker.latency();
    }
    ios.reading.take_if(|_| !app.loading());
    if let Some((index, work)) = ios.reading.take_if(|(_, work)| work.is_finished()) {
        app.loaded(index, work.join().ok().flatten());
    }
    wire_up(ios);
    let app = &mut ios.app;
    ios.display.resize(width, height);
    if app.draw_with(&mut ios.screen, width, &ios.workers, Some(&mut ios.display.gpu)) {
        if let Err(error) = ios.display.present(&ios.screen, seconds) {
            eprintln!("VARM: {error}");
        }
    }
    app.spent(start.elapsed().as_secs_f32() * 1000.0);
}

// 読み込み画面で回すワイヤーフレームを、別のスレッドで作って渡す
fn wire_up(ios: &mut Ios) {
    let app = &mut ios.app;
    let map = app.loading_map();
    if ios.wiring.as_ref().map(|(index, _)| *index) != map {
        ios.wiring = map.map(|index| {
            let (json, materials) = (ios.root.join("maps").join(format!("{}.json", app.maps[index])), ios.root.join("materials.json"));
            (index, Some(std::thread::spawn(move || wire::preview(&json, &materials))))
        });
    }
    let Some((index, slot)) = &mut ios.wiring else { return };
    if slot.as_ref().is_some_and(|work| !work.is_finished()) {
        app.wait_for_wire();
        return;
    }
    match slot.take().map(JoinHandle::join) {
        Some(Ok(Ok((edges, nav)))) => {
            app.wire(*index, edges);
            app.preview_nav(*index, &nav);
        }
        Some(Ok(Err(error))) => eprintln!("VARM: {error}"),
        _ => {}
    }
}
