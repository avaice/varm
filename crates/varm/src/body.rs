// 兵士の体。歩く、構える、倒れる形を決めて描き、弾が当たったかを調べる
use crate::cast::{self, Appearance, Character, Expression};
use crate::lanes::{Job, Lanes};
use crate::math::{Camera, Vec3, v3};
use crate::model::{Bone, Glow, HIT, LEVELS, Mesh, Models, Moved, Part, Shape};
use crate::player::Player;
use crate::render::Draw;
use crate::scene::Scene;
use crate::shade::{Limb, Shade};
use crate::simd::Cpu;
use crate::sunlit::{Cast, Caster};
use alloc::vec::Vec;
use core::cell::OnceCell;

// 形の、関節の位置（右足）。bin/models.rs と共有する
pub const WAIST: Vec3 = v3(0.0, 1.06, 0.0);
pub const NECK: Vec3 = v3(0.0, 1.48, 0.01);
pub const HIP: Vec3 = v3(0.098, 0.91, 0.0);
pub const KNEE: Vec3 = v3(0.102, 0.49, 0.0);
pub const ANKLE: Vec3 = v3(0.105, 0.085, -0.01);
const THIGH: f32 = HIP.y - KNEE.y;
const SHIN: f32 = KNEE.y - ANKLE.y;
const MUZZLE: Vec3 = v3(0.10, 1.49, 0.82);
const SNIPER_MUZZLE: Vec3 = v3(0.10, 1.49, 1.156);

const ERRORS: [f32; LEVELS] = [0.0, 0.0018, 0.0032, 0.0050, 0.0075, 0.0115, 0.0175, 0.0250]; // 形ごとの、元の形とのずれ（m）。tools の lods.rs の STEPS に、丸めの分を少し足したもの
const NEAR: f32 = 1.0; // 画面でのずれがこの画素数より小さければ、粗い形を使う
const DIM: f32 = 2.0; // 床に映る景色はぼかすので、もっと粗い形でよい
const ROUGH: usize = 6; // 影の形には、この段階より粗い形を使う
pub const SKYLIGHT: Vec3 = v3(0.35, 0.80, 0.48); // 日陰で、人物を照らす向き
const DUCK: f32 = 0.55; // 解除でしゃがむと、目の下がる高さ

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    Head,
    Chest,
    Leg,
}

pub struct Shot {
    pub far: f32,
    pub place: Place,
}

struct Bones {
    upper: Bone,
    head: Bone,
    pelvis: Bone,
    legs: [[Bone; 3]; 2], // 右、左
}

// オープニングで決める関節の向き。角度はラジアン。試合では使わない
#[derive(Clone, Copy, Default)]
pub struct Pose {
    pub glance: f32, // 首を横へ
    pub tilt: f32,   // 首を縦へ
    pub twist: f32,  // 上半身を横へ
    pub kneel: f32,  // 1 で片膝をつく
    pub sway: f32,   // 髪を揺らす量
    pub reach: f32,  // 銃を置いて、両手を床へ伸ばす。0 で銃を持っている
}

// 影の絵を細かくするほど、近くにあるか
pub fn near(renderer: &impl Draw, camera: &Camera, at: Vec3) -> bool {
    const FINE: f32 = 90.0; // 画面での 1 m の画素数
    renderer.size_at(camera, at, 1.0).is_none_or(|size| size > FINE)
}

const DARK: Glow = Glow { soft: v3(0.0, 0.0, 0.0), hard: v3(0.0, 0.0, 0.0), dir: v3(0.0, 1.0, 0.0) };

// at に置いた物に当たる光と、そこが日なたか。日なたでは太陽から、日陰では斜め上から当てる
pub fn lit(scene: &Scene, at: Vec3) -> (Glow, bool) {
    let light = scene.light_at(at);
    let level = (light.x + light.y + light.z) / 3.0;
    let color = light * (level.clamp(0.16, 1.3) / level.max(0.01));
    let sun = scene.air.sunlight();
    let top = sun.x.max(sun.y).max(sun.z);
    let sunny = top > 0.0 && scene.sun.y > 0.0 && scene.trace(at, scene.sun, 200.0).is_none();
    // まわりの日なたと釣り合う明るさ。白い服の柄が飛ばないように、上を抑える
    let glow = if sunny {
        Glow { soft: color * 0.50, hard: sun * (4.4 / top).min(0.60), dir: scene.sun }
    } else {
        Glow { soft: color * 0.85, hard: color * 0.55, dir: SKYLIGHT }
    };
    (glow, sunny)
}

// 頭に当てる光。逆光でも目と前髪が潰れないよう、強い光の一部をまわりからの光に回す
fn portrait(glow: &Glow, soft: f32, turned: f32, hard: f32) -> Glow {
    Glow { soft: glow.soft * soft + glow.hard * turned, hard: glow.hard * hard, dir: glow.dir }
}

// 描くときと影を落とすときに共通の、今の形
struct Stand<'a> {
    bones: Bones,
    head: Bone,                     // 表情に合わせて傾けた頭
    held: Option<(&'a Part, Bone)>, // 手にした物
    pose: Option<Pose>,
    reaching: f32, // 爆弾へ手を伸ばす度合い
}

// 部品 1 つを受け取る所。形、置き場所、曲げ方と曲がる幅の上限、顔のまわりか
type Take<'t, 'a> = &'t mut dyn FnMut(&'a Mesh, &Bone, Option<(&dyn Shape, f32)>, bool);

pub struct Body {
    at: Vec3,
    yaw: f32,
    pitch: f32,
    stride: f32,
    pace: (f32, f32), // 前と右へ動く速さ。1 で全速
    air: f32,         // 宙に浮いている度合い
    kick: f32,
    fall: f32, // 0 で立っている、1 で倒れている
    away: Vec3, // 倒れる向き
    gun: Option<[Bone; 2]>, // 倒れて手放した銃の、始めと落ちた先
    task: Option<Vec3>,     // 解除している爆弾
    bomb: Vec3,             // 解除した爆弾。立ち上がる間も向きに使う
    work: f32,              // 0 で立っている、1 で解除の姿勢
    laid: Option<Bone>,     // 解除の間、銃を置く所
    pub table: bool,        // 銃の代わりに、ターンテーブルを持っている
    glow: [Glow; 2], // 体と頭に当たっている光
    goal: [Glow; 2], // 光が近づいていく先
    ground: f32, // 影の落ちる床の高さ
    wait: f32,   // 明るさを調べ直すまでの秒数
}

// 物ごとに、どの段階の形を使うかを決める
pub struct Fit<'a> {
    camera: &'a Camera,
    size: f32,   // 1 m 先にある 1 m が、画面で何画素になるかを、許すずれの画素数で割ったもの
    last: usize, // 使ってよい、一番粗い段階
}

impl Fit<'_> {
    pub fn new<'a>(renderer: &impl Draw, camera: &'a Camera) -> Fit<'a> {
        let (slack, last) = if camera.flipped() { (DIM, LEVELS - 1) } else { (NEAR, LEVELS - 2) };
        Fit { camera, size: renderer.size_at(camera, camera.eye + camera.forward, 1.0).unwrap_or(0.0) / slack, last }
    }

    // 画面でのずれが目立たない、一番粗い段階。mesh は一番細かい形
    pub fn level(&self, mesh: &Mesh, bone: &Bone) -> usize {
        let far = (bone.place(mesh.middle) - self.camera.eye).dot(self.camera.forward);
        // 目の横や後ろまで広がる物は、画面の端にしか写らないので、一番細かい形は使わない
        let aside = (far < mesh.reach) as usize;
        let size = self.size / (far - mesh.reach * 0.5).max(mesh.reach).max(0.1);
        ERRORS[1..=self.last].iter().take_while(|error| size * **error < 1.0).count().max(aside)
    }
}

