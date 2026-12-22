// 手袋をはめた手と、袖。手の形は、関節の位置から作る
use super::Pile;
use super::field::*;
use super::finish::*;
use std::f32::consts::TAU;
use varm::math::{Vec3, v3};

const SIZES: [f32; 4] = [0.0101, 0.0105, 0.0099, 0.0087]; // 人さし指から小指までの、付け根の半径（手袋を含む）
const THUMB: f32 = 0.0116;

// 手の骨組み
pub struct Bones {
    pub wrist: Vec3,
    pub elbow: Vec3,
    pub back: Vec3,              // 手の甲の向き
    pub fingers: [[Vec3; 4]; 4], // 人さし指から小指。付け根、2 つの関節、先の中心
    pub thumb: [Vec3; 4],        // 手首の近くの付け根、2 つの関節、先の中心
}

// 太さの変わる骨 1 本。up は、骨に直角な、甲の側の向き
struct Bone {
    a: Vec3,
    b: Vec3,
    ra: f32,
    rb: f32,
    up: Vec3,
}

impl Bone {
    fn new(a: Vec3, b: Vec3, ra: f32, rb: f32, up: Vec3) -> Bone {
        let way = (b - a).unit();
        Bone { a, b, ra, rb, up: (up - way * way.dot(up)).unit() }
    }

    // 表面までの距離と、甲の側への寄り（手のひらの側なら負）
    fn far(&self, p: Vec3) -> (f32, f32) {
        let (pa, ba) = (p - self.a, self.b - self.a);
        let t = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
        let off = pa - ba * t;
        (off.length() - mix(self.ra, self.rb, t), off.dot(self.up))
    }
}

// 曲がる所。甲の側には布のひだ、手のひらの側には折れ目が付く
struct Joint {
    at: Vec3,
    up: Vec3,
    way: Vec3,
    size: f32,
}

impl Joint {
    // 布の盛り上がり（m）
    fn fold(&self, p: Vec3) -> f32 {
        let q = p - self.at;
        let (along, lift) = (q.dot(self.way), q.dot(self.up) / self.size);
        if along.abs() > 0.009 || q.length() > self.size * 1.8 {
            return 0.0;
        }
        let outer = ease(0.05, 0.60, lift) * (1.0 - ease(0.0046, 0.0074, along.abs()));
        let inner = ease(0.05, 0.60, -lift) * (1.0 - ease(0.0, 0.0013, along.abs()));
        (along * TAU / 0.0031).cos() * 0.00044 * outer - 0.0010 * inner
    }
}

struct Finger {
    bones: [Bone; 3],
    joints: [Joint; 2],
    pad: Option<Bone>, // 甲の側の、樹脂の細い当て物
}

impl Finger {
    fn new([a, b, c, d]: [Vec3; 4], size: f32, back: Vec3, pad: bool) -> Finger {
        // 曲がりの外側が、指の甲。まっすぐな指では、手の甲の向きを使う
        let outer = |a: Vec3, b: Vec3, c: Vec3, up: Vec3| ((b - a).unit() - (c - b).unit() + up * 0.35).unit();
        let (ub, uc) = (outer(a, b, c, back), outer(b, c, d, outer(a, b, c, back)));
        let way = |a: Vec3, b: Vec3, c: Vec3| ((b - a).unit() + (c - b).unit()).unit();
        let bones = [Bone::new(a, b, size * 1.10, size * 0.99, back + ub), Bone::new(b, c, size * 0.99, size * 0.93, ub + uc), Bone::new(c, d, size * 0.93, size * 0.82, uc)];
        let lift = bones[0].up * (size * 0.72);
        Finger {
            pad: pad.then(|| Bone::new(blur(a, b, 0.42) + lift, blur(a, b, 0.80) + lift, size * 0.50, size * 0.42, bones[0].up)),
            joints: [Joint { at: b, up: ub, way: way(a, b, c), size }, Joint { at: c, up: uc, way: way(b, c, d), size: size * 0.95 }],
            bones,
        }
    }

    fn far(&self, p: Vec3) -> (f32, f32) {
        let mut skin = Skin::default();
        self.bones.iter().for_each(|bone| skin.add(bone.far(p), 0.004));
        // 関節の骨の出っぱり
        for joint in &self.joints {
            let q = p - joint.at - joint.up * (joint.size * 0.17);
            skin.add((q.length() - joint.size * 0.96, q.dot(joint.up)), 0.004);
        }
        let (far, side) = skin.sum();
        (if far < 0.003 { far - self.joints.iter().map(|joint| joint.fold(p)).sum::<f32>() } else { far }, side)
    }
}

// なめらかにつないだ面。甲の側への寄りも、近い骨ほど強く効くように混ぜる
struct Skin {
    far: f32,
    side: f32,
    all: f32,
}

impl Default for Skin {
    fn default() -> Skin {
        Skin { far: f32::MAX, side: 0.0, all: 0.0 }
    }
}

