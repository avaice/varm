// 狙撃銃 ASW.338。原点は銃身の軸の上で、x は右、y は上、z は銃口の方
use super::Pile;
use super::field::*;
use super::finish::*;
use super::hands::*;
use std::f32::consts::TAU;
use std::sync::LazyLock;
use varm::math::{Vec3, v3};

const SCOPE: f32 = 0.060; // 照準器の軸の高さ
const TILT: (f32, f32) = (0.32, 0.95); // 握りの傾きの sin と cos

pub fn sniper(p: Vec3) -> (f32, Stuff) {
    let mut pile = Pile::default();
    body(p, &mut pile);
    hands(p, &mut pile);
    pile.0
}

// 銃だけ
pub fn body(p: Vec3, pile: &mut Pile) {
    if pile.near(p, v3(0.0, 0.0, 0.465), v3(0.016, 0.016, 0.392)) {
        barrel(p, pile);
    }
    if pile.near(p, v3(0.026, 0.004, -0.030), v3(0.054, 0.028, 0.142)) {
        action(p, pile);
    }
    if pile.near(p, v3(0.004, SCOPE - 0.006, 0.035), v3(0.046, 0.052, 0.216)) {
        scope(v3(p.x, p.y - SCOPE, p.z), pile);
    }
    if pile.near(p, v3(0.0, -0.022, 0.190), v3(0.030, 0.040, 0.222)) {
        fore(p, pile);
    }
    if pile.near(p, v3(0.0, -0.062, -0.218), v3(0.032, 0.100, 0.192)) {
        stock(p, pile);
    }
    if pile.near(p, v3(0.0, -0.075, -0.004), v3(0.018, 0.034, 0.080)) {
        under(p, pile);
    }
}

fn barrel(p: Vec3, pile: &mut Pile) {
    let round = p.x.hypot(p.y);
    let r = 0.0142 - (p.z - 0.10).clamp(0.0, 0.66) * 0.0050;
    let tube_of = cap(round - r, (p.z - 0.423).abs() - 0.343, 0.0008);
    // 6 本の溝。両端は丸く浅くなる
    let angle = repeat(p.x.atan2(p.y), TAU / 6.0) * round;
    let end = ((p.z - 0.440).abs() - 0.186).max(0.0);
    let flute = v3(angle, round - r - 0.0016, end).length() - 0.0036;
    pile.add(carve(tube_of, flute, 0.0006), DARK);
    // 銃口の制退器。横に 4 つの窓
    let brake = rod(p, 0.0, 0.0, 0.764, 0.846, 0.0145, 0.0016);
    let flat = (p.y.abs() - 0.0128) * 0.9;
    let hole = tube(p, 0.0, 0.0, 0.75, 0.86, 0.0062);
    let port = block(v3(p.x, p.y, repeat(p.z - 0.8035, 0.0170)), Vec3::default(), v3(0.03, 0.0072, 0.0052), 0.0022).max((p.z - 0.8035).abs() - 0.034);
    pile.add(brake.max(flat).max(-hole).max(-port), BLACKED);
    let nut = rod(p, 0.0, 0.0, 0.752, 0.764, 0.0132, 0.0010);
    let flats = (repeat(p.x.atan2(p.y), TAU / 8.0).abs() * round - 0.0016).max(0.0122 - round);
    pile.add(nut.max(-flats), STEEL);
}

