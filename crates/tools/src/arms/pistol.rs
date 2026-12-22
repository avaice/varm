// 拳銃。原点は銃身の軸の上で、x は右、y は上、z は銃口の方
use super::Pile;
use super::field::*;
use super::finish::*;
use super::hands::*;
use std::sync::LazyLock;
use varm::math::{Vec3, v3};

const TILT: (f32, f32) = (0.28, 0.96); // 握りの傾きの sin と cos

pub fn pistol(p: Vec3) -> (f32, Stuff) {
    let mut pile = Pile::default();
    let g = lean(p, GRIP_TOP, TILT);
    body(p, g, &mut pile);
    hands(p, &mut pile);
    pile.0
}

// 銃だけ
pub fn body(p: Vec3, g: Vec3, pile: &mut Pile) {
    if pile.near(p, v3(0.0, 0.001, 0.012), v3(0.018, 0.022, 0.116)) {
        slide(p, pile);
    }
    if pile.near(p, v3(0.0, -0.036, 0.006), v3(0.017, 0.030, 0.104)) {
        frame(p, pile);
    }
    if pile.near(p, v3(0.0, -0.075, -0.066), v3(0.019, 0.062, 0.054)) {
        grip(g, pile);
    }
}

fn slide(p: Vec3, pile: &mut Pile) {
    // 上へ行くほど細い断面の、長い箱。前は斜めに落とす
    let lean = (p.x.abs() - 0.0112) * 0.985 + (p.y - 0.002) * 0.17;
    let whole = bar(p, v3(0.0, -0.0005, 0.0150), v3(0.0117, 0.0128, 0.1050), 0.0052, 0.0009).max(lean).max((p.z - 0.1230 - p.y * 0.9) * 0.743);
    // 前半分の上は大きく開いていて、銃身が見える
    let open = bar(v3(p.x, p.z, p.y), v3(0.0, 0.0490, 0.0320), v3(0.02, 0.0510, 0.0318), 0.0110, 0.0);
    let port = block(p, v3(0.0125, 0.0040, 0.0140), v3(0.0060, 0.0060, 0.0180), 0.0030);
    let bore = tube(p, 0.0, 0.0, -0.0040, 0.14, 0.0083);
    let mut body = carve(whole, open, 0.0012).max(-port).max(-bore);
    // 後ろの滑り止め。少し寝かせた細い溝
    let teeth = {
        let z = p.z + 0.0745 + p.y * 0.12;
        let line = repeat(z, 0.0025).abs() - 0.00065;
        line.max(z.abs() - 0.0128).max((p.y + 0.0035).abs() - 0.0078).max(0.0105 - p.x.abs())
    };
    body = body.max(-teeth);
    // 側面を走る段と、上の面の浅い溝
    let step = ((p.y + 0.0072).abs() - 0.00035).max(0.0111 - p.x.abs()).max((p.z - 0.032).abs() - 0.086);
    body = body.max(-step);
    let crest = (repeat(p.x, 0.0014).abs() - 0.00028).max(p.x.abs() - 0.0042).max(0.0119 - p.y).max((p.z + 0.036).abs() - 0.032);
    pile.add(body.max(-crest), SLIDE);
    // 後ろの丸い蓋
    pile.add(rod(p, 0.0, 0.0010, -0.0912, -0.0880, 0.0046, 0.0006), STEEL);

    // 照門と照星。撃つ人の側に、白い点が 3 つ
    let rear = bar(p, v3(0.0, 0.0148, -0.0790), v3(0.0082, 0.0038, 0.0052), 0.0010, 0.0006).max((p.z + 0.0790) * -0.94 + (p.y - 0.0148) * 0.34 - 0.0052);
    let notch = block(p, v3(0.0, 0.0195, -0.0790), v3(0.0017, 0.0036, 0.02), 0.0002);
    pile.add(rear.max(-notch), BLACKED);
    let post = bar(p, v3(0.0, 0.0150, 0.1105), v3(0.0016, 0.0046, 0.0060), 0.0005, 0.0005).max((p.y - 0.0196) * 0.9 + (p.z - 0.1070) * 0.42);
    pile.add(post, BLACKED);
    let q = v3(p.x.abs(), p.y, p.z);
    pile.add(tube(q, 0.0044, 0.0152, -0.0850, -0.0830, 0.0011).max(-0.08435 - p.z), WHITE);
    pile.add(tube(q, 0.0, 0.0165, 0.1040, 0.1062, 0.0011).max(0.10420 - p.z), WHITE);

    // 銃身。根元は四角く太い
    let barrel = rod(p, 0.0, 0.0, -0.0040, 0.1210, 0.0067, 0.0008);
    let chamber = bar(p, v3(0.0, -0.0003, 0.0110), v3(0.0080, 0.0079, 0.0150), 0.0040, 0.0010);
    let hole = tube(p, 0.0, 0.0, 0.05, 0.14, 0.0046);
    pile.add(blend(barrel, chamber, 0.0015).max(-hole), BARREL);

    // 安全装置。両側の、根元の丸い板
    let lever = limb(q, v3(0.0126, 0.0036, -0.0725), v3(0.0126, 0.0070, -0.0880), 0.0038, 0.0032).max((q.x - 0.0128).abs() - 0.0016);
    let ribs = (repeat(p.z, 0.0014).abs() - 0.0003).max((p.z + 0.0850).abs() - 0.0036).max(0.0140 - q.x);
    let across = v3(q.z, q.y, q.x);
    pile.add(lever.max(-ribs).min(rod(across, -0.0725, 0.0036, 0.0105, 0.0140, 0.0046, 0.0006)), BLACKED);
    pile.add(rod(across, -0.0725, 0.0036, 0.0120, 0.0144, 0.0016, 0.0004), RED);
    // 輪の形の撃鉄
    let ring = cap(((p.y - 0.0012).hypot(p.z + 0.0962) - 0.0048).abs() - 0.0019, p.x.abs() - 0.0036, 0.0007);
    let neck = block(p, v3(0.0, -0.0100, -0.0930), v3(0.0034, 0.0095, 0.0036), 0.0010);
    pile.add(blend(ring, neck, 0.002), BLACKED);
}

