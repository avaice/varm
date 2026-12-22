// 手に持った物の絵を作る。光の来る向きごとに分けて描いておき、ゲームが、その場の明るさに合わせて混ぜる
//   gun <出力.bin> [--weapon rifle|sniper|pistol|turntable|scratch] [--samples 数] [--fine 縦横 2 倍の出力.bin] [--png ファイル] [--part 左,上,右,下]
// --part は、形を直しながら確かめるときに、画面の一部（0〜1）だけを描く
use canvas::encode_png;
use std::f32::consts::{PI, TAU};
use varm::light::{decode, encode};
use varm::math::{Vec3, v3};
use varm::sprite::{Disc, LAYERS, LOBES, OFF, Sprite, lobes};
use varm::work::Workers;
use varm_tools::arms::finish::{Finish, height, look};
use varm_tools::arms::{NEAR, Scene, Stuff, WAYS, WEAPONS, Weapon, slope, wear};
use varm_tools::threads::Threads;

const HALF_HEIGHT: f32 = 0.6225; // 銃を写すときの縦の視野の半分の tan。手に持った銃は視野と関係なく描く
const UNIT: usize = 768; // 画面の高さいっぱいを、この画素数として描く。1024×768 では、絵の 1 画素が画面の 1 画素になる
const HIGH: usize = UNIT * 2; // 2 倍の細かさで描いてから縮める
const WIDE: usize = HIGH * 16 / 9;
const SCALE: f32 = HALF_HEIGHT * 2.0 / HIGH as f32;
const FAR: f32 = 1.6;
const LAMP: usize = LOBES;
const WHITE: Vec3 = v3(1.0, 1.0, 1.0);

// 光の向きごとの、返ってくる光
type Light = [Vec3; LAYERS];

// 光の線が当たる距離と材質
fn march(scene: Scene, from: Vec3, dir: Vec3, mut t: f32, far: f32) -> Option<(f32, Stuff)> {
    for _ in 0..240 {
        let (d, stuff) = scene(from + dir * t);
        if d < 0.00005 + t * 0.00006 {
            return Some((t, stuff));
        }
        t += d * 0.8;
        if t > far {
            break;
        }
    }
    None
}

// 画素の中の点や、反射の向きを選ぶ数。4 次元ずつの、かたよりの少ない列（Sobol 列をかき混ぜたもの）
struct Dots {
    ways: [[u32; 32]; 4],
}

fn scramble(v: u32, seed: u32) -> u32 {
    let mut x = v.reverse_bits().wrapping_add(seed);
    for k in [0x6C50_B47C, 0xB82F_1E52, 0xC7AF_E638, 0x8D22_F6E6] {
        x ^= x.wrapping_mul(k);
    }
    x.reverse_bits()
}

fn hash(a: u32, b: u32) -> u32 {
    let mut h = a ^ b.wrapping_mul(0x9E37_79B9).wrapping_add(a << 6).wrapping_add(a >> 2);
    h = (h ^ h >> 16).wrapping_mul(0x45D9_F3B5);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h ^ h >> 16
}

impl Dots {
    fn new() -> Dots {
        // 次元ごとの、多項式の次数と係数と、始めの数
        let ways = [(0, 0, vec![]), (1, 0, vec![1]), (2, 1, vec![1, 3]), (3, 1, vec![1, 3, 1])].map(|(s, a, m): (usize, u32, Vec<u32>)| {
            let mut v = [0u32; 32];
            for i in 0..32 {
                v[i] = if s == 0 {
                    1 << (31 - i)
                } else if i < s {
                    m[i] << (31 - i)
                } else {
                    (1..s).fold(v[i - s] ^ v[i - s] >> s, |sum, k| sum ^ (a >> (s - 1 - k) & 1) * v[i - k])
                };
            }
            v
        });
        Dots { ways }
    }

    // seed の画素の index 番目の道の、set 組目の 4 つの数
    fn four(&self, seed: u32, index: u32, set: u32) -> [f32; 4] {
        let seed = hash(seed, set);
        let index = scramble(index, seed);
        std::array::from_fn(|k| {
            let value = (0..32).filter(|bit| index >> bit & 1 == 1).fold(0, |sum, bit| sum ^ self.ways[k][bit]);
            (scramble(value, hash(seed, k as u32 + 1)) >> 8) as f32 / (1u32 << 24) as f32
        })
    }
}

