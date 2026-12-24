// VARM を Mac / Windows で動かす（./dev.sh から呼ばれる）
//   run <マップ> [-draft]                  窓を開く。マップは最初に選んでおくもの
//   run <マップ> [-draft] -device <機種> [play ...]   窓か play の画面を、iOS 版のその機種の大きさとセーフエリアにする（DEVICES）
//   run <マップ> [-draft] shot <ファイル> [x y z yaw pitch]   マップだけを PNG に書く。x y z は足元、角度は度
//   run <マップ> [-draft] look <ファイル> [距離] [歩く速さ] [全員の向き（度）] [表情 0〜5] [人物 0〜4]   指定がなければ 5 人を並べる
//   run <マップ> [-draft] watch <名前> [-inspect|-traits] <秒>...   観戦の画面を、その秒数のところで <名前><秒>.png に書く。-inspect と -traits は F3 のデバッグの表示
//   run <マップ> [-draft] play <手順>...   攻撃側の 1 人を手順どおりに動かして、手順ごとに様子を書き出す
//       wait 秒 | forward 秒 | strafe 秒 | sneak 秒（Shift を押して斜めに歩く） | fire 秒 | scratch 秒（両ボタン） | turn 度 | weapon 1〜4 | wheel ±1 | aim | sense ±1（±0.01 で Shift 付き） | key esc|up|down|left|right|enter | click x,y（出す画面の画素） | shot ファイル | die 0
//   run ruins gpu-opening <名前> <秒>...   オープニングを GPU で描いて <名前><秒>.png に保存
//   run <マップ> [-draft] gpu-bench [枚数] [PNG]  GPU で BOT 戦を計測（表示待ちを除く）
//   run <マップ> [-draft] bench [画面の幅 高さ]   BOT だけの試合を映して、1 枚にかかる時間を計る
//   run <マップ> [-draft] vis              BOT だけの試合を全員の目で映して、見える面の一覧から漏れた面を数える
//   run <マップ> [-draft] sim [試合数] [値の名前]   名前（aim など）を書くと、片方の 5 人を高く、もう片方を低くして比べる
//                                           lead と書くと、まとめ役の判断だけを変えて比べる
//   run <マップ> [-draft] log [種] [ラウンド数]   BOT だけの試合の流れを、文字で書き出す
//   run <マップ> [-draft] sim [試合数]      BOT だけの試合を画面なしで早回しして、勝ち負けを数える
//   run <マップ> [-draft] rank [試合数] [出力.csv]   pt の違う 5 人ずつで戦わせて、pt と強さの差での勝ち方を数える
//   run <マップ> [-draft] flank [回数]       攻撃側を自分だけにして、守りの 1 人の背後へ忍び足で回り、気づかれた割合を数える
//   run <マップ> [-draft] tdm [試合数]      BOT だけの TDM を早回しして、点と長さ、止まっていた割合を書き出す
use canvas::encode_png;
use varm::app::{App, Ask, ERASE, Lang, Menu, Page, Typed};
use varm::game::{ATTACK, Art, Bomb, Game, Mode, Phase, SIZE, Why};
use varm::grenade::Toss;
use varm::math::{Camera, v3};
use varm::model::Models;
use varm::body::Body;
use varm::cast::{Appearance, CAST, FACES};
use varm::player::{Input, Player};
use varm::post::Post;
use varm::radio::{Area, Say, letter};
use varm::render::Renderer;
use varm::scene::Scene;
use varm::screen::Font;
use varm::sprite::Sprite;
use varm::tactics::Plan;
use varm::weapon::WEAPONS;
use varm::{HEIGHT, View, WIDTH};
#[cfg(any(target_os = "macos", windows))]
use varm_tools::gpu::{Display, Offscreen, SurfaceTargetUnsafe};
#[cfg(any(target_os = "macos", windows))]
use varm_tools::speaker::Speaker;
use varm_tools::threads::Threads;
use varm_tools::wire;
use std::path::Path;
use minifb::{InputCallback, Key, KeyRepeat, MouseButton, Window, WindowOptions};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::io::Read;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const MEMORY: usize = 256 << 20; // 面の絵に使う量
const OPEN: (usize, usize) = (1280, 800); // 開いたときの窓の大きさ
const MAPS: &str = "crates/tools/maps";
const MATERIALS: &str = "crates/tools/textures/materials.json";
const LADDER: &str = "build/fps/ranked.txt"; // ランクマッチの順位と設定
// 読み込みの間に流す曲（./dev.sh が作る）。流すマップ（None はほかのマップ）、ファイル、最初の小節の頭（秒）、1 小節の長さ（秒）
const SONGS: [(Option<&str>, &str, f64, f64); 2] = [
    (None, "build/fps/loading.wav", 0.591, 4.0 * 60.0 / 127.315),
    (Some("christmas"), "build/fps/loading-christmas.wav", 0.414, 6.0 * 60.0 / 171.98),
];

fn read<T>(path: &str, parse: impl Fn(&[u8]) -> Option<T>) -> Result<T, String> {
    let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    parse(&data).ok_or(format!("{path}: 読めません"))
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

// 手に持つ武器の絵。Weapon の順
const GUNS: [&str; WEAPONS] = ["gun", "sniper", "pistol", "turntable"];

// fine なら、武器は縦横 2 倍の細かさの絵を使う。GPU で大きな画面に描くとき用
fn art(fine: bool) -> Result<Art, String> {
    let held = |name: &str| read(&format!("build/fps/{name}{}.bin", if fine { "-fine" } else { "" }), Sprite::read);
    let guns: Vec<Sprite> = GUNS.iter().map(|name| held(name)).collect::<Result<_, _>>()?;
    Ok(Art::new(guns.try_into().ok().unwrap(), held("scratch")?, read("build/fps/models.bin", Models::read)?))
}

fn number<T: std::str::FromStr>(text: &String) -> Result<T, String> {
    text.parse().map_err(|_| format!("数ではありません: {text}"))
}

// iOS 版の画面を真似る機種。大きさはどれも横持ちのポイント
struct Device {
    points: (f32, f32),
    scale: f32,       // ポイントあたりの画素
    safe: (f32, f32), // 左右のセーフエリア
}

// 名前、ポイントの幅と高さ、画素の倍率、左右のセーフエリア
const DEVICES: [(&str, f32, f32, f32, f32, f32); 4] = [
    ("iphone", 874.0, 402.0, 3.0, 62.0, 62.0), // iPhone 17 Pro
    ("se", 667.0, 375.0, 2.0, 0.0, 0.0),       // iPhone SE
    ("ipad", 1180.0, 820.0, 2.0, 0.0, 0.0),    // iPad Air 11 インチ
    ("duo", 678.0, 466.0, 3.0, 84.0, 0.0),     // iPhone Duo の閉じた画面
];

impl Device {
    fn named(name: &str) -> Result<Device, String> {
        let names: Vec<&str> = DEVICES.iter().map(|d| d.0).collect();
        let &(_, width, height, scale, left, right) = DEVICES.iter().find(|d| d.0 == name).ok_or(format!("機種は {} のどれか: {name}", names.join("・")))?;
        Ok(Device { points: (width, height), scale, safe: (left, right) })
    }

    // Game.swift の pixels() と同じく、縦 820 画素ほどまでに抑える
    fn ratio(&self) -> f32 {
        self.scale.min(820.0 / self.points.1)
    }

    fn pixels(&self) -> (usize, usize) {
        let ratio = self.ratio();
        ((self.points.0 * ratio) as usize / 4 * 4, (self.points.1 * ratio) as usize / 4 * 4)
    }

    // Game.swift の frame() と同じく、片側だけの切り欠きは、その側の角にある、切り欠きの幅の四角の穴とする
    fn apply(&self, app: &mut App) {
        let (width, height) = self.pixels();
        let ratio = width as f32 / self.points.0;
        let (left, right) = self.safe;
        let (band, hole) = match (left > 0.0, right > 0.0) {
            (true, false) => ((0.0, 0.0), Some([0.0, 0.0, left, left])),
            (false, true) => ((0.0, 0.0), Some([self.points.0 - right, self.points.1 - right, self.points.0, self.points.1])),
            _ => ((left, right), None),
        };
        app.touch = true;
        app.resize(View::fit(width, height));
        app.safe((band.0 * ratio) as usize, (band.1 * ratio) as usize, hole.map(|rect| rect.map(|v| v * ratio)));
    }
}

fn main() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return Err("run <マップ>".into());
    }
    let map = args.remove(0);
    let draft = args.first().is_some_and(|a| a == "-draft");
    if draft {
        args.remove(0);
    }
    let device = if args.first().is_some_and(|a| a == "-device") {
        let name = args.get(1).ok_or("-device の機種がありません")?.clone();
        args.drain(..2);
        Some(Device::named(&name)?)
    } else {
        None
    };
    let path = format!("build/fps/{map}{}.bin", if draft { "-draft" } else { "" });
    match args.first().map(String::as_str) {
        Some("shot") => shot(&read(&path, Scene::read)?, &args[1..]),
        Some("look") => look(&read(&path, Scene::read)?, &args[1..]),
        Some("watch") => watch(read(&path, Scene::read)?, &args[1..]),
        Some("play") => play_steps(read(&path, Scene::read)?, &args[1..], device.as_ref()),
        #[cfg(any(target_os = "macos", windows))]
        Some("gpu-opening") => gpu_opening(read(&path, Scene::read)?, &args[1..]),
        #[cfg(any(target_os = "macos", windows))]
        Some("gpu-bench") => gpu_bench(read(&path, Scene::read)?, &args[1..]),
        Some("bench") => bench(read(&path, Scene::read)?, &args[1..]),
        Some("log") => log(&read(&path, Scene::read)?, args.get(1).map_or(Ok(0), number)?, args.get(2).map_or(Ok(3), number)?),
        Some("vis") => vis(read(&path, Scene::read)?),
        Some("flank") => flank(&read(&path, Scene::read)?, args.get(1).map_or(Ok(20), number)?),
        Some("tdm") => tdm(&read(&path, Scene::read)?, args.get(1).map_or(Ok(3), number)?),
        Some("rank") => rank(&read(&path, Scene::read)?, args.get(1).map_or(Ok(100), number)?, args.get(2).map(String::as_str)),
        Some("sim") => sim(&read(&path, Scene::read)?, args.get(1).map_or(Ok(5), number)?, args.get(2).map(String::as_str)),
        None => window(&map, draft, device.as_ref()),
        Some(other) => Err(format!("unknown command: {other}")),
    }
}

