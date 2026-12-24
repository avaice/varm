// マップを機械で調べる。VARM のマップ制作スキル（.agents/skills/varm-map）が使う
//   check <マップ> [-draft]   crates/tools/maps/<マップ>.json と、焼いた build/fps/<マップ>[-draft].bin を調べる
// 経路・開始時の見通し・最初に撃ち合える時間・長い射線・床どうしの長い射線・隠れる物の遠い床・開始位置の正面・広さ・明るさ・芋ポジの候補・材質の貼り方・同じ平面で重なる面・areas の外を書き出す
use varm::math::{Camera, Vec3, v3};
use varm::post::Post;
use varm::render::Renderer;
use varm::{HEIGHT, WIDTH};
use varm_tools::threads::Threads;
use varm::nav::{Nav, sees};
use varm::player::{Input, Player};
use varm::scene::Scene;
use varm_tools::level::Level;
use varm_tools::map;
use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};
use std::path::Path;

const EYE: f32 = 1.64;
const TICK: f32 = 1.0 / 60.0;
const SAMPLE: f32 = 0.25; // 歩いた跡を残す間隔（秒）
const TEAMS: [&str; 2] = ["攻撃", "防御"];

struct Route {
    name: String,
    team: usize,
    trail: Vec<Vec3>, // SAMPLE 秒ごとの足元
    seconds: f32,
    stuck: Option<Vec3>,
    timed: bool, // 到着時間の集計に使う（開始位置から A/B への、いつもの道）
    site: usize,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.first().ok_or("check <マップ> [-draft]")?;
    let draft = args.iter().any(|a| a == "-draft");
    let bin = format!("build/fps/{name}{}.bin", if draft { "-draft" } else { "" });
    let data = std::fs::read(&bin).map_err(|e| format!("{bin}: {e}"))?;
    let scene = Scene::read(&data).ok_or(format!("{bin}: 読めません"))?;
    let materials = map::materials(Path::new("crates/tools/textures/materials.json"))?;
    let level = map::load(Path::new(&format!("crates/tools/maps/{name}.json")), &materials)?;
    let shot = |file: &str, at: Vec3, yaw: f32, pitch: f32| {
        format!("./dev.sh{} {name} shot build/fps/{file}.png {:.2} {:.2} {:.2} {:.0} {:.0}", if draft { " --draft" } else { "" }, at.x, at.y, at.z, yaw.to_degrees(), pitch.to_degrees())
    };

    let nav = Nav::new(&scene);
    let routes = routes(&scene, &nav);
    report_routes(&scene, &routes);
    report_front(&scene, &shot);
    report_contact(&scene, &routes);
    let floor = samples(&nav, 1.0);
    let lights: Vec<f32> = floor.iter().map(|p| luminance(scene.light_at(*p + v3(0.0, 0.5, 0.0)))).collect();
    report_size(&nav, &floor);
    let median = report_light(&floor, &lights, &shot);
    report_views(&scene, &routes, &shot);
    report_lines(&scene, &routes, &shot);
    report_open_lines(&scene, &nav, &shot);
    report_cover(&scene, &floor, &shot);
    report_camps(&scene, &routes, &floor, &lights, median, &shot);
    report_materials(&level, &scene);
    report_overlap(&level);
    report_outside(&level, &nav);
    Ok(())
}

fn luminance(c: Vec3) -> f32 {
    0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z
}

fn flat(v: Vec3) -> f32 {
    v.x.hypot(v.z)
}

fn yaw_to(from: Vec3, to: Vec3) -> f32 {
    (to.x - from.x).atan2(to.z - from.z)
}

fn pitch_to(from: Vec3, to: Vec3) -> f32 {
    (to.y - from.y).atan2(flat(to - from).max(0.01))
}

fn site_name(i: usize) -> char {
    (b'A' + i as u8) as char
}

fn center(site: &(Vec3, Vec3)) -> Vec3 {
    v3((site.0.x + site.1.x) / 2.0, site.0.y.max(-1e3), (site.0.z + site.1.z) / 2.0)
}

// 曲がり角を順にたどって歩く。詰まったら、その場所を返す
fn walk(scene: &Scene, path: &[Vec3]) -> (Vec<Vec3>, f32, Option<Vec3>) {
    let mut player = Player::new(path[0], 0.0);
    let mut trail = vec![path[0]];
    let (mut time, mut since, mut next) = (0.0f32, 0.0f32, 1);
    let (mut mark, mut marked) = (path[0], 0.0f32);
    while next < path.len() {
        let way = path[next] - player.at;
        if flat(way) < 0.3 && way.y.abs() < 1.0 {
            next += 1;
            continue;
        }
        let turn = (way.x.atan2(way.z) - player.yaw + PI).rem_euclid(TAU) - PI;
        player.step(scene, Input { forward: 1.0, turn, ..Default::default() }, 1.0, TICK);
        time += TICK;
        since += TICK;
        if since >= SAMPLE {
            since -= SAMPLE;
            trail.push(player.at);
        }
        if time - marked >= 2.0 {
            if (player.at - mark).length() < 0.5 || time > 180.0 {
                return (trail, time, Some(player.at));
            }
            (mark, marked) = (player.at, time);
        }
    }
    (trail, time, None)
}