// 影の形に使う段階。slack は、許すずれ（m）
pub fn rough(slack: f32) -> usize {
    (ERRORS.iter().take_while(|error| **error < slack).count() - 1).max(ROUGH)
}

fn ease(v: f32) -> f32 {
    v * v * (3.0 - 2.0 * v)
}

// 構えた腕を、肩から angle だけ下へ回す
fn swing_arms(p: Vec3, angle: f32) -> Vec3 {
    const SHOULDER: f32 = 0.32;
    let angle = angle * ease(((p.z - 0.10) / 0.16).clamp(0.0, 1.0));
    let (s, c) = (libm::sinf(angle), libm::cosf(angle));
    let y = p.y - SHOULDER;
    v3(p.x, SHOULDER + y * c - p.z * s, p.z * c + y * s)
}

// 構えた腕を、肘から曲げ直して、両手を爆弾の上へ伸ばす。関節の位置は Nana の上半身の形から測った
struct Reach {
    arms: [Arm; 2],
}

struct Arm {
    joints: [Vec3; 3], // 構えた形の、肩、肘、手
    elbow: Vec3,       // 伸ばした先の肘
    turns: [Turn; 2],  // 二の腕、前腕の回し方
}

// from の向きを to の向きへ移す回転
struct Turn {
    axis: Vec3,
    sin: f32,
    cos: f32,
}

impl Turn {
    fn new(from: Vec3, to: Vec3) -> Turn {
        let (from, to) = (from.unit(), to.unit());
        let axis = from.cross(to);
        let sin = axis.length();
        Turn { axis: if sin > 1e-6 { axis * (1.0 / sin) } else { v3(1.0, 0.0, 0.0) }, sin, cos: from.dot(to) }
    }

    fn of(&self, v: Vec3) -> Vec3 {
        v * self.cos + self.axis.cross(v) * self.sin + self.axis * (self.axis.dot(v) * (1.0 - self.cos))
    }
}

impl Reach {
    fn new(k: f32) -> Reach {
        let arm = |joints: [Vec3; 3], to: Vec3, out: f32| {
            let [shoulder, elbow, hand] = joints;
            let (upper, fore) = ((elbow - shoulder).length(), (hand - elbow).length());
            let reach = hand + (to - hand) * k - shoulder;
            let length = reach.length().clamp(libm::fabsf(upper - fore) + 0.01, (upper + fore) * 0.995);
            let down = reach.unit();
            let along = (upper * upper - fore * fore + length * length) / (2.0 * length);
            let bend = (elbow - shoulder) * (1.0 - k) + v3(out, -0.6, -0.2) * k;
            let bend = (bend - down * bend.dot(down)).unit();
            let bent = shoulder + down * along + bend * libm::sqrtf((upper * upper - along * along).max(0.0));
            let turns = [Turn::new(elbow - shoulder, bent - shoulder), Turn::new(hand - elbow, shoulder + down * length - bent)];
            Arm { joints, elbow: bent, turns }
        };
        Reach {
            arms: [
                arm([v3(0.13, 0.30, 0.03), v3(0.21, 0.16, 0.15), v3(0.06, 0.37, 0.13)], v3(0.065, 0.13, 0.46), 1.0),
                arm([v3(-0.13, 0.30, 0.03), v3(-0.04, 0.19, 0.24), v3(0.11, 0.36, 0.42)], v3(-0.065, 0.13, 0.46), -1.0),
            ],
        }
    }

    fn shape(&self, p: Vec3) -> Vec3 {
        let gap = |a: Vec3, b: Vec3| {
            let t = ((p - a).dot(b - a) / (b - a).dot(b - a)).clamp(0.0, 1.0);
            ((p - a - (b - a) * t).length(), t)
        };
        let mut best: Option<(f32, f32, &Arm)> = None;
        for arm in &self.arms {
            let [shoulder, elbow, hand] = arm.joints;
            let ((upper, t), (fore, _)) = (gap(shoulder, elbow), gap(elbow, hand + (hand - elbow) * 0.3));
            let near = upper.min(fore);
            if best.is_none_or(|b| near < b.0) {
                let fade = if upper < fore { ease((t * 2.5).min(1.0)) } else { 1.0 };
                best = Some((near, fade, arm));
            }
        }
        let Some((near, fade, arm)) = best else { return p };
        let [shoulder, elbow, hand] = arm.joints;
        // 胴の前面は動かさない。手のまわりは、胸に近くても動かす
        let clear = ease(((p.z - 0.09) / 0.05).clamp(0.0, 1.0)).max(ease(((libm::fabsf(p.x) - 0.12) / 0.04).clamp(0.0, 1.0))).max(ease(((0.10 - (p - hand).length()) / 0.03).clamp(0.0, 1.0)));
        // 胴より前にあるものは、ふくらんだ袖も含めて腕
        let front = ease(((p.z - 0.125) / 0.035).clamp(0.0, 1.0)) * ease(((p.y - 0.10) / 0.04).clamp(0.0, 1.0));
        // 襟元のリボンは動かさない
        let out = |v: f32, edge: f32| ease(((v - edge) / 0.03).clamp(0.0, 1.0));
        let ribbon = out(libm::fabsf(p.x), 0.035).max(out(p.z, 0.175)).max(out(-p.y, -0.19));
        let weight = ((1.0 - ease(((near - 0.075) / 0.045).clamp(0.0, 1.0))) * fade * clear).max(front) * ribbon;
        if weight <= 0.0 {
            return p;
        }
        let share = ease(((gap(shoulder, elbow).0 - gap(elbow, hand + (hand - elbow) * 0.3).0) / 0.06 + 0.5).clamp(0.0, 1.0));
        let upper = shoulder + arm.turns[0].of(p - shoulder);
        let fore = arm.elbow + arm.turns[1].of(p - elbow);
        p + (upper + (fore - upper) * share - p) * weight
    }
}

// 倒れた体の崩れ方。仰向け、うつ伏せ、横向きの割合と、倒れる側（右が 1）
struct Limp {
    back: f32,
    front: f32,
    side: f32,
    turn: f32,
}

impl Limp {
    fn new(yaw: f32, away: Vec3, fall: f32) -> Limp {
        let flat = Bone::new(Vec3::default(), yaw, 0.0);
        let (ahead, right) = (flat.forward.dot(away), flat.right.dot(away));
        let k = ease(((fall - 0.25) / 0.75).clamp(0.0, 1.0));
        let (ahead2, right2) = (ahead * ahead * k, right * right * k);
        Limp { back: if ahead < 0.0 { ahead2 } else { 0.0 }, front: if ahead < 0.0 { 0.0 } else { ahead2 }, side: right2, turn: if right < 0.0 { -1.0 } else { 1.0 } }
    }

    fn all(&self) -> f32 {
        self.back + self.front + self.side
    }

    // 構えた腕を、肩から回す。仰向けは腹の上へ、うつ伏せは頭の方へ、横向きは体の前へ
    fn arms(&self, p: Vec3) -> Vec3 {
        swing_arms(p, self.back * 1.15 - self.front * 1.35 + self.side * 0.75)
    }
}

// bone に置いた形の頂点を、床より下なら床の上へ上げる
fn grounded(bone: &Bone, floor: f32, p: Vec3) -> Vec3 {
    let up = v3(bone.right.y, bone.up.y, bone.forward.y);
    let above = bone.at.y + p.dot(up) - floor - 0.012;
    if above < 0.0 { p - up * above } else { p }
}