fn shot(scene: &Scene, args: &[String]) -> Result<(), String> {
    let file = args.first().ok_or("ファイルの名前がありません")?;
    let numbers: Vec<f32> = args[1..].iter().map(number).collect::<Result<_, _>>()?;
    let eye = v3(0.0, 1.64, 0.0);
    let camera = match numbers[..] {
        [] => Camera::new(scene.attack[0].at + eye, scene.attack[0].yaw, 0.0),
        [x, y, z, yaw, pitch] => Camera::new(v3(x, y, z) + eye, yaw.to_radians(), pitch.to_radians()),
        _ => return Err("場所と向きは x y z yaw pitch の 5 つで書きます".into()),
    };
    let workers = Threads::new();
    let mut renderer = Renderer::new(scene, WIDTH, HEIGHT, MEMORY);
    loop {
        renderer.draw(scene, &camera, &workers);
        renderer.meshes(&camera, &workers);
        if renderer.settled() {
            break;
        }
    }
    save(file, &mut renderer, &workers)
}

// 描いた絵を仕上げて、PNG に書く
fn save(file: &str, renderer: &mut Renderer, workers: &Threads) -> Result<(), String> {
    let (width, height) = (renderer.width, renderer.height);
    let mut screen = vec![0u32; width * height];
    Post::new().finish(renderer, 0.0, &mut screen, width, (width, height), workers);
    write(file, width, height, &mut screen)
}

fn write(file: &str, width: usize, height: usize, screen: &mut [u32]) -> Result<(), String> {
    screen.iter_mut().for_each(|p| *p |= 0xFF00_0000);
    std::fs::write(file, encode_png(width, height, screen)).map_err(|e| e.to_string())
}

fn look(scene: &Scene, args: &[String]) -> Result<(), String> {
    let file = args.first().ok_or("ファイルの名前がありません")?;
    let far = args.get(1).map_or(Ok(2.4), number::<f32>)?;
    if !far.is_finite() || far <= 0.0 {
        return Err("距離は正の数で指定してください".into());
    }
    let pace = args.get(2).map_or(Ok(0.0), number::<f32>)?;
    let angle = args.get(3).map(|s| number::<f32>(s)).transpose()?;
    let face = args.get(4).map_or(Ok(0), number::<usize>)?;
    let face = *FACES.get(face).ok_or("表情は 0〜5")?;
    let single = args.get(5).map(|s| number::<usize>(s)).transpose()?;
    if single.is_some_and(|i| i >= CAST.len()) { return Err("人物は 0〜4".into()); }
    let art = art(false)?;
    let spawn = &scene.attack[0];
    let ahead = Camera::new(spawn.at, spawn.yaw, 0.0).forward;
    // 1 m より近ければ、顔を写す
    let camera = Camera::new(spawn.at + ahead * 4.5 + v3(0.0, if far < 1.0 { 1.6 } else { 0.94 }, 0.0), spawn.yaw, 0.0);
    let width = if single.is_some() { WIDTH } else if far < 1.0 { 2048 } else { 1536 };
    let workers = Threads::new();
    let mut renderer = Renderer::new(scene, width, HEIGHT, MEMORY);
    let mut bodies = Vec::new();
    for (i, who) in CAST.into_iter().enumerate() {
        if single.is_some_and(|index| index != i) { continue; }
        let column = if single.is_some() { 0.0 } else { i as f32 - 2.0 };
        let side = column * if far < 1.0 { far * 0.51 } else { (far * 0.42).min(1.25) };
        let at = spawn.at + ahead * 4.5 + camera.forward * far + camera.right * side;
        let turn = angle.map_or(i as f32 * std::f32::consts::FRAC_PI_2 + 0.3, f32::to_radians);
        let mut player = Player::new(at, spawn.yaw + std::f32::consts::PI + turn + (side / far).atan());
        let mut body = Body::new(scene, &player);
        if pace > 0.0 {
            for _ in 0..40 + i * 7 {
                player.step(scene, Input { forward: pace, ..Input::default() }, 1.0, 0.016);
                player.at = at;
                body.step(scene, &player, 0.016);
            }
        }
        bodies.push((body, Appearance { who, side: i % 2, expression: face }));
    }
    // 近い人の細かい絵は、見えてから何枚かかけて読む
    loop {
        renderer.draw(scene, &camera, &workers);
        bodies.iter().for_each(|(body, looks)| body.shade(&mut renderer, &camera, scene, &art.models, *looks, false));
        bodies.iter().for_each(|(body, looks)| body.draw(&mut renderer, &camera, &art.models, *looks));
        renderer.meshes(&camera, &workers);
        if renderer.settled() {
            break;
        }
    }
    save(file, &mut renderer, &workers)
}

fn watch(scene: Scene, args: &[String]) -> Result<(), String> {
    let name = args.first().ok_or("ファイルの名前がありません")?;
    let presses = args.iter().find_map(|a| match a.as_str() { "-inspect" => Some(1), "-traits" => Some(2), _ => None }).unwrap_or(0);
    let mut times: Vec<f32> = args[1..].iter().filter(|a| !a.starts_with('-')).map(number).collect::<Result<_, _>>()?;
    times.sort_by(f32::total_cmp);
    let mut app = App::new(vec![String::new()], art(false)?, read("build/fps/font.ttf", |data| Font::read(data.to_vec()))?, Lang::Ja, MEMORY, View::fit(WIDTH, HEIGHT));
    app.choose(Mode::Watch);
    app.start();
    app.loaded(0, Some(scene));
    for _ in 0..presses {
        app.step(Input::default(), Menu { debug: true, ..Menu::default() }, true, 0.0);
    }
    let workers = Threads::new();
    let mut screen = vec![0u32; WIDTH * HEIGHT];
    let mut now = 0.0;
    for time in times {
        while now < time {
            app.step(Input::default(), Menu::default(), true, 1.0 / 60.0);
            now += 1.0 / 60.0;
        }
        // 面の絵が揃うまで描く
        app.draw(&mut screen, WIDTH, &workers);
        while !app.settled() {
            app.draw(&mut screen, WIDTH, &workers);
        }
        app.draw(&mut screen, WIDTH, &workers);
        write(&format!("{name}{time}.png"), WIDTH, HEIGHT, &mut screen)?;
    }
    Ok(())
}

