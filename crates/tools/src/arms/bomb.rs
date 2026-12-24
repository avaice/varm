// 置いた爆弾。底の真ん中が原点で、x は横、y は上。大きさは、横 35cm、奥行き 22cm、高さ 19cm
use super::Pile;
use super::field::*;
use super::finish::*;
use varm::math::{Vec3, v3};

const CASE: Stuff = Stuff { color: v3(0.056, 0.062, 0.048), rough: 0.50, ..SAND };
const PAPER: Stuff = Stuff { color: v3(0.330, 0.105, 0.036), rough: 0.60, ..CARTRIDGE };
const CREAM: Stuff = Stuff { color: v3(0.55, 0.47, 0.33), rough: 0.62, ..WHITE };
const WEB: Stuff = Stuff { color: v3(0.022, 0.023, 0.021), rough: 0.85, ..RUBBER };
const STICKS: [f32; 4] = [-0.1080, -0.0360, 0.0360, 0.1080];
const STICK: (f32, f32) = (0.1500, 0.0340); // 筒の高さと半径
const PANEL: Vec3 = v3(-0.0200, 0.1500, 0.0780);

pub fn bomb(p: Vec3) -> (f32, Stuff) {
    let mut pile = Pile::default();
    case(p, &mut pile);
    if pile.near(p, v3(0.0, 0.150, -0.030), v3(0.150, 0.042, 0.076)) {
        sticks(p, &mut pile);
    }
    if pile.near(p, v3(0.015, 0.160, 0.078), v3(0.150, 0.032, 0.040)) {
        panel(p, &mut pile);
    }
    wires(p, &mut pile);
    pile.0
}

// 塗った鉄の箱。横腹に畝があり、上の縁が張り出す
fn case(p: Vec3, pile: &mut Pile) {
    let q = v3(p.x.abs(), p.y, p.z.abs());
    let body = block(p, v3(0.0, 0.0600, 0.0), v3(0.1660, 0.0580, 0.1000), 0.0080);
    let rib = block(q, v3(0.0, 0.0560, 0.0985), v3(0.1450, 0.0045, 0.0050), 0.0030)
        .min(block(q, v3(0.0, 0.0800, 0.0985), v3(0.1450, 0.0045, 0.0050), 0.0030))
        .min(block(q, v3(0.1645, 0.0680, 0.0), v3(0.0050, 0.0170, 0.0700), 0.0030));
    pile.add(blend(body, rib, 0.0030), CASE);
    pile.add(block(p, v3(0.0, 0.1110, 0.0), v3(0.1740, 0.0090, 0.1080), 0.0040), CASE);
    pile.add(block(p, v3(0.0, 0.0060, 0.0), v3(0.1700, 0.0060, 0.1040), 0.0030), CASE);
    // 角の当て板と鋲
    let corner = block(q, v3(0.1560, 0.0600, 0.0900), v3(0.0125, 0.0500, 0.0125), 0.0060);
    pile.add(corner, SATIN);
    for y in [0.0300, 0.0900] {
        pile.add(ball(q, v3(0.1530, y, 0.1005), 0.0042).min(ball(q, v3(0.1665, y, 0.0870), 0.0042)), STEEL);
    }
    // 前の留め金 2 つと、両わきの取っ手
    let latch = v3((p.x.abs() - 0.0850).abs(), p.y, p.z.abs());
    pile.add(block(latch, v3(0.0, 0.0980, 0.1100), v3(0.0130, 0.0190, 0.0030), 0.0016), STEEL);
    pile.add(limb(latch, v3(-0.0100, 0.0830, 0.1130), v3(0.0100, 0.0830, 0.1130), 0.0026, 0.0026), STEEL);
    let grip = v3(p.x.abs(), p.y, p.z.abs());
    let bend = [v3(0.1700, 0.0960, 0.0420), v3(0.1820, 0.0900, 0.0400), v3(0.1840, 0.0620, 0.0360), v3(0.1840, 0.0600, 0.0)];
    pile.add(bend.windows(2).map(|w| limb(grip, w[0], w[1], 0.0032, 0.0032)).fold(f32::MAX, f32::min), STEEL);
}