fn frame(p: Vec3, pile: &mut Pile) {
    let main = bar(p, v3(0.0, -0.0190, 0.0070), v3(0.0112, 0.0068, 0.0965), 0.0024, 0.0008).max((p.z - 0.1045 - (p.y + 0.0125) * 0.9) * 0.743);
    // 前の部分の、側面の浅い溝
    let groove = ((p.y + 0.0200).abs() - 0.0012).max(0.0106 - p.x.abs()).max((p.z - 0.074).abs() - 0.024);
    let tang = block(p, v3(0.0, -0.0235, -0.0840), v3(0.0112, 0.0110, 0.0110), 0.0062).max(-block(p, v3(0.0, -0.0100, -0.0950), v3(0.0042, 0.0125, 0.0130), 0.0010));
    pile.add(blend(carve(main, groove, 0.0004), tang, 0.005), FRAME);
    // 用心鉄。前は指が掛かるようにくぼむ
    let side = v3(p.z, p.y, p.x);
    let outer = bar(side, v3(0.0125, -0.0375, 0.0), v3(0.0350, 0.0150, 0.0052), 0.0075, 0.0012);
    let inner = bar(side, v3(0.0100, -0.0335, 0.0), v3(0.0298, 0.0130, 0.02), 0.0095, 0.0);
    let hook = pin(p, v3(0.0, -0.0395, 0.0625), 0.02, 0.0170);
    let lines = (repeat(p.y, 0.0018).abs() - 0.0004).max(0.0445 - p.z).max((p.y + 0.040).abs() - 0.009).max(p.x.abs() - 0.0040);
    pile.add(outer.max(-inner).max(-hook).max(-lines), FRAME);
    let trigger = cap(((p.y + 0.0340).hypot(p.z - 0.0400) - 0.0300).abs() - 0.0019, p.x.abs() - 0.0032, 0.0008).max(p.y + 0.024).max(-0.0475 - p.y).max(p.z - 0.030);
    pile.add(trigger, BLACKED);
    // 左の面の部品。スライドの留め、分解の爪、弾倉の留め金、軸
    let left = v3(p.z, p.y, -p.x);
    let stop = bar(left, v3(-0.0150, -0.0160, 0.0118), v3(0.0170, 0.0028, 0.0013), 0.0014, 0.0005);
    let pad = bar(left, v3(-0.0300, -0.0176, 0.0124), v3(0.0052, 0.0044, 0.0019), 0.0016, 0.0007);
    let ridges = (repeat(p.z, 0.0016).abs() - 0.00035).max(0.0136 - left.z).max((p.z + 0.030).abs() - 0.0042);
    pile.add(stop.min(pad.max(-ridges)), BLACKED);
    let latch = limb(left, v3(0.0300, -0.0205, 0.0118), v3(0.0420, -0.0282, 0.0118), 0.0036, 0.0029).max((left.z - 0.0118).abs() - 0.0014);
    pile.add(latch.min(rod(left, 0.0300, -0.0205, 0.0100, 0.0132, 0.0052, 0.0007)), BLACKED);
    pile.add(rod(side, 0.0300, -0.0205, 0.0100, 0.0126, 0.0034, 0.0006), BLACKED);
    let button = rod(left, -0.0235, -0.0400, 0.0110, 0.0150, 0.0050, 0.0010);
    let checks = (repeat(p.y + p.z, 0.0013).abs().min(repeat(p.y - p.z, 0.0013).abs()) - 0.0002).max(0.0146 - left.z);
    pile.add(button.max(-checks), BLACKED);
    for (y, z, r) in [(-0.0195, 0.0060, 0.0019), (-0.0225, -0.0830, 0.0017), (-0.0310, -0.0750, 0.0017)] {
        pile.add(pin(p, v3(0.0, y, z), 0.0116, r), STEEL);
    }
}