fn tangents(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.y.abs() > 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
    let a = a.cross(n).unit();
    (a, n.cross(a))
}

fn times(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.x * b.x, a.y * b.y, a.z * b.z)
}

// 光が当たった 1 点の性質
struct Spot {
    n: Vec3,    // 細かい凹凸まで含めた向き
    flat: Vec3, // 形の向き
    albedo: Vec3,
    shine: Vec3, // 正面からの照り返し
    alpha: f32,
    fuzz: f32, // 布の毛羽。斜めから見ると明るい
    across: Vec3,
    glow: Option<Vec3>,
}

// detail なら、細かい凹凸と、角の擦れや汚れまで調べる
fn spot(scene: Scene, p: Vec3, stuff: &Stuff, detail: bool) -> Spot {
    let hits = WAYS.map(|way| scene(p + way * NEAR));
    let out = slope(hits.map(|hit| hit.0));
    let steep = out.length().max(1e-3);
    let flat = out * (1.0 / steep);
    let (mut n, mut edge, mut hollow) = (flat, 0.0, 0.0);
    if detail {
        let bumps = std::array::from_fn::<f32, 4, _>(|k| if hits[k].1.finish == stuff.finish { height(p + WAYS[k] * NEAR, flat, &hits[k].1) } else { height(p, flat, stuff) });
        let tilt = slope(bumps);
        n = (flat - (tilt - flat * flat.dot(tilt))).unit();
        (edge, hollow) = wear(|p| scene(p).0, p, flat, steep);
    }
    let seen = look(p, flat, stuff, edge, hollow);
    let rough = seen.rough.clamp(0.06, 1.0);
    Spot {
        n,
        flat,
        albedo: seen.color * (1.0 - seen.metal),
        shine: seen.color * seen.metal + WHITE * (0.04 * (1.0 - seen.metal)),
        alpha: rough * rough,
        fuzz: if matches!(stuff.finish, Finish::Knit | Finish::Suede | Finish::Cloth) { 0.9 } else { 0.0 },
        across: stuff.across,
        glow: (stuff.finish == Finish::Lamp).then_some(stuff.color),
    }
}

impl Spot {
    fn fresnel(&self, cos: f32) -> Vec3 {
        let grazing = (1.0 - cos).clamp(0.0, 1.0).powi(5) * (1.0 - self.alpha * 0.8);
        self.shine + (WHITE - self.shine) * grazing
    }

    fn hidden(&self, cos: f32) -> f32 {
        let a2 = self.alpha * self.alpha;
        2.0 * cos / (cos + (a2 + (1.0 - a2) * cos * cos).sqrt())
    }

    // 細い溝のある面では、溝に直角な向きへ、面の傾きを散らす
    fn tilted(&self, u: f32) -> Vec3 {
        if self.across.dot(self.across) == 0.0 {
            return self.n;
        }
        // 正規分布に近い、つり鐘形
        let bell = (u.clamp(0.0005, 0.9995) / (1.0 - u.clamp(0.0005, 0.9995))).ln() * 0.55;
        (self.n + self.across * bell).unit()
    }

    // 鏡のような反射。新しい向きと、掛かる割合
    fn mirror(&self, dir: Vec3, u: [f32; 4]) -> Option<(Vec3, Vec3)> {
        let n = self.tilted(u[2]);
        let (a, b) = tangents(n);
        let view = v3(-dir.dot(a), -dir.dot(b), (-dir.dot(n)).max(0.02)).unit();
        // 見えている向きの小さな面だけから選ぶ
        let wide = v3(view.x * self.alpha, view.y * self.alpha, view.z).unit();
        let side = wide.x.hypot(wide.y);
        let s = if side > 1e-5 { v3(-wide.y / side, wide.x / side, 0.0) } else { v3(1.0, 0.0, 0.0) };
        let t = wide.cross(s);
        let (r, turn) = (u[0].sqrt(), u[1] * TAU);
        let x = r * turn.cos();
        let mid = 0.5 * (1.0 + wide.z);
        let y = (1.0 - mid) * (1.0 - x * x).max(0.0).sqrt() + mid * r * turn.sin();
        let h = s * x + t * y + wide * (1.0 - x * x - y * y).max(0.0).sqrt();
        let h = v3(h.x * self.alpha, h.y * self.alpha, h.z.max(1e-4)).unit();
        let cos = view.dot(h).max(0.0);
        let out = h * (2.0 * cos) - view;
        let way = a * out.x + b * out.y + n * out.z;
        (out.z > 0.0 && way.dot(self.flat) > 0.0).then(|| (way.unit(), self.fresnel(cos) * self.hidden(out.z)))
    }