// 紙で巻いた筒 4 本を、帯 2 本でくくる
fn sticks(p: Vec3, pile: &mut Pile) {
    let (y, radius) = STICK;
    let rolls = STICKS.map(|x| rod(p, x, y, -0.0980, 0.0360, radius, 0.0030));
    let turn = |x: f32| (p.x - x).atan2(p.y - y);
    for (i, (d, x)) in rolls.into_iter().zip(STICKS).enumerate() {
        // 端は紙を折りこんで、真ん中がくぼむ
        let hollow = rod(p, x, y, -0.1010, -0.0955, radius - 0.0060, 0.0010).min(rod(p, x, y, 0.0335, 0.0390, radius - 0.0060, 0.0010));
        let around = turn(x) + i as f32 * 0.35 - 0.5;
        // 印刷。白い帯に、字のような短い線と、縁取りの線
        let band = (-0.0420..-0.0080).contains(&p.z);
        let rim = (p.z + 0.0410).abs() < 0.0009 || (p.z + 0.0090).abs() < 0.0009;
        let line = ((p.z + 0.0330) / 0.0062).floor();
        let inside = (p.z + 0.0330 - line * 0.0062) < 0.0030 && (0.0..4.0).contains(&line);
        let word = dice((around * 34.0 / 0.9).floor() as i32, line as i32, 7) > 0.28;
        let text = inside && word && around.abs() < [0.62, 0.40, 0.55, 0.30][(line.max(0.0) as usize).min(3)];
        let stuff = if band && (rim || text) { Stuff { color: v3(0.035, 0.030, 0.028), ..CREAM } } else if band { CREAM } else { PAPER };
        pile.add(d.max(-hollow), stuff);
        pile.add(rod(p, x, y, -0.0962, 0.0342, radius - 0.0055, 0.0006), Stuff { color: v3(0.40, 0.26, 0.13), ..PAPER });
    }
    // 帯は、筒の上をなだらかに渡る
    let hull = rolls.into_iter().reduce(|a, b| blend(a, b, 0.0340)).unwrap() - 0.0022;
    for z in [-0.0640, 0.0110] {
        let strap = cap(hull, (p.z - z).abs() - 0.0100, 0.0008).max(0.112 - p.y);
        let stitch = ((p.z - z).abs() - 0.0078).abs() < 0.0006 && repeat(p.x, 0.0060).abs() < 0.0019;
        pile.add(strap, if stitch { Stuff { color: v3(0.16, 0.155, 0.13), ..WEB } } else { WEB });
        // 締める金具
        let frame = v3(p.x - 0.0720, p.y - 0.1720, p.z - z);
        let outer = block(frame, v3(0.0, 0.0, 0.0), v3(0.0110, 0.0028, 0.0145), 0.0020);
        let hole = block(frame, v3(0.0, 0.0, 0.0), v3(0.0062, 0.0100, 0.0106), 0.0010);
        pile.add(outer.max(-hole), STEEL);
        pile.add(limb(frame, v3(0.0, 0.0012, -0.0110), v3(0.0, 0.0012, 0.0110), 0.0016, 0.0016), STEEL);
    }
}

// 7 本の線で書く数字の、線の上にあるか。u と v は、字の真ん中から見た位置（m）
fn digit(u: f32, v: f32) -> bool {
    let (u, v) = (u.abs(), v);
    let (wide, tall, line) = (0.0052, 0.0052, 0.0011);
    let level = [0.0, tall * 2.0].iter().any(|y| (v.abs() - y).abs() < line && u < wide - line * 0.9);
    let post = (u - wide).abs() < line && v.abs() > line * 0.9 && v.abs() < tall * 2.0 - line * 0.2;
    level || post
}

