// 材質。色や照り返しのむら、角の擦れ、細かい凹凸を、場所から決める
use super::field::*;
use varm::math::{Vec3, v3};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Finish {
    Plain,
    Blued,    // 黒く染めた鋼。角は擦れて地金が出る
    Cast,     // 艶のない、ざらついた鋼
    Bare,     // 磨いた鋼
    Wood,     // 薄い板を重ねて、赤い塗料を塗った木。木目は z に沿う
    Bakelite, // 赤茶色の、まだらな樹脂
    Plastic,  // 細かい粒のある黒い樹脂
    Paint,    // 塗った金属や樹脂。角が欠けて下の黒が出る
    Knit,     // 手袋の布
    Suede,    // 手袋の当て革
    Cloth,    // 袖の布
    Brushed,  // 磨き筋のあるアルミ
    Vinyl,    // レコード
    Glass,
    Lamp,     // 自分で光る
    Label,    // 回るラベル。模様はゲームが掛ける
}

#[derive(Clone, Copy, Debug)]
pub struct Stuff {
    pub color: Vec3, // 金属なら、正面からの照り返しの色。ほかは地の色
    pub metal: f32,
    pub rough: f32,
    pub finish: Finish,
    pub at: (f32, f32), // 布の目をそろえるための、表面の上の位置（m）
    pub across: Vec3,   // 細い溝に直角な向き。溝の面はこの向きへ傾くので、照り返しが帯に伸びる
}

const fn stuff(color: Vec3, metal: f32, rough: f32, finish: Finish) -> Stuff {
    Stuff { color, metal, rough, finish, at: (0.0, 0.0), across: v3(0.0, 0.0, 0.0) }
}

pub const BLUED: Stuff = stuff(v3(0.105, 0.110, 0.124), 1.0, 0.33, Finish::Blued);
pub const COVER: Stuff = stuff(v3(0.130, 0.138, 0.156), 1.0, 0.27, Finish::Blued); // 上のふたや、よく触る所
pub const CAST: Stuff = stuff(v3(0.070, 0.073, 0.080), 1.0, 0.47, Finish::Cast);
pub const BLACK: Stuff = stuff(v3(0.030, 0.031, 0.034), 0.0, 0.40, Finish::Plastic);
pub const GRIP: Stuff = stuff(v3(0.024, 0.024, 0.026), 0.0, 0.58, Finish::Plastic);
pub const STEEL: Stuff = stuff(v3(0.46, 0.46, 0.45), 1.0, 0.30, Finish::Bare);
pub const DARK: Stuff = stuff(v3(0.115, 0.117, 0.126), 1.0, 0.31, Finish::Blued);
pub const WOOD: Stuff = stuff(v3(0.300, 0.082, 0.024), 0.0, 0.25, Finish::Wood);
pub const BAKELITE: Stuff = stuff(v3(0.150, 0.034, 0.012), 0.0, 0.24, Finish::Bakelite);
pub const SAND: Stuff = stuff(v3(0.360, 0.238, 0.117), 0.0, 0.46, Finish::Paint);
pub const GLOVE: Stuff = stuff(v3(0.046, 0.050, 0.043), 0.0, 0.80, Finish::Knit);
pub const SUEDE: Stuff = stuff(v3(0.125, 0.098, 0.064), 0.0, 0.72, Finish::Suede);
pub const SHELL: Stuff = stuff(v3(0.030, 0.031, 0.030), 0.0, 0.42, Finish::Plastic); // 指の付け根を守る樹脂
pub const CLOTH: Stuff = stuff(v3(0.100, 0.112, 0.060), 0.0, 0.92, Finish::Cloth);
pub const GLASS: Stuff = stuff(v3(0.03, 0.04, 0.06), 1.0, 0.05, Finish::Glass);
pub const SATIN: Stuff = stuff(v3(0.150, 0.166, 0.190), 1.0, 0.36, Finish::Cast);
pub const ALUMINUM: Stuff = stuff(v3(0.56, 0.57, 0.59), 1.0, 0.26, Finish::Brushed);
pub const CHROME: Stuff = stuff(v3(0.60, 0.61, 0.62), 1.0, 0.12, Finish::Plain);
pub const VINYL: Stuff = stuff(v3(0.045, 0.045, 0.050), 1.0, 0.20, Finish::Vinyl);
pub const LABEL: Stuff = stuff(v3(0.70, 0.70, 0.70), 0.0, 0.75, Finish::Label);
pub const SLIDE: Stuff = stuff(v3(0.092, 0.098, 0.110), 1.0, 0.36, Finish::Blued);
pub const FRAME: Stuff = stuff(v3(0.058, 0.061, 0.067), 1.0, 0.46, Finish::Cast);
pub const BLACKED: Stuff = stuff(v3(0.052, 0.054, 0.060), 1.0, 0.40, Finish::Blued);
pub const BARREL: Stuff = stuff(v3(0.200, 0.202, 0.208), 1.0, 0.25, Finish::Blued);
pub const WHITE: Stuff = stuff(v3(0.72, 0.72, 0.68), 0.0, 0.50, Finish::Plain);
pub const RUBBER: Stuff = stuff(v3(0.020, 0.020, 0.021), 0.0, 0.62, Finish::Plastic);
pub const LED_RED: Stuff = stuff(v3(1.60, 0.075, 0.040), 0.0, 0.30, Finish::Lamp);
pub const LED_GREEN: Stuff = stuff(v3(0.10, 1.30, 0.22), 0.0, 0.30, Finish::Lamp);
pub const LED_OFF: Stuff = stuff(v3(0.090, 0.012, 0.010), 0.0, 0.20, Finish::Plain);
pub const RED: Stuff = stuff(v3(0.42, 0.060, 0.045), 0.0, 0.50, Finish::Plain); // 安全装置の赤い点
pub const CARTRIDGE: Stuff = stuff(v3(0.62, 0.20, 0.035), 0.0, 0.45, Finish::Plain);

