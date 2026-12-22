// 小銃。原点は機関部の中心で、x は右、y は上、z は銃口の方
use super::Pile;
use super::field::*;
use super::finish::*;
use super::hands::*;
use std::sync::LazyLock;
use varm::math::{Vec3, v3};

const BORE: f32 = 0.004; // 銃身の高さ

pub fn rifle(p: Vec3) -> (f32, Stuff) {
    let mut pile = Pile::default();
    body(p, &mut pile);
    hands(p, &mut pile);
    pile.0
}

// 銃だけ。人物が持つ形にも使う
pub fn body(p: Vec3, pile: &mut Pile) {
    if pile.near(p, v3(0.004, -0.008, 0.012), v3(0.046, 0.056, 0.140)) {
        receiver(p, pile);
    }
    if pile.near(p, v3(0.0, 0.004, 0.205), v3(0.030, 0.046, 0.100)) {
        furniture(p, pile);
    }
    if pile.near(p, v3(0.0, 0.012, 0.300), v3(0.018, 0.050, 0.182)) {
        barrel(p, pile);
    }
    if pile.near(p, v3(0.0, -0.110, 0.090), v3(0.020, 0.120, 0.075)) {
        magazine(p, pile);
    }
    if pile.near(p, v3(0.0, -0.080, -0.050), v3(0.022, 0.075, 0.080)) {
        grip(p, pile);
    }
    if pile.near(p, v3(0.0, -0.045, -0.235), v3(0.026, 0.085, 0.145)) {
        stock(p, pile);
    }
}

// 頭の丸い鋲
fn rivet(p: Vec3, side: f32, y: f32, z: f32, size: f32) -> f32 {
    let q = v3(p.x * side, p.y - y, p.z - z);
    let deep = size * 1.15;
    ((q - v3(0.0160 - deep + 0.0013, 0.0, 0.0)).length() - deep).max(0.0140 - q.x)
}