fn action(p: Vec3, pile: &mut Pile) {
    // 機関部。上は平らで、照準器を載せる歯が並ぶ
    let round = bar(p, v3(0.0, 0.0010, -0.0200), v3(0.0178, 0.0175, 0.1150), 0.0125, 0.0014);
    let port = block(p, v3(0.0170, 0.0065, 0.0080), v3(0.0090, 0.0100, 0.0440), 0.0040);
    pile.add(carve(round, port, 0.0008), BLACKED);
    let rail = bar(p, v3(0.0, 0.0215, -0.0150), v3(0.0106, 0.0048, 0.1180), 0.0012, 0.0006);
    let under_cut = (p.x.abs() - 0.0106) * 0.78 + (0.0196 - p.y) * 0.62;
    let slots = bar(v3(p.x, p.y, repeat(p.z, 0.0100)), v3(0.0, 0.0258, 0.0), v3(0.02, 0.0026, 0.0026), 0.0006, 0.0);
    pile.add(rail.max(under_cut).max(-slots), BLACKED);
    // 遊底。右に出た握りと丸い玉
    pile.add(rod(p, 0.0, 0.0010, -0.060, 0.045, 0.0098, 0.001), STEEL);
    let shroud = rod(p, 0.0, 0.0, -0.1680, -0.1330, 0.0138, 0.0030);
    let rings = (repeat(p.z + 0.149, 0.0040).abs() - 0.0006).max((p.z + 0.150).abs() - 0.010).max(0.0131 - p.x.hypot(p.y));
    pile.add(shroud.max(-rings), BLACKED);
    pile.add(rod(p, 0.0, 0.0, -0.1735, -0.1660, 0.0046, 0.0010), RED);
    pile.add(blend(limb(p, v3(0.012, 0.001, -0.118), v3(0.056, -0.010, -0.126), 0.0062, 0.0046), ball(p, v3(0.012, 0.0, -0.118), 0.0095), 0.006), STEEL);
    let knob = limb(p, v3(0.059, -0.0110, -0.1268), v3(0.069, -0.0133, -0.1284), 0.0098, 0.0108);
    let way = v3(0.95, -0.23, -0.15).unit();
    let q = p - v3(0.064, -0.0120, -0.1276);
    let (a, b) = (way.cross(v3(0.0, 1.0, 0.0)).unit(), v3(0.0, 1.0, 0.0));
    let ribs = (repeat(q.dot(a).atan2(q.dot(b)), TAU / 24.0).abs() * 0.0108 - 0.0006).max(q.dot(way).abs() - 0.0070);
    pile.add(carve(knob, ribs.max(0.0096 - (q - way * q.dot(way)).length()), 0.0005), BLACKED);
}

// 周に沿って並ぶ、縦の細い溝
fn knurl(x: f32, y: f32, radius: f32, count: f32) -> f32 {
    (repeat(x.atan2(y), TAU / count).abs() * radius - radius * 0.052).max(radius * 0.955 - x.hypot(y))
}