fn parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = items.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items.chunks(chunk).map(|part| scope.spawn(|| part.iter().map(&work).collect::<Vec<R>>())).collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

fn routes(scene: &Scene, nav: &Nav) -> Vec<Route> {
    // 開始位置 → A/B（全員）。1 人目は BOT と同じように別の道も試す。帰り道と、A と B の行き来も歩く
    let mut jobs = Vec::new();
    for (team, spawns) in [&scene.attack, &scene.defend].into_iter().enumerate() {
        for (i, spawn) in spawns.iter().enumerate() {
            for (s, site) in scene.sites.iter().enumerate() {
                let label = format!("{}{} → {}", TEAMS[team], i + 1, site_name(s));
                for seed in 0..if i == 0 { 4 } else { 1 } {
                    let name = if seed == 0 { label.clone() } else { format!("{label}（別の道 {seed}）") };
                    jobs.push((name, team, spawn.at, center(site), seed, seed == 0, s));
                }
                jobs.push((format!("{} → {}{}", site_name(s), TEAMS[team], i + 1), 2, center(site), spawn.at, 0, false, s));
            }
        }
    }
    for (a, from) in scene.sites.iter().enumerate() {
        for (b, to) in scene.sites.iter().enumerate().filter(|(b, _)| *b != a) {
            jobs.push((format!("{} → {}", site_name(a), site_name(b)), 2, center(from), center(to), 0, false, b));
        }
    }
    parallel(&jobs, |(name, team, from, to, seed, timed, site)| {
        let (trail, seconds, stuck) = match nav.path(*from, *to, *seed) {
            Some(path) => walk(scene, &path),
            None => (Vec::new(), 0.0, Some(*from)),
        };
        Route { name: name.clone(), team: *team, trail, seconds, stuck, timed: *timed, site: *site }
    })
}

fn report_routes(scene: &Scene, routes: &[Route]) {
    println!("## 経路（BOT の道を Player::step で歩く）");
    let stuck: Vec<&Route> = routes.iter().filter(|r| r.stuck.is_some()).collect();
    if stuck.is_empty() {
        println!("詰まる所なし（{} 本）", routes.len());
    }
    for route in stuck {
        let at = route.stuck.unwrap();
        if route.trail.is_empty() {
            println!("✗ {}: 道がない", route.name);
        } else {
            println!("✗ {}: ({:.2}, {:.2}, {:.2}) で詰まる", route.name, at.x, at.y, at.z);
        }
    }
    println!();
    println!("到着（秒、歩く速さ 4.2 m/s）");
    let mut fastest = [[f32::MAX; 8]; 2];
    for team in 0..2 {
        let mut line = format!("  {}", TEAMS[team]);
        for s in 0..scene.sites.len() {
            let times: Vec<f32> = routes.iter().filter(|r| r.timed && r.team == team && r.site == s && r.stuck.is_none()).map(|r| r.seconds).collect();
            let (low, high) = times.iter().fold((f32::MAX, 0.0f32), |(a, b), t| (a.min(*t), b.max(*t)));
            fastest[team][s] = low;
            line += &if times.is_empty() { format!("  {}: -", site_name(s)) } else { format!("  {}: {low:.1}〜{high:.1}", site_name(s)) };
        }
        println!("{line}");
    }
    let mut line = "  守りの余裕（攻撃の最短 − 防御の最短）".to_string();
    for s in 0..scene.sites.len() {
        line += &format!("  {}: {:.1}", site_name(s), fastest[0][s] - fastest[1][s]);
    }
    println!("{line}");
    for s in 0..scene.sites.len() {
        let (attack, margin) = (fastest[0][s], fastest[0][s] - fastest[1][s]);
        if attack > 30.0 && attack < f32::MAX {
            println!("  △ 攻撃が {} まで {attack:.0} 秒。100 秒のラウンドの 3 割を歩くだけで使う（広すぎ）", site_name(s));
        } else if attack < 10.0 {
            println!("  △ 攻撃が {} まで {attack:.0} 秒。守りが構える前に走り込める（近すぎ）", site_name(s));
        }
        if margin < 2.0 {
            println!("  ✗ {} で守りの余裕が {margin:.1} 秒。守りが間に合わない", site_name(s));
        } else if margin > 12.0 && margin < 1e6 {
            println!("  △ {} で守りの余裕が {margin:.1} 秒。守りが楽すぎる", site_name(s));
        }
    }
    for route in routes.iter().filter(|r| r.team == 2 && !r.name.contains(TEAMS[0]) && !r.name.contains(TEAMS[1]) && r.stuck.is_none()) {
        // 置かれてから 40 秒で爆発し、解除に 6 秒かかる。撃ち合いの時間も要る
        let mark = if route.seconds > 25.0 { "  △ 置かれた後の取り返しに間に合いにくい" } else { "" };
        println!("  回る {}: {:.1}{mark}", route.name, route.seconds);
    }
    println!();

    println!("## 開始時の見通し（攻守の目どうし）");
    let mut seen = 0;
    for (i, a) in scene.attack.iter().enumerate() {
        for (j, d) in scene.defend.iter().enumerate() {
            if sees(scene, a.at + v3(0.0, EYE, 0.0), d.at + v3(0.0, EYE, 0.0)) {
                println!("✗ 攻撃{} と 防御{} が見える（{:.0} m）", i + 1, j + 1, (a.at - d.at).length());
                seen += 1;
            }
        }
    }
    if seen == 0 {
        println!("見える組なし（{} 組）", scene.attack.len() * scene.defend.len());
    }
    println!();
}