// 球の列（両端の半径は同じ）に当たるまでの距離
fn capsule(from: Vec3, dir: Vec3, a: Vec3, b: Vec3, radius: f32) -> Option<f32> {
    // 線どうしの一番近い所を求めて、そこから表面まで戻る
    let (axis, gap) = (b - a, from - a);
    let (along, length) = (axis.dot(dir), axis.dot(axis).max(1e-9));
    let below = length - along * along;
    let t = if below < 1e-6 { 0.0 } else { ((axis.dot(gap) - along * dir.dot(gap)) / below).clamp(0.0, 1.0) };
    let near = gap - axis * t;
    let far = -near.dot(dir);
    let miss = near.dot(near) - far * far;
    let inside = radius * radius - miss;
    (inside > 0.0 && far > 0.0).then(|| (far - libm::sqrtf(inside)).max(0.0))
}

// 膝が前に出た分だけ、ウエストを軸に裾を持ち上げる
fn skirt(bones: &Bones) -> Bone {
    let mut skirt = bones.pelvis;
    let knee = bones.legs.iter().map(|leg| (leg[1].at - skirt.at).dot(skirt.forward)).fold(0.0, f32::max);
    let lift = ((knee - 0.17) * 1.9).clamp(0.0, 0.44);
    let (s, c) = (libm::sinf(lift), libm::cosf(lift));
    skirt.up = bones.pelvis.up * c - bones.pelvis.forward * s;
    skirt.forward = bones.pelvis.forward * c + bones.pelvis.up * s;
    skirt.at = skirt.at + (bones.pelvis.up - skirt.up) * (WAIST.y - HIP.y);
    skirt
}

// 長いスカートの裾。脚より内側の所を水平に外へ押し出し、押された布はその下へまっすぐ垂らす。床より下は床の上へ上げる
struct Hem {
    legs: [(Vec3, Vec3, f32); 4], // スカートの形の座標の、腿とすねの軸の両端と太さ
    up: Vec3,                     // スカートの形の座標の、真上の向き
    floor: f32,                   // その向きの、床の高さ
}

const HEM_SOFT: f32 = 0.03; // 押し出し始めを、この幅でなだらかにする
const HEM_SIDE: f32 = 0.08; // 脚より、この幅だけ広い円で押す
const HEM_SLACK: f32 = 0.5; // 裾が元の形から動く距離の上限

impl Hem {
    fn new(skirt: &Bone, bones: &Bones, floor: f32) -> Hem {
        let local = |v: Vec3| {
            let d = v - skirt.at;
            v3(d.dot(skirt.right), d.dot(skirt.up), d.dot(skirt.forward))
        };
        let mut legs = [(Vec3::default(), Vec3::default(), 0.0); 4];
        for (i, [thigh, shin, foot]) in bones.legs.iter().enumerate() {
            legs[i * 2] = (local(thigh.at), local(shin.at), 0.09);
            legs[i * 2 + 1] = (local(shin.at), local(foot.at), 0.075);
        }
        let up = v3(skirt.right.y, skirt.up.y, skirt.forward.y);
        Hem { legs, up, floor: floor + 0.012 - skirt.at.y }
    }

}

impl Shape for Hem {
    fn bend(&self, points: &mut [Moved], cpu: Cpu) {
        cpu.run(Drape(self, points));
    }
}

// Hem の形に、頂点を 4 つずつ動かす
struct Drape<'a>(&'a Hem, &'a mut [Moved]);

impl Job for Drape<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Drape(hem, points) = self;
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        for Moved([x, y, z]) in points {
            let [px, py, pz] = [&*x, &*y, &*z].map(|v| unsafe { L::load_a(v.as_ptr().cast()) });
            // 軸からこの頂点への向き
            let flat = L::sqrtf(L::addf(L::mulf(px, px), L::mulf(pz, pz)));
            let inverse = L::divf(one, L::maxf(flat, all(1e-3)));
            let (ux, uz) = (L::mulf(px, inverse), L::mulf(pz, inverse));
            let mut need = zero;
            for (a, b, r) in &hem.legs {
                // 脚のうち、この頂点より上（太さの分だけ下も）にある所。布はそこからまっすぐ垂れる
                let top = L::subf(py, all(*r));
                let (low_a, low_b) = (L::moref(top, all(a.y)), L::moref(top, all(b.y)));
                let out = L::and(low_a, low_b);
                if L::signs(out) == 15 {
                    continue;
                }
                let cut = L::mulf(L::subf(top, all(a.y)), all(1.0 / (b.y - a.y)));
                let (from, to) = (L::and(cut, low_a), L::pick(low_b, cut, one));
                let step = L::mulf(L::subf(to, from), all(1.0 / 3.0));
                // 軸からこの頂点の向きへ伸ばした線に沿った位置と、横へずれた長さ
                let along = |v: Vec3| L::addf(L::mulf(all(v.x), ux), L::mulf(all(v.z), uz));
                let side = |v: Vec3| L::subf(L::mulf(all(v.x), uz), L::mulf(all(v.z), ux));
                let (far, wide) = (along(*b - *a), side(*b - *a));
                let mut at = (L::addf(L::addf(along(*a), all(*r)), L::mulf(far, from)), L::addf(side(*a), L::mulf(wide, from)));
                let by = (L::mulf(far, step), L::mulf(wide, step));
                let mut most = zero;
                for _ in 0..4 {
                    // その線が、太さ r の脚を出る所。脚の円の端で押し出しが急に途切れると、走るたびに裾が折り返すので、
                    // 接する放物線まで広げ、離れた頂点へも連続的に力を逃がす
                    most = L::maxf(most, L::subf(at.0, L::mulf(L::mulf(at.1, at.1), all(0.5 / (r + HEM_SIDE)))));
                    at = (L::addf(at.0, by.0), L::addf(at.1, by.1));
                }
                need = L::maxf(need, L::without(most, out));
            }
            // 同じ半径に押しつぶすと、表地と裏地が交互に見えてしまう。脚の周囲でも元のひだの厚みを残す
            let gap = L::subf(L::addf(need, L::mulf(L::maxf(L::subf(flat, all(0.14)), zero), all(0.32))), flat);
            // gap が -HEM_SOFT から HEM_SOFT までの間は、放物線でなだらかにつなぐ
            let soft = L::minf(L::maxf(L::addf(gap, all(HEM_SOFT)), zero), all(HEM_SOFT * 2.0));
            let grow = L::addf(L::mulf(L::mulf(soft, soft), all(0.25 / HEM_SOFT)), L::maxf(L::subf(gap, all(HEM_SOFT)), zero));
            let grow = L::and(L::minf(grow, all(HEM_SLACK)), L::moref(flat, all(1e-3)));
            let (px, pz) = (L::addf(px, L::mulf(ux, grow)), L::addf(pz, L::mulf(uz, grow)));
            let up = [hem.up.x, hem.up.y, hem.up.z].map(all);
            let above = L::subf(L::addf(L::addf(L::mulf(px, up[0]), L::mulf(py, up[1])), L::mulf(pz, up[2])), all(hem.floor));
            let below = L::minf(above, zero);
            for (to, (v, up)) in [x, y, z].into_iter().zip([px, py, pz].into_iter().zip(up)) {
                unsafe { L::store_a(to.as_mut_ptr().cast(), L::subf(v, L::mulf(up, below))) };
            }
        }
    }
}