fn scope(s: Vec3, pile: &mut Pile) {
    let round = s.x.hypot(s.y);
    // 覗く側。ゴムの縁、倍率の輪、くびれ
    let eye = rod(s, 0.0, 0.0, -0.1760, -0.1120, 0.0208, 0.0020);
    let taper = {
        let r = mix(0.0208, 0.0152, ease(-0.114, -0.080, s.z));
        cap(round - r, (s.z + 0.0960).abs() - 0.0180, 0.001)
    };
    let hollow = tube(s, 0.0, 0.0, -0.190, -0.1660, 0.0172);
    let ring_line = ((s.z + 0.1560).abs() - 0.0005).min((s.z + 0.1150).abs() - 0.0005).max(0.0202 - round);
    pile.add(eye.min(taper).max(-hollow).max(-ring_line), BLACKED);
    let zoom = rod(s, 0.0, 0.0, -0.1500, -0.1220, 0.0222, 0.0012);
    let teeth = (repeat(s.x.atan2(s.y), TAU / 30.0).abs() * 0.0222 - 0.0009).max((s.z + 0.1330).abs() - 0.0085).max(0.0211 - round);
    pile.add(zoom.max(-teeth), RUBBER);
    let fin = bar(v3(s.x, s.z, s.y), v3(0.0, -0.1360, 0.0240), v3(0.0022, 0.0100, 0.0040), 0.0010, 0.0010);
    pile.add(fin, RUBBER);
    pile.add(rod(s, 0.0, 0.0, -0.1790, -0.1740, 0.0214, 0.0016).max(0.0176 - round), RUBBER);
    // 筒と、つまみの付く箱
    pile.add(rod(s, 0.0, 0.0, -0.0900, 0.1300, 0.0152, 0.0), BLACKED);
    pile.add(bar(s, v3(0.0, 0.0, 0.0250), v3(0.0185, 0.0185, 0.0235), 0.0090, 0.0020), BLACKED);
    // 前の広がりと、日よけ
    let bell = {
        let r = mix(0.0152, 0.0310, ease(0.118, 0.186, s.z));
        cap(round - r, (s.z - 0.1500).abs() - 0.0340, 0.001)
    };
    let hood = rod(s, 0.0, 0.0, 0.1760, 0.2460, 0.0312, 0.0010);
    let grooves = (repeat(s.z - 0.2080, 0.0044).abs() - 0.0006).max((s.z - 0.2080).abs() - 0.0090).max(0.0305 - round);
    pile.add(bell.min(hood).max(-tube(s, 0.0, 0.0, 0.2360, 0.2600, 0.0282)).max(-grooves), BLACKED);
    pile.add(rod(s, 0.0, 0.0, 0.2280, 0.2380, 0.0285, 0.0), Stuff { color: v3(0.05, 0.03, 0.08), ..GLASS });
    // 覗く側の玉。青緑から紫に変わる膜の照り返し
    let radial = (round / 0.0172).min(1.0);
    let tint = (0.5 + 24.0 * s.y - 12.0 * s.x).clamp(0.0, 1.0);
    let color = (v3(0.050, 0.022, 0.090) * (1.0 - tint) + v3(0.010, 0.115, 0.140) * tint) * (0.50 + radial * radial * 1.1);
    let lens = v3(s.x, s.y, s.z + (1.0 - radial * radial) * 0.0026);
    pile.add(rod(lens, 0.0, 0.0, -0.1700, -0.1650, 0.0172, 0.0), Stuff { color, ..GLASS });

    // 上と左右のつまみ。縁に縦の溝、下の輪に白い目盛り
    let dial = |x: f32, y: f32, z: f32, low: f32, high: f32, r: f32, pile: &mut Pile| {
        let q = v3(x, y, z);
        let cap_of = rod(q, 0.0, 0.0, low + 0.0070, high, r, 0.0016);
        pile.add(cap_of.max(-knurl(x, y, r, 30.0).max(low + 0.0100 - z)), BLACKED);
        let base = rod(q, 0.0, 0.0, low - 0.004, low + 0.0066, r * 0.94, 0.0008);
        let angle = x.atan2(y);
        let long = if (angle / (TAU / 12.0)).round() * (TAU / 12.0) - angle > -0.02 && (angle / (TAU / 12.0)).round() * (TAU / 12.0) - angle < 0.02 { 0.0024 } else { 0.0014 };
        let tick = (repeat(angle, TAU / 60.0).abs() * r - 0.00022).max(z - low - 0.0062).max(low + 0.0062 - long - z).max(r * 0.94 - 0.0004 - x.hypot(y));
        pile.add(base, BLACKED);
        pile.add(base.max(tick) - 0.00004, WHITE);
        // 頭の硬貨の溝
        let slot = block(q, v3(0.0, 0.0, high), v3(0.0008, r * 0.62, 0.0010), 0.0);
        pile.add(rod(q, 0.0, 0.0, high - 0.002, high + 0.0008, r * 0.72, 0.0005).max(-slot), STEEL);
    };
    dial(s.x, s.z - 0.0250, s.y, 0.0180, 0.0430, 0.0148, pile);
    dial(s.y, s.z - 0.0250, s.x, 0.0180, 0.0400, 0.0132, pile);
    dial(s.y, s.z - 0.0250, -s.x, 0.0180, 0.0330, 0.0140, pile);
    // 台の輪。左右で挟んで、ねじで締める
    for z in [-0.0520, 0.0860] {
        let ring = rod(v3(s.x, s.y, s.z - z), 0.0, 0.0, -0.0095, 0.0095, 0.0192, 0.0010);
        let foot = bar(v3(s.x, s.y, s.z - z), v3(0.0, -0.0290, 0.0), v3(0.0125, 0.0105, 0.0095), 0.0024, 0.0010);
        let ear = bar(v3(s.x.abs(), s.y, s.z - z), v3(0.0190, 0.0, 0.0), v3(0.0060, 0.0058, 0.0095), 0.0016, 0.0010);
        let gap = (s.y.abs() - 0.0004).max(0.0160 - s.x.abs());
        pile.add(blend(blend(ring, foot, 0.004), ear, 0.002).max(-gap), SAND);
        for k in [-0.0048, 0.0048] {
            let q = v3(s.x.abs() - 0.0210, s.z - z - k, s.y);
            let head = rod(q, 0.0, 0.0, 0.0, 0.0078, 0.0026, 0.0005);
            let hex = tube(q, 0.0, 0.0, 0.0066, 0.0090, 0.0013);
            pile.add(head.max(-hex), STEEL);
        }
        let clamp = rod(v3(s.z - z, s.y, -s.x), 0.0, -0.0350, 0.0110, 0.0190, 0.0058, 0.0008);
        pile.add(clamp.max(-knurl(s.z - z, s.y + 0.0350, 0.0058, 14.0)), STEEL);
    }
}