// 操作する箱。数字の窓と、押しボタンと、明かり
fn panel(p: Vec3, pile: &mut Pile) {
    let q = p - PANEL;
    let shell = block(q, v3(0.0, -0.0040, 0.0), v3(0.0980, 0.0200, 0.0310), 0.0045);
    let window = block(q, v3(-0.0340, 0.0170, 0.0), v3(0.0500, 0.0030, 0.0190), 0.0020);
    let keys = block(q, v3(0.0560, 0.0170, 0.0), v3(0.0310, 0.0022, 0.0230), 0.0016);
    pile.add(shell.max(-window).max(-keys), BLACK);
    let frame = block(q, v3(-0.0340, 0.0160, 0.0), v3(0.0530, 0.0012, 0.0220), 0.0010).max(-block(q, v3(-0.0340, 0.0160, 0.0), v3(0.0490, 0.0050, 0.0180), 0.0016));
    pile.add(frame, SATIN);
    // 消えている数字も、うっすら見える
    let (u, v) = (q.x + 0.0340, q.z);
    let dots = u.abs() < 0.0014 && (v.abs() - 0.0045).abs() < 0.0014;
    let lit = dots || [-0.0340, -0.0170, 0.0170, 0.0340].iter().any(|x| digit(u - x - v * 0.10, v));
    pile.add(block(q, v3(-0.0340, 0.0130, 0.0), v3(0.0510, 0.0012, 0.0200), 0.0), if lit { Stuff { color: v3(0.62, 0.030, 0.016), ..LED_OFF } } else { Stuff { color: v3(0.020, 0.010, 0.010), rough: 0.12, ..LED_OFF } });
    // 押しボタン 4 列 3 段
    let (x, z) = (repeat(q.x - 0.0560 + 0.0070, 0.0140), repeat(q.z, 0.0140));
    let cell = ((q.x - 0.0560 + 0.0280) / 0.0140).floor();
    let inside = (q.x - 0.0560).abs() < 0.0280 && q.z.abs() < 0.0210;
    let key = block(v3(x, q.y, z), v3(0.0, 0.0160, 0.0), v3(0.0052, 0.0034, 0.0052), 0.0014);
    let mark = x.abs() < 0.0018 && z.abs() < 0.0024 && (x.abs() > 0.0009 || (z.abs() - 0.0015).abs() < 0.0006);
    let color = if cell >= 3.0 { v3(0.36, 0.045, 0.030) } else { v3(0.30, 0.295, 0.275) };
    let key = if inside { key } else { key.max(0.0030) };
    pile.add(key, if mark { RUBBER } else { Stuff { color, rough: 0.5, ..WHITE } });
    for x in [-0.0920, 0.0920] {
        pile.add(ball(q, v3(x, 0.0140, 0.0255), 0.0034).min(ball(q, v3(x, 0.0140, -0.0255), 0.0034)), STEEL);
    }
    // 赤い明かり
    let lamp = p - v3(0.1250, 0.1200, 0.0780);
    pile.add(rod(v3(lamp.x, lamp.z, lamp.y), 0.0, 0.0, -0.0100, 0.0300, 0.0215, 0.0020), SATIN);
    let ring = (repeat(lamp.x.atan2(lamp.z), std::f32::consts::TAU / 24.0).abs() * 0.0215 - 0.0010).max(0.0205 - lamp.x.hypot(lamp.z));
    pile.add(rod(v3(lamp.x, lamp.z, lamp.y), 0.0, 0.0, 0.0180, 0.0270, 0.0228, 0.0010).max(-ring), SATIN);
    let dome = (v3(lamp.x, (lamp.y - 0.0300) * 0.85, lamp.z).length() - 0.0165).max(0.0280 - lamp.y);
    pile.add(dome, Stuff { color: v3(0.95, 0.045, 0.020), rough: 0.14, ..LED_OFF });
}

// 筒から操作の箱へ渡る電線。なめらかな曲線
fn wires(p: Vec3, pile: &mut Pile) {
    const WIRES: [(Vec3, [Vec3; 4]); 5] = [
        (v3(0.80, 0.150, 0.012), [v3(-0.1080, 0.1500, 0.0330), v3(-0.1150, 0.1900, 0.0560), v3(-0.1300, 0.1980, 0.0880), v3(-0.1130, 0.1520, 0.0880)]),
        (v3(0.70, 0.69, 0.64), [v3(-0.0360, 0.1500, 0.0330), v3(-0.0360, 0.2020, 0.0500), v3(-0.0860, 0.2060, 0.0300), v3(-0.1010, 0.1660, 0.0560)]),
        (v3(0.030, 0.090, 0.42), [v3(0.0360, 0.1500, 0.0330), v3(0.0420, 0.1980, 0.0440), v3(0.0800, 0.2040, 0.0500), v3(0.0730, 0.1560, 0.0660)]),
        (v3(0.62, 0.030, 0.022), [v3(0.1080, 0.1500, 0.0330), v3(0.1100, 0.1960, 0.0400), v3(0.1520, 0.2000, 0.0560), v3(0.1460, 0.1320, 0.0740)]),
        (v3(0.60, 0.42, 0.030), [v3(0.0780, 0.1480, 0.0900), v3(0.0980, 0.1720, 0.1120), v3(0.1200, 0.1500, 0.1160), v3(0.1230, 0.1280, 0.0960)]),
    ];
    for (color, [a, b, c, d]) in WIRES {
        let (low, high) = [b, c, d].iter().fold((a, a), |(l, h), q| (v3(l.x.min(q.x), l.y.min(q.y), l.z.min(q.z)), v3(h.x.max(q.x), h.y.max(q.y), h.z.max(q.z))));
        if !pile.near(p, (low + high) * 0.5, (high - low) * 0.5 + v3(0.004, 0.004, 0.004)) {
            continue;
        }
        let at = |t: f32| {
            let s = 1.0 - t;
            a * (s * s * s) + b * (3.0 * s * s * t) + c * (3.0 * s * t * t) + d * (t * t * t)
        };
        const PARTS: usize = 14;
        let far = (0..PARTS).map(|i| limb(p, at(i as f32 / PARTS as f32), at((i + 1) as f32 / PARTS as f32), 0.0030, 0.0030)).fold(f32::MAX, f32::min);
        pile.add(far, Stuff { color, rough: 0.35, ..WHITE });
        // 根元の、留め具
        pile.add(limb(p, a, at(0.10), 0.0050, 0.0046), RUBBER);
    }
}