// 攻守が同時に走り出したとき、一番早く目が合う時間と場所
fn report_contact(scene: &Scene, routes: &[Route]) {
    println!("## 最初に撃ち合える時間（全員が同時に走り出す）");
    let attack: Vec<&Route> = routes.iter().filter(|r| r.team == 0 && r.stuck.is_none()).collect();
    let defend: Vec<&Route> = routes.iter().filter(|r| r.team == 1 && r.stuck.is_none()).collect();
    let pairs: Vec<(&Route, &Route)> = attack.iter().flat_map(|a| defend.iter().map(move |d| (*a, *d))).collect();
    let eye = v3(0.0, EYE, 0.0);
    let mut found: Vec<(usize, Vec3, Vec3, String)> = parallel(&pairs, |(a, d)| {
        let count = a.trail.len().max(d.trail.len());
        (0..count).find_map(|k| {
            let (p, q) = (a.trail[k.min(a.trail.len() - 1)], d.trail[k.min(d.trail.len() - 1)]);
            sees(scene, p + eye, q + eye).then(|| (k, p, q, format!("{} × {}", a.name, d.name)))
        })
    })
    .into_iter()
    .flatten()
    .collect();
    found.sort_by_key(|f| f.0);
    let mut shown: Vec<Vec3> = Vec::new();
    for (k, p, q, names) in found {
        if shown.iter().any(|s| (*s - p).length() < 6.0) {
            continue;
        }
        let mark = if (k as f32 * SAMPLE) < 5.0 { "✗ " } else { "" };
        println!("  {mark}{:.1} 秒: 攻撃 ({:.1}, {:.1}, {:.1}) と 防御 ({:.1}, {:.1}, {:.1})、{:.0} m（{names}）", k as f32 * SAMPLE, p.x, p.y, p.z, q.x, q.y, q.z, (p - q).length());
        shown.push(p);
        if shown.len() == 3 {
            break;
        }
    }
    if shown.is_empty() {
        println!("  目が合う組なし");
    }
    println!();
}

// 歩ける所を、だいたい grid m おきに 1 点ずつ
fn samples(nav: &Nav, grid: f32) -> Vec<Vec3> {
    let mut seen = HashSet::new();
    nav.nodes.iter().map(|n| n.at).filter(|p| seen.insert(((p.x / grid).floor() as i32, (p.z / grid).floor() as i32, (p.y / 2.0).floor() as i32))).collect()
}

fn report_size(nav: &Nav, floor: &[Vec3]) {
    println!("## 広さ");
    let (low, high) = floor.iter().fold((v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9)), |(a, b), p| (v3(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)), v3(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z))));
    let area = nav.nodes.len() as f32 * 0.0625;
    println!("  歩ける床 {area:.0} m²、東西 {:.0} m × 南北 {:.0} m、高さの差 {:.1} m", high.x - low.x, high.z - low.z, high.y - low.y);
    println!();
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    sorted[((sorted.len() - 1) as f32 * p) as usize]
}

fn report_light(floor: &[Vec3], lights: &[f32], shot: &impl Fn(&str, Vec3, f32, f32) -> String) -> f32 {
    println!("## 明るさ（床に当たる光。1 m おき）");
    let mut sorted = lights.to_vec();
    sorted.sort_by(f32::total_cmp);
    let median = percentile(&sorted, 0.5);
    println!("  10% {:.3}  中央 {median:.3}  90% {:.3}", percentile(&sorted, 0.1), percentile(&sorted, 0.9));
    // 中央の 1/4 より暗い所を、3 m ごとにまとめる
    let mut spots: Vec<(Vec3, usize, f32)> = Vec::new();
    for (p, light) in floor.iter().zip(lights).filter(|(_, l)| **l < median * 0.25) {
        match spots.iter_mut().find(|s| (s.0 - *p).length() < 3.0) {
            Some(spot) => {
                spot.1 += 1;
                spot.2 = spot.2.min(*light);
            }
            None => spots.push((*p, 1, *light)),
        }
    }
    spots.sort_by(|a, b| b.1.cmp(&a.1));
    let total: usize = spots.iter().map(|s| s.1).sum();
    println!("  中央の 1/4 より暗い所: {total} m²（{} か所）", spots.len());
    for (i, (p, count, light)) in spots.iter().take(8).enumerate() {
        println!("  △ ({:.1}, {:.1}, {:.1}) {count} m²、{light:.3}  {}", p.x, p.y, p.z, shot(&format!("dark-{}", i + 1), *p + v3(0.0, 0.0, -3.0), 0.0, -0.2));
    }
    println!();
    median
}