fn play_steps(scene: Scene, args: &[String], device: Option<&Device>) -> Result<(), String> {
    const STEP: f32 = 1.0 / 60.0;
    let mut app = App::new(vec![String::new()], art(device.is_some())?, read("build/fps/font.ttf", |data| Font::read(data.to_vec()))?, Lang::Ja, MEMORY, View::fit(WIDTH, HEIGHT));
    if let Some(device) = device {
        device.apply(&mut app);
    }
    let (width, height) = device.map_or((WIDTH, HEIGHT), Device::pixels);
    app.choose(Mode::Side(ATTACK));
    app.start();
    app.loaded(0, Some(scene));
    let workers = Threads::new();
    let mut screen = vec![0u32; width * height];
    // 機種を真似るときは、iOS と同じく GPU で描く
    #[cfg(any(target_os = "macos", windows))]
    let mut gpu = device.map(|_| Offscreen::new(width, height)).transpose()?;
    for pair in args.chunks(2) {
        let [name, value] = pair else { return Err(format!("{} の値がありません", pair[0])) };
        let (mut input, mut menu, mut seconds) = (Input::default(), Menu::default(), STEP);
        match name.as_str() {
            "wait" => seconds = number(value)?,
            "forward" => (input.forward, seconds) = (1.0, number(value)?),
            "strafe" => (input.side, seconds) = (1.0, number(value)?),
            "sneak" => (input.forward, input.side, input.walk, seconds) = (1.0, 1.0, true, number(value)?),
            "scratch" => (input.aim, input.fire, seconds) = (true, true, number(value)?),
            "fire" => (input.fire, seconds) = (true, number(value)?),
            "turn" => input.turn = number::<f32>(value)?.to_radians(),
            "weapon" => menu.number = Some(number(value)?),
            "wheel" => input.wheel = number(value)?,
            "aim" => input.aim = true,
            "drop" => input.drop = true,
            // 爆弾を持たせる
            "bomb" => {
                if let Some((_, game)) = app.game() {
                    game.bomb = varm::game::Bomb::Held(game.me.unwrap_or(0));
                }
            }
            // 自分を倒す
            "die" => {
                if let Some((_, game)) = app.game() {
                    let me = game.me.unwrap_or(0);
                    game.actors[me].health = 0;
                }
            }
            "sense" => (menu.faster, menu.slower, menu.shift) = (value.starts_with('+') || value.starts_with('1'), value.starts_with('-'), value.ends_with("0.01")),
            "key" => match value.as_str() {
                "esc" => menu.back = true,
                "up" => menu.up = true,
                "down" => menu.down = true,
                "left" => menu.left = true,
                "right" => menu.right = true,
                "enter" => menu.enter = true,
                other => return Err(format!("unknown key: {other}")),
            },
            // 出す画面の画素で x,y
            "click" => {
                let (x, y) = value.split_once(',').ok_or("click は x,y")?;
                (menu.pointer, menu.click) = (Some((number(&x.to_string())?, number(&y.to_string())?)), true);
            }
            "shot" => {
                #[cfg(any(target_os = "macos", windows))]
                if let Some(out) = &mut gpu {
                    loop {
                        out.reset();
                        app.draw_with(&mut screen, width, &workers, Some(&mut out.gpu));
                        out.submit(&screen, STEP);
                        if app.settled() {
                            break;
                        }
                        app.redraw();
                    }
                    out.wait();
                    out.save(value)?;
                    continue;
                }
                app.draw(&mut screen, width, &workers);
                while !app.settled() {
                    app.redraw();
                    app.draw(&mut screen, width, &workers);
                }
                write(value, width, height, &mut screen)?;
                continue;
            }
            // Enter で入力欄を開いて打つ。chat は Enter で、shout は Shift+Enter で送るまで
            "type" | "chat" | "shout" => {
                let mut typed = Typed::default();
                value.bytes().for_each(|byte| typed.push(byte));
                let send = (name != "type").then_some(Menu { enter: true, shift: name == "shout", ..Menu::default() });
                for menu in [Menu { enter: true, ..Menu::default() }, Menu { typed, ..Menu::default() }].into_iter().chain(send) {
                    app.step(Input::default(), menu, true, STEP);
                }
                app.step(Input::default(), Menu::default(), true, STEP); // 打った文は、次の枚で出る
                if let Some((_, game)) = app.game() {
                    println!("{name} {value}: {:?} {:?}", game.chat.log.last().map(|line| line.text(Lang::Ja)), game.bomb);
                }
                continue;
            }
            other => return Err(format!("unknown step: {other}")),
        }
        let before = app.game().map(|(_, game)| game.actors[0].player.at);
        let mut heard: Vec<String> = Vec::new();
        for frame in 0..(seconds / STEP).round().max(1.0) as usize {
            // 向きと持ち替えは、最初の 1 回だけ
            let (input, menu) = if frame == 0 { (input, menu) } else { (Input { turn: 0.0, weapon: None, wheel: 0, aim: name == "scratch", ..input }, Menu::default()) };
            app.step(input, menu, true, STEP);
            if let Some((_, game)) = app.game() {
                heard.extend(game.noises.iter().filter(|noise| noise.at.is_none()).map(|noise| format!("{:?}", noise.sound)));
            }
        }
        if let (Some(before), Some((_, game))) = (before, app.game()) {
            let actor = &game.actors[0];
            let moved = actor.player.at - before;
            println!("{name} {value}: moved {:.2} m, pace {:.2}, {:?} {}/{}, zoom {}, phase {:?}, bomb {:?}, heard {heard:?}", moved.x.hypot(moved.z), actor.player.pace(), actor.weapon, actor.ammo, actor.spare, actor.zoom(), game.phase, game.bomb);
        }
    }
    Ok(())
}

fn bench(scene: Scene, args: &[String]) -> Result<(), String> {
    let view = match args {
        [width, height] => View::fit(number::<usize>(width)?.max(128), number::<usize>(height)?.max(128)),
        _ => View::fit(WIDTH, HEIGHT),
    };
    let out = view.out();
    let workers = Threads::new();
    let mut game = Game::new(&scene, Rc::new(art(false)?), Mode::Watch, 5);
    let mut renderer = Renderer::new(&scene, view.width, view.height, MEMORY);
    let mut post = Post::new();
    let mut screen = vec![0u32; out.0 * out.1];
    let mut times: [Vec<f32>; 3] = Default::default();
    for _ in 0..1200 {
        let start = Instant::now();
        game.step(&scene, Input::default(), 0.016);
        let stepped = Instant::now();
        game.draw(&mut renderer, &scene, &workers);
        let drawn = Instant::now();
        post.finish(&mut renderer, 0.016, &mut screen, out.0, out, &workers);
        for (times, time) in times.iter_mut().zip([stepped - start, drawn - stepped, drawn.elapsed()]) {
            times.push(time.as_secs_f32() * 1000.0);
        }
    }
    for (name, mut times) in ["進行", "描画", "仕上げ"].into_iter().zip(times) {
        times.sort_by(f32::total_cmp);
        println!("{name}: 中央 {:.2} ms、最大 {:.2} ms", times[times.len() / 2], times[times.len() - 1]);
    }
    println!("面の絵: {} MB", renderer.memory() >> 20);
    Ok(())
}

fn vis(scene: Scene) -> Result<(), String> {
    let workers = Threads::new();
    let mut game = Game::new(&scene, Rc::new(art(false)?), Mode::Watch, 5);
    let mut renderer = Renderer::new(&scene, WIDTH, HEIGHT, MEMORY);
    let (mut views, mut unknown, mut wrong, mut worst, mut faces) = (0, 0, 0, 0, 0);
    for frame in 0..7200 {
        game.step(&scene, Input::default(), 0.016);
        if frame % 20 != 0 {
            continue;
        }
        for actor in &game.actors {
            let camera = actor.camera();
            views += 1;
            let Some(list) = scene.visible(camera.eye) else {
                unknown += 1;
                continue;
            };
            faces += list.iter().map(|word| word.count_ones() as usize).sum::<usize>();
            renderer.all = true;
            renderer.draw(&scene, &camera, &workers);
            let all = renderer.owners();
            renderer.all = false;
            renderer.draw(&scene, &camera, &workers);
            let pixels = all.into_iter().zip(renderer.owners()).filter(|(a, b)| a != b).count();
            wrong += (pixels > 0) as usize;
            worst = worst.max(pixels);
        }
    }
    println!("{views} 枚: 一覧のない場所 {unknown} 枚、違う画素のある絵 {wrong} 枚（最大 {worst} 画素）");
    println!("調べる面: 平均 {} / {}", faces / (views - unknown).max(1), scene.faces.len());
    Ok(())
}

// 試合の流れ。無線、撃破、5 秒ごとの全員の場所
fn log(scene: &Scene, seed: u32, count: u32) -> Result<(), String> {
    const STEP: f32 = 1.0 / 60.0;
    let mut game = Game::new(scene, Rc::new(art(false)?), Mode::Watch, seed * 99 + 1234);
    let (mut round, mut time, mut mark) = (u32::MAX, 0.0, 0.0);
    let place = |game: &Game, i: usize| match game.place(i) {
        Area::Site(i) => format!("{}", letter(i)),
        Area::Toward(i) => format!("{}寄り", letter(i)),
        Area::Middle => "中央".into(),
    };
    while game.round < count && game.phase != Phase::End {
        if game.round != round {
            (round, time, mark) = (game.round, 0.0, 0.0);
            println!("\n== ラウンド {}（{} - {}）", round + 1, game.score[0], game.score[1]);
        }
        game.step(scene, Input::default(), STEP);
        let label = |i: usize| format!("{}{}", if game.side(game.actors[i].team) == 0 { "攻" } else { "守" }, game.actors[i].name);
        time += STEP;
        for line in game.radio.log.iter().flatten().filter(|line| line.age < STEP * 0.5) {
            println!("{time:5.1} {}「{}」", label(line.who), line.say.text(Lang::Ja));
        }
        for line in game.chat.log.iter().filter(|line| line.age < STEP) {
            println!("{time:5.1} {}> {}", label(line.who), line.text(Lang::Ja));
        }
        for kill in game.feed.iter().filter(|kill| kill.age < STEP * 1.5) {
            let far = (game.actors[kill.by].player.at - game.actors[kill.who].player.at).length();
            println!("{time:5.1} ** {}（{}）→ {}（{}）{far:.0} m{}", label(kill.by), place(&game, kill.by), label(kill.who), place(&game, kill.who), if kill.head { " 頭" } else { "" });
        }
        mark -= STEP;
        if mark <= 0.0 && game.phase == Phase::Fight {
            mark = 5.0;
            let list: Vec<String> = (0..SIZE * 2).filter(|i| game.actors[*i].alive()).map(|i| format!("{}:{}{}", label(i), place(&game, i), if game.actors[i].player.pace() > 0.1 { "→" } else { "" })).collect();
            println!("{time:5.1} -- {} {:?}", list.join(" "), game.bomb);
        }
        if game.phase == Phase::Over && game.time > 4.5 - STEP * 0.5 {
            println!("{time:5.1} == {} {:?}", if game.side(game.won.0) == 0 { "攻撃の勝ち" } else { "防御の勝ち" }, game.won.1);
        }
    }
    Ok(())
}