    // 表面で散らばる光
    fn spread(&self, dir: Vec3, u: f32, v: f32) -> Option<(Vec3, Vec3)> {
        let (a, b) = tangents(self.n);
        let (r, turn) = (u.sqrt(), v * TAU);
        let way = a * (r * turn.cos()) + b * (r * turn.sin()) + self.n * (1.0 - u).max(0.0).sqrt();
        (way.dot(self.flat) > 0.0).then(|| (way.unit(), self.scatter(dir)))
    }

    fn scatter(&self, dir: Vec3) -> Vec3 {
        let cos = (-dir.dot(self.n)).clamp(0.0, 1.0);
        let pass = WHITE - self.fresnel(cos);
        times(self.albedo, pass) * (1.0 + self.fuzz * (1.0 - cos).powi(3))
    }
}

// それぞれの向きから来る光の形。写り込みに輪郭が出るように、半分ほどを明るい板の形に寄せる
fn sky(dir: Vec3) -> [f32; LOBES] {
    // 板の中なら 1。縁は少しぼかす
    let panel = |u: f32, v: f32, at: (f32, f32), half: (f32, f32), soft: f32| {
        let edge = |d: f32, half: f32| ((half - d.abs()) / soft + 0.5).clamp(0.0, 1.0);
        edge(u - at.0, half.0) * edge(v - at.1, half.1)
    };
    let [right, left, up, down, front, back] = lobes(dir);
    let side = |d: f32| 1.0 / d.abs().max(1e-3);
    let (x, y, z) = (side(dir.x), side(dir.y), side(dir.z));
    // 板の明るさは、向きごとの光の合計が変わらないように決めてある（tests）
    let shape = |lit: f32, base: f32, gain: f32| base + gain * lit;
    [
        right * shape(panel(dir.y * x, dir.z * x, (0.30, 0.0), (0.20, 1.30), 0.10), 0.62, 1.928),
        left * shape(panel(dir.y * x, dir.z * x, (0.42, 0.10), (0.30, 1.10), 0.12), 0.58, 1.733),
        up * shape(panel(dir.x * y, dir.z * y, (-0.22, 0.10), (0.26, 0.95), 0.10), 0.55, 1.800),
        down,
        front * shape(panel(dir.x * z, dir.y * z, (0.0, 0.35), (0.65, 0.28), 0.12), 0.66, 1.719),
        back * shape(panel(dir.x * z, dir.y * z, (-0.35, 0.50), (0.45, 0.35), 0.15), 0.72, 2.137),
    ]
}

struct Studio<'a> {
    weapon: &'a Weapon,
    dots: Dots,
}