// 線が、bone に置いた形の、髪でない三角形に当たるたびに、その距離を hit へ渡す
fn mesh_hits(mesh: &Mesh, bone: &Bone, from: Vec3, dir: Vec3, hit: &mut impl FnMut(f32)) {
    bent_hits(mesh, bone, None, from, dir, hit);
}

// shape があれば、描くときと同じに頂点を動かしてから当てる
fn bent_hits(mesh: &Mesh, bone: &Bone, shape: Option<&Reach>, from: Vec3, dir: Vec3, hit: &mut impl FnMut(f32)) {
    // 形の座標へ移す。左右逆の形は x を逆にする
    let flip = if bone.mirror { -1.0 } else { 1.0 };
    let local = |v: Vec3| v3(v.dot(bone.right) * flip, v.dot(bone.up), v.dot(bone.forward));
    let (from, dir) = (local(from - bone.at), local(dir));
    let gap = mesh.middle - from;
    let along = gap.dot(dir);
    let reach = mesh.reach + if shape.is_some() { 0.5 } else { 0.0 };
    if along < -reach || gap.dot(gap) - along * along > reach * reach {
        return;
    }
    for face in &mesh.faces {
        if matches!(mesh.corners[face[0] as usize].stuff, cast::HAIR | cast::LIGHT_HAIR) {
            continue;
        }
        let [a, b, c] = face.map(|i| {
            let at = mesh.corners[i as usize].at;
            shape.map_or(at, |shape| shape.shape(at))
        });
        let (ab, ac) = (b - a, c - a);
        let p = dir.cross(ac);
        let det = ab.dot(p);
        if libm::fabsf(det) < 1e-9 {
            continue;
        }
        let inv = 1.0 / det;
        let s = from - a;
        let u = s.dot(p) * inv;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = s.cross(ab);
        let v = dir.dot(q) * inv;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let far = ac.dot(q) * inv;
        if far > 0.0 {
            hit(far);
        }
    }
}

impl Body {
    pub fn new(scene: &Scene, player: &Player) -> Body {
        let mut body = Body {
            at: player.at,
            yaw: player.yaw,
            pitch: 0.0,
            stride: 0.0,
            pace: (0.0, 0.0),
            air: 0.0,
            kick: 0.0,
            fall: 0.0,
            away: Vec3::default(),
            gun: None,
            task: None,
            bomb: Vec3::default(),
            work: 0.0,
            laid: None,
            table: false,
            glow: [DARK; 2],
            goal: [DARK; 2],
            ground: player.at.y,
            wait: 0.0,
        };
        body.light(scene, 1.0);
        body
    }

    pub fn kick(&mut self) {
        self.kick = 1.0;
    }

    // dir へ飛ぶ弾で倒れる。壁にめり込まない向きを選ぶ
    pub fn die(&mut self, scene: &Scene, dir: Vec3) {
        let flat = v3(dir.x, 0.0, dir.z);
        let flat = if flat.length() > 0.01 { flat.unit() } else { v3(1.0, 0.0, 0.0) };
        let side = v3(flat.z, 0.0, -flat.x);
        let room = |dir: &Vec3| scene.trace(self.at + v3(0.0, 0.5, 0.0), *dir, 2.0).map_or(2.0, |hit| hit.far);
        let ways = [flat, (flat + side).unit(), (flat - side).unit(), side, -side, -flat];
        self.away = ways.iter().copied().find(|dir| room(dir) > 1.9).unwrap_or_else(|| ways.into_iter().max_by(|a, b| room(a).total_cmp(&room(b))).unwrap_or(flat));
        self.gun = Some([self.held(&self.bones()), self.drop_gun(scene, self.away)]);
        self.task = None;
        self.fall = 0.001;
    }

    // 爆弾を解除している間は、その場所を渡す
    pub fn defuse(&mut self, bomb: Option<Vec3>) {
        self.task = bomb.filter(|_| self.fall <= 0.0);
    }

    // しゃがんで目の下がっている高さ
    pub fn duck(&self) -> f32 {
        ease(self.work) * DUCK
    }

    // しゃがんでいる間の、胸と頭の位置
    pub fn kneeling(&self) -> Option<(Vec3, Vec3)> {
        (self.work > 0.0 && self.fall <= 0.0).then(|| {
            let bones = self.bones();
            (bones.upper.place(v3(0.0, 0.19, 0.0)), bones.head.place(v3(0.0, 0.15, 0.02)))
        })
    }

    // 銃のある所。解除の間は脇に置く
    fn held(&self, bones: &Bones) -> Bone {
        match self.laid {
            Some(laid) if self.work > 0.0 => between(bones.upper, laid, self.work),
            _ => bones.upper,
        }
    }

    // 手放した銃が、横になって落ちる先。体の脇の、壁の手前
    fn drop_gun(&self, scene: &Scene, away: Vec3) -> Bone {
        const MIDDLE: Vec3 = v3(0.10, 1.45 - WAIST.y, 0.42); // 銃の中ほど
        let side = v3(away.z, 0.0, -away.x);
        let hand = Bone::new(self.at, self.yaw, 0.0).right;
        let side = if side.dot(hand) < 0.0 { -side } else { side };
        let chest = self.at + v3(0.0, 0.5, 0.0);
        let want = away * 0.35 + side * 0.55;
        let far = want.length();
        let room = scene.trace(chest, want.unit(), far + 0.45).map_or(far, |hit| (hit.far - 0.45).clamp(0.0, far));
        let spot = chest + want.unit() * room;
        let floor = scene.trace(spot, v3(0.0, -1.0, 0.0), 3.0).map_or(self.at.y, |hit| spot.y - hit.far);
        let along = (away + side * 0.45).unit();
        let up = v3(0.0, 1.0, 0.0);
        let mut gun = Bone { at: Vec3::default(), right: up, up: along.cross(up), forward: along, mirror: false };
        gun.at = v3(spot.x, floor + 0.035, spot.z) - gun.turn(MIDDLE);
        gun
    }

    // 倒れきった体に当たるまでの距離
    pub fn corpse(&self, from: Vec3, dir: Vec3) -> Option<f32> {
        let foot = self.at + v3(0.0, 0.15, 0.0);
        if self.fall < 1.0 { None } else { capsule(from, dir, foot - self.away * 0.7, foot + self.away * 0.75, 0.28) }
    }

    pub fn step(&mut self, scene: &Scene, player: &Player, seconds: f32) {
        let follow = (seconds * 12.0).min(1.0);
        (self.at, self.yaw) = (player.foot(), player.yaw);
        if let Some(bomb) = self.task {
            self.bomb = bomb;
        }
        let toward = v3(self.bomb.x - self.at.x, 0.0, self.bomb.z - self.at.z);
        if self.fall <= 0.0 {
            let was = self.work;
            self.work = if self.task.is_some() { (self.work + seconds * 3.2).min(1.0) } else { (self.work - seconds * 4.0).max(0.0) };
            if was <= 0.0 && self.work > 0.0 {
                let ahead = if toward.length() > 0.05 { toward.unit() } else { Bone::new(self.at, self.yaw, 0.0).forward };
                self.laid = Some(self.drop_gun(scene, ahead));
            }
        }
        // 解除している間は、見回しても体は爆弾へ向ける
        if self.work > 0.0 && toward.length() > 0.05 {
            let gap = libm::atan2f(toward.x, toward.z) - self.yaw;
            self.yaw += libm::atan2f(libm::sinf(gap), libm::cosf(gap)) * ease(self.work);
        }
        self.pitch += (player.pitch - self.pitch) * follow;
        let pace = player.pace();
        let way = if self.fall > 0.0 || self.task.is_some() { (0.0, 0.0) } else { player.way() };
        self.pace = (self.pace.0 + (way.0 - self.pace.0) * follow, self.pace.1 + (way.1 - self.pace.1) * follow);
        self.stride += pace * seconds * 10.5;
        self.air += (!player.grounded() as i32 as f32 - self.air) * follow;
        self.kick *= 1.0 - (seconds * 14.0).min(1.0);
        if self.fall > 0.0 {
            self.fall = (self.fall + seconds * (0.9 + self.fall * 3.2)).min(1.0);
        }
        // 跳んでいる間、影は下の床に残る
        self.ground = if player.grounded() { self.at.y } else { scene.trace(self.at + v3(0.0, 0.5, 0.0), v3(0.0, -1.0, 0.0), 6.0).map_or(self.at.y, |hit| self.at.y + 0.5 - hit.far) };
        self.light(scene, seconds);
    }