// 道の上から、進む向きと逆向きを実際に描いて、画面の明るさを測る。自動露出は 4 倍までしか上げないので、暗すぎる所は暗いまま映る
fn report_views(scene: &Scene, routes: &[Route], shot: &impl Fn(&str, Vec3, f32, f32) -> String) {
    println!("## 画面の明るさ（道の上から描く）");
    let marks = marks(routes);
    let mut seen = HashSet::new();
    let views: Vec<(Vec3, f32)> = marks.iter().flatten().filter(|m| m.team < 2 && seen.insert(((m.at.x / 6.0).floor() as i32, (m.at.z / 6.0).floor() as i32, (m.at.y / 2.0).floor() as i32)))
        .flat_map(|m| { let yaw = m.way.x.atan2(m.way.z); [(m.at, yaw), (m.at, yaw + PI)] }).collect();
    let workers = Threads::new();
    let mut renderer = Renderer::new(scene, WIDTH, HEIGHT, 256 << 20);
    let mut screen = vec![0u32; WIDTH * HEIGHT];
    let mut found: Vec<(f32, f32, Vec3, f32)> = Vec::new(); // 平均、黒い画素の割合、場所、向き
    for (at, yaw) in views {
        let camera = Camera::new(at + v3(0.0, EYE, 0.0), yaw, 0.0);
        renderer.draw(scene, &camera, &workers);
        while !renderer.settled() {
            renderer.draw(scene, &camera, &workers);
        }
        Post::new().finish(&mut renderer, 0.0, &mut screen, WIDTH, (WIDTH, HEIGHT), &workers);
        let lumas: Vec<f32> = screen.iter().map(|p| (p >> 16 & 255) as f32 * 0.2126 + (p >> 8 & 255) as f32 * 0.7152 + (p & 255) as f32 * 0.0722).collect();
        let mean = lumas.iter().sum::<f32>() / lumas.len() as f32;
        let black = lumas.iter().filter(|l| **l < 16.0).count() as f32 / lumas.len() as f32;
        found.push((mean, black, at, yaw));
    }
    let mut means: Vec<f32> = found.iter().map(|f| f.0).collect();
    means.sort_by(f32::total_cmp);
    let count = |low: f32, high: f32| found.iter().filter(|f| (low..high).contains(&f.1)).count();
    println!("  {} 枚  平均の明るさ（0〜255） 10% {:.0}  中央 {:.0}  90% {:.0}", means.len(), percentile(&means, 0.1), percentile(&means, 0.5), percentile(&means, 0.9));
    println!("  黒い画素（16 未満）が 4 割を超える画面 {} 枚、2.5〜4 割 {} 枚", count(0.4, 1.1), count(0.25, 0.4));
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut shown: Vec<Vec3> = Vec::new();
    for (mean, black, at, yaw) in found.iter().filter(|f| f.1 >= 0.25) {
        if shown.iter().any(|s| (*s - *at).length() < 4.0) {
            continue;
        }
        let mark = if *black >= 0.4 { "✗" } else { "△" };
        println!("  {mark} 黒 {:.0}%、平均 {mean:.0}  {}", black * 100.0, shot(&format!("view-{}", shown.len() + 1), *at, *yaw, 0.0));
        shown.push(*at);
        if shown.len() == 10 {
            break;
        }
    }
    println!();
}

struct Mark {
    at: Vec3,
    team: usize,
    way: Vec3,  // 進む向き（水平、長さ 1）
    time: f32, // 走り出してからの秒
}

// 道の上の点を、2 m おきに 1 つずつ
fn marks(routes: &[Route]) -> Vec<Vec<Mark>> {
    routes.iter().map(|route| {
        let mut list: Vec<Mark> = Vec::new();
        for (k, p) in route.trail.iter().enumerate() {
            if list.last().is_some_and(|m| (m.at - *p).length() < 2.0) {
                continue;
            }
            let ahead = route.trail[(k + 4).min(route.trail.len() - 1)] - route.trail[k.saturating_sub(4)];
            let way = if flat(ahead) > 0.1 { v3(ahead.x, 0.0, ahead.z) * (1.0 / flat(ahead)) } else { v3(0.0, 0.0, 1.0) };
            list.push(Mark { at: *p, team: route.team, way, time: k as f32 * SAMPLE });
        }
        list
    }).collect()
}

fn report_lines(scene: &Scene, routes: &[Route], shot: &impl Fn(&str, Vec3, f32, f32) -> String) {
    println!("## 長い射線（攻撃の道と防御の道の間）");
    let marks = marks(routes);
    let grid = |p: Vec3| ((p.x / 3.0).floor() as i32, (p.z / 3.0).floor() as i32, (p.y / 2.0).floor() as i32);
    let pick = |team: usize| {
        let mut seen = HashSet::new();
        marks.iter().flatten().filter(|m| m.team == team && seen.insert(grid(m.at))).map(|m| m.at).collect::<Vec<Vec3>>()
    };
    let (attack, defend) = (pick(0), pick(1));
    let eye = v3(0.0, EYE, 0.0);
    let mut lines: Vec<(f32, Vec3, Vec3)> = parallel(&attack, |a| {
        defend.iter().filter(|d| (**d - *a).length() > 30.0 && sees(scene, *a + eye, **d + eye)).map(|d| ((*d - *a).length(), *a, *d)).max_by(|x, y| x.0.total_cmp(&y.0))
    })
    .into_iter()
    .flatten()
    .collect();
    lines.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut shown: Vec<(Vec3, Vec3)> = Vec::new();
    for (far, a, d) in lines {
        if shown.iter().any(|(x, y)| (*x - a).length() < 8.0 && (*y - d).length() < 8.0) {
            continue;
        }
        let mark = if far > 45.0 { "△ " } else { "" };
        println!("  {mark}{far:.0} m: ({:.1}, {:.1}, {:.1}) ↔ ({:.1}, {:.1}, {:.1})  {}", a.x, a.y, a.z, d.x, d.y, d.z, shot(&format!("line-{}", shown.len() + 1), a, yaw_to(a, d), pitch_to(a + eye, d + eye)));
        shown.push((a, d));
        if shown.len() == 5 {
            break;
        }
    }
    if shown.is_empty() {
        println!("  30 m を超える射線なし");
    }
    println!();
}