fn fore(p: Vec3, pile: &mut Pile) {
    // 角を大きく落とした、砂色の長い台。先は斜めに切る
    let q = v3(p.x, p.y + 0.0180, p.z - 0.2000);
    let sides = (q.x.abs() - 0.0260).max(q.y.abs() - 0.0350).max((q.x.abs() + q.y.abs() - 0.0500) * 0.7071);
    let whole = cap(sides, (q.z.abs() - 0.2000).max((p.z - p.y * 0.5 - 0.3920) * 0.89), 0.0018);
    let trough = tube(p, 0.0, 0.0, 0.0, 0.5, 0.0172).min(block(p, v3(0.0, 0.020, 0.25), v3(0.0172, 0.020, 0.25), 0.0));
    // 側面の長穴。部品を付けるための窓で、奥は暗い
    let side = v3(p.x.abs(), p.y, p.z);
    let window = {
        let z = repeat(p.z - 0.2350, 0.0480);
        bar(v3(z, p.y + 0.0150, side.x), v3(0.0, 0.0, 0.0260), v3(0.0165, 0.0046, 0.0040), 0.0045, 0.0).max((p.z - 0.2350).abs() - 0.1200)
    };
    let low = {
        let z = repeat(p.z - 0.2590, 0.0480);
        let slant = (side.x - 0.0205) * 0.7071 + (-0.0455 - p.y) * 0.7071;
        block(v3(z, slant, (side.x - 0.0205) * 0.7071 - (-0.0455 - p.y) * 0.7071), v3(0.0, 0.0, 0.0), v3(0.0150, 0.0030, 0.0040), 0.0028).max((p.z - 0.2590).abs() - 0.0960)
    };
    let line = ((p.y + 0.0350).abs() - 0.0006).max(0.0254 - side.x);
    pile.add(carve(carve(whole.max(-trough), window, 0.0010), low, 0.0010).max(-line), SAND);
    pile.add(block(v3(side.x, p.y, p.z), v3(0.0180, -0.0150, 0.2350), v3(0.0040, 0.0080, 0.1250), 0.001), BLACK);
    for z in [0.0620, 0.1580, 0.3570] {
        screw(v3(p.z - z, p.y - 0.0040, side.x), 0.0262, pile);
    }
    // 先の下に付く、二脚の台
    pile.add(bar(v3(p.x, p.z, p.y), v3(0.0, 0.3300, -0.0560), v3(0.0130, 0.0240, 0.0050), 0.0030, 0.0012), BLACKED);
    pile.add(rod(v3(p.x, p.y + 0.0600, p.z - 0.3300), 0.0, 0.0, -0.0080, 0.0080, 0.0045, 0.001), STEEL);
}

