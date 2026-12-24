// 持ち運べるターンテーブル。原点は回転盤の中心の高さの天板で、x は右、y は上、z は奥。幅 36cm、奥行 29cm
use super::Pile;
use super::field::*;
use super::finish::*;
use super::hands::*;
use std::f32::consts::TAU;
use std::sync::LazyLock;
use varm::math::{Vec3, v3};

pub const CENTER: Vec3 = v3(-0.045, 0.0112, 0.0); // 回るラベルの中心
pub const LABEL_SIZE: f32 = 0.046;
pub const LAMP: Vec3 = v3(-0.1580, 0.0042, -0.0798); // 回転盤の点を照らす赤い明かり
const PIVOT: Vec3 = v3(0.132, 0.034, 0.088); // 腕の支点

pub fn turntable(p: Vec3) -> (f32, Stuff) {
    let mut pile = Pile::default();
    body(p, &mut pile);
    RIGHT.put(p, &mut pile);
    pile.0
}

// 本体だけ
pub fn body(p: Vec3, pile: &mut Pile) {
    if pile.near(p, v3(0.0, -0.022, 0.0), v3(0.184, 0.036, 0.149)) {
        deck(p, pile);
    }
    if pile.near(p, v3(CENTER.x, 0.008, 0.0), v3(0.139, 0.018, 0.139)) {
        platter(p - v3(CENTER.x, 0.0, 0.0), pile);
    }
    if pile.near(p, v3(0.110, 0.026, 0.030), v3(0.062, 0.030, 0.142)) {
        arm(p, pile);
    }
}

fn deck(p: Vec3, pile: &mut Pile) {
    let flat = v3(p.x, p.z, p.y);
    // 天板。磨いた金属で、縁を丸める。回転盤のまわりは一段くぼむ
    let plate = bar(flat, v3(0.0, 0.0, -0.0090), v3(0.1800, 0.1450, 0.0090), 0.0120, 0.0024);
    let well = disc(p, v3(CENTER.x, 0.0, 0.0), 0.1395, -0.0050, 0.02) - 0.0006;
    pile.add(carve(plate, well, 0.0010), Stuff { at: (p.z, p.x), across: v3(0.0, 0.0, 0.10), ..SATIN });
    pile.add(bar(flat, v3(0.0, 0.0, -0.0190), v3(0.1788, 0.1438, 0.0020), 0.0110, 0.0004), BLACK);
    let base = bar(flat, v3(0.0, 0.0, -0.0360), v3(0.1812, 0.1462, 0.0155), 0.0130, 0.0050);
    let seam = (p.y + 0.0355).abs() - 0.0006;
    pile.add(carve(base, seam.max(0.1450 - p.z.abs()).max(-0.1800 + p.x.abs()), 0.0004), RUBBER);
    // 四隅の皿ねじ
    let corner = v3(p.x.abs() - 0.1700, p.y, p.z.abs() - 0.1350);
    let cross = (corner.x.abs().min(corner.z.abs()) - 0.0005).max(corner.x.hypot(corner.z) - 0.0022).max(-0.0004 - p.y);
    pile.add(disc(corner, v3(0.0, 0.0, 0.0), 0.0036, -0.003, 0.0004).max(-cross), STEEL);

    // 回す・止めるの大きなボタンと、速さのボタン。光る縁と点が付く
    let button = |x: f32, z: f32, half: (f32, f32), high: f32| bar(flat, v3(x, z, 0.0), v3(half.0, half.1, high), 0.0022, 0.0010);
    let pit = |x: f32, z: f32, half: (f32, f32)| bar(flat, v3(x, z, 0.0006), v3(half.0 + 0.0014, half.1 + 0.0014, 0.0008), 0.0030, 0.0004);
    pile.add(pit(-0.1500, -0.1180, (0.0190, 0.0150)), BLACK);
    pile.add(button(-0.1500, -0.1180, (0.0190, 0.0150), 0.0042), Stuff { at: (p.z, p.x), across: v3(0.0, 0.0, 0.08), ..ALUMINUM });
    // 三角と四角の印
    let (u, v) = (p.x + 0.1500, p.z + 0.1180);
    let play = (u + 0.0072 - 0.0020).abs().max(v.abs()) - 0.0020;
    let play = play.max((v.abs() * 0.87 + (u + 0.0072) * 0.5) - 0.0024);
    let stop = (u - 0.0052).abs().max(v.abs()) - 0.0021;
    let line = (u + 0.0004 + v * 0.3).abs().max(v.abs() - 0.0030) - 0.0003;
    pile.add(play.min(stop).min(line).max((p.y - 0.0042).abs() - 0.00006), BLACK);
    for (i, x) in [-0.1120, -0.0900].into_iter().enumerate() {
        pile.add(pit(x, -0.1260, (0.0080, 0.0070)), BLACK);
        pile.add(button(x, -0.1260, (0.0080, 0.0070), 0.0032), Stuff { at: (p.z, p.x), across: v3(0.0, 0.0, 0.08), ..ALUMINUM });
        let lit = ball(p, v3(x, 0.0030, -0.1215), 0.0013);
        pile.add(lit, if i == 0 { LED_RED } else { LED_OFF });
    }
    // 電源のつまみと、点を照らす赤い明かり
    let post = p - v3(-0.1675, 0.0, -0.0865);
    let tower = rod(v3(post.x, post.z, p.y), 0.0, 0.0, -0.002, 0.0150, 0.0090, 0.0016);
    let ribs = (repeat(post.x.atan2(post.z), TAU / 24.0).abs() * 0.0090 - 0.0005).max(0.0085 - p.y).max(0.0085 - post.x.hypot(post.z));
    let window = block(post, v3(0.0066, 0.0042, 0.0046), v3(0.0042, 0.0026, 0.0042), 0.0010);
    pile.add(tower.max(-ribs).max(-window), ALUMINUM);
    pile.add(window + 0.0012, LED_RED);
    // 速さを変えるつまみの溝、目盛り、つまみ
    pile.add(button(0.1600, -0.0600, (0.0110, 0.0600), 0.0012), BLACK);
    let slot = bar(flat, v3(0.1600, -0.0600, 0.0010), v3(0.0014, 0.0520, 0.0012), 0.0010, 0.0);
    pile.add(slot, BLACKED);
    let long = if repeat(p.z + 0.0600, 0.0250).abs() < 0.0012 { 0.0046 } else { 0.0026 };
    let ticks = (repeat(p.z + 0.0600, 0.0050).abs() - 0.00028).max((p.z + 0.0600).abs() - 0.0510).max((p.x - 0.1600 + 0.0060).abs() - long * 0.5).max((p.y - 0.0012).abs() - 0.00006);
    pile.add(ticks, WHITE);
    let cap_of = bar(flat, v3(0.1600, -0.0520, 0.0052), v3(0.0088, 0.0062, 0.0044), 0.0016, 0.0014);
    let dip = pin(p, v3(0.1600, 0.0160, -0.0520), 0.02, 0.0078);
    pile.add(carve(cap_of, dip, 0.0008), BLACKED);
    pile.add(block(p, v3(0.1600, 0.0083, -0.0520), v3(0.0088, 0.0006, 0.0004), 0.0), WHITE);
    pile.add(ball(p, v3(0.1712, 0.0010, -0.0600), 0.0013), LED_GREEN);
}