// 人の回り込みをまねる。ほかの攻撃側を消し、守りが持ち場に着いてから、1 人の背後 7 m を目指して忍び足で歩く
fn flank(scene: &Scene, count: u32) -> Result<(), String> {
    const STEP: f32 = 1.0 / 60.0;
    let art = Rc::new(art(false)?);
    let mut counts = BTreeMap::new();
    for seed in 0..count {
        let mut game = Game::new(scene, art.clone(), Mode::Side(ATTACK), seed * 7 + 3);
        while game.phase != Phase::Fight {
            game.step(scene, Input::default(), STEP);
        }
        for i in 1..SIZE {
            game.actors[i].health = 0;
        }
        game.bomb = Bomb::Held(0);
        for _ in 0..(15.0 / STEP) as usize {
            game.step(scene, Input::default(), STEP);
        }
        let target = SIZE + seed as usize % SIZE;
        let (mut path, mut plan, mut behind) = (Vec::new(), 0.0, 0.0);
        let mut result = "着けない";
        for _ in 0..(75.0 / STEP) as usize {
            if game.phase != Phase::Fight || !game.actors[0].alive() {
                result = "倒された";
                break;
            }
            let noticed = |i: usize| game.actors[i].brain.as_ref().is_some_and(|brain| brain.fights());
            if noticed(target) {
                result = "狙った相手に気づかれた";
                break;
            }
            if (SIZE..SIZE * 2).any(|i| i != target && game.actors[i].alive() && noticed(i)) {
                result = "ほかの守りに気づかれた";
                break;
            }
            let (me, other) = (&game.actors[0], &game.actors[target]);
            let facing = Camera::new(other.player.at, other.player.yaw, 0.0).forward;
            let gap = me.player.at - other.player.at;
            let away = facing.dot(v3(gap.x, 0.0, gap.z).unit()) < 0.0;
            behind = if gap.length() < 9.0 && away && game.sees(scene, other.player.eye(), me.chest()) { behind + STEP } else { 0.0 };
            if behind > 0.5 {
                result = "背後を取った";
                break;
            }
            plan -= STEP;
            if plan <= 0.0 {
                plan = 0.5;
                let goal = other.player.at - facing * 7.0;
                path = game.nav.path(me.player.at, goal, 0).or_else(|| game.nav.path(me.player.at, other.player.at, 0)).unwrap_or_default();
            }
            while path.len() > 1 && (path[0] - me.player.at).length() < 0.6 {
                path.remove(0);
            }
            let mut input = Input { walk: true, ..Input::default() };
            if let Some(next) = path.first() {
                let way = *next - me.player.at;
                let want = way.x.atan2(way.z);
                input.turn = (want - me.player.yaw + PI).rem_euclid(TAU) - PI;
                input.forward = 1.0;
            }
            game.step(scene, input, STEP);
        }
        *counts.entry(result).or_insert(0) += 1;
    }
    println!("{count} 回: {counts:?}");
    Ok(())
}

fn tdm(scene: &Scene, count: u32) -> Result<(), String> {
    const STEP: f32 = 1.0 / 60.0;
    let art = Rc::new(art(false)?);
    for seed in 0..count {
        let mut game = Game::new(scene, art.clone(), Mode::Team(false), seed * 99 + 1234);
        let (mut time, mut still) = (0.0, (0.0, 0.0));
        while game.phase != Phase::End {
            game.step(scene, Input::default(), STEP);
            if game.phase == Phase::Fight {
                time += STEP;
                for actor in game.actors.iter().filter(|actor| actor.alive()) {
                    still = (still.0 + (actor.player.pace() < 0.1) as u32 as f32, still.1 + 1.0);
                }
            }
        }
        let top = game.actors.iter().max_by_key(|actor| actor.kills).map_or(String::new(), |actor| format!("{} {}/{}", actor.name, actor.kills, actor.deaths));
        println!("{} - {}  {}:{:02}  止まっていた {}  最多 {top}", game.score[0], game.score[1], time as u32 / 60, time as u32 % 60, value_part(still.0, still.1));
    }
    Ok(())
}

fn value_part(value: f32, all: f32) -> String {
    format!("{:.0}%", value / all.max(1.0) * 100.0)
}

// 1 ラウンドの結果
struct Round {
    side: usize, // 勝った側
    team: usize, // 勝った組
    why: Why,
    plan: Plan,
    guard: usize, // 攻めた場所の守りが、0: 薄い、1: 均等、2: 厚い
    planted: bool,
    time: f32,
    show: Show,
}

// 見どころになった回数
#[derive(Clone, Copy, Default)]
struct Show {
    kills: u32,
    trades: u32,  // 4 秒以内に、倒した敵を味方が倒し返した
    backs: u32,   // 横や後ろから倒した
    blinds: u32,  // 目のくらんだ敵を倒した
    heads: u32,
    tosses: u32,
    spree: u32,   // 1 人が倒した最大の数
    clutch: u32,  // 1 人で残って 2 人以上に勝った、その敵の数
    chance: u32,  // 1 人で 2 人以上を相手に残った
    pair: u32,    // そのうち、相手が 2 人
    veils: u32,   // 煙越しに倒した
    star: u32,    // 試合で一番倒した人の数。最後のラウンドだけ
    total: u32,   // その試合の撃破数
    plays: [u32; 6], // 煙の中で置く、置くふり、解除のふり、煙に巻く、煙を抜ける、煙の中で解除
    ranks: [[u32; 2]; 3], // 経験の少ない人、普通の人、多い人の、撃破と死亡。最後のラウンドだけ
    waste: bool,  // 攻撃側が生きているのに解除された
    turned: bool, // 先に 2 人以上少なくなった方が勝った
    still: f32,   // 生きている人が、見どころもなく止まっていた割合
    sway: f32,    // 撃ち合っていない BOT が、1 秒の中で向きを行き来させた角度の和（ラジアン）
    looked: f32,  // その秒数
    unseen: [f32; 2], // 敵がこちらを向いて撃てる所にいるのに、気づいていない人の秒数。前から、横か後ろから
}

// 1 試合を最後まで進める。組ごとの撃破と死亡も返す
fn play(scene: &Scene, art: &Rc<Art>, seed: u32, name: Option<&str>) -> (Vec<Round>, [[u32; 2]; 2]) {
    const STEP: f32 = 1.0 / 60.0;
    let mut game = Game::new(scene, art.clone(), Mode::Watch, seed * 99 + 1234);
    // 先に攻める有利が偏らないように、高い方の組を試合ごとに替える
    let high = seed as usize % 2;
    let captains = [0, 1].map(|team| game.minds[team].captain);
    for (i, actor) in game.actors.iter_mut().enumerate() {
        let Some(brain) = &mut actor.brain else { continue };
        if name == Some("lead") && captains.contains(&Some(i)) {
            brain.base.judge = if i / SIZE == high { 0.85 } else { 0.35 };
        }
        for (_, part) in brain.base.parts().into_iter().filter(|part| Some(part.0) == name) {
            *part = if i / SIZE == high { 0.9 } else { 0.1 };
        }
        brain.stir(0.0);
    }
    let (mut rounds, mut phase, mut time, mut planted) = (Vec::new(), game.phase, 0.0, false);
    let (mut show, mut dead, mut lone, mut worst) = (Show::default(), Vec::<(usize, usize, f32)>::new(), [0; 2], [0i32; 2]);
    let (mut spree, mut still) = ([0; SIZE * 2], (0.0, 0.0));
    const YAWS: usize = 36; // 撃たれて振り向く前の向きを見るため、0.6 秒分を覚えておく
    let (mut yaws, mut tick) = ([[0.0f32; SIZE * 2]; YAWS], 0);
    let mut turns = [(0.0f32, 0.0f32); SIZE * 2]; // 1 秒の中で回した角度の、大きさの和と、向きを含めた和
    while game.phase != Phase::End {
        game.step(scene, Input::default(), STEP);
        if game.phase == Phase::Fight {
            time += STEP;
            planted |= matches!(game.bomb, Bomb::Planted { .. });
            for actor in game.actors.iter().filter(|actor| actor.alive()) {
                still = (still.0 + (actor.player.pace() < 0.1) as u32 as f32, still.1 + 1.0);
            }
            if tick % 6 == 0 {
                for actor in game.actors.iter().filter(|a| a.alive() && a.brain.as_ref().is_some_and(|brain| !brain.fights())) {
                    let facing = Camera::new(actor.player.at, actor.player.yaw, 0.0).forward;
                    for other in game.actors.iter().filter(|other| other.team != actor.team && other.alive()) {
                        let way = actor.chest() - other.player.eye();
                        let aimed = Camera::new(other.player.eye(), other.player.yaw, 0.0).forward.dot(v3(way.x, 0.0, way.z).unit()) > 0.7;
                        if way.length() < 30.0 && aimed && game.sees(scene, other.player.eye(), actor.chest()) {
                            show.unseen[(facing.dot(v3(-way.x, 0.0, -way.z).unit()) < 0.5) as usize] += STEP * 6.0;
                            break;
                        }
                    }
                }
            }
            for (i, actor) in game.actors.iter().enumerate() {
                if actor.alive() && actor.brain.as_ref().is_some_and(|brain| !brain.fights()) {
                    let turn = (actor.player.yaw - yaws[tick % YAWS][i] + PI).rem_euclid(TAU) - PI;
                    turns[i] = (turns[i].0 + turn.abs(), turns[i].1 + turn);
                    show.looked += STEP;
                }
                if tick % 60 == 0 {
                    show.sway += turns[i].0 - turns[i].1.abs();
                    turns[i] = (0.0, 0.0);
                }
            }
        }
        tick += 1;
        for line in game.radio.log.iter().flatten().filter(|line| line.age < STEP * 0.5) {
            if let Some(i) = [Say::Cloak, Say::Bluff, Say::Trick, Say::Vanish, Say::Pierce].iter().position(|say| *say == line.say) {
                show.plays[i] += 1;
            }
        }
        for kill in game.feed.iter().filter(|kill| kill.age < STEP * 1.5 && kill.by != kill.who) {
            let (by, who) = (&game.actors[kill.by], &game.actors[kill.who]);
            let way = (by.player.at - who.player.at).unit();
            show.kills += 1;
            show.heads += kill.head as u32;
            show.veils += game.smokes.iter().any(|smoke| smoke.hides(by.player.eye(), who.chest())) as u32;
            show.blinds += (who.blind > 0.0) as u32;
            show.backs += (Camera::new(who.player.at, yaws[tick % YAWS][kill.who], 0.0).forward.dot(way) < 0.5) as u32;
            show.trades += dead.iter().any(|(killer, _, at)| *killer == kill.who && time - at < 4.0) as u32;
            dead.push((kill.by, kill.who, time));
            spree[kill.by] += 1;
            show.spree = show.spree.max(spree[kill.by]);
        }
        for (i, actor) in game.actors.iter().enumerate() {
            yaws[tick % YAWS][i] = actor.player.yaw;
        }
        if game.phase == Phase::Fight {
            let left = [0, 1].map(|team| game.actors.iter().filter(|a| a.team == team && a.alive()).count() as i32);
            for team in 0..2 {
                if left[team] == 1 && lone[team] == 0 && left[1 - team] > 1 {
                    lone[team] = left[1 - team] as u32;
                    show.chance += 1;
                    show.pair += (left[1 - team] == 2) as u32;
                }
                worst[team] = worst[team].max(left[1 - team] - left[team]);
            }
        }
        if phase == Phase::Fight && game.phase == Phase::Over {
            let (team, why) = game.won;
            (show.clutch, show.turned, show.still) = (lone[team], worst[team] >= 2, still.0 / f32::max(still.1, 1.0));
            show.plays[5] = matches!(game.bomb, Bomb::Defused(at) if game.cloaked(at)) as u32;
            show.waste = why == Why::Defused && game.actors.iter().any(|a| game.side(a.team) == 0 && a.alive());
            show.tosses = game.actors.iter().map(|a| 2 - a.smokes - a.flashes).sum();
            rounds.push(Round { side: game.side(team), team: team ^ high, why, plan: game.tactics.plan, guard: game.tactics.heavy.map_or(1, |site| if site == game.tactics.site { 2 } else { 0 }), planted, time, show });
            (time, planted, show, lone, worst, spree, still) = (0.0, false, Show::default(), [0; 2], [0; 2], [0; SIZE * 2], (0.0, 0.0));
            dead.clear();
        }
        phase = game.phase;
    }
    if let Some(last) = rounds.last_mut() {
        last.show.star = game.actors.iter().map(|actor| actor.kills).max().unwrap_or(0);
        for actor in &game.actors {
            let Some(brain) = &actor.brain else { continue };
            let rank = &mut last.show.ranks[((brain.base.craft * 3.0) as usize).min(2)];
            *rank = [rank[0] + actor.kills, rank[1] + actor.deaths];
        }
        last.show.total = game.actors.iter().map(|actor| actor.kills).sum();
    }
    let mut scores = [[0; 2]; 2];
    for (i, actor) in game.actors.iter().enumerate() {
        let score = &mut scores[i / SIZE ^ high];
        *score = [score[0] + actor.kills, score[1] + actor.deaths];
    }
    (rounds, scores)
}