impl Skin {
    fn add(&mut self, (far, side): (f32, f32), k: f32) {
        self.far = if self.all == 0.0 { far } else { blend(self.far, far, k) };
        let weight = (-far / 0.0025).clamp(-60.0, 20.0).exp();
        self.side += side * weight;
        self.all += weight;
    }

    fn sum(&self) -> (f32, f32) {
        (self.far, self.side / self.all.max(1e-30))
    }
}

pub struct Hand {
    at: Vec3, // 手を囲む箱
    half: Vec3,
    palm: Vec<Bone>,
    ball: Bone, // 親指の付け根のふくらみ
    web: (Vec3, Vec3), // 親指と人さし指のあいだの膜
    patch: (Vec3, Vec3), // 膜を補強する革。親指を一周せず、手の甲へも回りこまない位置に寄せる
    fingers: [Finger; 4],
    thumb: Finger,
    knuckles: [Vec3; 4],
    back: Vec3,
    across: Vec3, // 小指の方
    wrist: Vec3,
    elbow: Vec3,
}

impl Hand {
    pub fn new(bones: Bones) -> Hand {
        let Bones { wrist, elbow, back, fingers, thumb } = bones;
        let across = (fingers[3][0] - fingers[0][0]).unit();
        let roots: [Vec3; 4] = std::array::from_fn(|i| wrist + across * ((i as f32 - 1.5) * 0.0092));
        let mut palm: Vec<Bone> = (0..4).map(|i| Bone::new(roots[i], fingers[i][0], 0.0130, SIZES[i] * 1.12, back)).collect();
        // 手のひらの肉と、小指の側のふくらみ
        let middle = (fingers[1][0] + fingers[2][0]) * 0.5;
        palm.push(Bone::new(wrist - back * 0.003, middle - back * 0.0045, 0.0165, 0.0110, back));
        palm.push(Bone::new(roots[3] - back * 0.005, blur(roots[3], fingers[3][0], 0.62) - back * 0.005, 0.0145, 0.0120, back));
        // 手首。腕の向きへ伸ばして、袖の中までつなぐ
        let arm = (elbow - wrist).unit();
        palm.push(Bone::new(wrist + (middle - wrist).unit() * 0.010, wrist + arm * 0.042, 0.0185, 0.0262, back));
        let cuff = wrist + arm * 0.030;
        let all = fingers.iter().flatten().chain(&thumb).chain(&roots).chain([&cuff]);
        let (low, high) = all.fold((wrist, wrist), |(low, high), p| (v3(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z)), v3(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z))));
        // 親指の甲は、手の甲より外へ向く
        let out = (thumb[1] - (roots[0] + fingers[0][0]) * 0.5).unit();
        let web = (blur(thumb[0], thumb[1], 0.72), blur(roots[0], fingers[0][0], 0.74));
        let inside = (web.1 - web.0).unit();
        Hand {
            at: (low + high) * 0.5,
            half: (high - low) * 0.5 + v3(0.024, 0.024, 0.024),
            ball: Bone::new(thumb[0], thumb[1], 0.0160, 0.0128, back + out),
            web,
            patch: (web.0 + inside * 0.012 - back * 0.003, web.1 - inside * 0.004 - back * 0.010),
            knuckles: std::array::from_fn(|i| fingers[i][0] + back * (SIZES[i] * 0.55)),
            fingers: std::array::from_fn(|i| Finger::new(fingers[i], SIZES[i], back, true)),
            thumb: Finger::new([blur(thumb[0], thumb[1], 0.6), thumb[1], thumb[2], thumb[3]], THUMB, back + out, false),
            palm,
            back,
            across,
            wrist,
            elbow,
        }
    }

    pub fn put(&self, p: Vec3, pile: &mut Pile) {
        if pile.near(p, self.at, self.half) {
            self.glove(p, pile);
        }
        sleeve(p, self.wrist, self.elbow, pile);
    }

    fn glove(&self, p: Vec3, pile: &mut Pile) {
        let mut palm = Skin::default();
        self.palm.iter().for_each(|bone| palm.add(bone.far(p), 0.011));
        palm.add(self.ball.far(p), 0.016);
        palm.add((limb(p, self.web.0, self.web.1, 0.0088, 0.0092), 0.0), 0.015);
        // となりの指とは、深い溝で分かれる
        let mut fingers = Skin::default();
        self.fingers.iter().for_each(|finger| fingers.add(finger.far(p), 0.0014));
        let mut skin = palm;
        skin.add(fingers.sum(), 0.006);
        skin.add(self.thumb.far(p), 0.007);
        let (hand, side) = skin.sum();
        if hand > 0.006 {
            return pile.add(hand - 0.0035, GLOVE);
        }
        // 手のひらの側は革で、甲の側の布と縫い合わせてある
        let suede = (side + 0.0022).min(limb(p, self.patch.0, self.patch.1, 0.0150, 0.0150));
        let seam = 0.0004 * (1.0 - ease(0.0002, 0.0010, suede.abs()));
        let edge = 0.0004 * (1.0 - ease(-0.0016, -0.0006, suede));
        pile.add(hand + seam - edge, if suede < 0.0 { SUEDE } else { GLOVE });
        // 指の付け根を守る樹脂。関節ごとに盛り上がり、間に溝がある
        let [a, b, c, d] = self.knuckles;
        let band = limb(p, a, b, 0.0098, 0.0098).min(limb(p, b, c, 0.0098, 0.0096)).min(limb(p, c, d, 0.0096, 0.0088));
        let mut shell = cap(hand - 0.0020, band, 0.0015);
        for (i, at) in self.knuckles.iter().enumerate() {
            shell = blend(shell, ball(p, *at + self.back * (SIZES[i] * 0.26), SIZES[i] * 0.84), 0.0030);
        }
        for pair in self.knuckles.windows(2) {
            let q = p - (pair[0] + pair[1]) * 0.5;
            shell = carve(shell, (q.dot(self.across).abs() - 0.0006).max(0.0011 - hand), 0.0006);
        }
        pile.add(shell, SHELL);
        // 指の甲の、細い当て物
        for finger in &self.fingers {
            if let Some(pad) = &finger.pad {
                pile.add(cap(hand - 0.0013, pad.far(p).0, 0.0010), SHELL);
            }
        }
    }
}