// p は回転盤の中心から
fn platter(p: Vec3, pile: &mut Pile) {
    let r = p.x.hypot(p.z);
    let out = v3(p.x, 0.0, p.z) * (1.0 / r.max(1e-6));
    // 縁を斜めに落とした盤。側面に、大きさの違う点を 4 列並べる
    let lip = 0.1366 + (0.0030 - p.y).clamp(-0.0060, 0.0070) * 0.22;
    let plate = cap(r - lip, (p.y - 0.0025).abs() - 0.0065, 0.0010);
    pile.add(plate, Stuff { at: (r, 0.0), across: out * 0.14, ..ALUMINUM });
    let row = ((p.y + 0.0036) / 0.0031).floor().clamp(0.0, 3.0);
    let step = TAU / [150.0, 162.0, 174.0, 186.0][row as usize];
    let dot = v3(repeat(p.z.atan2(p.x), step) * 0.1366, p.y + 0.0036 - (row + 0.5) * 0.0031, 0.0);
    let dots = cap(dot.x.hypot(dot.y) - 0.00118, (r - lip).abs() - 0.0005, 0.0004);
    pile.add(dots, CHROME);
    // 滑る布の縁
    pile.add(cap(r - 0.1300, (p.y - 0.0092).abs() - 0.0004, 0.0003), RUBBER);
    // レコード。曲の切れ目は溝がなく、鏡のように光る
    let track = [0.0640, 0.0795, 0.0940, 0.1075];
    let plain = r > 0.1218 || r < 0.0575 || track.iter().any(|t| (r - t).abs() < 0.0009);
    let groove = if plain { 0.0 } else { (r * TAU / 0.00125).sin() * 0.000010 + (r * 233.0).sin() * (r * 611.0).sin() * 0.00002 };
    let edge = cap(r - 0.1245, (p.y - 0.0103).abs() - 0.0009, 0.0008);
    pile.add(edge + groove, Stuff { at: (r, 0.0), across: out * if plain { 0.03 } else { 0.34 }, ..VINYL });
    pile.add(disc(p, Vec3::default(), LABEL_SIZE, 0.0108, 0.0113) - 0.0002, LABEL);
    let spindle = rod(v3(p.x, p.z, p.y), 0.0, 0.0, 0.0, 0.0240, 0.0036, 0.0022);
    pile.add(spindle, CHROME);
}