// 開始位置の正面の奥行き。壁の目の前から始まると、どこへ行けばいいか迷う
fn report_front(scene: &Scene, shot: &impl Fn(&str, Vec3, f32, f32) -> String) {
    println!("## 開始位置の正面（目の高さ、向きの左右 30 度の中央）");
    for (team, list) in [&scene.attack, &scene.defend].into_iter().enumerate() {
        let fronts: Vec<f32> = list.iter().map(|s| {
            let mut far: Vec<f32> = (-3..=3).map(|k| {
                let yaw = s.yaw + (k as f32 * 10.0).to_radians();
                scene.trace(s.at + v3(0.0, EYE, 0.0), v3(yaw.sin(), 0.0, yaw.cos()), 100.0).map_or(100.0, |h| h.far)
            }).collect();
            far.sort_by(f32::total_cmp);
            far[3]
        }).collect();
        let (worst, near) = fronts.iter().enumerate().fold((0, f32::MAX), |b, (i, f)| if *f < b.1 { (i, *f) } else { b });
        let mark = if near < 5.0 { "✗ " } else if near < 10.0 { "△ " } else { "" };
        println!("  {mark}{}: 最短 {near:.1} m（{}人目）  {}", TEAMS[team], worst + 1, shot(&format!("front-{team}"), list[worst].at, list[worst].yaw, 0.0));
    }
    println!();
}

// 道に限らず、歩ける床どうしの長い射線。開けた部屋はスナイパーが一方的に強くなる
fn report_open_lines(scene: &Scene, nav: &Nav, shot: &impl Fn(&str, Vec3, f32, f32) -> String) {
    println!("## 床どうしの長い射線（2 m おきの全組）");
    let points = samples(nav, 2.0);
    let eye = v3(0.0, EYE, 0.0);
    let best: Vec<Option<(f32, Vec3)>> = parallel(&points, |a| {
        points.iter().filter(|b| (**b - *a).length() > 30.0 && sees(scene, *a + eye, **b + eye)).map(|b| ((*b - *a).length(), *b)).max_by(|x, y| x.0.total_cmp(&y.0))
    });
    let open = best.iter().filter(|b| b.is_some()).count();
    println!("  30 m より遠くを見通せる床 {:.0}%（{open} / {} 点）", open as f32 * 100.0 / points.len().max(1) as f32, points.len());
    let mut lines: Vec<(f32, Vec3, Vec3)> = points.iter().zip(&best).filter_map(|(a, b)| b.map(|(far, b)| (far, *a, b))).collect();
    lines.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut shown: Vec<(Vec3, Vec3)> = Vec::new();
    for (far, a, b) in lines {
        if shown.iter().any(|(x, y)| ((*x - a).length() < 10.0 && (*y - b).length() < 10.0) || ((*x - b).length() < 10.0 && (*y - a).length() < 10.0)) {
            continue;
        }
        let mark = if far > 45.0 { "✗ " } else { "△ " };
        println!("  {mark}{far:.0} m: ({:.1}, {:.1}, {:.1}) ↔ ({:.1}, {:.1}, {:.1})  {}", a.x, a.y, a.z, b.x, b.y, b.z, shot(&format!("open-{}", shown.len() + 1), a, yaw_to(a, b), pitch_to(a + eye, b + eye)));
        shown.push((a, b));
        if shown.len() == 8 {
            break;
        }
    }
    println!();
}