    // まわりの光を時々調べ、少しずつ近づける。日なたと日陰の境目でも、急に明るさが変わらない
    fn light(&mut self, scene: &Scene, seconds: f32) {
        self.wait -= seconds;
        if self.wait <= 0.0 {
            self.wait = 0.12;
            let (glow, sunny) = lit(scene, self.at + v3(0.0, 1.2, 0.0));
            self.goal = [glow, if sunny { portrait(&glow, 1.32, 0.22, 0.65) } else { portrait(&glow, 1.32, 0.44, 0.76) }];
        }
        let follow = (seconds * 10.0).min(1.0);
        for (glow, goal) in self.glow.iter_mut().zip(&self.goal) {
            let near = |a: Vec3, b: Vec3| a + (b - a) * follow;
            *glow = Glow { soft: near(glow.soft, goal.soft), hard: near(glow.hard, goal.hard), dir: near(glow.dir, goal.dir).unit() };
        }
    }

    // 姿勢を外から決める（オープニング）。時刻から決めるので、コマを飛ばしても歩幅は合う
    pub fn stage(&mut self, stride: f32, pitch: f32, pace: (f32, f32), fall: f32, glow: Glow) {
        (self.stride, self.pitch, self.pace, self.fall) = (stride, pitch, pace, fall);
        self.glow = [glow, portrait(&glow, 1.18, 0.36, 0.76)];
        self.ground = self.at.y;
    }

    fn bones(&self) -> Bones {
        self.posed(None)
    }

    // pose があれば、オープニングの、大きく揺れる走り方と関節の向きにする
    fn posed(&self, pose: Option<Pose>) -> Bones {
        let flat = Bone::new(self.at, self.yaw, 0.0);
        let speed = libm::sqrtf(self.pace.0 * self.pace.0 + self.pace.1 * self.pace.1).min(1.0);
        let fold = libm::sinf(self.fall * core::f32::consts::PI) * 0.30; // 崩れるときに膝が折れる
        let staged = pose.is_some() as u8 as f32;
        let limp = Limp::new(self.yaw, self.away, self.fall);
        let loose = limp.all();
        let work = if pose.is_none() { ease(self.work) * (1.0 - loose) } else { 0.0 };
        let knee = pose.map_or(work, |p| p.kneel * (1.0 - loose));
        // 前後に動いている割合。足を寄せるのも、かかとを跳ね上げるのも、前後に動くときだけ
        let ahead = libm::fabsf(self.pace.0) / (libm::fabsf(self.pace.0) + libm::fabsf(self.pace.1) + 1e-4);
        // 腰は落とさず、足が開いたときに弾む
        let bob = (1.0 - libm::fabsf(libm::cosf(self.stride))) * 0.045 * speed * speed;
        let low = 0.045 + knee * 0.505 + speed * (0.008 + staged * 0.006) - bob + fold - self.air * 0.02;

        let hips = flat.place(v3(0.0, HIP.y - low, 0.0));
        // 歩く向きへ、腰を少しひねる
        let twist = (self.pace.1 * 0.45 * if self.pace.0 < -0.1 { -1.0 } else { 1.0 }).clamp(-0.5, 0.5);
        let swing = staged * libm::sinf(self.stride) * speed;
        let pelvis = Bone::new(hips, self.yaw + twist * 0.6 + swing * 0.145, 0.0);
        let lean = -self.pace.0.max(0.0) * 0.07;
        let upper = match pose {
            Some(pose) => {
                let mut upper = Bone::new(flat.place(v3(0.0, WAIST.y - low, speed * 0.04)), self.yaw + (pose.twist - swing * 0.10) * (1.0 - loose), (self.pitch * 0.75 + lean * 3.0 + self.kick * 0.02) * (1.0 - loose) - limp.side * 0.22);
                upper.roll(libm::cosf(self.stride) * speed * 0.065 - self.pace.1 * 0.14);
                upper
            }
            None => Bone::new(flat.place(v3(0.0, WAIST.y - low, 0.0)), self.yaw, ((self.pitch * 0.75 + lean).clamp(-0.7, 0.7) + self.kick * 0.02) * (1.0 - loose) * (1.0 - ease(self.work)) - 0.76 * work - limp.side * 0.22),
        };
        let mut head = Bone::new(upper.place(NECK - WAIST), self.yaw + 0.06, self.pitch * 0.9);
        head.at = head.at - upper.forward * (self.kick * 0.006);
        if pose.is_some() || self.fall > 0.0 || work > 0.0 {
            let (glance, tilt) = pose.map_or((0.06, self.pitch * 0.9 * (1.0 - work) - 0.62 * work), |pose| (pose.glance, pose.tilt - speed * 0.08));
            let droop = limp.turn * (limp.back * 0.65 + limp.front * 1.25);
            head = Bone::new(head.at, self.yaw + glance * (1.0 - loose) + 0.06 * loose + droop, tilt * (1.0 - loose) - limp.side * 0.25);
            head.roll(limp.turn * limp.side * 0.38);
        }

        let legs = [1.0f32, -1.0].map(|side| {
            let phase = self.stride + if side > 0.0 { 0.0 } else { core::f32::consts::PI };
            let swing = libm::sinf(phase) * (0.30 + staged * 0.145);
            // 足を前へ戻す間。蹴った直後を高くして、かかとを後ろへ跳ね上げる
            let back = libm::cosf(phase).max(0.0);
            let back = back * back * (1.0 - 0.45 * libm::sinf(phase));
            let kick = back * speed * speed * speed;
            let lift = kick * (0.23 + staged * 0.07) + back * speed * (1.0 - speed) * 0.12 + self.air * if side > 0.0 { 0.22 } else { 0.10 };
            let stand = (1.0 - speed) * if side > 0.0 { -0.13 } else { 0.15 }; // 構えているときは、左足が前
            let kneel = knee * if side > 0.0 { -0.35 } else { 0.235 };
            let apart = 0.115 - speed * ahead * 0.048 + kick * ahead * 0.035; // 走る足は体の中心寄り。跳ねたかかとは少し外へ
            let trail = kick * ahead * 0.15 * if self.pace.0 < 0.0 { -1.0 } else { 1.0 };
            let mut foot = v3(side * apart + self.pace.1 * swing, ANKLE.y + lift, stand + self.pace.0 * swing - trail + kneel);
            if loose > 0.0 {
                // 仰向けは右膝を立てて左足を投げ出す。うつ伏せは両足を開き、横向きは両膝を曲げる
                let right = side > 0.0;
                let rest = v3(side * 0.115, ANKLE.y, 0.0) * loose
                    + if right { v3(0.03, 0.27, -0.09) } else { v3(-0.13, 0.015, -0.07) } * limp.back
                    + if right { v3(0.08, 0.03, 0.07) } else { v3(-0.06, 0.01, 0.07) } * limp.front
                    + if right { v3(-0.05, 0.24, 0.25) } else { v3(0.05, 0.11, 0.10) } * limp.side;
                foot = foot * (1.0 - loose) + rest;
            }
            let hip = pelvis.place(v3(HIP.x * side, 0.0, 0.0));
            let mut ankle = flat.place(foot);
            let reach = ankle - hip;
            let length = reach.length().clamp(0.3, (THIGH + SHIN) * 0.999);
            let down = reach.unit();
            ankle = hip + down * length;
            // 腿とすねの長さから、膝の位置を決める
            let along = (THIGH * THIGH - SHIN * SHIN + length * length) / (2.0 * length);
            let out = libm::sqrtf((THIGH * THIGH - along * along).max(0.0));
            // 膝は少し内向き
            let bend = pelvis.forward - pelvis.right * (side * (0.05 + speed * ahead * 0.07));
            let bend = (bend - down * bend.dot(down)).unit();
            let knee = hip + down * along + bend * out;
            let part = |at: Vec3, to: Vec3| {
                let up = (at - to).unit();
                let forward = (bend - up * bend.dot(up)).unit();
                Bone { at, right: up.cross(forward), up, forward, mirror: side < 0.0 }
            };
            let toe = if side > 0.0 { 0.10 } else { 0.04 } * (1.0 - speed) - side * 0.07 * speed * ahead;
            let mut foot = Bone::new(ankle, self.yaw + toe, -lift * 1.6);
            foot.mirror = side < 0.0;
            [part(hip, knee), part(knee, ankle), foot]
        });
        let mut bones = Bones { upper, head, pelvis, legs };
        if self.fall > 0.0 {
            bones.topple(self.at, self.away, ease(self.fall) * 1.52);
        }
        bones
    }