// 表面の 1 点の、むらまで含めた材質
#[derive(Clone, Copy)]
pub struct Look {
    pub color: Vec3,
    pub metal: f32,
    pub rough: f32,
}

// 板を重ねた木の、板の番号と、板の中の位置
fn ply(p: Vec3) -> (i32, f32) {
    let bent = p.x + 0.0011 * noise(v3(p.x * 30.0, p.y * 30.0, p.z * 11.0)) + 0.0004 * noise(v3(p.x * 80.0, p.y * 90.0, p.z * 40.0));
    let at = bent / 0.0017;
    (at.floor() as i32, at - at.floor())
}

// 木の目に沿って、細長く伸びたむら
fn grain(p: Vec3, ply: i32, fine: f32) -> f32 {
    let k = dice(ply, 7, 1) * 40.0;
    noise(v3(p.y * 420.0 * fine + k, p.x * 160.0 * fine, p.z * 16.0 * fine + k)) * 0.65 + noise(v3(p.y * 1100.0 * fine - k, p.x * 300.0, p.z * 34.0 * fine)) * 0.35
}

// edge は角の尖り具合、hollow はくぼみの深さ（どちらも 0〜1）
pub fn look(p: Vec3, n: Vec3, stuff: &Stuff, edge: f32, hollow: f32) -> Look {
    let Stuff { color, metal, rough, finish, at, .. } = *stuff;
    let blotch = murmur(p * 62.0, 3);
    match finish {
        Finish::Blued | Finish::Cast => {
            let fine = murmur(p * 260.0, 2);
            // 手に触れる所ほど、つやが出る
            let mut color = color * (1.0 + blotch * 0.30 + fine * 0.10);
            let mut rough = rough * (1.0 + blotch * 0.28 + fine * 0.12);
            // 傷。向きの違う 2 組
            let flat = if n.x.abs() > n.y.abs().max(n.z.abs()) { (p.z, p.y) } else if n.y.abs() > n.z.abs() { (p.z, p.x) } else { (p.x, p.y) };
            let nick = scratches(flat.0 * 0.7, flat.1, 0.016, 0.00022, 3).max(scratches(flat.0, flat.1 * 0.8, 0.009, 0.00016, 5) * 0.6);
            let gain = if finish == Finish::Blued { 1.0 } else { 0.55 };
            // 角は、染めが落ちて地金が見える
            let worn = ease(0.22, 0.52, edge + blotch * 0.20 + fine * 0.14) * (0.55 + 0.45 * ease(-0.5, 0.4, murmur(p * 24.0, 2)));
            let bare = (worn * 0.85).max(nick * 0.30) * gain;
            color = blur(color, v3(0.42, 0.415, 0.40), bare);
            rough = mix(rough, 0.30, bare);
            // くぼみに溜まった油とほこり
            let dirt = ease(0.35, 0.95, hollow + blotch * 0.25) * 0.65;
            color = blur(color, v3(0.030, 0.027, 0.023), dirt);
            Look { color, metal: metal * (1.0 - dirt * 0.6), rough: mix(rough, 0.72, dirt).clamp(0.08, 1.0) }
        }
        Finish::Bare => {
            let fine = murmur(p * 300.0, 2);
            let dirt = ease(0.4, 1.0, hollow + blotch * 0.2) * 0.6;
            Look { color: blur(color * (1.0 + blotch * 0.18), v3(0.05, 0.04, 0.032), dirt), metal, rough: (rough * (1.0 + fine * 0.25 + blotch * 0.2) + dirt * 0.3).clamp(0.08, 1.0) }
        }
        Finish::Wood => {
            let (index, inside) = ply(p);
            let tone = dice(index, 3, 9);
            let line = grain(p, index, 1.0);
            // 板ごとの濃さ、木目、板のあいだの糊の線
            let glue = 1.0 - ease(0.0, 0.10, inside.min(1.0 - inside));
            let depth = (0.50 + (tone - 0.5) * 0.80 + line * 0.42 + blotch * 0.14).clamp(0.0, 1.0);
            let light = v3(color.x * 1.55, color.y * 1.75, color.z * 1.7);
            let dark = v3(color.x * 0.52, color.y * 0.40, color.z * 0.42);
            let mut wood = blur(dark, light, depth) * (1.0 - glue * 0.35);
            // 導管の細い溝
            let pore = ease(0.42, 0.75, grain(p, index + 31, 1.7));
            wood = wood * (1.0 - pore * 0.40);
            // 角は塗りが薄くなって、白っぽい木が出る。くぼみには汚れが溜まる
            let worn = ease(0.30, 0.62, edge + blotch * 0.22);
            wood = blur(wood, v3(0.46, 0.25, 0.115) * (0.8 + depth * 0.4), worn * 0.62);
            let dirt = ease(0.35, 0.95, hollow + blotch * 0.2);
            wood = blur(wood, v3(0.030, 0.014, 0.008), dirt * 0.65);
            Look { color: wood, metal, rough: (rough * (1.0 + blotch * 0.35) + pore * 0.12 + worn * 0.25 + dirt * 0.3).clamp(0.10, 1.0) }
        }
        Finish::Bakelite => {
            let swirl = murmur(v3(p.x * 70.0, p.y * 95.0 + murmur(p * 40.0, 2) * 2.0, p.z * 70.0), 4);
            let deep = blur(color, v3(0.050, 0.010, 0.005), ease(-0.15, 0.5, swirl) * 0.7);
            let worn = ease(0.35, 0.7, edge + blotch * 0.2);
            Look { color: blur(deep, color * 1.7, worn * 0.4) * (1.0 - hollow * 0.4), metal, rough: (rough * (1.0 + blotch * 0.4)).clamp(0.1, 1.0) }
        }
        Finish::Plastic => {
            let worn = ease(0.32, 0.65, edge + blotch * 0.25);
            let dust = ease(0.4, 1.0, hollow + blotch * 0.2) * 0.35;
            let color = blur(color * (1.0 + blotch * 0.25), color * 2.2 + v3(0.01, 0.01, 0.01), worn * 0.5);
            Look { color: blur(color, v3(0.060, 0.054, 0.045), dust), metal, rough: (rough * (1.0 + blotch * 0.22) - worn * 0.10 + dust * 0.3).clamp(0.1, 1.0) }
        }
        Finish::Paint => {
            let fine = murmur(p * 240.0, 3);
            let shade = 1.0 + blotch * 0.12 + fine * 0.05;
            // 欠けた所は、下の黒い地が出る。まわりは擦れて明るい
            let hurt = edge + blotch * 0.24 + fine * 0.16;
            let chip = ease(0.50, 0.54, hurt);
            let rub = ease(0.26, 0.46, hurt) * (1.0 - chip);
            let mut paint = blur(color * shade, v3(0.52, 0.40, 0.25), rub * 0.45);
            let dirt = ease(0.22, 0.95, hollow + blotch * 0.28);
            paint = blur(paint, v3(0.085, 0.056, 0.030), dirt * 0.62);
            let flat = if n.x.abs() > n.y.abs().max(n.z.abs()) { (p.z, p.y) } else if n.y.abs() > n.z.abs() { (p.z, p.x) } else { (p.x, p.y) };
            let nick = scratches(flat.0 * 0.6, flat.1, 0.021, 0.00026, 11);
            paint = blur(paint, v3(0.16, 0.115, 0.068), nick * 0.55);
            Look { color: blur(paint, v3(0.050, 0.050, 0.052), chip), metal, rough: (rough * (1.0 + blotch * 0.2 + fine * 0.1) + dirt * 0.2 - chip * 0.08).clamp(0.12, 1.0) }
        }
        Finish::Knit => {
            // 斜めの畝。糸の山は明るい
            let (u, v) = weave(p, n);
            let rib = ((u + v) * std::f32::consts::TAU / 0.0021).sin() * ((u - v) * std::f32::consts::TAU / 0.0021).sin();
            let dust = ease(-0.1, 0.8, murmur(p * 34.0, 3) + edge * 0.5) * 0.35;
            let color = color * (1.0 + rib * 0.32 + murmur(p * 520.0, 2) * 0.28) * (1.0 - hollow * 0.45);
            Look { color: blur(color, v3(0.120, 0.112, 0.090), dust), metal, rough }
        }
        Finish::Suede => {
            let fine = murmur(p * 330.0, 3);
            let shine = ease(0.1, 0.7, edge + blotch * 0.4);
            let color = color * (1.0 + blotch * 0.34 + fine * 0.26) * (1.0 - hollow * 0.55);
            Look { color: blur(color, color * 0.62, shine * 0.5), metal, rough: (rough - shine * 0.22).clamp(0.2, 1.0) }
        }
        Finish::Cloth => {
            let thread = (at.0 * std::f32::consts::TAU / 0.0016).sin() * (at.1 * std::f32::consts::TAU / 0.0016).sin();
            // 破れ止めの、太い糸の升目
            let grid = 1.0 - ease(0.0002, 0.0006, repeat(at.0, 0.0072).abs().min(repeat(at.1, 0.0072).abs()));
            // 迷彩。大きなまだらを 3 色に分ける
            let camo = murmur(v3(p.x * 26.0 + 3.0, p.y * 26.0, p.z * 17.0), 3);
            let other = murmur(v3(p.x * 34.0 - 9.0, p.y * 34.0 + 4.0, p.z * 22.0), 3);
            let mut shade = color;
            shade = blur(shade, v3(0.052, 0.066, 0.036), ease(0.06, 0.10, camo));
            shade = blur(shade, v3(0.165, 0.150, 0.092), ease(0.14, 0.18, other) * (1.0 - ease(0.06, 0.10, camo)));
            shade = blur(shade, v3(0.030, 0.033, 0.024), ease(0.30, 0.34, camo - other * 0.3));
            let color = shade * (1.0 + thread * 0.16 + grid * 0.18 + murmur(p * 600.0, 2) * 0.22 + blotch * 0.10) * (1.0 - hollow * 0.35);
            Look { color: blur(color, color * 1.35 + v3(0.008, 0.008, 0.006), ease(0.2, 0.7, edge) * 0.5), metal, rough }
        }
        Finish::Brushed => {
            let line = noise(v3(at.0 * 2600.0, 0.0, 0.0)) * 0.5 + noise(v3(at.0 * 900.0, 7.0, 0.0)) * 0.5;
            Look { color: color * (1.0 + line * 0.10 + blotch * 0.06) * (1.0 - hollow * 0.35), metal, rough: (rough * (1.0 + line * 0.30 + blotch * 0.12)).clamp(0.08, 1.0) }
        }
        Finish::Vinyl => Look { color: color * (1.0 + blotch * 0.12), metal, rough: (rough * (1.0 + murmur(p * 90.0, 3) * 0.35)).clamp(0.06, 1.0) },
        Finish::Plain | Finish::Glass | Finish::Lamp | Finish::Label => Look { color: color * (1.0 + blotch * 0.06), metal, rough },
    }
}