// 隠れる物の遠い床。腰の高さで 16 方向を見て、一番近い壁か物までが 5 m を超える所
fn report_cover(scene: &Scene, floor: &[Vec3], shot: &impl Fn(&str, Vec3, f32, f32) -> String) {
    println!("## 隠れる物の遠い床（腰の高さで、一番近い壁か物まで 5 m 超）");
    let near: Vec<f32> = parallel(floor, |p| {
        (0..16).map(|k| {
            let a = k as f32 * TAU / 16.0;
            scene.trace(*p + v3(0.0, 1.0, 0.0), v3(a.sin(), 0.0, a.cos()), 30.0).map_or(30.0, |h| h.far)
        }).fold(f32::MAX, f32::min)
    });
    let bare = near.iter().filter(|n| **n > 5.0).count();
    println!("  {bare} m²（歩ける床の {:.0}%）", bare as f32 * 100.0 / floor.len().max(1) as f32);
    let mut spots: Vec<(f32, Vec3)> = near.iter().zip(floor).filter(|(n, _)| **n > 5.0).map(|(n, p)| (*n, *p)).collect();
    spots.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut shown: Vec<Vec3> = Vec::new();
    for (n, p) in spots {
        if shown.iter().any(|s| (*s - p).length() < 10.0) {
            continue;
        }
        println!("  △ ({:.1}, {:.1}, {:.1}) まわり {n:.1} m なにもない  {}", p.x, p.y, p.z, shot(&format!("bare-{}", shown.len() + 1), p, 0.0, 0.0));
        shown.push(p);
        if shown.len() == 8 {
            break;
        }
    }
    println!();
}

struct Camp {
    at: Vec3,
    score: usize,
    behind: usize, // 背後か、3 m 以内で初めて見える道の数
    watch: usize,  // 見える道の数
    ways: usize,   // 見られる向きの数（45 度ごと）
    dark: bool,
    high: bool,
    from: Vec3, // 背後から来る道の、初めて見える所
}

// 芋ポジの候補。道を歩く人に、後ろか間近まで気づかれない所、見られる向きの少ない高い所や暗い所
fn report_camps(scene: &Scene, routes: &[Route], floor: &[Vec3], lights: &[f32], median: f32, shot: &impl Fn(&str, Vec3, f32, f32) -> String) {
    println!("## 芋ポジの候補（道から 1.5〜20 m の所）");
    let marks = marks(routes);
    let all: Vec<&Mark> = marks.iter().flatten().collect();
    let cell = |p: Vec3| ((p.x / 4.0).floor() as i32, (p.z / 4.0).floor() as i32);
    let mut near: HashMap<(i32, i32), Vec<Vec3>> = HashMap::new();
    for m in &all {
        near.entry(cell(m.at)).or_default().push(m.at);
    }
    let closest = |p: Vec3| {
        let (x, z) = cell(p);
        (-5..=5).flat_map(|dz| (-5..=5).map(move |dx| (x + dx, z + dz))).filter_map(|c| near.get(&c)).flatten().map(|q| (*q - p).length()).fold(f32::MAX, f32::min)
    };
    let spots: Vec<(Vec3, f32)> = floor.iter().zip(lights).filter(|(p, _)| (1.5..20.0).contains(&closest(**p))).map(|(p, l)| (*p, *l)).collect();
    let eye = v3(0.0, EYE, 0.0);
    let mut camps: Vec<Camp> = parallel(&spots, |(at, light)| {
        // 先に着ける側が待ち伏せる。見るのは相手の道だけ
        let arrive = |team: usize| marks.iter().flatten().filter(|m| m.team == team).map(|m| m.time + (m.at - *at).length() / 4.2).fold(f32::MAX, f32::min);
        let enemy = if arrive(0) < arrive(1) { 1 } else { 0 };
        let (mut watch, mut ways, mut from) = (0, 0u8, *at);
        let mut lowest = f32::MAX;
        let mut behind: HashSet<(i32, i32, i32)> = HashSet::new();
        for list in marks.iter().filter(|l| l.first().is_some_and(|m| m.team == enemy)) {
            if list.iter().all(|m| (m.at - *at).length() > 25.0) {
                continue;
            }
            lowest = lowest.min(list.iter().map(|m| m.at.y).fold(f32::MAX, f32::min));
            let Some(first) = list.iter().find(|m| (m.at - *at).length() < 25.0 && sees(scene, m.at + eye, *at + eye)) else { continue };
            watch += 1;
            let to = *at - first.at;
            let angle = (first.way.dot(v3(to.x, 0.0, to.z) * (1.0 / flat(to).max(0.01)))).clamp(-1.0, 1.0).acos().to_degrees();
            // 同じ所から見つける道は 1 本と数える
            if (angle > 110.0 || to.length() < 3.0) && behind.insert(((first.at.x / 3.0).floor() as i32, (first.at.z / 3.0).floor() as i32, (first.at.y / 2.0).floor() as i32)) {
                from = first.at;
            }
            let bin = (((first.at.x - at.x).atan2(first.at.z - at.z) + PI) / (PI / 4.0)) as u32 % 8;
            ways |= 1 << bin;
        }
        let behind = behind.len();
        let ways = ways.count_ones() as usize;
        let dark = *light < median * 0.35;
        let high = at.y > lowest + 1.5 && watch >= 2;
        let score = behind * 2 + if watch >= 3 && ways <= 2 { 3 } else { 0 } + if dark { 2 } else { 0 } + if high { 2 } else { 0 };
        Camp { at: *at, score, behind, watch, ways, dark, high, from }
    });
    camps.sort_by(|a, b| b.score.cmp(&a.score).then(b.behind.cmp(&a.behind)));
    let mut shown: Vec<Vec3> = Vec::new();
    for camp in camps.iter().filter(|c| c.score >= 4) {
        if shown.iter().any(|s| (*s - camp.at).length() < 5.0) {
            continue;
        }
        let mut why = Vec::new();
        if camp.behind > 0 {
            why.push(format!("相手が背後か 3 m 以内で初めて気づく入り方 {} 通り", camp.behind));
        }
        if camp.watch >= 3 && camp.ways <= 2 {
            why.push(format!("相手の道 {} 本を見張れるのに、見られる向きは {} つ", camp.watch, camp.ways));
        }
        if camp.dark {
            why.push("暗い".into());
        }
        if camp.high {
            why.push("道より高い".into());
        }
        let n = shown.len() + 1;
        println!("  △ ({:.1}, {:.1}, {:.1}) {}", camp.at.x, camp.at.y, camp.at.z, why.join("、"));
        let target = if camp.behind > 0 { camp.from } else { camp.at + v3(0.0, 0.0, 1.0) };
        println!("      芋から: {}", shot(&format!("camp-{n}"), camp.at, yaw_to(camp.at, target), 0.0));
        if camp.behind > 0 {
            println!("      道から: {}", shot(&format!("camp-{n}-from"), camp.from, yaw_to(camp.from, camp.at), pitch_to(camp.from + eye, camp.at + eye)));
        }
        shown.push(camp.at);
        if shown.len() == 12 {
            break;
        }
    }
    if shown.is_empty() {
        println!("  なし");
    }
    println!();
}