fn arm(p: Vec3, pile: &mut Pile) {
    let base = v3(p.x - PIVOT.x, p.z - PIVOT.z, p.y);
    let round = base.x.hypot(base.y);
    let around = v3(base.x, 0.0, base.y) * (1.0 / round.max(1e-6));
    // 高さを変える台。外の輪に目盛り
    let ring = rod(base, 0.0, 0.0, -0.0020, 0.0095, 0.0320, 0.0016);
    let angle = base.x.atan2(base.y);
    let tick = (repeat(angle, TAU / 72.0).abs() * 0.0320 - 0.00035).max(p.y - 0.0080).max(0.0045 - p.y).max(0.0316 - round);
    pile.add(ring, Stuff { at: (round, 0.0), across: around * 0.12, ..ALUMINUM });
    pile.add(ring.max(tick) - 0.00005, BLACK);
    let collar = rod(base, 0.0, 0.0, 0.0080, 0.0165, 0.0215, 0.0014);
    let knurls = (repeat(angle, TAU / 48.0).abs() * 0.0215 - 0.0007).max(0.0206 - round).max(0.0100 - p.y);
    pile.add(collar.max(-knurls), BLACKED);
    pile.add(rod(base, 0.0, 0.0, 0.0150, 0.0420, 0.0088, 0.0012), CHROME);
    // 腕を支える、二股の枠
    let way = (v3(0.118, 0.030, -0.020) - PIVOT).unit();
    let side = v3(-way.z, 0.0, way.x);
    let q = p - PIVOT;
    let (s, y, t) = (q.dot(side), q.y, q.dot(way));
    let yoke = (v3(s, y, 0.0).length() - 0.0150).abs().hypot(t) - 0.0028;
    pile.add(yoke, BLACKED);
    pile.add(cap(y.hypot(t) - 0.0030, s.abs() - 0.0190, 0.0006), STEEL);
    // S 字に曲がった、磨いた管
    let (bend, neck, shell) = (v3(0.118, 0.030, -0.020), v3(0.086, 0.0275, -0.064), v3(0.068, 0.0235, -0.088));
    let tube_of = blend(blend(limb(p, PIVOT, bend, 0.0044, 0.0040), limb(p, bend, neck, 0.0040, 0.0037), 0.006), limb(p, neck, shell + (neck - shell) * 0.45, 0.0037, 0.0036), 0.004);
    pile.add(tube_of, CHROME);
    // 重り。溝のある太い円柱と、数字の輪
    let tail = PIVOT - way * 0.0560;
    let q = p - tail;
    let (along, out) = (q.dot(way), (q - way * q.dot(way)).length());
    pile.add(limb(p, PIVOT, PIVOT - way * 0.0700, 0.0046, 0.0046), CHROME);
    let weight = cap(out - 0.0148, (along + 0.004).abs() - 0.0125, 0.0014);
    let rings = (repeat(along + 0.004, 0.0032).abs() - 0.0006).max(0.0140 - out).max((along + 0.004).abs() - 0.0100);
    pile.add(weight.max(-rings), BLACKED);
    pile.add(cap(out - 0.0128, (along - 0.0115).abs() - 0.0030, 0.0006), ALUMINUM);

    // 針先の部品。黒い枠、橙の針の箱、指かけ
    let way = (shell - neck).unit();
    let side = v3(way.z, 0.0, -way.x).unit();
    let q = p - shell;
    let q = v3(q.dot(side), q.y, q.dot(way));
    pile.add(cap((q.x.hypot(q.y - 0.001)) - 0.0052, (q.z + 0.0190).abs() - 0.0040, 0.0010), CHROME);
    let head = bar(v3(q.x, q.z, q.y), v3(0.0, 0.0, 0.0), v3(0.0095, 0.0165, 0.0024), 0.0030, 0.0012);
    let holes = bar(v3(q.x.abs(), repeat(q.z, 0.0090), q.y), v3(0.0040, 0.0, 0.0), v3(0.0012, 0.0030, 0.01), 0.0010, 0.0).max(q.z.abs() - 0.0130);
    pile.add(carve(head, holes, 0.0006), BLACKED);
    pile.add(limb(q, v3(0.0090, 0.0010, 0.0080), v3(0.0190, 0.0030, 0.0120), 0.0015, 0.0015).min(limb(q, v3(0.0190, 0.0030, 0.0120), v3(0.0250, 0.0070, 0.0125), 0.0015, 0.0018)), CHROME);
    let cartridge = block(q, v3(0.0, -0.0062, 0.0030), v3(0.0070, 0.0040, 0.0110), 0.0016);
    pile.add(cartridge, CARTRIDGE);
    pile.add(block(q, v3(0.0, -0.0086, 0.0110), v3(0.0052, 0.0020, 0.0060), 0.0012), WHITE);
    pile.add(limb(q, v3(0.0, -0.0098, 0.0120), v3(0.0, -0.0118, 0.0168), 0.0008, 0.0004), CHROME);
    // 腕置きと、腕を上げる小さな棒
    pile.add(limb(p, v3(0.1620, 0.0, 0.0100), v3(0.1620, 0.0200, 0.0100), 0.0036, 0.0030), BLACKED);
    let hook = ((p.x - 0.1620).hypot(p.y - 0.0250) - 0.0055).abs() - 0.0014;
    pile.add(hook.max((p.z - 0.0100).abs() - 0.0030).max(p.y - 0.0275), BLACKED);
    pile.add(limb(p, v3(0.1660, 0.0080, 0.0620), v3(0.1720, 0.0220, 0.0500), 0.0016, 0.0016).min(ball(p, v3(0.1720, 0.0220, 0.0500), 0.0032)), CHROME);
}