    pub fn eye(&self) -> Vec3 {
        self.bones().head.place(v3(0.0, 0.15, 0.10))
    }

    // 銃口の場所と、銃の向き
    pub fn muzzle(&self) -> (Vec3, Vec3) {
        let upper = self.bones().upper;
        (upper.place(MUZZLE - WAIST), upper.forward)
    }

    pub fn muzzle_posed(&self, pose: Pose, sniper: bool) -> (Vec3, Vec3) {
        let upper = self.posed(Some(pose)).upper;
        (upper.place(if sniper { SNIPER_MUZZLE } else { MUZZLE } - WAIST), upper.forward)
    }

    pub fn fallen(&self) -> bool {
        self.fall > 0.0
    }

    // 描く形の三角形に当てる。髪、スカート、銃のように、中に体がない所は通り抜ける
    pub fn trace(&self, from: Vec3, dir: Vec3, models: &Models, who: Character) -> Option<Shot> {
        // 体を囲む球に届かなければ、調べない
        let middle = self.at + v3(0.0, 0.95, 0.0) - from;
        let along = middle.dot(dir);
        if self.fall > 0.0 || along < -1.2 || middle.dot(middle) - along * along > 1.3 {
            return None;
        }
        let bones = self.bones();
        let start = who.start();
        let model = |part: usize| &models.0[part][HIT];
        let low = bones.pelvis.at - bones.pelvis.up * 0.15;
        let mut best: Option<Shot> = None;
        let mut add = |far: f32, place: Place| {
            if best.as_ref().is_none_or(|b| far < b.far) {
                best = Some(Shot { far, place });
            }
        };
        // 髪に覆われた所は、頭の骨の球で当てる
        let skull = bones.head.place(v3(0.0, 0.17, 0.02));
        if let Some(far) = capsule(from, dir, skull, skull + v3(0.0, 0.03, 0.0), 0.118) {
            add(far, Place::Head);
        }
        mesh_hits(model(start + cast::HEAD), &bones.head, from, dir, &mut |far| add(far, Place::Head));
        let arms = (self.work > 0.0).then(|| Reach::new(ease(self.work)));
        bent_hits(model(start + cast::UPPER), &bones.upper, arms.as_ref(), from, dir, &mut |far| add(far, Place::Chest));
        for [thigh, shin, foot] in &bones.legs {
            // 腿の付け根は胴として当たる
            mesh_hits(model(cast::THIGH), thigh, from, dir, &mut |far| add(far, if (from + dir * far - low).dot(bones.pelvis.up) > 0.0 { Place::Chest } else { Place::Leg }));
            mesh_hits(model(start + cast::SHIN), shin, from, dir, &mut |far| add(far, Place::Leg));
            mesh_hits(model(start + cast::SHOE), foot, from, dir, &mut |far| add(far, Place::Leg));
        }
        best
    }

    // 髪の結び目。歩幅に合わせて毛先を揺らす
    fn locks(&self, head: Bone, pose: Option<Pose>) -> Bone {
        let speed = (self.pace.0.abs() + self.pace.1.abs()).min(1.0);
        let sway = libm::sinf(self.stride - 0.6) * speed * 0.11;
        let mut hair = head;
        hair.at = head.place(cast::KNOT - NECK);
        hair.roll(pose.map_or(sway, |pose| sway * 1.8 + pose.sway));
        hair
    }

    // 床に影を落とす形。体と、手にした物の、おおよその太さの線
    fn limbs(&self, bones: &Bones, who: Character, held: Option<&Bone>) -> Vec<Limb> {
        let limb = |bone: &Bone, from: Vec3, to: Vec3, thick: (f32, f32)| Limb { from: bone.place(from), to: bone.place(to), thick };
        let mut limbs = alloc::vec![
            limb(&bones.head, v3(0.0, 0.17, 0.0), v3(0.0, 0.12, -0.03), (0.125, 0.115)),
            limb(&bones.upper, v3(0.0, -0.06, 0.0), v3(0.0, 0.30, 0.0), (0.110, 0.125)),
            limb(&bones.upper, v3(-0.13, 0.31, 0.02), v3(0.13, 0.31, 0.02), (0.060, 0.060)),
            limb(&bones.pelvis, v3(0.0, 0.10, 0.0), if who.gown() { v3(0.0, -0.42, 0.0) } else { v3(0.0, -0.16, 0.0) }, if who.gown() { (0.12, 0.25) } else { (0.12, 0.20) }),
        ];
        let reach = Reach::new(ease(self.work)).arms;
        for Arm { joints, elbow, turns } in &reach {
            let hand = *elbow + turns[1].of(joints[2] - joints[1]);
            limbs.push(limb(&bones.upper, joints[0], *elbow, (0.055, 0.045)));
            limbs.push(limb(&bones.upper, *elbow, hand, (0.045, 0.040)));
        }
        for [thigh, shin, foot] in &bones.legs {
            limbs.push(Limb { from: thigh.at, to: shin.at, thick: (0.085, 0.060) });
            limbs.push(Limb { from: shin.at, to: foot.at, thick: (0.060, 0.042) });
            limbs.push(limb(foot, v3(0.0, -0.045, -0.04), v3(0.0, -0.055, 0.13), (0.045, 0.040)));
        }
        if let Some(gun) = held {
            let line = if self.table { (v3(-0.10, 0.30, 0.42), v3(0.28, 0.30, 0.42), (0.16, 0.16)) } else { (v3(0.10, 0.36, 0.02), MUZZLE - WAIST, (0.055, 0.018)) };
            limbs.push(limb(gun, line.0, line.1, line.2));
        }
        limbs
    }

    pub fn draw(&self, renderer: &mut impl Draw, camera: &Camera, models: &Models, appearance: Appearance) {
        self.draw_posed(renderer, camera, models, appearance, None);
    }