// 傾いた握りの座標。top から握りの軸に沿って y が下へ伸びる
pub fn lean(p: Vec3, top: Vec3, (s, c): (f32, f32)) -> Vec3 {
    let g = p - top;
    v3(g.x, g.y * c + g.z * s, g.z * c - g.y * s)
}

// 握りの座標から、元の座標へ
pub fn stand(g: Vec3, top: Vec3, (s, c): (f32, f32)) -> Vec3 {
    top + v3(g.x, g.y * c - g.z * s, g.z * c + g.y * s)
}

// 手首の帯と袖。袖はしわを寄せ、口は折り返して縫う
fn sleeve(p: Vec3, wrist: Vec3, elbow: Vec3, pile: &mut Pile) {
    // 遠くでは、しわを調べない。しわと折り返しまで含む、太めの棒で囲む
    let far = limb(p, wrist, elbow, 0.044, 0.078);
    if far >= pile.0.0 {
        return;
    }
    if far > 0.012 {
        return pile.add(far, CLOTH);
    }
    let way = (elbow - wrist).unit();
    let along = (p - wrist).dot(way);
    let out = p - wrist - way * along;
    let a = if way.y.abs() > 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) }.cross(way).unit();
    let b = way.cross(a);
    let angle = out.dot(a).atan2(out.dot(b));
    let around = angle * 0.043;
    // 手首の帯。留める舌が、上の面に重なる
    let strap = cap(out.length() - 0.0268 - along * 0.10, (along - 0.013).abs() - 0.0125, 0.0015);
    let tab = cap(cap(out.length() - 0.0286 - along * 0.10, (along - 0.013).abs() - 0.0105, 0.001), (around - 0.012).abs() - 0.018, 0.002);
    pile.add(strap, Stuff { at: (along, around), ..GLOVE });
    pile.add(tab, SUEDE);
    // 袖。口の近くほど布が余って、しわが深い
    let start = 0.030;
    let q = along - start;
    let radius = 0.0352 + q.max(0.0) * 0.085;
    let wave = q * 88.0 + 1.7 * (angle + 0.7).sin() + 1.4 * noise(v3(q * 17.0, angle.cos() * 1.3, angle.sin() * 1.3)) + 0.8 * (angle * 2.0 + 1.0).sin();
    let ridge = 1.0 - (wave * 0.5).sin().abs();
    let deep = 0.0036 * (0.30 + 0.70 * ease(-0.35, 0.45, noise(v3(q * 13.0 + 4.0, angle.cos() * 1.6, angle.sin() * 1.6 + 2.0)))) * ease(0.018, 0.045, q) * (1.0 - 0.45 * ease(0.08, 0.25, q));
    let soft = 0.0024 * murmur(v3(q * 21.0, angle.cos() * 1.9 + 5.0, angle.sin() * 1.9), 2) * ease(0.0, 0.05, q);
    let fold = ridge * ridge * deep + soft;
    // 口の折り返しと、縫い目の溝
    let hem = 0.0012 * (1.0 - ease(0.0165, 0.0180, q)) - 0.0007 * (1.0 - ease(0.0, 0.0009, (q - 0.0172).abs())) - 0.0004 * (1.0 - ease(0.0, 0.0006, (q - 0.0030).abs()));
    let side = out.length() - radius - fold - hem;
    // 袖の口は開いていて、中は暗い
    let inner = out.length() - radius + 0.0022;
    let shell = cap(side, -q, 0.0010).max(-inner.max(q - 0.02));
    let cloth = Stuff { at: (along, around * (radius / 0.043)), ..CLOTH };
    pile.add(shell.max(along - 0.42), cloth);
}