// ランクマッチの組み方で、片方の pt をずらして戦わせる。1 試合が 1 行
fn rank(scene: &Scene, count: u32, out: Option<&str>) -> Result<(), String> {
    use varm::ladder::Ladder;
    use varm::roster::PEOPLE;
    art(false)?;
    let (next, done) = (AtomicU32::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            scope.spawn(|| {
                let art = Rc::new(art(false).unwrap());
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= count {
                        break;
                    }
                    let mut ladder = Ladder::new();
                    let mut dice = varm::effects::Dice(seed.wrapping_mul(2_654_435_761) | 1);
                    for _ in 0..seed % 7 {
                        dice.next();
                    }
                    let center = 50 + dice.below(1450) as i32;
                    let gap = dice.below(601) as i32 - 300;
                    let mut teams = [ladder.pick(center, varm::ladder::NEAR, false)[0], ladder.pick(center + gap, varm::ladder::NEAR, false)[1]];
                    // 同じ人が両方に入ったら、組み直す
                    while teams[1].iter().any(|who| teams[0].contains(who)) {
                        teams[1] = ladder.pick(center + gap, varm::ladder::NEAR, false)[1];
                    }
                    let mut game = Game::with(scene, art.clone(), Mode::Watch, seed * 99 + 1234, teams);
                    while game.phase != Phase::End {
                        game.step(scene, Input::default(), 1.0 / 60.0);
                    }
                    let average = |team: &[usize; SIZE], value: &dyn Fn(usize) -> f32| team.iter().map(|who| value(*who)).sum::<f32>() / SIZE as f32;
                    let mut line = vec![
                        average(&teams[0], &|who| ladder.points(who) as f32) - average(&teams[1], &|who| ladder.points(who) as f32),
                        average(&teams[0], &|who| ladder.points(who) as f32),
                    ];
                    for part in 0..6 {
                        let value = |who: usize| PEOPLE[who].traits.clone().parts()[part].1.clone();
                        line.push(average(&teams[0], &value) - average(&teams[1], &value));
                    }
                    line.extend([game.score[0] as f32, game.score[1] as f32]);
                    done.lock().unwrap().push(line);
                }
            });
        }
    });
    let lines = done.into_inner().unwrap();
    if let Some(out) = out {
        let text: String = lines.iter().map(|line| line.iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(",") + "\n").collect();
        std::fs::write(out, format!("gap,center,aim,react,recoil,sense,judge,craft,won,lost\n{text}")).map_err(|e| e.to_string())?;
    }
    for (low, high) in [(-300.0, -150.0), (-150.0, -50.0), (-50.0, 50.0), (50.0, 150.0), (150.0, 300.1)] {
        let part: Vec<&Vec<f32>> = lines.iter().filter(|line| (low..high).contains(&line[0])).collect();
        let wins = part.iter().filter(|line| line[8] > line[9]).count();
        let rounds = part.iter().map(|line| line[8]).sum::<f32>() / part.iter().map(|line| line[8] + line[9]).sum::<f32>().max(1.0);
        println!("pt の差 {low:+.0}〜{high:+.0}: {} 試合、勝ち {:.0}%、ラウンド {:.0}%", part.len(), wins as f32 / part.len().max(1) as f32 * 100.0, rounds * 100.0);
    }
    Ok(())
}