// 1 面に 1 枚貼る材質（meters なし）の貼り方
fn report_materials(level: &Level, scene: &Scene) {
    println!("## 材質の貼り方（meters のない材質）");
    struct Use {
        thin: Vec<(usize, Vec3, f32, f32)>, // 立体、中心、幅、高さ
        stretched: Vec<(usize, Vec3, f32)>,
        widest: f32,
        per_solid: HashMap<usize, usize>,
    }
    let mut uses: HashMap<&str, Use> = HashMap::new();
    for part in level.parts.iter().filter(|p| p.round.is_none()) {
        let face = &part.face;
        let name = level.used[face.texture].as_str();
        if level.settings(face.texture).is_none_or(|m| m.meters.is_some()) {
            continue;
        }
        let middle = face.points.iter().fold(Vec3::default(), |a, p| a + *p) * (1.0 / face.points.len() as f32);
        if !level.playable(middle + face.normal * 0.05) {
            continue; // 捨てられる面
        }
        let entry = uses.entry(name).or_insert_with(|| Use { thin: Vec::new(), stretched: Vec::new(), widest: 0.0, per_solid: HashMap::new() });
        let (short, long) = (face.width.min(face.height), face.width.max(face.height));
        // 絵の形に比べて、面がどれだけ細長いか
        let shape = scene.textures.get(face.texture).map_or(1.0, |own| own.wide as f32 / own.tall as f32);
        let ratio = face.width.max(1e-3) / face.height.max(1e-3) / shape;
        let stretch = ratio.max(1.0 / ratio);
        entry.widest = entry.widest.max(short);
        *entry.per_solid.entry(part.solid).or_default() += 1;
        if short < 0.25 && long / short.max(1e-3) > 3.0 {
            // 1 cm に満たない面や短い縁は、遠目には線にしか見えない
            if short >= 0.03 && long >= 0.5 {
                entry.thin.push((part.solid, middle, face.width, face.height));
            }
        } else if stretch > 1.6 && face.points.len() == 4 {
            entry.stretched.push((part.solid, middle, stretch));
        }
    }
    // 模様の濃淡（明るさの標準偏差）。ほぼ 1 色なら、伸びても縁に出ても目立たない
    let plain = |name: &str| {
        let Some(texture) = level.used.iter().position(|u| u == name).and_then(|i| scene.textures.get(i)) else { return false };
        let values: Vec<f32> = texture.colors().step_by(7).map(|[r, g, b]| r as f32 * 0.2126 + g as f32 * 0.7152 + b as f32 * 0.0722).collect();
        let mean = values.iter().sum::<f32>() / values.len().max(1) as f32;
        (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / values.len().max(1) as f32).sqrt() < 10.0
    };
    let mut names: Vec<&&str> = uses.keys().filter(|n| !plain(n)).collect();
    // 目立つ順（厚みの面の一番大きいもの）
    let size = |n: &&&str| uses[**n].thin.iter().map(|t| t.2 * t.3).fold(0.0f32, f32::max);
    names.sort_by(|a, b| size(b).total_cmp(&size(a)).then(a.cmp(b)));
    let mut quiet = true;
    for name in names {
        let entry = &uses[*name];
        let counts: Vec<usize> = entry.per_solid.values().copied().collect();
        let few = counts.iter().filter(|c| **c <= 2).count();
        let many: Vec<(&usize, &usize)> = entry.per_solid.iter().filter(|(_, c)| **c >= 4).collect();
        // 縁（厚み）の面に出ているのは、ほかに大きな面で使っている材質だけを見る
        let mut thin: Vec<_> = entry.thin.iter().filter(|_| entry.widest >= 0.3).collect();
        thin.sort_by(|a, b| (b.2 * b.3).total_cmp(&(a.2 * a.3)));
        let mut lines = Vec::new();
        if !thin.is_empty() {
            let (_, p, w, h) = thin[0];
            lines.push(format!("厚みの面にも出ている {} 面（一番大きいのは ({:.1}, {:.1}, {:.1}) の {w:.2}×{h:.2} m）", thin.len(), p.x, p.y, p.z));
        }
        if few > 0 && !many.is_empty() {
            let (solid, count) = many[0];
            let p = level.solids[*solid].min;
            lines.push(format!("ほかでは 1〜2 面なのに、立体 {} 個で {count} 面以上（例: ({:.1}, {:.1}, {:.1}) の立体）", many.len(), p.x, p.y, p.z));
        }
        if !entry.stretched.is_empty() {
            let worst = entry.stretched.iter().max_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
            lines.push(format!("縦横比 1.6 を超えて伸びる面 {} 面（最大 {:.1} 倍、({:.1}, {:.1}, {:.1})）", entry.stretched.len(), worst.2, worst.1.x, worst.1.y, worst.1.z));
        }
        for line in &lines {
            println!("  △ {name}: {line}");
            quiet = false;
        }
    }
    if quiet {
        println!("  気になる所なし");
    }
    println!();
}