// g は握りに沿った座標
fn grip(g: Vec3, pile: &mut Pile) {
    // 背は丸くふくらみ、前には縦の溝
    let down = v3(g.x, g.z, g.y);
    let core = bar(down, v3(0.0, -0.0020, -0.0470), v3(0.0130, 0.0280, 0.0480), 0.0085, 0.0020).max(pin(g, v3(0.0, -0.052, 0.20), 0.05, 0.229));
    let flutes = (repeat(g.x, 0.0026).abs() - 0.0005).max(g.x.abs() - 0.0068).max(0.0252 - g.z).max((g.y + 0.058).abs() - 0.030);
    pile.add(core.max(-flutes), FRAME);
    // 両側の板。縁を残して、ひし形の細かい刻み。真ん中に丸い印
    let side = v3(g.z, g.y, g.x.abs());
    let panel = bar(side, v3(-0.0020, -0.0490, 0.0128), v3(0.0215, 0.0415, 0.0036), 0.0060, 0.0016);
    let inside = block(v3(g.z, g.y, 0.0), v3(-0.0020, -0.0490, 0.0), v3(0.0178, 0.0375, 0.01), 0.0040);
    let medal = (g.y + 0.0490).hypot(g.z + 0.0020);
    let screws = (g.y + 0.0170).hypot(g.z - 0.004).min((g.y + 0.0815).hypot(g.z + 0.004));
    let check = (repeat(g.y + g.z * 1.5, 0.0030).abs().min(repeat(g.y - g.z * 1.5, 0.0030).abs()) * 0.55 - 0.0005).max(0.0158 - side.z).max(inside).max(0.0068 - medal).max(0.0048 - screws);
    pile.add(panel.max(-check), GRIP);
    let badge = rod(side, -0.0020, -0.0490, 0.0150, 0.0168, 0.0056, 0.0005);
    let line = |along: f32, off: f32| off.abs().max(along.abs() - 0.0030) - 0.0005;
    let mark = ((medal - 0.0042).abs() - 0.0003).min(line(g.z + 0.0020, g.y + 0.0490)).min(line(g.y + 0.0490, g.z + 0.0020)).max(0.0165 - side.z);
    pile.add(badge.max(-mark), STEEL);
    for (y, z) in [(-0.0170, 0.0040), (-0.0815, -0.0040)] {
        let slot = block(side, v3(z, y, 0.0172), v3(0.0006, 0.0050, 0.0012), 0.0);
        pile.add(rod(side, z, y, 0.0140, 0.0166, 0.0034, 0.0005).max(-slot), STEEL);
    }
    // 弾倉の底の板
    pile.add(bar(down, v3(0.0, -0.0010, -0.0975), v3(0.0136, 0.0262, 0.0036), 0.0070, 0.0014), GRIP);
}

// 右手で握り、左手を添える。右手の水かきは撃鉄の下で、人さし指は引き金に、親指は左の面に沿って前へ
static RIGHT: LazyLock<Hand> = LazyLock::new(|| {
    let around = |y: f32| [v3(0.0270, y, -0.012), v3(0.0240, y, 0.032), v3(-0.0020, y, 0.0360), v3(-0.0225, y, 0.024)].map(|g| stand(g, GRIP_TOP, TILT));
    Hand::new(Bones {
        wrist: v3(0.013, -0.072, -0.142),
        elbow: v3(0.10, -0.30, -0.33),
        back: v3(0.86, 0.30, -0.42).unit(),
        fingers: [[v3(0.0270, -0.0370, -0.0390), v3(0.0170, -0.0390, 0.0010), v3(0.0045, -0.0400, 0.0205), v3(-0.0080, -0.0410, 0.0170)], around(-0.030), around(-0.048), around(-0.065)],
        thumb: [v3(-0.0040, -0.0580, -0.1080), v3(-0.0220, -0.0350, -0.0780), v3(-0.0235, -0.0215, -0.0450), v3(-0.0208, -0.0180, -0.0170)],
    })
});

// 左手は手のひらを左の板に当て、指を右手の指に重ねる。親指は右の親指の下
static LEFT: LazyLock<Hand> = LazyLock::new(|| {
    let around = |y: f32| [v3(-0.0350, y, 0.008), v3(-0.0225, y, 0.0475), v3(0.0060, y, 0.0520), v3(0.0265, y, 0.037)].map(|g| stand(g, GRIP_TOP, TILT));
    Hand::new(Bones {
        wrist: v3(-0.043, -0.114, -0.110),
        elbow: v3(-0.17, -0.32, -0.30),
        back: v3(-0.94, -0.18, 0.28).unit(),
        fingers: [around(-0.022), around(-0.040), around(-0.057), around(-0.073)],
        thumb: [v3(-0.0380, -0.0800, -0.0880), v3(-0.0335, -0.0540, -0.0520), v3(-0.0260, -0.0410, -0.0200), v3(-0.0215, -0.0370, 0.0090)],
    })
});
const GRIP_TOP: Vec3 = v3(0.0, -0.025, -0.048);

fn hands(p: Vec3, pile: &mut Pile) {
    RIGHT.put(p, pile);
    LEFT.put(p, pile);
}