    // staged は、オープニングの姿勢と、小銃の代わりに持つ銃
    pub fn draw_posed(&self, renderer: &mut impl Draw, camera: &Camera, models: &Models, appearance: Appearance, staged: Option<(Pose, Option<&Part>)>) {
        if self.unseen(renderer, camera) {
            return;
        }
        let stand = self.stand(models, appearance, staged);
        let posed = stand.pose.is_some();
        let colors = cast::colors(appearance.who, appearance.side);
        let start = appearance.who.start();
        let fit = Fit::new(renderer, camera);
        let bones = &stand.bones;
        let parts = [(cast::UPPER, &bones.upper), (cast::HEAD, &bones.head), (cast::SKIRT, &bones.pelvis)].into_iter()
            .chain(bones.legs.iter().flat_map(|[_, shin, foot]| [(cast::SHIN, shin), (cast::SHOE, foot)]));
        let closest = parts.map(|(part, bone)| fit.level(&models.0[start + part][0], bone)).min().unwrap_or(0);
        // 一番細かい形の絵は、近づいてから読む。読めるまでは、1 つ粗い形で描く
        let finest = (closest > 0 || !renderer.fine(&models.0[start + cast::UPPER][0])) as usize;
        // オープニングの近くからの絵では、部位の境目が目立たないように、体の全部を同じ段階にする
        let level = |mesh: &Mesh, bone: &Bone| if posed { closest } else { fit.level(mesh, bone) }.max(finest);
        self.parts(models, appearance, &stand, &level, &mut |mesh, bone, shape, face| {
            renderer.bent(camera, mesh, bone, &colors, &self.glow[face as usize], shape);
        });
    }

    // 床や壁に影を落とす。誰の体を描くよりも先に、全員の分を呼ぶ。own は、目の持ち主（体は描かない）
    pub fn shade(&self, renderer: &mut impl Draw, camera: &Camera, scene: &Scene, models: &Models, appearance: Appearance, own: bool) {
        self.shade_posed(renderer, camera, scene, models, appearance, None, own, (&mut Cast::default(), false));
    }

    // cast は日なたの影の置き場と、1 枚前の影をずらして使ってよいか
    #[allow(clippy::too_many_arguments)]
    pub fn shade_posed(&self, renderer: &mut impl Draw, camera: &Camera, scene: &Scene, models: &Models, appearance: Appearance, staged: Option<(Pose, Option<&Part>)>, own: bool, (cast, again): (&mut Cast, bool)) {
        let foot = v3(self.at.x, self.ground, self.at.z);
        let stand = OnceCell::new();
        let stand = || stand.get_or_init(|| self.stand(models, appearance, staged));
        if !again || !cast.follow(scene, foot) {
            let (low, high) = self.room();
            let mut caster = Caster::new(scene, renderer, camera, foot, low, high);
            if let Some(caster) = &mut caster {
                let level = rough(caster.slack());
                self.parts(models, appearance, stand(), &|_, _| level, &mut |mesh, bone, shape, _| caster.add(mesh, bone, shape.map(|(shape, _)| shape)));
            }
            cast.renew(caster, foot);
        }
        cast.shades.iter().for_each(|shade| renderer.shade(camera, shade));
        // 日の光が当たらない分だけ、まわりからの柔らかい光を遮る影を置く
        if own || self.unseen(renderer, camera) {
            return;
        }
        let floors = scene.floors(foot, if self.fallen() { 1.8 } else { 1.2 });
        let power = scene.sunlit.dim(scene, &floors, foot);
        if power > 0.0 {
            let stand = stand();
            let limbs = self.limbs(&stand.bones, appearance.who, stand.held.as_ref().map(|(_, bone)| bone));
            let dir = if staged.is_some() { self.glow[0].dir } else { SKYLIGHT };
            renderer.shade(camera, &Shade::new(&limbs, self.ground, dir, power, floors, near(renderer, camera, foot)));
        }
    }

    // 体の収まる箱
    fn room(&self) -> (Vec3, Vec3) {
        // 倒れた体は、横に長い
        let reach = if self.fallen() { 2.2 } else { 1.0 };
        (self.at - v3(reach, 0.0, reach), self.at + v3(reach, 1.95, reach))
    }

    fn unseen(&self, renderer: &impl Draw, camera: &Camera) -> bool {
        let (low, high) = self.room();
        renderer.size_at(camera, self.at + v3(0.0, 0.9, 0.0), 1.1).is_none() || renderer.hidden(camera, low, high)
    }