// 六角穴のねじ。z が面から外へ向く
fn screw(q: Vec3, face: f32, pile: &mut Pile) {
    let head = rod(q, 0.0, 0.0, face - 0.0030, face + 0.0006, 0.0040, 0.0006);
    let angle = repeat(q.x.atan2(q.y), TAU / 6.0);
    let hex = (q.x.hypot(q.y) * angle.cos() - 0.0018).max(face - 0.0012 - q.z);
    pile.add(head.max(-hex), STEEL);
}

fn stock(p: Vec3, pile: &mut Pile) {
    let side = v3(p.x.abs(), p.y, p.z);
    let middle = bar(p, v3(0.0, -0.0360, -0.0600), v3(0.0258, 0.0240, 0.0800), 0.0090, 0.0040);
    let comb = bar(p, v3(0.0, -0.0220, -0.2050), v3(0.0210, 0.0240, 0.0900), 0.0100, 0.0060);
    // 床尾は、下へ広がって親指の穴を囲む
    let slope = (p.y + 0.0580 + (p.z + 0.3150) * -0.30).abs() - 0.0620;
    let butt = cap(cap(side.x - 0.0226, slope, 0.0090), (p.z + 0.3150).abs() - 0.0660, 0.0080);
    let web = bar(p, v3(0.0, -0.1080, -0.2150), v3(0.0150, 0.0100, 0.0900), 0.0060, 0.0040);
    let whole = blend(blend(blend(middle, comb, 0.010), butt, 0.012), web, 0.010);
    let dish = block(side, v3(0.0290, -0.0560, -0.3120), v3(0.0040, 0.0290, 0.0380), 0.0035);
    let line = ((p.z + 0.1420).abs() - 0.0005).max(0.0200 - side.x).max((p.y + 0.030).abs() - 0.03);
    pile.add(carve(whole, dish, 0.0016).max(-line).max(-tube(p, 0.0, 0.0, -0.18, 0.5, 0.0182)), SAND);
    // 頬当て。2 本の柱で高さを変える
    let rest = bar(p, v3(0.0, 0.0150, -0.2450), v3(0.0190, 0.0100, 0.0640), 0.0085, 0.0060);
    pile.add(rest, SAND);
    let pad = bar(p, v3(0.0, 0.0205, -0.2450), v3(0.0176, 0.0066, 0.0560), 0.0060, 0.0050);
    pile.add(pad, RUBBER);
    for z in [-0.2850, -0.2050] {
        pile.add(disc(p, v3(0.0, 0.0, z), 0.0034, -0.0060, 0.0120), STEEL);
    }
    let wheel = rod(v3(p.z + 0.2050, p.y + 0.0130, side.x), 0.0, 0.0, 0.0190, 0.0245, 0.0078, 0.0010);
    pile.add(wheel.max(-knurl(p.z + 0.2050, p.y + 0.0130, 0.0078, 18.0)), BLACKED);
    // 床尾のゴム。横の溝が並ぶ
    let rubber = cap(cap(side.x - 0.0222, (p.y + 0.0660).abs() - 0.0660, 0.0085), (p.z + 0.3920).abs() - 0.0100, 0.0050);
    let ribs = (repeat(p.y, 0.0060).abs() - 0.0009).max(0.0212 - side.x).max((p.z + 0.3930).abs() - 0.0060);
    pile.add(rubber.max(-ribs), RUBBER);
    // 握り。前に指の段
    let g = lean(p, GRIP_TOP, TILT);
    let bump = 0.0011 * (g.y * TAU / 0.021).cos() * ease(0.004, 0.016, g.z);
    let grip = limb(g, v3(0.0, 0.0, 0.0), v3(0.0, -0.100, 0.0), 0.0192, 0.0184) - bump;
    let stipple = noise(p * 1150.0) * 0.00028;
    pile.add(grip - stipple, GRIP);
    for (y, z) in [(-0.0400, -0.0100), (-0.0400, -0.1120), (-0.0200, -0.1720)] {
        screw(v3(p.z - z, p.y - y, side.x), if z < -0.15 { 0.0212 } else { 0.0258 }, pile);
    }
}