// 同じ平面で重なる、材質の違う 2 つの面。描画は番号の小さい方だけを描くので、片方の模様が消える
fn report_overlap(level: &Level) {
    println!("## 同じ平面で重なる面（片方の模様しか描かれない）");
    let key = |n: Vec3, d: f32| ((n.x * 100.0).round() as i32, (n.y * 100.0).round() as i32, (n.z * 100.0).round() as i32, (d * 1000.0).round() as i32);
    let mut planes: HashMap<(i32, i32, i32, i32), Vec<usize>> = HashMap::new();
    for (i, part) in level.parts.iter().enumerate() {
        planes.entry(key(part.face.normal, part.face.distance)).or_default().push(i);
    }
    let span = |i: usize, axis: Vec3| level.parts[i].face.points.iter().map(|p| axis.dot(*p)).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let buried = |p: Vec3| level.solids.iter().any(|s| s.planes.iter().all(|(n, d)| n.dot(p) < *d));
    let mut found: Vec<(Vec3, f32, String, String)> = Vec::new();
    for (k, list) in &planes {
        let mut group = list.clone();
        if let Some(more) = planes.get(&(k.0, k.1, k.2, k.3 + 1)) {
            group.extend(more);
        }
        let normal = level.parts[list[0]].face.normal;
        let u = if normal.y.abs() > 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) }.cross(normal).unit();
        let w = normal.cross(u);
        for (a, &i) in list.iter().enumerate() {
            for &j in group.iter().skip(a + 1) {
                let (pi, pj) = (&level.parts[i], &level.parts[j]);
                if pi.solid == pj.solid || pi.face.texture == pj.face.texture || pi.face.normal.dot(pj.face.normal) < 0.999 || (pi.face.distance - pj.face.distance).abs() > 0.001 {
                    continue;
                }
                let ((a0, a1), (b0, b1)) = (span(i, u), span(j, u));
                let ((c0, c1), (d0, d1)) = (span(i, w), span(j, w));
                let (x0, x1, y0, y1) = (a0.max(b0), a1.min(b1), c0.max(d0), c1.min(d1));
                let overlap = (x1 - x0).max(0.0) * (y1 - y0).max(0.0);
                if overlap < 0.0025 {
                    continue;
                }
                let middle = normal * pi.face.distance + u * ((x0 + x1) / 2.0) + w * ((y0 + y1) / 2.0);
                let front = middle + normal * 0.02;
                if !level.playable(front) || buried(front) {
                    continue; // 見えない所
                }
                found.push((middle, overlap, level.used[pi.face.texture].clone(), level.used[pj.face.texture].clone()));
            }
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut shown: Vec<Vec3> = Vec::new();
    for (p, overlap, a, b) in &found {
        if shown.iter().any(|s| (*s - *p).length() < 1.0) {
            continue;
        }
        println!("  ✗ ({:.2}, {:.2}, {:.2}) {a} と {b}、{overlap:.2} m²", p.x, p.y, p.z);
        shown.push(*p);
        if shown.len() == 10 {
            break;
        }
    }
    if shown.is_empty() {
        println!("  なし");
    } else if found.len() > shown.len() {
        println!("  ほか {} 組", found.len() - shown.len());
    }
    println!();
}

// 立てるのに、目が areas の外に出る所。外の面は捨てられるので、穴が見える
fn report_outside(level: &Level, nav: &Nav) {
    println!("## areas の外に立てる所");
    let mut spots: Vec<(Vec3, usize)> = Vec::new();
    for node in nav.nodes.iter().filter(|n| !level.playable(n.at + v3(0.0, EYE, 0.0))) {
        match spots.iter_mut().find(|s| (s.0 - node.at).length() < 3.0) {
            Some(spot) => spot.1 += 1,
            None => spots.push((node.at, 1)),
        }
    }
    spots.sort_by(|a, b| b.1.cmp(&a.1));
    for (p, count) in spots.iter().take(10) {
        println!("  ✗ ({:.1}, {:.1}, {:.1}) 付近 {:.1} m²", p.x, p.y, p.z, *count as f32 * 0.0625);
    }
    if spots.is_empty() {
        println!("  なし");
    }
}