fn receiver(p: Vec3, pile: &mut Pile) {
    // 薄い鋼板を曲げた箱
    let shell = bar(p, v3(0.0, -0.0135, -0.002), v3(0.0160, 0.0235, 0.104), 0.0040, 0.0008);
    // 弾倉の上の、浅い楕円のへこみ
    let dent = limb(p, v3(-0.0245, -0.0235, 0.048), v3(-0.0245, -0.0235, 0.078), 0.0100, 0.0100);
    let mut steel = carve(shell, dent, 0.0024);
    // 前の補強と、上の縁の折り返し
    let front = bar(p, v3(0.0, -0.0135, 0.092), v3(0.0166, 0.0240, 0.0115), 0.0040, 0.0006);
    steel = blend(steel, front, 0.0012);
    let lip = block(p, v3(0.0, 0.0085, -0.004), v3(0.0168, 0.0018, 0.098), 0.0008);
    steel = steel.min(lip);
    // 下の縁の、ごく浅い線
    let line = cap((p.y + 0.0335).abs() - 0.0005, 0.0154 - p.x.abs(), 0.0);
    steel = steel.max(-line.max((p.z + 0.03).abs() - 0.062));
    pile.add(steel, BLUED);
    for (y, z, size) in [(-0.0030, 0.0940, 0.0030), (-0.0205, 0.0940, 0.0030), (-0.0290, 0.0860, 0.0026), (-0.0265, 0.0190, 0.0028), (-0.0050, -0.0880, 0.0030), (-0.0230, -0.0900, 0.0030), (-0.0290, -0.0780, 0.0026)] {
        pile.add(rivet(p, 1.0, y, z, size).min(rivet(p, -1.0, y, z, size)), BLUED);
    }
    // 引き金や撃鉄の軸。左の面では、細い板が抜け止めになる
    for (y, z) in [(-0.0190, -0.0060), (-0.0190, -0.0330), (-0.0070, -0.0480)] {
        let head = pin(p, v3(0.0, y, z), 0.0172, 0.0031);
        let hole = pin(p, v3(-0.0175, y, z), 0.0010, 0.0014);
        pile.add(carve(head, hole, 0.0004), STEEL);
    }
    pile.add(limb(p, v3(-0.0163, -0.0175, 0.0010), v3(-0.0163, -0.0172, -0.0400), 0.0008, 0.0008), CAST);
    // 右の面の切り替えの板と、薬莢の口。左からはほとんど見えない
    pile.add(limb(p, v3(0.0172, -0.0060, -0.040), v3(0.0172, -0.0120, 0.030), 0.0044, 0.0026).max((p.x - 0.0174).abs() - 0.0009), BLUED);

    // 上のふた。横に畝を打ち出した薄い板
    let arch = |grow: f32| {
        let q = v3(p.x, (p.y - 0.0120).max(0.0), 0.0);
        let side = q.x.hypot(q.y) - 0.0162 - grow;
        cap(side.max(0.0078 - p.y), (p.z + 0.0035).abs() - 0.0975, 0.0016)
    };
    let mut cover = arch(0.0);
    if (p.z + 0.012).abs() < 0.075 {
        // 畝は 8 本。ふもとはなだらかで、下の縁の手前で消える
        let ridge = 1.0 - ease(0.0008, 0.0030, repeat(p.z + 0.012, 0.0172).abs());
        let fade = ease(0.0100, 0.0165, p.y) * (1.0 - ease(0.064, 0.068, (p.z + 0.012).abs()));
        cover -= 0.0013 * ridge * fade;
    }
    // 右の、引き手の通る切り欠き
    let slot = block(p, v3(0.0165, 0.0100, 0.052), v3(0.0050, 0.0065, 0.043), 0.002);
    let bolt = rod(p, 0.0040, 0.0105, -0.040, 0.094, 0.0098, 0.001);
    pile.add(bolt, STEEL);
    pile.add(cover.max(-slot), COVER);
    // 引き手
    let handle = blend(limb(p, v3(0.0100, 0.0110, 0.052), v3(0.0270, 0.0125, 0.052), 0.0042, 0.0034), limb(p, v3(0.0270, 0.0125, 0.052), v3(0.0365, 0.0165, 0.0535), 0.0036, 0.0050), 0.003);
    pile.add(handle, COVER);
    // 後ろに出た、ばねの留め
    let button = bar(p, v3(0.0, 0.0125, -0.1015), v3(0.0052, 0.0072, 0.0050), 0.0030, 0.0012);
    let lines = (repeat(p.y, 0.0022).abs() - 0.0005).max(p.z + 0.1052);
    pile.add(button.max(-lines), CAST);

    // 照門の台。前へ低くなり、上に距離の目盛りの付いた板が載る
    let slope = 0.0318 - (p.z - 0.118).max(0.0) * 0.20;
    let base = bar(p, v3(0.0, 0.0165, 0.1235), v3(0.0118, 0.0170, 0.0250), 0.0030, 0.0012).max(p.y - slope);
    let bed = block(p, v3(0.0, 0.0350, 0.1170), v3(0.0070, 0.0060, 0.0300), 0.001);
    pile.add(carve(base, bed, 0.0010), BLUED);
    let leaf_y = 0.0315 + (0.146 - p.z) * 0.045;
    let leaf = bar(v3(p.x, p.y - leaf_y, p.z), v3(0.0, 0.0, 0.1130), v3(0.0062, 0.0013, 0.0330), 0.0008, 0.0006);
    let marks = (repeat(p.z, 0.0050).abs() - 0.00035).max(p.x.abs() - 0.0050).max(0.0010 - (p.y - leaf_y)).max((p.z - 0.121).abs() - 0.0135);
    pile.add(leaf.max(-marks), BLUED);
    let slider = bar(p, v3(0.0, leaf_y, 0.1020), v3(0.0104, 0.0031, 0.0040), 0.0014, 0.0010);
    pile.add(slider.max(-((repeat(p.z, 0.0016).abs() - 0.0003).max(0.0098 - p.x.abs()))), BLUED);
    let notch = bar(p, v3(0.0, leaf_y + 0.0030, 0.0815), v3(0.0062, 0.0042, 0.0016), 0.0010, 0.0005);
    let cut = pin(v3(p.z, p.y, p.x), v3(0.0815, leaf_y + 0.0065, 0.0), 0.004, 0.0014).min(block(p, v3(0.0, leaf_y + 0.0095, 0.0815), v3(0.0014, 0.0030, 0.004), 0.0));
    pile.add(notch.max(-cut), BLUED);
}