// 弾倉、用心鉄、引き金
fn under(p: Vec3, pile: &mut Pile) {
    let shell = bar(v3(p.x, p.z, p.y), v3(0.0, 0.0340, -0.0680), v3(0.0135, 0.0345, 0.0290), 0.0036, 0.0010);
    let rib = (repeat(p.y + 0.0700, 0.0095).abs() - 0.0012).max(0.0128 - p.x.abs()).max((p.z - 0.0340).abs() - 0.0260);
    pile.add(carve(shell, rib, 0.0006), BLACKED);
    pile.add(bar(v3(p.x, p.z, p.y), v3(0.0, 0.0340, -0.0985), v3(0.0152, 0.0370, 0.0042), 0.0040, 0.0012), RUBBER);
    let side = v3(p.z, p.y, p.x);
    let outer = bar(side, v3(-0.0460, -0.0720, 0.0), v3(0.0360, 0.0180, 0.0056), 0.0060, 0.0012);
    let inner = bar(side, v3(-0.0460, -0.0680, 0.0), v3(0.0318, 0.0185, 0.03), 0.0075, 0.0);
    pile.add(outer.max(-inner), BLACKED);
    let trigger = cap(((p.y + 0.0680).hypot(p.z) - 0.0400).abs() - 0.0020, p.x.abs() - 0.0034, 0.0008).max(p.y + 0.058).max(-0.0800 - p.y).max(p.z + 0.020);
    pile.add(trigger, STEEL);
}

// 左手は前の台を下から支え、親指は左の面に沿う。右手は握りを包み、親指は穴を通して左の面へ
static LEFT: LazyLock<Hand> = LazyLock::new(|| {
    let around = |z: f32| [v3(-0.002, -0.0800, z), v3(0.0345, -0.0640, z + 0.002), v3(0.0398, -0.0350, z + 0.003), v3(0.0338, -0.0145, z + 0.004)];
    Hand::new(Bones {
        wrist: v3(-0.034, -0.110, 0.138),
        elbow: v3(-0.175, -0.330, -0.150),
        back: v3(-0.30, -0.95, -0.10).unit(),
        fingers: [around(0.2450), around(0.2240), around(0.2030), around(0.1840)],
        thumb: [v3(-0.0370, -0.0920, 0.1580), v3(-0.0420, -0.0600, 0.1810), v3(-0.0415, -0.0350, 0.2070), v3(-0.0380, -0.0200, 0.2320)],
    })
});

static RIGHT: LazyLock<Hand> = LazyLock::new(|| {
    // 握りに沿う 3 本は、握りの座標で決める
    let around = |y: f32| [v3(0.0270, y, -0.010), v3(0.0225, y, 0.027), v3(-0.0030, y, 0.0315), v3(-0.0235, y, 0.018)].map(|g| stand(g, GRIP_TOP, TILT));
    Hand::new(Bones {
        wrist: v3(0.022, -0.150, -0.190),
        elbow: v3(0.12, -0.33, -0.40),
        back: v3(0.88, 0.10, -0.46).unit(),
        fingers: [[v3(0.0275, -0.0670, -0.0920), v3(0.0215, -0.0680, -0.0540), v3(0.0100, -0.0715, -0.0310), v3(-0.0035, -0.0750, -0.0320)], around(-0.035), around(-0.053), around(-0.070)],
        thumb: [v3(0.0060, -0.0950, -0.1560), v3(-0.0180, -0.0640, -0.1360), v3(-0.0340, -0.0450, -0.1130), v3(-0.0360, -0.0355, -0.0850)],
    })
});
const GRIP_TOP: Vec3 = v3(0.0, -0.055, -0.103);

fn hands(p: Vec3, pile: &mut Pile) {
    LEFT.put(p, pile);
    RIGHT.put(p, pile);
}