impl Studio<'_> {
    // 目から dir の向きに見える光。何にも当たらなければ None
    fn view(&self, eye: Vec3, dir: Vec3, seed: u32, index: u32) -> Option<Light> {
        let scene = self.weapon.scene;
        let (t, stuff) = march(scene, eye, dir, 0.04, FAR)?;
        let p = eye + dir * t;
        let mut out = Light::default();
        let s = spot(scene, p, &stuff, true);
        if let Some(glow) = s.glow {
            out[LAMP] = out[LAMP] + glow;
        }
        let u = self.dots.four(seed, index, 1);
        self.lamp(p, dir, &s, WHITE, (u[2], u[3]), &mut out);
        // 初めに当たった所では、照り返しと、散らばる光の、両方をたどる
        self.follow(p, &s, s.mirror(dir, u), seed, index, 2, &mut out);
        if s.albedo.x + s.albedo.y + s.albedo.z > 0.0 {
            let u = self.dots.four(seed, index, 7);
            self.follow(p, &s, s.spread(dir, u[0], u[1]), seed, index, 8, &mut out);
        }
        Some(out)
    }

    fn follow(&self, p: Vec3, from: &Spot, way: Option<(Vec3, Vec3)>, seed: u32, index: u32, set: u32, out: &mut Light) {
        let Some((mut dir, mut through)) = way else { return };
        let mut p = p + from.flat * 0.0003;
        for depth in 0..4 {
            let Some((t, stuff)) = march(self.weapon.scene, p, dir, 0.0, FAR) else {
                let parts = sky(self.weapon.turn(dir));
                (0..LOBES).for_each(|i| out[i] = out[i] + through * parts[i]);
                return;
            };
            p = p + dir * t;
            let s = spot(self.weapon.scene, p, &stuff, false);
            if let Some(glow) = s.glow {
                out[LAMP] = out[LAMP] + times(through, glow);
            }
            let u = self.dots.four(seed, index, set + depth);
            if depth == 0 {
                self.lamp(p, dir, &s, through, (u[1], u[2]), out);
            }
            // ここからは、どちらか片方だけをたどる
            let (bright, soft) = (s.shine.y + 0.1, s.albedo.y);
            let chance = bright / (bright + soft);
            let next = if u[3] < chance {
                s.mirror(dir, [u[0], u[1], u[2], 0.0]).map(|(way, part)| (way, part * (1.0 / chance)))
            } else {
                s.spread(dir, u[0], u[1]).map(|(way, part)| (way, part * (1.0 / (1.0 - chance))))
            };
            let Some((way, part)) = next else { return };
            (dir, through) = (way, times(through, part));
            if through.x.max(through.y).max(through.z) < 0.004 {
                return;
            }
            p = p + s.flat * 0.0003;
        }
    }

    // 物に付いた明かりから、じかに届く光
    fn lamp(&self, p: Vec3, dir: Vec3, s: &Spot, through: Vec3, u: (f32, f32), out: &mut Light) {
        let lamp = &self.weapon.lamp;
        let to = lamp.at - p;
        let far = to.length();
        if far < lamp.radius * 1.05 {
            return;
        }
        let edge = (1.0 - (lamp.radius / far).powi(2)).sqrt();
        let (cos, turn) = (1.0 - u.0 * (1.0 - edge), u.1 * TAU);
        let sin = (1.0 - cos * cos).max(0.0).sqrt();
        let (a, b) = tangents(to * (1.0 / far));
        let way = (a * (turn.cos() * sin) + b * (turn.sin() * sin) + to * (cos / far)).unit();
        let facing = way.dot(s.n);
        if facing <= 0.0 || way.dot(s.flat) <= 0.0 || march(self.weapon.scene, p + s.flat * 0.0003, way, 0.0, far - lamp.radius).is_some() {
            return;
        }
        let h = (way - dir).unit();
        let (view, half) = ((-dir.dot(s.n)).max(0.02), h.dot(s.n).max(0.0));
        let a2 = s.alpha * s.alpha;
        let spike = a2 / (PI * (half * half * (a2 - 1.0) + 1.0).powi(2));
        let shine = s.fresnel(h.dot(way)) * (spike * s.hidden(facing) * s.hidden(view) / (4.0 * facing * view)).min(30.0);
        let solid = TAU * (1.0 - edge);
        let light = lamp.power * (0.0625 / (lamp.radius * lamp.radius) * solid * facing);
        out[LAMP] = out[LAMP] + times(times(through, shine + s.scatter(dir) * (1.0 / PI)), light);
    }

    // 画素の中心を通る線が回るラベルに当たれば、ラベルの上の位置。x と y は、2 倍の細かさの画素での中心
    fn label(&self, eye: Vec3, x: f32, y: f32) -> u16 {
        let Some((center, size)) = self.weapon.disc else { return OFF };
        let dir = self.weapon.back(ray(x, y));
        match march(self.weapon.scene, eye, dir, 0.04, FAR) {
            Some((t, stuff)) if stuff.finish == Finish::Label => {
                let local = eye + dir * t - center;
                let angle = (local.z.atan2(local.x) / TAU).rem_euclid(1.0) * 256.0;
                let radius = (local.x.hypot(local.z) / size * 255.0).min(255.0);
                (angle as u16 & 255) << 8 | radius as u16
            }
            _ => OFF,
        }
    }
}