fn furniture(p: Vec3, pile: &mut Pile) {
    // 下の持ち手。横が手のひらの形にふくらむ
    let swell = 0.0028 * (1.0 - ((p.z - 0.196) / 0.055).powi(2)).max(0.0);
    let lower = {
        let q = v3(p.x * 0.0225 / (0.0225 + swell), p.y, p.z);
        let main = bar(q, v3(0.0, -0.0105, 0.2010), v3(0.0225, 0.0185, 0.0850), 0.0115, 0.0030);
        // 上の縁は、銃身に沿って削ってある
        main.max((q.x.abs() - 0.0125) * 0.80 + (q.y - 0.0030) * 0.60 - 0.0045)
    };
    // 放熱の溝
    let vent = limb(v3(p.x.abs(), p.y, p.z), v3(0.0235, 0.0005, 0.243), v3(0.0215, 0.0005, 0.266), 0.0026, 0.0026);
    pile.add(carve(lower, vent, 0.0015), WOOD);
    // 上の持ち手。ガスの管を包む
    let q = v3(p.x, p.y - 0.0255, p.z);
    let upper = cap((q.x * 0.98).hypot(q.y) - 0.0152, (p.z - 0.2085).abs() - 0.0555, 0.0026).max(-0.0065 - q.y);
    pile.add(upper, Stuff { color: v3(0.285, 0.076, 0.022), ..WOOD });
    // 両端の鋼の輪
    for (z, half, radius) in [(0.1510, 0.0024, 0.0150), (0.2665, 0.0026, 0.0150)] {
        pile.add(cap(q.x.hypot(q.y) - radius, (p.z - z).abs() - half, 0.0008).max(-0.0075 - q.y), BLUED);
    }
    let rear = bar(p, v3(0.0, -0.0085, 0.1130), v3(0.0205, 0.0175, 0.0035), 0.0095, 0.0010);
    pile.add(rear, BLUED);
    let front = bar(p, v3(0.0, -0.0085, 0.2905), v3(0.0205, 0.0170, 0.0058), 0.0095, 0.0014);
    pile.add(front, BLUED);
    pile.add(pin(p, v3(0.0, -0.0010, 0.2915), 0.0215, 0.0024), STEEL);
}

fn barrel(p: Vec3, pile: &mut Pile) {
    pile.add(tube(p, 0.0, BORE, 0.100, 0.452, 0.0075), DARK);
    // ガスの管と、銃身から斜めに上がる口
    pile.add(rod(p, 0.0, 0.0255, 0.140, 0.316, 0.0078, 0.001), BLUED);
    let ring = rod(p, 0.0, BORE, 0.312, 0.346, 0.0118, 0.0012);
    let rise = limb(p, v3(0.0, 0.0060, 0.342), v3(0.0, 0.0240, 0.318), 0.0098, 0.0100).max(0.300 - p.z);
    let block_top = rod(p, 0.0, 0.0255, 0.300, 0.330, 0.0100, 0.0014);
    pile.add(blend(blend(ring, rise, 0.004), block_top, 0.003), CAST);
    // 銃身の下の、掃除の棒
    pile.add(rod(p, 0.0, BORE - 0.0145, 0.290, 0.446, 0.0021, 0.0008), STEEL);
    // 照星。2 枚の耳が、上で丸く向き合う
    let collar = rod(p, 0.0, BORE, 0.378, 0.410, 0.0112, 0.0012);
    let tower = bar(p, v3(0.0, 0.0185, 0.3930), v3(0.0068, 0.0120, 0.0100), 0.0020, 0.0014);
    let waist = pin(p, v3(0.0, 0.0165, 0.3930), 0.02, 0.0042);
    let foot = bar(p, v3(0.0, -0.0090, 0.3930), v3(0.0050, 0.0070, 0.0120), 0.0015, 0.0010);
    pile.add(blend(blend(collar, carve(tower, waist, 0.002), 0.003), foot, 0.003), CAST);
    let hood = {
        let q = v3(p.x, p.y - 0.0415, 0.0);
        let ear = (q.x.hypot(q.y) - 0.0105).abs() - 0.0014;
        cap(ear.max(q.y - 0.0058).max(-0.0115 - q.y), (p.z - 0.3930).abs() - 0.0075, 0.0007)
    };
    let saddle = bar(p, v3(0.0, 0.0310, 0.3930), v3(0.0085, 0.0024, 0.0075), 0.0012, 0.0008);
    pile.add(blend(hood, saddle, 0.0015), CAST);
    pile.add(disc(p, v3(0.0, 0.0, 0.3930), 0.0013, 0.030, 0.0440).min(disc(p, v3(0.0, 0.0, 0.3930), 0.0030, 0.030, 0.0350)), STEEL);
    // 斜めに切った、銃口の部品
    let nut = rod(p, 0.0, BORE, 0.440, 0.452, 0.0100, 0.0008);
    let teeth = (repeat(p.x.atan2(p.y - BORE), std::f32::consts::TAU / 12.0).abs() * 0.0100 - 0.0007).max(0.0092 - p.x.hypot(p.y - BORE)).max(0.440 - p.z).max(p.z - 0.452);
    pile.add(nut.max(-teeth), CAST);
    let slant = rod(p, 0.0, BORE, 0.452, 0.4780, 0.0098, 0.0010);
    let slice = (p.z - 0.4745) * 0.86 + (p.y - BORE - 0.0098) * 0.40;
    let bore = tube(p, 0.0, BORE, 0.44, 0.50, 0.0056);
    pile.add(slant.max(slice).max(-bore), CAST);
}