fn sim(scene: &Scene, count: u32, name: Option<&str>) -> Result<(), String> {
    if let Some(name) = name.filter(|name| *name != "lead" && !varm::roster::PLAIN.clone().parts().iter().any(|part| part.0 == *name)) {
        return Err(format!("知らない値です: {name}"));
    }
    art(false)?; // 読めなければ、ここで知らせる
    let (next, done) = (AtomicU32::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            scope.spawn(|| {
                let art = Rc::new(art(false).unwrap());
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= count {
                        break;
                    }
                    let result = play(scene, &art, seed, name);
                    done.lock().unwrap().push(result);
                }
            });
        }
    });

    let (mut rounds, mut scores, mut games, mut close) = (Vec::new(), [[0; 2]; 2], 0, 0);
    for (list, score) in done.into_inner().unwrap() {
        close += (list.len() >= 11) as u32;
        games += list.last().is_some_and(|round: &Round| round.team == 0) as u32;
        rounds.extend(list);
        (0..4).for_each(|i| scores[i / 2][i % 2] += score[i / 2][i % 2]);
    }
    let all = rounds.len() as f32;
    let number = |test: &dyn Fn(&Round) -> bool| rounds.iter().filter(|round| test(round)).count();
    let time = rounds.iter().map(|round| round.time).sum::<f32>() / all;
    println!("攻撃 {} 勝、防御 {} 勝、設置 {:.0}%、平均 {time:.0} 秒", number(&|r| r.side == 0), number(&|r| r.side == 1), number(&|r| r.planted) as f32 / all * 100.0);
    let (mut whys, mut plans) = (BTreeMap::new(), BTreeMap::new());
    for round in &rounds {
        *whys.entry(format!("{:?}", round.why)).or_insert(0) += 1;
        let plan = plans.entry(format!("{:?}", round.plan)).or_insert([0, 0]);
        *plan = [plan[0] + (round.side == 0) as u32, plan[1] + 1];
    }
    println!("{whys:?}");
    plans.iter().for_each(|(plan, [won, all])| println!("{plan}: {all} 回、攻撃の勝ち {:.0}%", *won as f32 / *all as f32 * 100.0));
    let sum = |value: &dyn Fn(&Show) -> f32| rounds.iter().map(|round| value(&round.show)).sum::<f32>();
    let kills = sum(&|show| show.kills as f32);
    let part = |value: &dyn Fn(&Show) -> f32, all: f32| value_part(sum(value), all);
    println!("接戦 {}/{count} 試合、人数差 2 からの逆転 {}、1 人残りからの勝ち {}（1 対 2 では {}、1 対 3 以上は {} 回）、3 人以上 {}、4 人以上 {}", close,
        part(&|s| s.turned as u32 as f32, all), part(&|s| (s.clutch > 0) as u32 as f32, sum(&|s| s.chance as f32)), part(&|s| (s.clutch == 2) as u32 as f32, sum(&|s| s.pair as f32)), sum(&|s| (s.clutch > 2) as u32 as f32), part(&|s| (s.spree > 2) as u32 as f32, all), part(&|s| (s.spree > 3) as u32 as f32, all));
    println!("撃破のうち: 撃ち返し {}、横か背後 {}、閃光 {}、頭 {}。投げ物 {:.1} 個/ラウンド、止まっている時間 {}、攻撃側が残ったまま解除 {}、煙越し {}、一番倒した人の割合 {}",
        part(&|s| s.trades as f32, kills), part(&|s| s.backs as f32, kills), part(&|s| s.blinds as f32, kills), part(&|s| s.heads as f32, kills), sum(&|s| s.tosses as f32) / all, part(&|s| s.still, all), part(&|s| s.waste as u32 as f32, all), part(&|s| s.veils as f32, kills), part(&|s| s.star as f32, sum(&|s| s.total as f32)));
    let plays = ["煙の中で置く", "置くふり", "解除のふり", "煙に巻く", "煙を抜ける", "煙の中で解除"];
    println!("敵に狙われているのに気づいていない時間（1 ラウンドあたり）: 前から {:.1} 秒、横か後ろから {:.1} 秒", sum(&|s| s.unseen[0]) / all, sum(&|s| s.unseen[1]) / all);
    println!("撃ち合っていないときの、向きの行き来: {:.1} 度/秒", (sum(&|s| s.sway) / sum(&|s| s.looked).max(1.0)).to_degrees());
    println!("100 ラウンドあたり: {}", plays.iter().enumerate().map(|(i, name)| format!("{name} {:.0}", sum(&|s| s.plays[i] as f32) / all * 100.0)).collect::<Vec<_>>().join("、"));
    println!("撃破 / 死亡: {}", ["経験の少ない人", "普通の人", "多い人"].iter().enumerate().map(|(i, name)| format!("{name} {:.2}", sum(&|s| s.ranks[i][0] as f32) / sum(&|s| s.ranks[i][1] as f32).max(1.0))).collect::<Vec<_>>().join("、"));
    for (i, label) in ["薄い所", "均等", "厚い所"].into_iter().enumerate() {
        // 高い方が攻めたときと、低い方が攻めたとき
        let [high, low] = [0, 1].map(|team| {
            let all = number(&|r| r.guard == i && r.team ^ r.side == team);
            format!("{all} 回 {:.0}%", number(&|r| r.guard == i && r.team ^ r.side == team && r.side == 0) as f32 / all.max(1) as f32 * 100.0)
        });
        println!("{label}を攻めた: {high}、{low}");
    }
    if let Some(name) = name {
        let [[kills, deaths], [others, losses]] = scores;
        // 実力が同じでも、勝ち数の差は、3 回に 1 回はこれより大きくなる
        println!("{name} 高い方 {} 勝、撃破 {kills}、死亡 {deaths}。低い方 {} 勝、撃破 {others}、死亡 {losses}。偶然の差 ±{:.0}。試合は高い方の {games} 勝 {} 敗", number(&|r| r.team == 0), number(&|r| r.team == 1), all.sqrt(), count - games);
    }
    Ok(())
}

// マウスの固定。ポインターを止めて隠し、動いた量だけを受け取る
mod mouse {
    #[cfg(target_os = "macos")]
    use std::ffi::{c_char, c_void};