// スクラッチで動く左手と袖は、本体と別に描く
pub fn scratch(p: Vec3) -> (f32, Stuff) {
    let mut pile = Pile::default();
    SCRATCH.put(p, &mut pile);
    pile.0
}

// 左手は手のひらを下にして、指を開いてレコードにのせる。指は盤の中心の方へ向く
static SCRATCH: LazyLock<Hand> = LazyLock::new(|| {
    let way = v3(0.62, 0.0, 0.78).unit();
    let side = v3(-way.z, 0.0, way.x); // 小指の方
    let index = v3(CENTER.x - 0.060, 0.030, -0.092);
    let wrist = index - way * 0.086 + side * 0.026 + v3(0.0, 0.024, 0.0);
    let fingers = std::array::from_fn(|i| {
        let k = i as f32;
        // 付け根は、中指が一番前で一番高い
        let base = index + side * (0.0195 * k) + way * [0.0, 0.004, -0.002, -0.012][i] + v3(0.0, [0.0, 0.002, 0.001, -0.003][i], 0.0);
        let fan = (way + side * (0.15 * k - 0.18)).unit();
        let length = [0.064, 0.070, 0.065, 0.052][i];
        // 指先は、盤の上に軽く触れる
        let at = |t: f32, y: f32| v3(base.x + fan.x * length * t, y, base.z + fan.z * length * t);
        [base, at(0.50, base.y + 0.003), at(0.82, 0.0255), at(1.0, 0.0190)]
    });
    let thumb = [wrist + way * 0.018 - side * 0.018 - v3(0.0, 0.006, 0.0), index - side * 0.026 - way * 0.026 - v3(0.0, 0.004, 0.0), index - side * 0.042 + way * 0.004 - v3(0.0, 0.005, 0.0), index - side * 0.050 + way * 0.029 - v3(0.0, 0.0095, 0.0)];
    Hand::new(Bones { wrist, elbow: wrist + v3(-0.060, -0.110, -0.260), back: v3(0.0, 1.0, 0.0), fingers, thumb })
});

// 右手は、本体の右手前の角を下から持つ。親指は天板の上、ほかの指は底へ回す
static RIGHT: LazyLock<Hand> = LazyLock::new(|| {
    let under = |z: f32| [v3(0.2010, -0.0560, z - 0.018), v3(0.1760, -0.0640, z), v3(0.1520, -0.0625, z + 0.008), v3(0.1340, -0.0560, z + 0.012)];
    Hand::new(Bones {
        wrist: v3(0.212, -0.078, -0.212),
        elbow: v3(0.250, -0.200, -0.450),
        back: v3(0.70, -0.70, -0.10).unit(),
        fingers: [under(-0.108), under(-0.128), under(-0.147), under(-0.165)],
        thumb: [v3(0.2060, -0.0400, -0.1950), v3(0.1930, -0.0080, -0.1720), v3(0.1760, 0.0090, -0.1480), v3(0.1570, 0.0100, -0.1290)],
    })
});