fn magazine(p: Vec3, pile: &mut Pile) {
    // 下へ行くほど前へ曲がる
    let bend = (p.y + 0.055).min(0.0);
    let q = v3(p.x, p.y, p.z - 0.0560 - bend * bend * 2.5);
    // 打ち出した畝。横の面は縦に 3 本、上の方に横の段
    let flat = (0.0112 - p.x.abs()).abs() < 0.006;
    let mut rise = 0.0;
    if flat {
        let ribs = [-0.0165, 0.0, 0.0165].iter().map(|z| 1.0 - ease(0.0018, 0.0040, (q.z - z).abs())).fold(0.0, f32::max);
        let fade = ease(-0.070, -0.080, q.y) * ease(-0.196, -0.186, q.y);
        let band = 1.0 - ease(0.0010, 0.0026, (q.y + 0.0660).abs());
        rise = 0.0013 * (ribs * fade).max(band);
    }
    let shell = bar(v3(q.x, q.z, q.y), v3(0.0, 0.0, -0.1170), v3(0.0112, 0.0310, 0.0850), 0.0034, 0.0010) - rise;
    pile.add(shell, CAST);
    // 背の厚い縁と、底の板
    let spine = bar(v3(q.x, q.z, q.y), v3(0.0, 0.0318, -0.1240), v3(0.0060, 0.0024, 0.0750), 0.0014, 0.001);
    pile.add(spine, CAST);
    let floor = bar(v3(q.x, q.z, q.y), v3(0.0, 0.0, -0.2030), v3(0.0134, 0.0345, 0.0034), 0.0040, 0.0012);
    pile.add(floor, CAST);
}

fn grip(p: Vec3, pile: &mut Pile) {
    // 用心鉄と、弾倉の留め金と、引き金
    let outer = block(p, v3(0.0, -0.0500, -0.0140), v3(0.0060, 0.0180, 0.0330), 0.0060);
    let inner = block(p, v3(0.0, -0.0480, -0.0140), v3(0.02, 0.0180, 0.0310), 0.0060);
    pile.add(carve(outer, inner, 0.0006).max(p.y + 0.0355), BLUED);
    pile.add(limb(p, v3(0.0, -0.0380, 0.0165), v3(0.0, -0.0560, 0.0125), 0.0034, 0.0026).max(p.x.abs() - 0.0052), CAST);
    let trigger = (((p.y + 0.0480).hypot(p.z - 0.0080) - 0.0230).abs() - 0.0018).max(p.x.abs() - 0.0032).max(p.y + 0.034).max(-0.0620 - p.y).max(p.z + 0.006);
    pile.add(trigger, STEEL);
    // 握り。指の当たる前は丸く、横に細かい溝
    let g = v3(p.x, p.y + 0.040, p.z + 0.058);
    let g = v3(g.x, g.y * 0.94 - g.z * 0.34, g.z * 0.94 + g.y * 0.34);
    let wide = 0.0128 + 0.0022 * ease(-0.02, -0.09, g.y);
    let shape = bar(v3(g.x, g.z, g.y), v3(0.0, 0.0, -0.0520), v3(wide, 0.0190, 0.0520), 0.0105, 0.0035);
    let rows = (repeat(g.y, 0.0040).abs() - 0.0007).max((g.y + 0.052).abs() - 0.030).max(g.z.abs() - 0.0125).max(wide - 0.0010 - g.x.abs());
    pile.add(shape.max(-rows), BAKELITE);
}