    #[cfg(target_os = "macos")]
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn CGAssociateMouseAndMouseCursorPosition(connected: u32) -> i32;
        fn CGGetLastMouseDelta(x: *mut i32, y: *mut i32);
        fn CGEventSourceCounterForEventType(state: i32, kind: u32) -> u32;
    }

    #[cfg(target_os = "macos")]
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    // このアプリが前面にあるか。minifb の is_active は、macOS では正しくない
    #[cfg(target_os = "macos")]
    pub fn active() -> bool {
        unsafe {
            let get: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
            let ask: extern "C" fn(*mut c_void, *mut c_void) -> i8 = std::mem::transmute(objc_msgSend as *const ());
            let app = get(objc_getClass(c"NSApplication".as_ptr()), sel_registerName(c"sharedApplication".as_ptr()));
            ask(app, sel_registerName(c"isActive".as_ptr())) != 0
        }
    }

    #[cfg(target_os = "macos")]
    pub fn lock(on: bool) {
        unsafe { CGAssociateMouseAndMouseCursorPosition(!on as u32) };
        motion();
    }

    // 前に呼んでから動いた量。右と下が正
    #[cfg(target_os = "macos")]
    pub fn motion() -> (i32, i32) {
        let (mut x, mut y) = (0, 0);
        unsafe { CGGetLastMouseDelta(&mut x, &mut y) };
        (x, y)
    }

    // 左ボタンが押された回数の通し番号。どのアプリで押されたものも数える。
    // minifb はボタンの状態しか持たないので、1 枚の間に押して離すと分からない
    #[cfg(target_os = "macos")]
    pub fn presses() -> u32 {
        unsafe { CGEventSourceCounterForEventType(0, 1) } // kCGEventSourceStateCombinedSessionState, kCGEventLeftMouseDown
    }

    // 窓の中身の大きさと、その中のポインタの位置（左上から数えたポイント。外なら None）。
    // minifb は縁を引いて変えた大きさしか知らないので、最大化や全画面では古いままになり、全画面ではポインタも縦にずれる
    #[cfg(target_os = "macos")]
    pub fn view(window: &minifb::Window) -> ((usize, usize), Option<(f32, f32)>) {
        use minifb::HasWindowHandle;
        use raw_window_handle::RawWindowHandle;
        #[repr(C)]
        struct Pair(f64, f64);
        #[repr(C)]
        struct Rect(Pair, Pair);
        let Ok(RawWindowHandle::AppKit(handle)) = window.window_handle().map(|handle| handle.as_raw()) else {
            return (window.get_size(), window.get_mouse_pos(minifb::MouseMode::Discard));
        };
        let view = handle.ns_view.as_ptr();
        unsafe {
            let send = objc_msgSend as *const ();
            let get: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = std::mem::transmute(send);
            let ask: extern "C" fn(*mut c_void, *mut c_void) -> i8 = std::mem::transmute(send);
            let rect: extern "C" fn(*mut c_void, *mut c_void) -> Rect = std::mem::transmute(send);
            let point: extern "C" fn(*mut c_void, *mut c_void) -> Pair = std::mem::transmute(send);
            let convert: extern "C" fn(*mut c_void, *mut c_void, Pair, *mut c_void) -> Pair = std::mem::transmute(send);
            let Rect(_, Pair(width, height)) = rect(view, sel_registerName(c"bounds".as_ptr()));
            let at = point(get(view, sel_registerName(c"window".as_ptr())), sel_registerName(c"mouseLocationOutsideOfEventStream".as_ptr()));
            let Pair(x, y) = convert(view, sel_registerName(c"convertPoint:fromView:".as_ptr()), at, std::ptr::null_mut());
            let y = if ask(view, sel_registerName(c"isFlipped".as_ptr())) != 0 { y } else { height - y };
            let inside = (0.0..width).contains(&x) && (0.0..height).contains(&y);
            ((width as usize, height as usize), inside.then_some((x as f32, y as f32)))
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn view(window: &minifb::Window) -> ((usize, usize), Option<(f32, f32)>) {
        (window.get_size(), window.get_mouse_pos(minifb::MouseMode::Discard))
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn active() -> bool { true }
    #[cfg(not(target_os = "macos"))]
    pub fn presses() -> u32 { 0 }
    #[cfg(not(target_os = "macos"))]
    pub fn lock(_: bool) {}
    #[cfg(windows)]
    pub fn motion(window: &minifb::Window, fresh: bool) -> (i32, i32) {
        #[repr(C)]
        struct Point { x: i32, y: i32 }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ClientToScreen(hwnd: *mut std::ffi::c_void, point: *mut Point) -> i32;
            fn GetCursorPos(point: *mut Point) -> i32;
            fn SetCursorPos(x: i32, y: i32) -> i32;
        }
        let (w, h) = window.get_size();
        let mut center = Point { x: w as i32 / 2, y: h as i32 / 2 };
        let mut at = Point { x: 0, y: 0 };
        // 遊んでいる窓が前面の間だけ中央に戻し、画面の端でも視点が止まらないようにする。
        unsafe {
            if ClientToScreen(window.get_window_handle(), &mut center) == 0 || GetCursorPos(&mut at) == 0 || SetCursorPos(center.x, center.y) == 0 {
                return (0, 0);
            }
        }
        if fresh { (0, 0) } else { (at.x - center.x, at.y - center.y) }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn motion() -> (i32, i32) { (0, 0) }
}

// オープニング用に読んだマップでは Ask::Load が来ないので、表示中のマップに合わせる。
#[derive(Default)]
struct Wiring {
    map: Option<usize>,
    work: Option<std::thread::JoinHandle<Result<wire::Preview, String>>>,
}

impl Wiring {
    fn update(&mut self, app: &mut App) {
        let map = app.loading_map();
        if self.map != map {
            self.map = map;
            self.work = map.map(|index| {
                let name = app.maps[index].clone();
                std::thread::spawn(move || wire::preview(Path::new(&format!("{MAPS}/{name}.json")), Path::new(MATERIALS)))
            });
        }
        if self.work.as_ref().is_some_and(|work| !work.is_finished()) {
            app.wait_for_wire();
            return;
        }
        if let (Some(index), Some(work)) = (map, self.work.take()) {
            match work.join() {
                Ok(Ok((edges, nav))) => {
                    app.wire(index, edges);
                    app.preview_nav(index, &nav);
                }
                Ok(Err(error)) => eprintln!("{error}"),
                Err(_) => {}
            }
        }
    }
}

// 光を焼いている途中のマップ
struct Baking {
    index: usize,
    child: Child,
    log: Arc<Mutex<String>>,
}

impl Baking {
    fn new(index: usize, name: &str, draft: bool) -> Result<Baking, String> {
        #[cfg(unix)]
        let mut command = {
            let mut cmd = Command::new("./dev.sh");
            cmd.process_group(0);
            if draft {
                cmd.arg("--draft");
            }
            cmd.args(["bake", name]);
            cmd
        };
        // Windows で未生成のマップは、Mac 用のフォント生成などを通さずに焼く。
        #[cfg(windows)]
        let mut command = {
            let mut cmd = Command::new("cargo");
            cmd.args(["run", "--manifest-path", "crates/tools/Cargo.toml", "--release", "--no-default-features", "--bin", "bake", "--"]);
            cmd.arg(format!("{MAPS}/{name}.json"));
            cmd.arg(format!("build/fps/{name}{}.bin", if draft { "-draft" } else { "" }));
            if draft {
                cmd.args(["--samples", "12"]);
            }
            cmd
        };
        let mut child = command.stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let log = Arc::new(Mutex::new(String::new()));
        let (mut pipe, text) = (child.stderr.take().unwrap(), log.clone());
        std::thread::spawn(move || {
            let mut part = [0; 4096];
            while let Ok(count @ 1..) = pipe.read(&mut part) {
                text.lock().unwrap().push_str(&String::from_utf8_lossy(&part[..count]));
            }
        });
        Ok(Baking { index, child, log })
    }

    // 最後に出た、空でない行
    fn line(&self) -> String {
        self.log.lock().unwrap().split(['\r', '\n']).map(|line| line.trim_start_matches("\x1b[K").trim()).rfind(|line| !line.is_empty()).unwrap_or("").to_string()
    }
}

impl Drop for Baking {
    // 焼くのをやめる。dev.sh の中で動いている道具も一緒に止める
    fn drop(&mut self) {
        #[cfg(unix)]
        unsafe extern "C" {
            fn kill(id: i32, signal: i32) -> i32;
        }
        if let Ok(None) = self.child.try_wait() {
            #[cfg(windows)]
            let _ = self.child.kill();
            #[cfg(unix)]
            unsafe { kill(-(self.child.id() as i32), 15) };
            let _ = self.child.wait();
        }
    }
}

// 窓に打たれた字をためる
struct Chars(Rc<RefCell<Vec<u32>>>);

impl InputCallback for Chars {
    fn add_char(&mut self, c: u32) {
        self.0.borrow_mut().push(c);
    }
}

// macOS は Shift を押したまま回したホイールを横スクロールとして届ける。
fn wheel_turn((x, y): (f32, f32), shift_in_game: bool) -> i32 {
    let delta = if shift_in_game && y == 0.0 { x } else { y };
    (delta < 0.0) as i32 - (delta > 0.0) as i32
}

#[test]
fn shifted_wheel_keeps_direction() {
    for delta in [-1.0, 1.0] {
        let normal = wheel_turn((0.0, delta), false);
        assert_ne!(normal, 0);
        assert_eq!(wheel_turn((delta, 0.0), true), normal);
        assert_eq!(wheel_turn((-delta, delta), true), normal);
        assert_eq!(wheel_turn((delta, 0.0), false), 0);
    }
}

fn window(map: &str, draft: bool, device: Option<&Device>) -> Result<(), String> {
    let mut maps: Vec<String> = std::fs::read_dir(MAPS).map_err(|e| format!("{MAPS}: {e}"))?
        .filter_map(|entry| Some(entry.ok()?.file_name().to_str()?.strip_suffix(".json")?.to_string())).collect();
    maps.sort();
    let first = maps.iter().position(|name| name == map).unwrap_or(0);
    let mut app = App::new(maps, art(cfg!(any(target_os = "macos", windows)))?, read("build/fps/font.ttf", |data| Font::read(data.to_vec()))?, Lang::Ja, MEMORY, View::fit(OPEN.0, OPEN.1));
    app.pick(first);
    for (map, path, first, bar) in SONGS {
        app.song(map, read(path, song)?, first, bar);
    }
    if let Ok(text) = std::fs::read_to_string(LADDER) {
        app.restore(&text);
    }
    let workers = Threads::new();
    let mut baking: Option<Baking> = None;
    let mut reading: Option<(usize, std::thread::JoinHandle<Option<Scene>>)> = None;
    let mut wiring = Wiring::default();

    // 機種を真似るときは、窓をその機種のポイントの大きさにして、画素の数で描く
    let open = device.map_or(OPEN, |d| (d.points.0 as usize, d.points.1 as usize));
    let mut window = Window::new("VARM", open.0, open.1, WindowOptions { resize: device.is_none(), ..WindowOptions::default() }).map_err(|e| e.to_string())?;
    window.set_target_fps(240);
    // チャットに打つ字
    let chars = Rc::new(RefCell::new(Vec::new()));
    window.set_input_callback(Box::new(Chars(chars.clone())));
    let mut screen = Vec::new();
    let mut last = Instant::now();
    let (mut since, mut count, mut spent) = (Instant::now(), 0, 0.0);
    let mut locked = false;
    let mut ready = false; // 固定したクリックを離すまでは撃たない
    let mut before = [true; 7];
    let mut owed = 0.0f32; // 押した回数で先に数えたクリックの、遅れて来るボタンの変化を待つ残り秒
    let (mut counted, mut focused) = (mouse::presses(), false);
    #[cfg(any(target_os = "macos", windows))]
    let (speaker, mut sound) = (Speaker::open(), Vec::new());
    #[cfg(any(target_os = "macos", windows))]
    let mut display = Screen::open(window)?;
    loop {
        #[cfg(any(target_os = "macos", windows))]
        let window = &mut display.window;
        if !window.is_open() { break; }
        let seconds = last.elapsed().as_secs_f32().min(0.1);
        last = Instant::now();
        let down = window.get_mouse_down(MouseButton::Left);
        let (size, inside) = mouse::view(&window);
        #[cfg(windows)]
        let active = window.is_active();
        #[cfg(not(windows))]
        let active = mouse::active();
        let lock = app.aiming() && active && (locked || inside.is_some());
        // 窓を前に出したクリックは数えない
        let presses = mouse::presses();
        let pressed = presses != counted && active && focused && (locked || inside.is_some());
        (counted, focused) = (presses, active);
        let fresh = lock != locked;
        if fresh {
            mouse::lock(lock);
            window.set_cursor_visibility(!lock);
            (locked, ready) = (lock, false);
        }
        ready |= locked && !down;

        let held = |key: Key| window.is_key_down(key);
        let axis = |plus: Key, minus: Key| held(plus) as i32 as f32 - held(minus) as i32 as f32;
        let shift = held(Key::LeftShift) || held(Key::RightShift);
        let turned = window.get_scroll_wheel().map_or(0, |delta| wheel_turn(delta, locked && shift));
        let mut input = Input {
            forward: axis(Key::W, Key::S),
            side: axis(Key::D, Key::A),
            turn: axis(Key::Right, Key::Left) * seconds * 2.2,
            look: axis(Key::Up, Key::Down) * seconds * 1.6,
            jump: held(Key::Space),
            fire: ready && (down || pressed && !fresh),
            reload: held(Key::R),
            act: held(Key::E),
            drop: window.is_key_pressed(Key::G, KeyRepeat::No),
            toss: [(Key::Q, Toss::Smoke), (Key::F, Toss::Flash)].into_iter().find(|(key, _)| held(*key)).map(|(_, toss)| (toss, None)),
            walk: shift,
            run: false,
            aim: locked && window.get_mouse_down(MouseButton::Right),
            weapon: None,
            // 奥へ回すと正の値が届く
            wheel: if locked { turned } else { 0 },
        };
        if locked {
            #[cfg(windows)]
            let (dx, dy) = mouse::motion(window, fresh);
            #[cfg(not(windows))]
            let (dx, dy) = mouse::motion();
            input.turn += dx as f32 * varm::app::TURN;
            input.look -= dy as f32 * varm::app::TURN;
        }
        let numbers = [Key::Key1, Key::Key2, Key::Key3, Key::Key4, Key::Key5, Key::Key6, Key::Key7, Key::Key8, Key::Key9];
        let page = [(Key::Z, Page::Plan), (Key::X, Page::Talk)].into_iter().find(|(key, _)| window.is_key_pressed(*key, KeyRepeat::No)).map(|(_, page)| page);
        let number = numbers.iter().position(|key| window.is_key_pressed(*key, KeyRepeat::No)).map(|i| i + 1);
        let now = [held(Key::Up), held(Key::Down), held(Key::Left), held(Key::Right), held(Key::Enter), held(Key::Escape), down];
        let [up, below, left, right, enter, back, click]: [bool; 7] = std::array::from_fn(|i| now[i] && !before[i]);
        // minifb のボタンの状態は押した回数より遅れて変わる。回数で先に数えたら、遅れて来る変化は 1 回だけ数えない
        let late = click && !pressed && owed > 0.0;
        owed = if pressed && !down { 0.1 } else if late || down { 0.0 } else { (owed - seconds).max(0.0) };
        let click = pressed || click && !late;
        before = now;
        let [slower, faster] = [Key::LeftBracket, Key::RightBracket].map(|key| window.is_key_pressed(key, KeyRepeat::No));
        let mut typed = Typed::default();
        chars.borrow_mut().drain(..).filter_map(|c: u32| u8::try_from(c).ok()).filter(|byte| (b' '..=b'~').contains(byte)).for_each(|byte| typed.push(byte));
        if window.is_key_pressed(Key::Backspace, KeyRepeat::Yes) {
            typed.push(ERASE);
        }
        let ratio = device.map_or(1.0, |d| d.pixels().0 as f32 / d.points.0);
        let menu = Menu { up, down: below, left, right, enter, back, click, board: held(Key::Tab), debug: window.is_key_pressed(Key::F3, KeyRepeat::No), radio: page, number, pointer: inside.map(|(x, y)| (x * ratio, y * ratio)), slower, faster, wheel: if locked { 0 } else { turned }, typed, shift };

        // HUD と描画先を窓と同じ大きさにして、転送量を抑える
        let (width, height) = match device {
            Some(device) => {
                device.apply(&mut app);
                device.pixels()
            }
            None => {
                let (width, height) = (size.0.max(64) / 4 * 4, size.1.max(64) / 4 * 4);
                app.resize(View::fit(width, height));
                (width, height)
            }
        };
        screen.resize(width * height, 0);

        if app.opening().is_some() {
            let scene = read(&format!("build/fps/{}{}.bin", varm::opening::MAP, if draft { "-draft" } else { "" }), Scene::read).ok();
            app.opened(scene, std::fs::read("build/fps/opening.bin").ok().as_deref());
        }
        let start = Instant::now();
        match app.step(input, menu, locked, seconds) {
            Some(Ask::Quit) => break,
            Some(Ask::Load(index)) => {
                drop(baking.take());
                let path = format!("build/fps/{}{}.bin", app.maps[index], if draft { "-draft" } else { "" });
                if cfg!(windows) && std::path::Path::new(&path).exists() {
                    reading = Some((index, std::thread::spawn(move || read(&path, Scene::read).ok())));
                } else {
                    reading = None;
                    baking = Some(Baking::new(index, &app.maps[index], draft)?);
                }
                app.note = Some("Loading...".into());
            }
            None => {}
        }
        if let Some(text) = app.saved() {
            std::fs::write(LADDER, text).map_err(|e| format!("{LADDER}: {e}"))?;
        }
        #[cfg(any(target_os = "macos", windows))]
        if let Some(speaker) = &speaker {
            // 次の枚までに途切れない分を、先に渡しておく
            sound.resize(speaker.wanted(app.audio_ahead(seconds * 2.0 + 0.02)), 0);
            app.sound(&mut sound);
            speaker.push(&sound);
            app.latency = speaker.latency();
        }
        baking.take_if(|_| !app.loading());
        reading.take_if(|_| !app.loading());
        wiring.update(&mut app);
        if let Some((index, work)) = reading.take_if(|(_, work)| work.is_finished()) {
            app.loaded(index, work.join().ok().flatten());
        }
        if let Some(work) = &mut baking {
            match work.child.try_wait().map_err(|e| e.to_string())? {
                None => {
                    let line = work.line();
                    if line.starts_with("Baking lighting...") {
                        app.note = Some(line);
                    }
                }
                Some(status) => {
                    let (index, line) = (work.index, work.line());
                    baking = None;
                    if status.success() {
                        let path = format!("build/fps/{}{}.bin", app.maps[index], if draft { "-draft" } else { "" });
                        reading = Some((index, std::thread::spawn(move || read(&path, Scene::read).ok())));
                    } else {
                        if app.loading() {
                            app.loaded(index, None);
                        }
                        eprintln!("{line}");
                        app.note = Some("Map baking failed".into());
                    }
                }
            }
        }
        #[cfg(any(target_os = "macos", windows))]
        {
            display.display.resize(width, height);
            if app.draw_with(&mut screen, width, &workers, Some(&mut display.display.gpu)) {
                display.display.present(&screen, seconds)?;
            }
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        app.draw(&mut screen, width, &workers);
        #[cfg(any(target_os = "macos", windows))]
        let window = &mut display.window;
        let ms = start.elapsed().as_secs_f32() * 1000.0;
        app.spent(ms);
        spent += ms;
        count += 1;
        let passed = since.elapsed().as_secs_f32();
        if passed >= 0.5 {
            window.set_title(&format!("VARM  {width}x{height}  {:.0} fps  {:.1} ms", count as f32 / passed, spent / count as f32));
            (since, count, spent) = (Instant::now(), 0, 0.0);
        }
        #[cfg(any(target_os = "macos", windows))]
        window.update();
        #[cfg(not(any(target_os = "macos", windows)))]
        window.update_with_buffer(&screen, width, height).map_err(|e| e.to_string())?;
    }
    mouse::lock(false);
    Ok(())
}

// 窓と、そこへ GPU で描く先。描く先を先に捨てる
#[cfg(any(target_os = "macos", windows))]
struct Screen {
    display: Display,
    window: Window,
}

#[cfg(any(target_os = "macos", windows))]
impl Screen {
    fn open(window: Window) -> Result<Screen, String> {
        let (width, height) = window.get_size();
        let display = unsafe { Display::open(SurfaceTargetUnsafe::from_window(&window).map_err(|e| e.to_string())?, width, height)? };
        Ok(Screen { display, window })
    }
}

// ウィンドウの同期待ちを除いた、BOT 戦と HUD の描画速度。最後の 1 枚だけ任意で保存。
#[cfg(any(target_os = "macos", windows))]
fn gpu_bench(scene: Scene, args: &[String]) -> Result<(), String> {
    let (width, height) = (1280, 800);
    let frames = args.first().map_or(Ok(300usize), number)?.max(1);
    let mut out = Offscreen::new(width, height)?;
    let mut app = App::new(vec![String::new()], art(true)?, read("build/fps/font.ttf", |d| Font::read(d.to_vec()))?, Lang::Ja, MEMORY, View::fit(width, height));
    app.choose(Mode::Watch);
    app.start();
    app.loaded(0, Some(scene));
    let workers = Threads::new();
    let mut hud = vec![0; width * height];
    let mut start = Instant::now();
    for i in 0..frames + 30 {
        if i == 30 {
            out.wait();
            start = Instant::now();
        }
        out.reset();
        app.step(Input::default(), Menu::default(), true, 0.016);
        app.draw_with(&mut hud, width, &workers, Some(&mut out.gpu));
        out.submit(&hud, 0.016);
    }
    out.wait();
    let ms = start.elapsed().as_secs_f64() * 1000. / frames as f64;
    println!("{width}x{height}  {frames} frames  {ms:.2} ms/frame  {:.1} fps", 1000. / ms);
    if let Some(path) = args.get(1) {
        out.save(path)?;
    }
    Ok(())
}

// オープニングを GPU で描いて <名前><秒>.png に保存
#[cfg(any(target_os = "macos", windows))]
fn gpu_opening(scene: Scene, args: &[String]) -> Result<(), String> {
    use varm::opening::{Opening, Show};
    use varm::render::Draw;
    let (prefix, times) = args.split_first().ok_or("出力先と秒数を指定してください")?;
    if times.is_empty() {
        return Err("秒数を指定してください".into());
    }
    let art = art(true)?;
    let opening = read("build/fps/opening.bin", Opening::read)?;
    let workers = Threads::new();
    let (width, height) = (1280, 800);
    let mut out = Offscreen::new(width, height)?;
    let hud = vec![0xff000000; width * height];
    for arg in times {
        let t = number::<f32>(arg)?;
        if !t.is_finite() {
            return Err("時刻が不正です".into());
        }
        out.reset();
        let grade = Show::render(&mut out.gpu, &opening, &scene, &art, t, false, &workers);
        out.gpu.grade(grade);
        out.submit(&hud, 1.);
        out.save(&format!("{prefix}{arg}.png"))?;
    }
    Ok(())
}

#[test]
fn aimed_only_at_a_visible_enemy() {
    std::env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let scene = read("build/fps/warehouse.bin", Scene::read).unwrap();
    let mut game = Game::new(&scene, Rc::new(art(false).unwrap()), Mode::Side(ATTACK), 3);
    while game.phase != Phase::Fight {
        game.step(&scene, Input::default(), 1.0 / 60.0);
    }
    let me = &game.actors[0].player;
    let ahead = Camera::new(me.at, me.yaw, 0.0).forward;
    let mut put = |game: &mut Game, side: f32| {
        let at = game.actors[0].player.at + ahead * 3.0 + v3(ahead.z, 0.0, -ahead.x) * side;
        let player = Player::new(at, game.actors[0].player.yaw);
        (game.actors[SIZE].body, game.actors[SIZE].player) = (Body::new(&scene, &player), player);
    };
    game.actors[0].player.pitch = 0.0;
    put(&mut game, 0.0);
    assert!(game.aimed(&scene));
    put(&mut game, 1.5);
    assert!(!game.aimed(&scene));
}