fn ray(x: f32, y: f32) -> Vec3 {
    v3((x - WIDE as f32 * 0.5) * SCALE, (HIGH as f32 * 0.5 - y) * SCALE, 1.0).unit()
}

// 1 画素の、光の向きごとの色と、物のある割合
#[derive(Clone, Copy, Default)]
struct Cell {
    light: Light,
    cover: f32,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("gun <出力.bin> [--weapon rifle|sniper|pistol|turntable|scratch] [--samples 数] [--fine 縦横 2 倍の出力.bin] [--png ファイル] [--part 左,上,右,下]")?;
    let (mut samples, mut png, mut fine, mut weapon, mut part) = (32, None, None, &WEAPONS[0], vec![0.0, 0.0, 1.0, 1.0]);
    while let Some(option) = args.next() {
        let value = args.next().ok_or(format!("{option} の値がありません"))?;
        match option.as_str() {
            "--samples" => samples = value.parse().map_err(|_| "--samples は数で書きます")?,
            "--png" => png = Some(value),
            "--fine" => fine = Some(value),
            "--part" => part = value.split(',').filter_map(|v| v.parse::<f32>().ok()).collect(),
            "--weapon" => weapon = WEAPONS.iter().find(|w| w.name == value).ok_or(format!("unknown weapon: {value}"))?,
            _ => return Err(format!("unknown option: {option}")),
        }
    }
    let &[left, top, right, bottom] = &part[..] else { return Err("--part は、左,上,右,下を 0〜1 で書きます".into()) };
    let studio = Studio { weapon, dots: Dots::new() };
    let eye = weapon.back(-weapon.place);
    let mut cells = vec![Cell::default(); WIDE * HIGH];
    Threads::new().each(cells.chunks_mut(WIDE).enumerate().collect(), |(y, row)| {
        if !(top..=bottom).contains(&(y as f32 / HIGH as f32)) {
            return;
        }
        for (x, cell) in row.iter_mut().enumerate().filter(|(x, _)| (left..=right).contains(&(*x as f32 / WIDE as f32))) {
            let seed = (y * WIDE + x) as u32;
            let shoot = |dx: f32, dy: f32| weapon.back(ray(x as f32 + dx, y as f32 + dy));
            // まわりの 5 点が外れたら、何もない所とみなす
            if [(0.5, 0.5), (-0.5, -0.5), (1.5, -0.5), (-0.5, 1.5), (1.5, 1.5)].iter().all(|(dx, dy)| march(weapon.scene, eye, shoot(*dx, *dy), 0.04, FAR).is_none()) {
                continue;
            }
            for i in 0..samples {
                // 画素の中心のまわりに、つり鐘形に散らす
                let u = studio.dots.four(seed, i, 0);
                let (r, turn) = (0.46 * (-2.0 * (1.0 - u[0]).max(1e-6).ln()).sqrt(), u[1] * TAU);
                if let Some(light) = studio.view(eye, shoot(0.5 + r * turn.cos(), 0.5 + r * turn.sin()), seed, i) {
                    // 極端に明るい点は、粒になって残るので抑える
                    (0..LAYERS).for_each(|k| cell.light[k] = cell.light[k] + v3(light[k].x.min(9.0), light[k].y.min(9.0), light[k].z.min(9.0)));
                    cell.cover += 1.0;
                }
            }
            let part = 1.0 / f32::max(cell.cover, 1.0);
            cell.light.iter_mut().for_each(|c| *c = *c * part);
            cell.cover /= samples as f32;
        }
    });
    let half: Vec<Cell> = (0..WIDE / 2 * (HIGH / 2)).map(|i| {
        let at = i / (WIDE / 2) * 2 * WIDE + i % (WIDE / 2) * 2;
        let four = [at, at + 1, at + WIDE, at + WIDE + 1].map(|i| cells[i]);
        let cover = four.iter().map(|c| c.cover).sum::<f32>();
        let light = std::array::from_fn(|k| four.iter().fold(Vec3::default(), |sum, c| sum + c.light[k] * c.cover) * (1.0 / cover.max(1e-6)));
        Cell { light, cover: cover * 0.25 }
    }).collect();
    if let Some(path) = fine {
        save(&path, &sprite(&studio, eye, &cells, WIDE, 1.0)?)?;
    }
    let small = sprite(&studio, eye, &half, WIDE / 2, 2.0)?;
    if let Some(path) = png {
        std::fs::write(&path, show(&small)).map_err(|e| format!("{path}: {e}"))?;
    }
    save(&out, &small)
}