// 編んだ布の目の位置。面の向きに一番近い軸から、まっすぐ写す
fn weave(p: Vec3, n: Vec3) -> (f32, f32) {
    let q = v3(n.x.abs(), n.y.abs(), n.z.abs());
    if q.x > q.y.max(q.z) { (p.y, p.z) } else if q.y > q.z { (p.x, p.z) } else { (p.x, p.y) }
}

// 細かい凹凸の高さ（m）。n は面の向き
pub fn height(p: Vec3, n: Vec3, stuff: &Stuff) -> f32 {
    match stuff.finish {
        Finish::Blued | Finish::Bare => murmur(p * 420.0, 2) * 0.000006 + murmur(p * 90.0, 2) * 0.000014,
        Finish::Cast => murmur(p * 760.0, 2) * 0.000022 + murmur(p * 120.0, 2) * 0.000020,
        Finish::Wood => {
            let (index, inside) = ply(p);
            let glue = 1.0 - ease(0.0, 0.10, inside.min(1.0 - inside));
            grain(p, index, 1.0) * 0.000012 - glue * 0.000014 + murmur(p * 70.0, 2) * 0.00003
        }
        Finish::Bakelite => murmur(p * 90.0, 2) * 0.00003,
        Finish::Plastic => murmur(p * 900.0, 2) * 0.000020,
        Finish::Paint => murmur(p * 520.0, 2) * 0.000016,
        Finish::Knit => {
            let (u, v) = weave(p, n);
            let k = std::f32::consts::TAU / 0.0021;
            ((u + v) * k).sin() * ((u - v) * k).sin() * 0.00007 + murmur(p * 700.0, 2) * 0.00005
        }
        Finish::Suede => murmur(p * 640.0, 3) * 0.00006 + murmur(p * 120.0, 2) * 0.00007,
        Finish::Cloth => {
            let (u, v) = stuff.at;
            let k = std::f32::consts::TAU / 0.0016;
            let grid = 1.0 - ease(0.0002, 0.0006, repeat(u, 0.0072).abs().min(repeat(v, 0.0072).abs()));
            (u * k).sin() * (v * k).sin() * 0.00004 + grid * 0.00006 + murmur(p * 150.0, 3) * 0.00012
        }
        _ => 0.0,
    }
}