fn stock(p: Vec3, pile: &mut Pile) {
    // 機関部のすぐ後ろは細く、床尾へ広がる
    let t = ((-0.104 - p.z) / 0.245).clamp(0.0, 1.0);
    let top = mix(0.0040, -0.0125, t.powf(0.8));
    let low = mix(-0.0330, -0.1160, t * t * 0.30 + t * 0.70);
    let half = (top - low) * 0.5;
    let wide = mix(0.0148, 0.0182, t);
    let q = v3(p.x, p.y - (top + low) * 0.5, p.z);
    let round = mix(0.0100, 0.0130, t);
    let (x, y) = (q.x.abs() - wide + round, q.y.abs() - half + round);
    let side = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - round;
    let wood = cap(side, (p.z + 0.2215).abs() - 0.1185, 0.0016);
    // 後ろの下の、掃除道具の穴はない。上の面の、ねじ止めの鋼の舌
    pile.add(wood, WOOD);
    let tongue = bar(p, v3(0.0, 0.0018, -0.1180), v3(0.0058, 0.0028, 0.0200), 0.0022, 0.0014);
    pile.add(tongue, BLUED);
    for z in [-0.1130, -0.1290] {
        let screw = disc(p, v3(0.0, 0.0, z), 0.0036, 0.0020, 0.0056) - 0.0003;
        let slot = block(p, v3(0.0, 0.0060, z), v3(0.0006, 0.0012, 0.0050), 0.0);
        pile.add(screw.max(-slot), STEEL);
    }
    // 床尾の鋼の板
    let plate = bar(p, v3(0.0, -0.0645, -0.3420), v3(0.0186, 0.0530, 0.0022), 0.0130, 0.0012);
    pile.add(plate, BLUED);
    // 吊り紐の金具。左の面の小さな台と、動く輪
    pile.add(rod(v3(p.y, p.z, p.x), -0.0330, -0.1850, -0.0190, -0.0140, 0.0085, 0.001).max(p.x), BLUED);
    let ring = {
        let q = p - v3(-0.0225, -0.0420, -0.1850);
        let (y, z) = (q.y.abs() - 0.0060, q.z.abs() - 0.0110);
        let frame = (y.max(0.0).hypot(z.max(0.0)) + y.max(z).min(0.0) - 0.0025).abs();
        frame.hypot(q.x) - 0.0013
    };
    pile.add(ring, STEEL);
}

// 左手は下の持ち手を下から包み、親指は左の面に沿って前へ。右手は握りを包み、人さし指は引き金の横
static LEFT: LazyLock<Hand> = LazyLock::new(|| {
    let around = |z: f32| [v3(-0.004, -0.0535, z), v3(0.0325, -0.0385, z + 0.002), v3(0.0385, -0.0085, z + 0.003), v3(0.0295, 0.0110, z + 0.004)];
    Hand::new(Bones {
        wrist: v3(-0.033, -0.082, 0.138),
        elbow: v3(-0.165, -0.300, -0.130),
        back: v3(-0.30, -0.95, -0.10).unit(),
        fingers: [around(0.2450), around(0.2240), around(0.2030), around(0.1840)],
        thumb: [v3(-0.0350, -0.0640, 0.1580), v3(-0.0405, -0.0320, 0.1810), v3(-0.0395, -0.0060, 0.2070), v3(-0.0345, 0.0085, 0.2320)],
    })
});

static RIGHT: LazyLock<Hand> = LazyLock::new(|| Hand::new(Bones {
    wrist: v3(0.020, -0.120, -0.156),
    elbow: v3(0.110, -0.300, -0.340),
    back: v3(0.86, 0.10, -0.50).unit(),
    fingers: [
        [v3(0.0265, -0.0580, -0.0690), v3(0.0235, -0.0500, -0.0310), v3(0.0190, -0.0510, -0.0080), v3(0.0060, -0.0530, 0.0010)],
        [v3(0.0275, -0.0765, -0.0730), v3(0.0235, -0.0810, -0.0360), v3(0.0020, -0.0830, -0.0280), v3(-0.0180, -0.0830, -0.0420)],
        [v3(0.0275, -0.0945, -0.0810), v3(0.0235, -0.1005, -0.0425), v3(0.0020, -0.1030, -0.0345), v3(-0.0180, -0.1030, -0.0485)],
        [v3(0.0265, -0.1110, -0.0900), v3(0.0220, -0.1190, -0.0530), v3(0.0025, -0.1215, -0.0450), v3(-0.0160, -0.1215, -0.0570)],
    ],
    thumb: [v3(0.0060, -0.0880, -0.1260), v3(-0.0150, -0.0620, -0.1010), v3(-0.0250, -0.0520, -0.0710), v3(-0.0245, -0.0465, -0.0440)],
}));

fn hands(p: Vec3, pile: &mut Pile) {
    LEFT.put(p, pile);
    RIGHT.put(p, pile);
}