// 描いた絵から、物の写っている範囲を切り出す。step は、2 倍の細かさの画素での 1 画素の大きさ
fn sprite(studio: &Studio, eye: Vec3, cells: &[Cell], wide: usize, step: f32) -> Result<Sprite, String> {
    let high = cells.len() / wide;
    let covered = |x: usize, y: usize| cells[y * wide + x].cover > 0.002;
    let left = (0..wide).find(|x| (0..high).any(|y| covered(*x, y))).ok_or("画面に入っていません")?;
    let right = (0..wide).rev().find(|x| (0..high).any(|y| covered(*x, y))).unwrap() + 1;
    let top = (0..high).find(|y| (left..right).any(|x| covered(x, *y))).unwrap();
    let (width, height) = (right - left, high - top);
    let cut: Vec<&Cell> = (top..high).flat_map(|y| &cells[y * wide + left..y * wide + right]).collect();
    let cover: Vec<u8> = cut.iter().map(|c| (c.cover * 255.0 + 0.5) as u8).collect();
    let lights = (0..LAYERS).map(|k| {
        let colors: Vec<[f32; 4]> = cut.iter().map(|c| {
            let [r, g, b] = [c.light[k].x, c.light[k].y, c.light[k].z].map(|v| v * c.cover);
            [r, g, b, c.cover]
        }).collect();
        widen(colors, width, height).iter().map(|[r, g, b, _]| (encode(*r) as u32) << 16 | (encode(*g) as u32) << 8 | encode(*b) as u32).collect()
    }).collect();
    // 回るラベルの画素を囲む範囲
    let spots: Vec<u16> = (0..cut.len()).map(|i| if cut[i].cover > 0.0 { studio.label(eye, ((left + i % width) as f32 + 0.5) * step, ((top + i / width) as f32 + 0.5) * step) } else { OFF }).collect();
    let marked: Vec<(usize, usize)> = (0..cut.len()).filter(|i| spots[*i] != OFF).map(|i| (i % width, i / width)).collect();
    let disc = (!marked.is_empty()).then(|| {
        let (x0, x1) = (marked.iter().map(|p| p.0).min().unwrap(), marked.iter().map(|p| p.0).max().unwrap() + 1);
        let (y0, y1) = (marked.iter().map(|p| p.1).min().unwrap(), marked.iter().map(|p| p.1).max().unwrap() + 1);
        Disc { left: x0, top: y0, width: x1 - x0, height: y1 - y0, spots: (y0..y1).flat_map(|y| spots[y * width + x0..y * width + x1].iter().copied()).collect() }
    });
    let tip = studio.weapon.turn(studio.weapon.muzzle) + studio.weapon.place;
    Ok(Sprite {
        width,
        height,
        unit: high as f32,
        at: (left as f32 - wide as f32 * 0.5, top as f32 - high as f32 * 0.5),
        muzzle: (tip.x / tip.z / (SCALE * step), -tip.y / tip.z / (SCALE * step)),
        cover,
        lights,
        disc,
    })
}