    fn stand<'a>(&self, models: &'a Models, Appearance { who, expression, .. }: Appearance, staged: Option<(Pose, Option<&'a Part>)>) -> Stand<'a> {
        let pose = staged.map(|(pose, _)| pose);
        let bones = self.posed(pose);
        let hand = match self.gun.filter(|_| self.fallen()) {
            Some([from, to]) => between(from, to, (self.fall * 1.25).min(1.0)),
            None => self.held(&bones),
        };
        let gun = staged.and_then(|(_, gun)| gun).unwrap_or(&models.0[if self.table && models.0.len() > cast::TABLE { cast::TABLE } else { cast::HELD }]);
        // 視線の傾きは見た目だけに反映し、当たり判定の関節は動かさない。
        let mut head = bones.head;
        // オープニングでは、表情を替えても頭を動かさない
        head.roll(match if pose.is_some() { Expression::Rest } else { expression } {
            Expression::Happy => 0.14,
            Expression::Hurt => -0.11,
            Expression::Rest | Expression::Blink => match who {
                Character::Nana => 0.07, Character::Ruri => -0.055, Character::Yuki => 0.045,
                Character::Shiori => -0.025, Character::Mia => -0.08,
            },
            _ => 0.0,
        });
        Stand {
            bones,
            head,
            held: pose.is_none_or(|pose| pose.reach <= 0.0).then_some((gun, hand)),
            pose,
            reaching: pose.map_or(ease(self.work), |pose| pose.reach),
        }
    }

    // 体と手にした物の部品を、1 つずつ out に渡す。level は、部品ごとに使う形の段階
    fn parts<'a>(&self, models: &'a Models, Appearance { who, expression, .. }: Appearance, stand: &Stand<'a>, level: &dyn Fn(&Mesh, &Bone) -> usize, out: Take<'_, 'a>) {
        let Stand { bones, head, held, pose, reaching } = stand;
        let (head, pose, reaching) = (*head, *pose, *reaching);
        let loose = self.fallen();
        let start = who.start();
        let model = |part: usize, bone: &Bone| &models.0[part][level(&models.0[part][0], bone)];
        if let Some((gun, hand)) = held {
            out(&gun[level(&gun[0], hand)], hand, None, false);
        }
        // シオリの後ろ髪は頭・上着・スカートにも分割されている。
        // オープニングの深い前傾でも、境界の両側を同じ位置で曲げる。
        let joined = pose.is_some() && who == Character::Shiori && !loose;
        if joined {
            let arms = (reaching > 0.0).then(|| Reach::new(reaching));
            let hair = self.locks(head, pose);
            let mut piece = |mesh: &'a Mesh, bone: &Bone, pivot: Vec3, face: bool, reach: Option<&Reach>| {
                let shape = |local: Vec3| {
                    let p = local + pivot;
                    // 正面の顔・腕・ポーチと裾は元の関節のまま。
                    let back = ease(((0.01 - p.z) / 0.045).clamp(0.0, 1.0));
                    let weight = back * ease(((p.y - 0.94) / 0.12).clamp(0.0, 1.0));
                    let original = reach.map_or(local, |arms| arms.shape(local));
                    if weight == 0.0 {
                        return original;
                    }
                    // 根元は頭に、肩より下は背中に沿わせ、毛先だけ軽く揺らす。
                    let root = ease(((p.y - 1.36) / 0.18).clamp(0.0, 1.0));
                    let tip = ease(((1.40 - p.y) / 0.34).clamp(0.0, 1.0))
                        * ease(((-p.z - 0.09) / 0.06).clamp(0.0, 1.0));
                    let torso = bones.upper.place(p - WAIST);
                    let top = head.place(p - NECK);
                    let sway = hair.place(p - cast::KNOT) - top;
                    let d = torso + (top - torso) * root + sway * (0.35 * tip) - bone.at;
                    let bent = v3(d.dot(bone.right), d.dot(bone.up), d.dot(bone.forward));
                    original + (bent - original) * weight
                };
                out(mesh, bone, Some((&shape, 1.0)), face);
            };
            let skirt = skirt(bones);
            piece(model(start + cast::UPPER, &bones.upper), &bones.upper, WAIST, false, arms.as_ref());
            piece(model(start + cast::HEAD, &head), &head, NECK, true, None);
            piece(model(start + cast::LOCKS, &hair), &hair, cast::KNOT, true, None);
            piece(model(start + cast::SKIRT, &skirt), &skirt, v3(0.0, HIP.y, 0.0), false, None);
        } else {
            if !loose && reaching <= 0.0 {
                out(model(start + cast::UPPER, &bones.upper), &bones.upper, None, false);
            }
            out(model(start + cast::HEAD, &head), &head, None, true);
        }
        // 顔は、頭と同じ段階でないと、額や頬のふちが合わない
        out(&models.0[start + cast::FACE + expression as usize][level(&models.0[start + cast::HEAD][0], &head)], &head, None, true);
        if !loose && !joined {
            let hair = self.locks(head, pose);
            out(model(start + cast::LOCKS, &hair), &hair, None, true);
            if !who.gown() {
                let skirt = skirt(bones);
                out(model(start + cast::SKIRT, &skirt), &skirt, None, false);
            }
        }
        let thigh_part = models.thigh(who);
        for [thigh, shin, foot] in &bones.legs {
            for (part, bone) in [(thigh_part, thigh), (start + cast::SHIN, shin), (start + cast::SHOE, foot)] {
                out(model(part, bone), bone, None, false);
            }
        }
        // 長いスカートは傾けずに、脚に当たる所だけ広げる
        if who.gown() {
            let hem = Hem::new(&bones.pelvis, bones, self.at.y);
            out(model(start + cast::SKIRT, &bones.pelvis), &bones.pelvis, Some((&hem, HEM_SLACK)), false);
        }
        if reaching > 0.0 && !loose && !joined {
            let arms = Reach::new(reaching);
            let shape = |p: Vec3| arms.shape(p);
            out(model(start + cast::UPPER, &bones.upper), &bones.upper, Some((&shape, 1.0)), false);
        }
        // 倒れた体は、腕を崩し、髪と服を床に沿わせる
        if loose {
            let floor = self.at.y;
            let limp = Limp::new(self.yaw, self.away, self.fall);
            let arms = Reach::new(ease(self.work) * (1.0 - limp.all()));
            let shape = |p: Vec3| grounded(&bones.upper, floor, limp.arms(if self.work > 0.0 { arms.shape(p) } else { p }));
            out(model(start + cast::UPPER, &bones.upper), &bones.upper, Some((&shape, 1.0)), false);
            let hair = self.locks(head, pose);
            let shape = |p: Vec3| grounded(&hair, floor, p);
            out(model(start + cast::LOCKS, &hair), &hair, Some((&shape, 0.8)), true);
            if !who.gown() {
                let skirt = skirt(bones);
                let shape = |p: Vec3| grounded(&skirt, floor, p);
                out(model(start + cast::SKIRT, &skirt), &skirt, Some((&shape, HEM_SLACK)), false);
            }
        }
    }
}

// 手元の from から、床の to へ移る途中の銃。横へはすぐに、下へは落ちる速さで
fn between(from: Bone, to: Bone, t: f32) -> Bone {
    let (side, drop) = (ease(t), t * t);
    let mix = |a: Vec3, b: Vec3| a + (b - a) * side;
    let forward = mix(from.forward, to.forward).unit();
    let up = mix(from.up, to.up);
    let up = (up - forward * up.dot(forward)).unit();
    let mut at = mix(from.at, to.at);
    at.y = from.at.y + (to.at.y - from.at.y) * drop;
    Bone { at, right: up.cross(forward), up, forward, mirror: false }
}

impl Bones {
    // 体ごと、足元を軸に away の向きへ angle だけ倒す
    fn topple(&mut self, foot: Vec3, away: Vec3, angle: f32) {
        let (s, c) = (libm::sinf(angle), libm::cosf(angle));
        let turn = |v: Vec3| {
            let (along, rest) = (v.dot(away), v - away * v.dot(away) - v3(0.0, v.y, 0.0));
            rest + away * (along * c + v.y * s) + v3(0.0, v.y * c - along * s, 0.0)
        };
        let lift = v3(0.0, s * 0.17, 0.0) - away * (s * 0.75);
        let mut all: Vec<&mut Bone> = alloc::vec![&mut self.upper, &mut self.head, &mut self.pelvis];
        all.extend(self.legs.iter_mut().flatten());
        for bone in all {
            bone.at = foot + turn(bone.at - foot) + lift;
            (bone.right, bone.up, bone.forward) = (turn(bone.right), turn(bone.up), turn(bone.forward));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1 点だけ動かす
    fn bend(hem: &Hem, p: Vec3, cpu: Cpu) -> Vec3 {
        let mut points = [Moved([p.x, p.y, p.z].map(|v| [9.0, 9.0, v, 9.0]))];
        hem.bend(&mut points, cpu);
        let [x, y, z] = points[0].0;
        v3(x[2], y[2], z[2])
    }

    #[test]
    fn running_hem_preserves_layer_order() {
        let leg = (v3(0.0, 0.0, -0.35), v3(0.0, -0.7, -0.35), 0.075);
        let hem = Hem { legs: [leg; 4], up: v3(0.0, 1.0, 0.0), floor: -1.0 };
        for cpu in Cpu::every() {
            let radius = |r: f32| -bend(&hem, v3(0.0, -0.6, -r), cpu).z;
            assert!(radius(0.31) - radius(0.30) > 0.003);
            assert!(radius(0.30) >= 0.425);
        }
    }

    // 脚に当たらない所は動かさず、床より下は床の上へ上げる
    #[test]
    fn hem_moves_only_what_legs_or_floor_push() {
        let leg = (v3(0.1, 0.0, 0.0), v3(0.1, -0.4, 0.0), 0.09);
        let hem = Hem { legs: [leg; 4], up: v3(0.0, 1.0, 0.0), floor: -0.8 };
        for cpu in Cpu::every() {
            for p in [v3(0.3, -0.2, 0.1), v3(-0.2, -0.3, 0.25), v3(0.0, 0.3, 0.0), v3(0.0, -0.3, 0.0)] {
                assert!((bend(&hem, p, cpu) - p).length() < 1e-5, "{p:?} {:?}", bend(&hem, p, cpu));
            }
            let p = bend(&hem, v3(0.3, -0.9, 0.1), cpu);
            assert!((p.y + 0.8).abs() < 1e-5 && p.x > 0.29, "{p:?}");
            assert!(bend(&hem, v3(0.12, -0.3, 0.0), cpu).x > 0.16);
        }
    }
}