// 何もない所に、まわりの色を広げる。JPEG にしたときに、縁の色がにじまない。色には 4 番目の割合が掛けてあり、割って返す
fn widen(colors: Vec<[f32; 4]>, width: usize, height: usize) -> Vec<[f32; 4]> {
    if width == 1 && height == 1 {
        let [r, g, b, a] = colors[0];
        return vec![[r, g, b].map(|v| v / a.max(1e-9))].into_iter().map(|[r, g, b]| [r, g, b, 1.0]).collect();
    }
    let (wide, tall) = (width.div_ceil(2), height.div_ceil(2));
    let small: Vec<[f32; 4]> = (0..wide * tall).map(|i| {
        let (x, y) = (i % wide * 2, i / wide * 2);
        [(0, 0), (1, 0), (0, 1), (1, 1)].iter().filter(|(dx, dy)| x + dx < width && y + dy < height).fold([0.0; 4], |sum, (dx, dy)| {
            let c = colors[(y + dy) * width + x + dx];
            std::array::from_fn(|k| sum[k] + c[k])
        })
    }).collect();
    let small = widen(small, wide, tall);
    colors.iter().enumerate().map(|(i, c)| {
        // 縁の画素は、半端な割合の分だけ、まわりの色を混ぜる
        let near = small[i / width / 2 * wide + i % width / 2];
        let part = (c[3] * 4.0).min(1.0);
        std::array::from_fn(|k| if k == 3 { 1.0 } else { c[k] / c[3].max(1e-9) * part + near[k] * (1.0 - part) })
    }).collect()
}

fn save(path: &str, sprite: &Sprite) -> Result<(), String> {
    let data = sprite.write(|width, height, pixels| {
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 93).encode(&bytes, width as u16, height as u16, jpeg_encoder::ColorType::Rgb).expect("JPEG を作れません");
        out
    });
    println!("{path}: {}x{}, {} KB", sprite.width, sprite.height, data.len() / 1024);
    std::fs::write(path, data).map_err(|e| format!("{path}: {e}"))
}

// 見て確かめるための絵。上が、昼の外のような明かり。下に、向きごとの光を 1 枚ずつ並べる
fn show(sprite: &Sprite) -> Vec<u8> {
    let day = [v3(0.9, 0.8, 0.7), v3(0.7, 0.8, 0.95), v3(1.5, 1.45, 1.35), v3(0.35, 0.32, 0.28), v3(0.9, 0.9, 0.9), v3(0.6, 0.62, 0.65), Vec3::default()];
    let sets: Vec<Light> = std::iter::once(day).chain((0..LAYERS).map(|k| std::array::from_fn(|i| if i == k { WHITE } else { Vec3::default() }))).collect();
    let (width, height) = (sprite.width, sprite.height);
    let mut out = vec![0; width * 2 * height * sets.len().div_ceil(2)];
    for (index, set) in sets.iter().enumerate() {
        for i in 0..width * height {
            let color = (0..LAYERS).fold(Vec3::default(), |sum, k| {
                let p = sprite.lights[k][i];
                sum + times(v3(decode((p >> 16) as u8), decode((p >> 8) as u8), decode(p as u8)), set[k])
            });
            let a = sprite.cover[i] as f32 / 255.0;
            let film = |v: f32| ((v * (2.51 * v + 0.03) / (v * (2.43 * v + 0.59) + 0.14)).clamp(0.0, 1.0).powf(1.0 / 2.2) * a + 0.42 * (1.0 - a)) * 255.0;
            let [r, g, b] = [color.x, color.y, color.z].map(|v| film(v) as u32);
            out[(index / 2 * height + i / width) * width * 2 + index % 2 * width + i % width] = r << 16 | g << 8 | b;
        }
    }
    encode_png(width * 2, out.len() / (width * 2), &out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 板の形に寄せても、向きごとの光の合計は変わらないこと
    #[test]
    fn panels_keep_the_light() {
        let count = 400_000;
        let mut sums = [(0.0f64, 0.0f64); LOBES];
        for i in 0..count {
            let y = 1.0 - (i as f32 + 0.5) / count as f32 * 2.0;
            let turn = i as f32 * 2.399_963;
            let r = (1.0 - y * y).sqrt();
            let dir = v3(r * turn.cos(), y, r * turn.sin());
            let (all, parts) = (lobes(dir), sky(dir));
            (0..LOBES).for_each(|k| sums[k] = (sums[k].0 + all[k] as f64, sums[k].1 + parts[k] as f64));
        }
        let gains = sums.map(|(all, part)| part / all);
        assert!(gains.iter().all(|gain| (gain - 1.0).abs() < 0.02), "{gains:?}");
    }
}
