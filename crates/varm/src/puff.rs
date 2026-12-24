// 爆発の煙と炎、煙玉の煙。もくもくした塊の絵を何枚も重ねる。
// 重ねる面積が広いほど粗い絵の上で手前から重ね、向こうが見えなくなった所は飛ばす。最後に、画面の細かさへ 1 度だけ広げる
use crate::air::code;
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::MAX;
use crate::math::{Camera, Vec3, v3};
use crate::objects::{Area, wide};
use crate::render::Renderer;
use crate::sight::{DEPTH, TILE};
use alloc::vec;
use alloc::vec::Vec;

pub const SIDE: usize = 128; // 塊の絵の一辺
pub const KINDS: usize = 8; // 始めの SOFTER 枚は、玉のはっきりした爆発の煙。残りは、ふちの長く薄れる、柔らかい煙
pub const SOFTER: usize = 4;
pub const STEPS: usize = 4; // 絵を半分ずつ縮めた段の数。小さく映る塊に使う
const LAYERS: f32 = 200_000.0; // 重ねる画素の数の目安。これを超えたら、粗い絵にする
const REST: i32 = 3; // 向こうの見える割合（255 で全部）がここまで減ったら、もう見えないことにする
pub const SOFT: (f32, f32) = (1.3, 0.78); // 壁や床にめり込む所で、薄れきるまでの奥行きと、そのうち、塊の真ん中より手前の分（m）

// 火の色。熱さ（0〜1）に掛ける割合と、引く値。青ほど熱い所にしか出ないので、熱い順に、白、黄、橙、赤になる
pub const FLAME: [(f32, f32); 3] = [(1.95, 0.04), (1.62, 0.22), (1.25, 0.46)];

// 1 つの塊。絵を貼った、目の方を向く丸
#[derive(Clone, Copy)]
pub struct Puff {
    pub at: Vec3,
    pub radius: f32,
    pub kind: usize, // どの絵か
    pub turn: f32,   // 絵の向き（ラジアン）
    pub base: Vec3,  // 目の方を向いた所の色。ここから 3 つは、詰めた値（light::encode の 0〜1）
    pub right: Vec3, // 画面の右を向いた所の色から、base を引いたもの
    pub up: Vec3,    // 画面の上を向いた所の、同じもの
    pub heat: f32,   // 0 なら煙だけ。1 なら全体が燃える
    pub cover: f32,  // 一番濃い所の濃さ
}

impl Puff {
    // 光を当てたときの base、right、up。color は面の色、soft はまわりからの光、lights は、光の来る向きと強さ
    pub fn lit(camera: &Camera, color: Vec3, soft: Vec3, lights: &[(Vec3, Vec3)]) -> [Vec3; 3] {
        // 煙は光を通すので、横から当たる光も、裏側まで少し回る
        let tone = |normal: Vec3| {
            let light = lights.iter().fold(soft, |sum, (dir, power)| sum + *power * (0.5 + 0.5 * normal.dot(*dir)));
            let part = |color: f32, light: f32| libm::cbrtf((color * light / MAX).clamp(0.0, 1.0));
            v3(part(color.x, light.x), part(color.y, light.y), part(color.z, light.z))
        };
        let slope = |axis: Vec3| (tone(axis) - tone(axis * -1.0)) * 0.5;
        [tone(camera.forward * -1.0), slope(camera.right), slope(camera.up)]
    }
}

// 塊の絵。KINDS 枚を縦に並べたものを、大きい段から順に STEPS 段。青と緑は、表面の向き（絵の右と上。128 が 0）、
// 赤は、火の見えやすさ、一番上の 8 ビットは濃さ
pub fn picture(cloud: impl Fn(usize, usize) -> (f32, f32)) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::with_capacity(first(STEPS));
    let mut dice = crate::effects::Dice(0x51f1_5e5d);
    for kind in 0..KINDS {
        let soft = kind >= SOFTER;
        // 大小の玉を、半球の上に並べる（真ん中の x, y, z と半径）
        let balls: [[f32; 4]; 44] = core::array::from_fn(|i| {
            if i == 0 {
                return [0.0, 0.0, 0.0, 0.55];
            }
            let angle = dice.part() * core::f32::consts::TAU;
            let far = libm::sqrtf(dice.part()) * if soft { 0.60 } else { 0.70 };
            let size = (0.31 - far * 0.20) * (0.62 + 0.55 * dice.part()) * if soft { 1.25 } else { 1.0 };
            [libm::cosf(angle) * far, libm::sinf(angle) * far, libm::sqrtf(0.60 - far * far) * (0.45 + 0.35 * dice.part()), size]
        });
        let place = |i: usize| ((i % SIDE) as f32 + 0.5, (i / SIDE) as f32 + 0.5);
        let spot = |v: f32| (v - SIDE as f32 * 0.5) * (2.0 / SIDE as f32);
        // 一番手前の玉の高さと、玉の中への深さ
        let mut high: Vec<f32> = Vec::with_capacity(SIDE * SIDE);
        let mut solid: Vec<f32> = Vec::with_capacity(SIDE * SIDE);
        for i in 0..SIDE * SIDE {
            let (rough, fine) = cloud((i % SIDE + kind * 37) % SIDE, (i / SIDE + kind * 71) % SIDE);
            let (x, y) = place(i);
            // むらの分だけずらして、玉のふちを崩す
            let (across, down) = if soft { ((rough - 0.5) * 0.30, (fine - 0.5) * 0.30) } else { ((rough - 0.5) * 0.16, (fine - 0.5) * 0.16) };
            let (x, y) = (spot(x) + across, spot(y) + down);
            let (mut top, mut deep) = (0.0f32, 0.0f32);
            for [bx, by, bz, size] in balls {
                let gap = size * size - (x - bx) * (x - bx) - (y - by) * (y - by);
                if gap > 0.0 {
                    let rise = libm::sqrtf(gap);
                    (top, deep) = (top.max(bz + rise), deep.max(rise / size.max(0.18)));
                }
            }
            high.push(top + (rough - 0.5) * 0.10 + (fine - 0.5) * 0.05);
            solid.push(deep);
        }
        // 縦と横に、幅 reach * 2 + 1 で平均する
        let blur = |from: &[f32], reach: usize| {
            let along = |from: &[f32], step: usize, other: usize| -> Vec<f32> {
                (0..SIDE * SIDE).map(|i| {
                    let at = i / step % SIDE;
                    let line = i / other % SIDE * other;
                    let (first, last) = (at.saturating_sub(reach), (at + reach).min(SIDE - 1));
                    (first..=last).map(|k| from[line + k * step]).sum::<f32>() / (last - first + 1) as f32
                }).collect()
            };
            along(&along(from, 1, SIDE), SIDE, 1)
        };
        let (near, wide) = (blur(&high, if soft { 6 } else { 1 }), blur(&high, 9));
        for i in 0..SIDE * SIDE {
            let (x, y) = (i % SIDE, i / SIDE);
            let read = |x: usize, y: usize| near[y.min(SIDE - 1) * SIDE + x.min(SIDE - 1)];
            // 1 点は 2 / SIDE の幅
            let scale = SIDE as f32 / 4.0;
            let across = (read(x.saturating_sub(1), y) - read(x + 1, y)) * scale;
            let up = (read(x, y + 1) - read(x, y.saturating_sub(1))) * scale;
            let long = libm::sqrtf(1.0 + across * across + up * up);
            let (px, py) = place(i);
            let far = spot(px) * spot(px) + spot(py) * spot(py);
            let edge = ((0.94 - far) * 4.0).clamp(0.0, 1.0); // 絵の端では、必ず消える
            let dense = if soft { (solid[i] * 1.25 - 0.05).clamp(0.0, 1.0) * (1.0 - far * 0.35) } else { (solid[i] * 2.1).min(1.0) };
            let dense = dense * dense * (3.0 - 2.0 * dense) * edge;
            // 火は、玉と玉の間の奥まった所と、真ん中ほど見える
            let heat = (0.62 + (wide[i] - high[i]) * 2.6 - far * 0.42).clamp(0.0, 1.0);
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
            let turn = |v: f32| (128.0 + v / long * 127.0 + 0.5) as u32;
            out.push(byte(dense) << 24 | byte(heat) << 16 | turn(up) << 8 | turn(across));
        }
    }
    for step in 1..STEPS {
        let (side, from) = (SIDE >> step, first(step - 1));
        for i in 0..side * side * KINDS {
            let at = from + i / side * 2 * side * 2 + i % side * 2;
            let four = [out[at], out[at + 1], out[at + side * 2], out[at + side * 2 + 1]];
            out.push([0, 8, 16, 24].into_iter().fold(0, |sum, shift| sum | (four.iter().map(|v| v >> shift & 255).sum::<u32>() + 2) / 4 << shift));
        }
    }
    out
}

// 段 step の絵の始まり
pub fn first(step: usize) -> usize {
    (0..step).map(|step| (SIDE >> step) * (SIDE >> step) * KINDS).sum()
}
// 煙玉の煙の芯。塊の間を埋めて、決まった範囲の向こうを必ず隠す
#[derive(Clone, Copy)]
pub struct Core {
    pub at: Vec3,
    pub radius: f32, // 煙の半径
    pub floor: f32,  // 床の高さ
    pub tone: Vec3,  // だいたいの色（詰めた値）
    pub cover: f32,  // 煙全体の濃さ
}

pub const SOLID: f32 = 0.90; // 芯の半径の、煙の半径に対する割合
const FULL: f32 = 0.80; // 目が煙の外にあるとき、煙の真ん中からこの割合までの所を通る視線では、向こうが全く見えない
pub const SHUT: f32 = 1.0 - FULL * FULL / (SOLID * SOLID); // 芯を通り抜ける長さ（芯の直径を 1 とする）の 2 乗が、これ以上なら、向こうが全く見えない
pub const REACH: f32 = 1.2; // 塊のふちまでの半径の、煙の半径に対する割合
pub const DEEP: f32 = 2.2;  // 塊のふちから数えた厚みの 1 / DEEP まで入った物は、もう見えない
pub const FADE: f32 = 0.45; // 見え始めてから見えなくなるまでの、一番短い奥行き（m）
const VEIL: f32 = 0.6; // 煙の真ん中にいるときの、目の前の霞の濃さ

impl Core {
    // 塊より先に重ねる、目の前の霞の濃さ。目が煙の中に入るほど濃い
    pub fn veil(&self, camera: &Camera) -> f32 {
        ((1.0 - (camera.eye - self.at).length() / self.radius) / 0.35).clamp(0.0, 1.0) * VEIL
    }

    // 目からの奥行きがこれより大きい塊は、芯の後ろに隠れる
    pub fn depth(&self, camera: &Camera) -> f32 {
        let out = self.at - camera.eye;
        out.dot(camera.forward) + (self.radius - out.length()).max(0.0) * 1.2
    }

    // 視線の先で、それより奥の物が煙で全く見えなくなる奥行き。煙が薄くて、向こうの見える所では None。
    // out は煙の真ん中から見た目の位置、way は視線の奥行き 1 m 分。spare を 1 より大きくすると、その分だけ厚い所に限る。計算は Fill と同じ
    fn shuts(&self, out: Vec3, way: Vec3, spare: f32) -> Option<f32> {
        let (long, toward) = (way.dot(way), -way.dot(out));
        let pass = |size: f32| {
            let root = libm::sqrtf((toward * toward - long * (out.dot(out) - size * size)).max(0.0));
            [toward - root, toward + root].map(|v| (v / long).max(0.0))
        };
        let size = self.radius * SOLID;
        let [from, to] = pass(size);
        if (to - from) * (to - from) * long < 4.0 * size * size * SHUT * spare {
            return None;
        }
        let [from, to] = pass(self.radius * REACH);
        Some(from + (to - from) / DEEP)
    }

    // 向こうが全く見えない所に張る幕。煙が薄れ始めていたり、画面に入っていなかったりすれば None
    pub(crate) fn screen(&self, camera: &Camera, width: usize, height: usize, pitch: f32) -> Option<Screen> {
        if self.cover < 1.0 {
            return None;
        }
        let out = camera.eye - self.at;
        let (wide, tall) = (width as f32 * 0.5, height as f32 * 0.5);
        let way = |x: f32, y: f32| camera.forward + camera.right * ((x - wide) * pitch) + camera.up * ((tall - y) * pitch);
        // 煙の映りうる範囲
        let ahead = -out.dot(camera.forward);
        let size = self.radius * SOLID;
        let (x, y, reach) = if ahead > size * 1.2 {
            let scale = 1.0 / (ahead * pitch);
            (wide - out.dot(camera.right) * scale, tall + out.dot(camera.up) * scale, size / (ahead - size) / pitch)
        } else {
            (wide, tall, f32::MAX)
        };
        // 目が煙の真ん中に近いと、見えなくならないのは、真ん中と反対の側の、円錐の中だけになる。升の角の間にそれが隠れていることもあるので、少し厚い所に限る
        let ring = out.dot(out) < size * size * (1.0 - 4.0 * SHUT);
        let spare = if ring { 1.06 } else { 1.0 };
        let range = |at: f32, count: usize| (((at - reach) / TILE as f32).max(0.0) as usize, ((at + reach) / TILE as f32).clamp(0.0, count as f32) as usize);
        let ((left, right), (top, bottom)) = (range(x, width / TILE), range(y, height / TILE));
        let mut far = self.shuts(out, way(x.clamp(0.0, wide * 2.0), y.clamp(0.0, tall * 2.0)), 1.0).unwrap_or(0.0);
        let mut line = |row: usize| {
            let mut full = |column: &usize| self.shuts(out, way((column * TILE) as f32, (row * TILE) as f32), spare).inspect(|depth| far = far.max(*depth)).is_some();
            if ring {
                // 一番長く続く所を使う
                let (mut best, mut from) = ((0, 0), left);
                for column in left..=right {
                    if !full(&column) {
                        from = column + 1;
                    } else if column - from > best.1 - best.0 {
                        best = (from, column);
                    }
                }
                return (best.0 < best.1).then_some(best);
            }
            // 見えなくなる視線は円錐の中にまとまっているので、左右の端だけ探せばよい
            let from = (left..=right).find(&mut full)?;
            let to = (from..=right).rfind(&mut full)?;
            // 一番奥まで見えるのは、端とは限らない
            (from..to).step_by(4).for_each(|column| { full(&column); });
            Some((from, to))
        };
        let mut bands = vec![(0, 0); height / TILE];
        let mut above = (top <= bottom).then(|| line(top)).flatten();
        for row in top..bottom {
            let below = line(row + 1);
            if let (Some(a), Some(b)) = (above, below) {
                let (from, to) = (a.0.max(b.0), a.1.min(b.1));
                if from < to {
                    bands[row] = ((from * TILE) as u16, (to * TILE) as u16);
                }
            }
            above = below;
        }
        let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
        let color = part(self.tone.x) << 16 | part(self.tone.y) << 8 | part(self.tone.z);
        bands.iter().any(|(from, to)| from < to).then_some(Screen { far: far * 1.02, bands, color: color | code(far) })
    }
}

// 煙で向こうが全く見えない所に張る、画面に平行な幕。この後ろの物は、描かずに済む
pub(crate) struct Screen {
    pub far: f32, // 奥行き（m）
    pub bands: Vec<(u16, u16)>, // TILE 行ごとの、左右の端
    pub color: u32,
}

// 塊を重ねる、粗い絵。画素 (BORDER, BORDER) の真ん中が、画面で描く範囲の左上の角に当たる。1 倍のときは、左上の画素の真ん中
#[derive(Default)]
struct Sheet {
    width: usize,
    mix: Aligned,   // 濃さを掛けた色（青、緑、赤）と、濃さ
    near: Aligned,  // 重なった塊の平均の 1/z（奥行きの表と同じ尺度の f32）。重ね終わったら、煙の見え始める奥行き（m）に変える
    thick: Aligned, // そこから 1 m 奥へ行くごとに、煙の見える割合が増える量
    rows: Vec<Row>,
}

impl Sheet {
    fn clear(&mut self, width: usize, height: usize) {
        self.width = width;
        for sheet in [&mut self.mix, &mut self.near, &mut self.thick] {
            sheet.resize(width * height);
        }
        self.mix[..width * height].fill(0);
        self.near[..width * height].fill(0);
        self.rows.clear();
        self.rows.resize(height, Row { from: u16::MAX, to: 0, left: 0, right: width as u16 });
    }
}

// 粗い絵の 1 行
#[derive(Clone, Copy)]
struct Row {
    from: u16, // 塊のある範囲
    to: u16,
    left: u16, // まだ向こうの見える所のある範囲。4 の倍数
    right: u16,
}

#[derive(Default)]
pub(crate) struct Heap {
    rough: Sheet, // 8 倍に伸ばすときは、ここに重ねてから、縦横 2 倍にして sheet に移す
    sheet: Sheet,
    shut: Aligned, // sheet の画素から、画面の 4 画素分の間で、これより奥の物は全く見えない 1/z（奥行きの表と同じ尺度の整数）。見える所では -1
    line: Aligned, // 画面の 1 行分に混ぜた、色（1 画素 8 バイト）と near と thick
}

// 塊を 1 つ、今まで重ねたものの後ろに足す
struct Daub<'a> {
    picture: &'a [u32], // side 四方
    side: usize,
    sheet: &'a mut Sheet,
    at: (f32, f32),
    size: f32,
    step: (f32, f32), // 右へ 1 画素進むごとに、絵の上で進む量（点の数）
    base: [i16; 8], // ここから 5 つは、青、緑、赤、濃さの順に 2 画素分。255 を 255 * 64 で表す
    across: [i16; 8],
    up: [i16; 8],
    gain: [i16; 8],
    loss: [i16; 8],
    cover: f32,
    depth: Option<f32>, // near に足す、奥行きの表と同じ尺度の 1/z
    layer: usize, // 何枚目か
}

impl Job for Daub<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        if self.depth.is_some() { self.lay::<L, true>() } else { self.lay::<L, false>() }
    }
}

impl Daub<'_> {
    #[inline(always)]
    fn lay<L: Lanes, const DEPTHS: bool>(self) {
        let Daub { picture, side, sheet: Sheet { width, mix, near, rows, .. }, at, size, step, base, across, up, gain, loss, cover, depth, layer } = self;
        let (width, height) = (*width, rows.len());
        assert!(picture.len() == side * side && side >= 4 && width % 4 == 0 && mix.len() >= width * height && near.len() >= width * height);
        let all = L::allf;
        let zero = L::zero();
        let order = L::order();
        let (limit, stride) = (L::all32((side as i32 - 2) << 16 | (side as i32 - 2)), L::all32((side as i32) << 16 | 1));
        let [base, across, up, gain, loss] = [base, across, up, gain, loss].map(|v| unsafe { L::load(v.as_ptr().cast()) });
        let ramp = L::setf([0.5, 1.5, 2.5, 3.5]);
        let middle = side as f32 * 0.5 - 0.5;
        let cover = L::all32((cover.clamp(0.0, 1.0) * 65535.0) as i32);
        let depth = all(depth.unwrap_or(0.0) / 65536.0);
        let (byte, sign, most) = (L::all32(255), L::all16(128), L::all16(255 * 64));
        let (top, bottom) = ((at.1 - size).max(0.0) as usize, ((at.1 + size).max(0.0) as usize + 1).min(height));
        for y in top..bottom {
            let py = y as f32 + 0.5 - at.1;
            let half = size * size - py * py;
            if half <= 0.0 {
                continue;
            }
            let half = libm::sqrtf(half);
            let row = &mut rows[y];
            let (left, right) = ((at.0 - half).max(0.0) as usize & !3, ((at.0 + half).max(0.0) as usize + 4 & !3).min(width));
            let (left, right) = (left.max(row.left as usize), right.min(row.right as usize));
            if left >= right {
                continue;
            }
            (row.from, row.to) = (row.from.min(left as u16), row.to.max(right as u16));
            let (u, v) = (all(middle - py * step.1), all(middle + py * step.0));
            let mut noise = Noise::<L>::new(y, layer);
            // 向こうの見える所の、最初と最後
            let (mut first, mut last) = (right, left);
            for x in (left..right).step_by(4) {
                unsafe {
                    let to = mix.as_mut_ptr().add(y * width + x);
                    let old = L::load_a(to.cast());
                    // 向こうの見える割合。どの画素も見えないなら、もう何を重ねても変わらない
                    let rest = L::sub32(byte, L::shr32::<24>(old));
                    if L::signs(L::more32(rest, L::all32(REST))) == 0 {
                        continue;
                    }
                    (first, last) = (first.min(x), x + 4);
                    let px = L::addf(all(x as f32 - at.0), ramp);
                    let fixed = |start: L::V, step: f32| L::whole(L::mulf(L::maxf(L::addf(start, L::mulf(px, all(step))), zero), all(128.0)));
                    let spot = L::or(fixed(u, step.0), L::shl32::<16>(fixed(v, step.1)));
                    let texel = L::four(picture.as_ptr(), picture.as_ptr().add(side), spot, limit, stride, order, None);
                    // 重ねる割合（0〜65535）
                    let part = L::high16(L::shl32::<8>(L::shr32::<24>(texel)), cover);
                    let part = L::high16(part, L::mul16(rest, L::all32(257)));
                    if L::signs(L::more32(part, L::all32(127))) == 0 {
                        continue;
                    }
                    if DEPTHS {
                        let back = near.as_mut_ptr().add(y * width + x).cast();
                        L::store_a(back, L::addf(L::load_a(back), L::mulf(L::small(part), depth)));
                    }
                    let (part0, part1) = wide::<L>(part);
                    let (nx0, nx1) = wide::<L>(L::and(texel, byte));
                    let (ny0, ny1) = wide::<L>(L::and(L::shr32::<8>(texel), byte));
                    let (hot0, hot1) = wide::<L>(L::and(L::shr32::<16>(texel), byte));
                    let color = |nx: L::V, ny: L::V, hot: L::V, part: L::V, round: L::V| {
                        let turned = |n: L::V, by: L::V| L::mulr16(L::shl16::<8>(L::sub16(n, sign)), by);
                        let smoke = L::max16(L::add16(base, L::add16(turned(nx, across), turned(ny, up))), zero);
                        let fire = L::min16(L::subs16(L::high16(L::shl16::<8>(hot), gain), loss), most);
                        // 2 つの光の和の 3 乗根の、およその値
                        let sum = L::min16(L::add16(L::max16(smoke, fire), L::shr16::<3>(L::min16(smoke, fire))), most);
                        L::shr16::<8>(L::add16(L::high16(L::shl16::<2>(sum), part), round))
                    };
                    let [round0, round1] = noise.next();
                    L::store_a(to.cast(), L::adds8(old, L::pack16(color(nx0, ny0, hot0, part0, round0), color(nx1, ny1, hot1, part1, round1))));
                }
            }
            // 端から見えなくなった分は、次から調べない
            if left == row.left as usize {
                row.left = first as u16;
            }
            if right == row.right as usize {
                row.right = last as u16;
            }
        }
    }
}

// 重ね終わった粗い絵の near を、濃さで割って平均の奥行きにし、そこから、煙の見え始める奥行きを求める
struct Level<'a> {
    sheet: &'a mut Sheet,
    middle: f32, // 何もない所に入れる奥行き
}

impl Job for Level<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let len = self.sheet.width * self.sheet.rows.len();
        let (mix, near) = (&self.sheet.mix[..len], &mut self.sheet.near[..len]);
        assert!(len % 4 == 0);
        let (one, middle) = (L::allf(1.0), L::allf(self.middle));
        for i in (0..len).step_by(4) {
            unsafe {
                let to = near.as_mut_ptr().add(i).cast();
                let near = L::load_a(to);
                let cover = L::small(L::shr32::<24>(L::load_a(mix.as_ptr().add(i).cast())));
                let z = L::mulf(L::mulf(cover, L::allf(DEPTH / 255.0)), L::over(L::maxf(near, one)));
                L::store_a(to, L::subf(L::pick(L::moref(near, one), z, middle), L::allf(SOFT.1)));
            }
        }
    }
}

// 芯を、今まで重ねたものの後ろに足す
struct Fill<'a> {
    core: &'a Core,
    share: f32,
    sheet: &'a mut Sheet,
    wash: Wash, // 粗い絵の上での色
    last: bool, // near と thick も求める
    out: Vec3, // 煙の真ん中から見た、目の位置
    way: Vec3, // 粗い絵の左上の画素を通る視線の、奥行き 1 m 分
    right: Vec3, // 右と下へ 1 画素進むごとの、その違い
    down: Vec3,
}

impl Job for Fill<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Fill { core, share, sheet: Sheet { width, mix, near, thick, rows }, wash, last, out, way, right, down } = self;
        let width = *width;
        let len = width * rows.len();
        assert!(width % 4 == 0 && [&*mix, &*near, &*thick].iter().all(|sheet| sheet.len() >= len));
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        // 青、緑、赤、濃さの順に 2 画素分
        let pair = |a: Vec3, b: Vec3, last: f32| unsafe { L::load(pair(a, b, last).as_ptr().cast()) };
        let (low, high, across) = (pair(wash.low, wash.low, 1.0), pair(wash.high, wash.high, 1.0), pair(wash.across * 4.0, wash.across * 4.0, 0.0));
        let gap = |part: f32| all(out.dot(out) - core.radius * core.radius * part * part);
        let (solid, reach) = (gap(SOLID), gap(REACH));
        let scale = all(1.0 / (4.0 * core.radius * core.radius * SOLID * SOLID * SHUT));
        let rim = all(core.radius * core.radius * 0.16);
        let eye = all((core.at.y + out.y - core.floor).max(0.0)); // 床から目までの高さ
        let share = all(share * 65535.0);
        let byte = L::all32(255);
        for (y, row) in rows.iter_mut().enumerate() {
            let way = way + down * y as f32;
            // 視線の長さの 2 乗と、煙の真ん中に一番近づく所までの長さ
            let (long, slope, turn) = (way.dot(way), way.dot(right) * 2.0, right.dot(right));
            let mut noise = Noise::<L>::new(y, 0);
            let first = wash.base + wash.down * y as f32;
            let mut colors = [-4.0, -2.0].map(|x| pair(first + wash.across * x, first + wash.across * (x + 1.0), 1.0));
            for x in (0..width).step_by(4) {
                colors = [L::add16(colors[0], across), L::add16(colors[1], across)];
                let over = L::addf(all(x as f32), L::setf([0.0, 1.0, 2.0, 3.0]));
                let long = L::addf(all(long), L::mulf(over, L::addf(all(slope), L::mulf(over, all(turn)))));
                let toward = L::subf(all(-way.dot(out)), L::mulf(over, all(right.dot(out))));
                let (flat, square) = (L::over(long), L::mulf(toward, toward));
                // 球に入る所と出る所の奥行き。球から外れた視線でも、少なくとも least の 2 乗の厚みの半分はあることにする
                let pass = |gap: L::V, least: L::V| {
                    let root = L::sqrtf(L::maxf(L::subf(square, L::mulf(long, gap)), least));
                    [L::subf(toward, root), L::addf(toward, root)].map(|v| L::maxf(L::mulf(v, flat), zero))
                };
                unsafe {
                    let at = mix.as_mut_ptr().add(y * width + x);
                    let old = L::load_a(at.cast());
                    let dense = L::shr32::<24>(old);
                    let [from, to] = pass(solid, zero);
                    if last {
                        // 手前に塊のある所では塊のふちから、ない所では芯の表面から、向こうが隠れ始める。床との境目が、塊の形にまだらになる
                        let [first, end] = pass(reach, L::mulf(long, rim));
                        let hidden = L::addf(first, L::mulf(L::subf(end, first), all(1.0 / DEEP)));
                        let front = L::minf(L::addf(from, L::mulf(L::subf(first, from), L::mulf(L::small(dense), all(1.0 / 255.0)))), L::subf(hidden, all(FADE)));
                        // 床に当たる視線は、そこまで
                        let fall = L::subf(all(-way.y), L::mulf(over, all(right.y)));
                        let floor = L::pick(L::moref(fall, all(1e-3)), L::mulf(eye, L::over(L::maxf(fall, all(1e-3)))), all(1e6));
                        L::store_a(near.as_mut_ptr().add(y * width + x).cast(), front);
                        let deep = L::mulf(L::subf(L::minf(hidden, floor), front), all(0.9));
                        L::store_a(thick.as_mut_ptr().add(y * width + x).cast(), L::over(L::maxf(deep, all(FADE))));
                    }
                    let rest = L::sub32(byte, dense);
                    if L::signs(L::more32(rest, L::all32(REST))) == 0 {
                        continue;
                    }
                    let through = L::subf(to, from);
                    let thin = L::subf(one, L::minf(L::mulf(L::mulf(L::mulf(through, through), long), scale), one));
                    let part = L::whole(L::mulf(L::subf(one, L::mulf(thin, thin)), share));
                    let part = L::high16(part, L::mul16(rest, L::all32(257)));
                    if L::signs(L::more32(part, L::all32(127))) == 0 {
                        continue;
                    }
                    (row.from, row.to) = (row.from.min(x as u16), row.to.max(x as u16 + 4));
                    let (part0, part1) = wide::<L>(part);
                    let laid = |color: L::V, part: L::V, round: L::V| {
                        let color = L::max16(L::min16(color, high), low);
                        L::shr16::<8>(L::add16(L::high16(L::shl16::<2>(color), part), round))
                    };
                    let [round0, round1] = noise.next();
                    L::store_a(at.cast(), L::adds8(old, L::pack16(laid(colors[0], part0, round0), laid(colors[1], part1, round1))));
                }
            }
        }
    }
}

// 粗い絵を、縦横 2 倍に伸ばす。画素 i は 2 * i に来て、その間は両どなりの平均になる
struct Double<'a> {
    from: &'a Sheet,
    to: &'a mut Sheet,
}

impl Job for Double<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Double { from, to } = self;
        let (width, height) = (from.width, from.rows.len());
        assert!(width % 4 == 0 && to.width == width * 2 && to.rows.len() == height * 2);
        let half = L::allf(0.5);
        for (k, (from, to)) in [(&from.mix, &mut to.mix), (&from.near, &mut to.near), (&from.thick, &mut to.thick)].into_iter().enumerate() {
            assert!(from.len() >= width * height && to.len() >= width * height * 4);
            let mean = |a: L::V, b: L::V| if k == 0 { L::mean8(a, b) } else { L::mulf(L::addf(a, b), half) };
            for y in 0..height * 2 {
                let (above, below) = (y / 2 * width, y.div_ceil(2).min(height - 1) * width);
                let mut now = L::zero();
                for x in (0..=width).step_by(4) {
                    unsafe {
                        let next = if x < width { mean(L::load_a(from.as_ptr().add(above + x).cast()), L::load_a(from.as_ptr().add(below + x).cast())) } else { L::zero() };
                        if x > 0 {
                            let between = mean(now, L::slip(now, next));
                            let to = to.as_mut_ptr().add(y * width * 2 + x * 2 - 8);
                            L::store_a(to.cast(), L::low32s(now, between));
                            L::store_a(to.add(4).cast(), L::up32s(now, between));
                        }
                        now = next;
                    }
                }
            }
        }
        for (y, row) in to.rows.iter_mut().enumerate() {
            let (a, b) = (from.rows[y / 2], from.rows[y.div_ceil(2).min(height - 1)]);
            (row.from, row.to) = ((a.from.min(b.from) as usize * 2).saturating_sub(1).min(width * 2) as u16, (a.to.max(b.to) as usize * 2).min(width * 2) as u16);
        }
    }
}

// Heap::shut を求める。画面の 4 画素は、粗い絵の span 画素に当たる
struct Shut<'a> {
    sheet: &'a Sheet,
    shut: &'a mut [u32],
    span: usize,
}

impl Job for Shut<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Shut { sheet: Sheet { width, mix, near, thick, rows }, shut, span } = self;
        let (width, height) = (*width, rows.len());
        assert!(width % 4 == 0 && [&**mix, &**near, &**thick, &*shut].iter().all(|sheet| sheet.len() >= width * height));
        let none = L::allf(-1.0);
        for i in (0..width * height).step_by(4) {
            unsafe {
                let read = |sheet: &[u32]| L::load_a(sheet.as_ptr().add(i).cast());
                let far = L::addf(read(near), L::over(read(thick)));
                let full = L::more32(L::shr32::<24>(read(mix)), L::all32(254 - REST));
                // およその逆数の誤差の分だけ、奥に見積もる
                L::store_a(shut.as_mut_ptr().add(i).cast(), L::pick(full, L::mulf(L::over(L::maxf(far, L::allf(1e-3))), L::allf(DEPTH * 0.998)), none));
            }
        }
        // 上下左右の画素の、一番奥。行 y の値は、行 y + 1 の値を使い終わるまで変えない
        for y in 0..height {
            let below = if y + 1 < height { width } else { 0 };
            for (reach, down) in [(1, true), (2, false)] {
                if reach > span {
                    continue;
                }
                let at = |x: usize, shut: &[u32]| unsafe {
                    let from = shut.as_ptr().add(y * width + x);
                    let own = L::load_a(from.cast());
                    if down { L::minf(own, L::load_a(from.add(below).cast())) } else { own }
                };
                let mut now = at(0, shut);
                for x in (0..width).step_by(4) {
                    let next = if x + 4 < width { at(x + 4, shut) } else { none };
                    unsafe { L::store_a(shut.as_mut_ptr().add(y * width + x).cast(), L::minf(now, L::slip(now, next))) };
                    now = next;
                }
            }
        }
        for i in (0..width * height).step_by(4) {
            unsafe {
                let to = shut.as_mut_ptr().add(i).cast();
                L::store_a(to, L::whole(L::load_a(to)));
            }
        }
    }
}

// 粗い絵を、画面に重ねる
struct Spread<'a> {
    area: Area<'a>,
    sheet: &'a Sheet,
    shut: Option<&'a [u32]>, // 向こうの見えない所を調べてあれば
    line: &'a mut [u32],
    border: usize,
    scale: usize, // 粗い絵の 1 画素の、画面での幅。1、2、4
    cover: f32,   // 全体の濃さ
    code: u32,    // 奥行きの番号（air::code）
    dim: f32,     // 粗い絵の色に掛ける割合。1 倍のときは使わない
}

impl Job for Spread<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        match self.scale {
            1 => self.lay::<L, 4>(),
            2 => self.lay::<L, 2>(),
            _ => self.lay::<L, 1>(),
        }
    }
}

impl Spread<'_> {
    // SPAN は、画面の 4 画素に当たる、粗い絵の画素の数
    #[inline(always)]
    fn lay<L: Lanes, const SPAN: usize>(self) {
        let Spread { mut area, sheet: Sheet { width, mix, near, thick, rows }, shut, line: kept, border, scale, cover, code, dim } = self;
        let (width, height) = (*width, rows.len());
        assert!(width % 4 == 0 && height >= 2 && [&**mix, &**near, &**thick].iter().chain(&shut).all(|sheet| sheet.len() >= width * height) && kept.len() >= width * 4);
        assert!(scale * SPAN == 4 && (area.right - area.left).div_ceil(4) * SPAN + border < width);
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        let (left, top, right) = (area.left, area.top, area.right);
        // 前の 2 画素と後ろの 2 画素が、それぞれ、となり合う 2 つの粗い画素の間のどこにあるか。後ろの 2 画素は、after だけ先の 2 つの間
        let places = |a: f32, b: f32| {
            let lanes = [a, a, a, a, b, b, b, b].map(|v| (v * 32767.0) as i16);
            unsafe { L::load(lanes.as_ptr().cast()) }
        };
        let (part0, part1, after) = if SPAN == 1 { (places(0.125, 0.375), places(0.625, 0.875), 0) } else { (places(0.25, 0.75), places(0.25, 0.75), 1) };
        // 奥行きは、4 画素の左の端と右の端の間を直線でつなぐ
        let along = L::setf(if SPAN == 4 { [0.0, 0.25, 0.5, 0.75] } else { [0.125, 0.375, 0.625, 0.875] });
        let whole = L::all32(((255 * (code >> 24)) >> 8 << 24) as i32);
        let dim = {
            let dim = (dim * 32767.0) as i16;
            unsafe { L::load([dim, dim, dim, 32767, dim, dim, dim, 32767].as_ptr().cast()) }
        };
        let (code, most) = (L::all32((code >> 24) as i32), all(cover.clamp(0.0, 1.0) * 65535.0));
        let (tint, rest) = kept.split_at_mut(width * 2);
        let (front, gain) = rest.split_at_mut(width);
        area.rows(|y, line, depth| {
            let v = (y - top) * 2 + if SPAN == 4 { 0 } else { 1 };
            let (row, part) = (border + v / (scale * 2), (v % (scale * 2)) as f32 / (scale * 2) as f32);
            if row + 1 >= height {
                return;
            }
            let (from, to) = (rows[row].from.min(rows[row + 1].from) as usize, rows[row].to.max(rows[row + 1].to) as usize);
            if from >= to {
                return;
            }
            let from = left + (from.saturating_sub(border + 1) * scale) / 4 * 4;
            let to = right.min(left + (to + 1).saturating_sub(border) * scale);
            // 上下の行を混ぜておく。1 倍のときは、上の行のまま
            let start = row * width;
            let columns = ((border + (from - left) / scale) & !3..(border + (to.max(from) - left).div_ceil(scale) + 5).min(width)).step_by(4);
            if SPAN < 4 {
                let part = L::all16((part * 32767.0) as i16);
                for i in columns.clone() {
                    unsafe {
                        let (a, b) = (L::load_a(mix.as_ptr().add(start + i).cast()), L::load_a(mix.as_ptr().add(start + width + i).cast()));
                        let to = tint.as_mut_ptr().add(i * 2);
                        for (k, a, b) in [(0, L::low8(zero, a), L::low8(zero, b)), (4, L::up8(zero, a), L::up8(zero, b))] {
                            let (a, b) = (L::shr16::<1>(a), L::shr16::<1>(b));
                            L::store_a(to.add(k).cast(), L::mulr16(L::add16(a, L::mulr16(L::sub16(b, a), part)), dim));
                        }
                    }
                }
            }
            // 8 ビットに丸めるときの足し前。画素ごとに変えて、なめらかな所に段が見えないようにする
            let round = |x: usize| {
                let own = |x: usize| (ORDER[y % 4][x] * 8 + 4) as i16;
                let lanes = [own(x), own(x), own(x), own(x), own(x + 1), own(x + 1), own(x + 1), own(x + 1)];
                unsafe { L::load(lanes.as_ptr().cast()) }
            };
            let (round0, round1) = (round(0), round(2));
            let mut ready = false;
            for x in (from..to).step_by(4) {
                let at = border + (x - left) / scale;
                unsafe {
                    let texel = if SPAN == 4 {
                        L::load_a(mix.as_ptr().add(start + at).cast())
                    } else {
                        let pick = |at: usize| {
                            let v = L::load8(tint.as_ptr().add(at * 2).cast());
                            L::low64(v, v)
                        };
                        let blend = |a: L::V, b: L::V, part: L::V, round: L::V| L::shr16::<7>(L::add16(L::add16(a, L::mulr16(L::sub16(b, a), part)), round));
                        let (a, b) = (pick(at), pick(at + 1));
                        let (c, d) = if SPAN == 1 { (a, b) } else { (b, pick(at + after + 1)) };
                        L::pack16(blend(a, b, part0, round0), blend(c, d, part1, round1))
                    };
                    let deep = L::load_a(depth.add(x).cast());
                    // 4 画素とも、煙で向こうが全く見えないなら、煙の色だけになる
                    if let Some(shut) = shut && L::signs(L::more32(deep, L::all32(*shut.as_ptr().add(start + at) as i32))) == 0 {
                        L::store_a(line.add(x).cast(), L::or(L::and(texel, L::all32(0x00FF_FFFF)), whole));
                        continue;
                    }
                    let cover = L::shr32::<24>(texel);
                    if L::signs(L::more32(cover, zero)) == 0 {
                        continue;
                    }
                    if !core::mem::replace(&mut ready, true) && SPAN < 4 {
                        for i in columns.clone() {
                            for (sheet, to) in [(&**near, &mut *front), (&**thick, &mut *gain)] {
                                let (a, b) = (L::load_a(sheet.as_ptr().add(start + i).cast()), L::load_a(sheet.as_ptr().add(start + width + i).cast()));
                                L::store_a(to.as_mut_ptr().add(i).cast(), L::addf(a, L::mulf(L::subf(b, a), all(part))));
                            }
                        }
                    }
                    let (front, gain) = if SPAN < 4 { (front.as_ptr(), gain.as_ptr()) } else { (near.as_ptr().add(start), thick.as_ptr().add(start)) };
                    let [front, gain] = [front, gain].map(|line| {
                        let (own, next) = (f32::from_bits(*line.add(at)), f32::from_bits(*line.add(at + SPAN)));
                        L::addf(all(own), L::mulf(all(next - own), along))
                    });
                    let wall = L::mulf(all(DEPTH), L::over(L::maxf(L::small(deep), one)));
                    let seen = L::whole(L::mulf(L::minf(L::maxf(L::mulf(L::subf(wall, front), gain), zero), one), most));
                    // 一番上の 8 ビットは、濃さの代わりに、濃さを掛けた奥行きの番号にする
                    let mark = L::shl32::<24>(L::shr32::<8>(L::mul16(cover, code)));
                    let color = L::or(L::and(texel, L::all32(0x00FF_FFFF)), mark);
                    let (seen0, seen1) = wide::<L>(seen);
                    let (cover0, cover1) = wide::<L>(L::high16(L::mul16(cover, L::all32(257)), seen));
                    let to = line.add(x).cast();
                    let old = L::load_a(to);
                    let laid = |old: L::V, color: L::V, seen: L::V, cover: L::V| {
                        let left = L::sub16(old, L::high16(old, cover));
                        L::shr16::<8>(L::adds16(left, L::high16(color, seen)))
                    };
                    L::store_a(to, L::pack16(laid(L::low8(zero, old), L::low8(zero, color), seen0, cover0), laid(L::up8(zero, old), L::up8(zero, color), seen1, cover1)));
                }
            }
        });
    }
}

const ORDER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

// 1 枚重ねるごとに 8 ビットへ丸めるときの、足し前（0〜255）の乱数。4 つの色で揃えて、暗い煙に色のむらが出ないようにする
struct Noise<L: Lanes>([L::V; 2]);

impl<L: Lanes> Noise<L> {
    #[inline(always)]
    fn new(y: usize, layer: usize) -> Noise<L> {
        let mut seed = (y as u32 * 0x9E37 + layer as u32 * 0x6D2B + 0x51F1).wrapping_mul(0x2545_F491);
        let mut own = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 8) as i16
        };
        let mut pair = || {
            let (a, b) = (own(), own());
            let lanes = [a, a, a, a, b, b, b, b];
            unsafe { L::load(lanes.as_ptr().cast()) }
        };
        Noise([pair(), pair()])
    }

    #[inline(always)]
    fn next(&mut self) -> [L::V; 2] {
        for state in &mut self.0 {
            *state = L::add16(L::mul16(*state, L::all16(25173)), L::all16(13849));
        }
        [L::shr16::<8>(self.0[0]), L::shr16::<8>(self.0[1])]
    }
}

// 画面に映る塊
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub puff: &'a Puff,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub near: f32, // 1/z
    pub cover: f32,
}

// 塊の色を、画面の上でなめらかに傾いた、1 枚の色で表したもの。詰めた値
#[derive(Clone, Copy)]
pub struct Wash {
    pub base: Vec3,   // 画面の左上の角の色
    pub across: Vec3, // 右へ 1 画素進むごとの違い
    pub down: Vec3,
    pub low: Vec3, // 色の範囲
    pub high: Vec3,
}

impl Wash {
    fn fit(list: &[Seen], tone: Vec3) -> Wash {
        let zero = Vec3::default();
        // 広くて濃い塊ほど重く見る、最小二乗
        let weight = |seen: &Seen| seen.cover * seen.size * seen.size;
        let all = list.iter().map(weight).sum::<f32>();
        if all <= 0.0 {
            return Wash { base: tone, across: zero, down: zero, low: tone, high: tone };
        }
        let (mut x, mut y, mut color) = (0.0, 0.0, zero);
        for seen in list {
            let part = weight(seen) / all;
            (x, y, color) = (x + seen.x * part, y + seen.y * part, color + seen.puff.base * part);
        }
        let (mut xx, mut xy, mut yy, mut cx, mut cy) = (0.0, 0.0, 0.0, zero, zero);
        let (mut low, mut high) = (color, color);
        for seen in list {
            let (part, dx, dy, base) = (weight(seen) / all, seen.x - x, seen.y - y, seen.puff.base);
            // 塊は、真ん中だけでなく、広がった先でも同じ色をしている
            let own = seen.size * seen.size * 0.25;
            (xx, xy, yy) = (xx + (dx * dx + own) * part, xy + dx * dy * part, yy + (dy * dy + own) * part);
            (cx, cy) = (cx + (base - color) * (dx * part), cy + (base - color) * (dy * part));
            low = v3(low.x.min(base.x), low.y.min(base.y), low.z.min(base.z));
            high = v3(high.x.max(base.x), high.y.max(base.y), high.z.max(base.z));
        }
        let scale = 1.0 / (xx * yy - xy * xy);
        let (across, down) = ((cx * yy - cy * xy) * scale, (cy * xx - cx * xy) * scale);
        Wash { base: color - across * x - down * y, across, down, low, high }
    }

    fn times(self, k: f32) -> Wash {
        Wash { base: self.base * k, across: self.across * k, down: self.down * k, low: self.low * k, high: self.high * k }
    }

    // 画素 i の真ん中が、もとの at + i * scale に当たる絵の上での色
    fn moved(self, (x, y): (f32, f32), scale: f32) -> Wash {
        Wash { base: self.base + self.across * x + self.down * y, across: self.across * scale, down: self.down * scale, ..self }
    }
}

// 2 画素分の色。詰めた値の 1 を 255 * 64 で表す
fn pair(a: Vec3, b: Vec3, last: f32) -> [i16; 8] {
    [a.z, a.y, a.x, last, b.z, b.y, b.x, last].map(|v| (v * (255.0 * 64.0)).clamp(-32767.0, 32767.0) as i16)
}

// 重ねる順に並べた、ひと続きの塊
pub struct Stack<'a> {
    pub list: Vec<Seen<'a>>, // 手前から
    pub middle: usize, // 芯は、この番号の塊より奥、ひとつ前の塊より手前に重ねる
    pub veil: f32,     // 一番手前に重ねる芯の濃さ
    pub wash: Wash,    // 芯の色
    pub left: f32, // 画面の上で、塊と芯のある範囲
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    sum: f32, // 重ねる面積の合計
    pub deep: f32, // 全体の、だいたいの奥行き
}

impl<'a> Stack<'a> {
    // project は、画面の上の位置と 1/z を求める。画面に映らなければ None
    pub fn new(camera: &Camera, puffs: &'a [Puff], core: Option<&Core>, (wide, tall): (f32, f32), pitch: f32, project: impl Fn(Vec3) -> Option<(f32, f32, f32)>) -> Option<Stack<'a>> {
        let mut list: Vec<Seen> = puffs.iter().filter_map(|puff| {
            let (x, y, near) = project(puff.at)?;
            let size = puff.radius * near / pitch;
            // 目の前まで来た塊は、近いほど薄くする
            let cover = puff.cover * (1.4 / (near * puff.radius) - 0.5).clamp(0.0, 1.0);
            let inside = x + size > 0.0 && y + size > 0.0 && x - size < wide && y - size < tall;
            (inside && size > 0.5 && cover > 0.004).then_some(Seen { puff, x, y, size, near, cover })
        }).collect();
        list.sort_by(|a, b| b.near.total_cmp(&a.near));
        let (mut left, mut right, mut top, mut bottom, mut sum) = (wide, 0.0f32, tall, 0.0f32, 0.0);
        for Seen { x, y, size, .. } in &list {
            (left, right, top, bottom) = (left.min(x - size), right.max(x + size), top.min(y - size), bottom.max(y + size));
            sum += (size * 2.0).min(wide) * (size * 2.0).min(tall) * 0.8;
        }
        let mut stack = Stack { middle: list.len(), veil: 0.0, wash: Wash::fit(&list, core.map_or(Vec3::default(), |core| core.tone)), left, right, top, bottom, sum, deep: 0.0, list };
        let Some(core) = core else {
            stack.deep = stack.list.len() as f32 / stack.list.iter().map(|seen| seen.near).sum::<f32>();
            return (!stack.list.is_empty()).then_some(stack);
        };
        let (size, ahead) = (core.radius * SOLID, (core.at - camera.eye).dot(camera.forward));
        if ahead > size * 1.2 {
            // 球の端は、真ん中の距離で計るより少し外に映る
            let (x, y, _) = project(core.at)?;
            let reach = size / (ahead - size) / pitch;
            (stack.left, stack.right, stack.top, stack.bottom) = (left.min(x - reach), right.max(x + reach), top.min(y - reach), bottom.max(y + reach));
        } else if ahead > -size {
            (stack.left, stack.right, stack.top, stack.bottom) = (0.0, wide, 0.0, tall);
        } else {
            return None;
        }
        let depth = core.depth(camera);
        stack.middle = stack.list.iter().position(|seen| depth * seen.near < 1.0).unwrap_or(stack.list.len());
        stack.veil = core.veil(camera);
        // 塊の間から見える奥は、塊より暗い。煙の中では、同じ明るさにする
        stack.wash = stack.wash.times(0.90 + stack.veil / VEIL * 0.10);
        // 霞は、煙の手前の側までの分を掛ける
        stack.deep = (ahead - core.radius * 0.5).max(0.0);
        Some(stack)
    }

    // 塊を重ねておく絵の 1 画素の幅。大きいほど、粗い絵にする。wide は画面の幅で、unit は、標準の細かさの絵の 1 画素の、画面での幅
    pub fn scale(&self, wide: f32, unit: f32) -> usize {
        let (sum, across) = (self.sum / (unit * unit), (self.right.min(wide) - self.left.max(0.0)) / unit);
        if sum <= LAYERS && across < 480.0 { 1 } else if sum <= LAYERS * 4.0 && across < 960.0 { 2 } else if sum <= LAYERS * 16.0 { 4 } else { 8 }
    }
}

impl Renderer {
    // 向こうの見えない煙を、先に知らせる。次の draw で、その後ろに隠れる所を描かずに済ませる
    pub fn shroud(&mut self, core: &Core) {
        self.fogs.push(*core);
    }

    // ひと続きの煙と炎。塊を何枚も重ねる。core は、煙玉の煙の芯
    pub fn puffs(&mut self, camera: &Camera, puffs: &[Puff], core: Option<&Core>) {
        let (wide, tall, pitch) = (self.width as f32, self.height as f32, self.pitch());
        let Some(stack) = Stack::new(camera, puffs, core, (wide, tall), pitch, |p| self.project(camera, p)) else { return };
        let scale = stack.scale(wide, 1.0);
        let Stack { list, middle, veil, wash, left, right, top, bottom, deep, .. } = stack;
        let cpu = self.cpu;
        let mut props = core::mem::take(&mut self.props);
        let front = |z: f32, radius: f32| 1.0 / (z - radius).max(0.01);
        let near = list.iter().map(|seen| front(1.0 / seen.near, seen.puff.radius)).fold(core.map_or(0.0, |core| front((core.at - camera.eye).dot(camera.forward), core.radius)), f32::max);
        self.veil([left, right, top, bottom], near);
        if let (Some(props), Some(mut area)) = (&mut props, self.area((left, right), (top, bottom))) {
            area.left &= !3;
            let (left, top) = (area.left as f32, area.top as f32);
            let Heap { rough, sheet, shut, line } = &mut props.heap;
            // 端の画素は、いつも空にしておく
            let border = if scale == 8 { 1 } else { 4 / scale };
            let width = ((area.right - area.left).div_ceil(scale) + border + 6).next_multiple_of(4);
            let height = (area.bottom - area.top).div_ceil(scale) + border + 2;
            let drawn = if scale == 8 { &mut *rough } else { &mut *sheet };
            drawn.clear(width, height);
            let part = 1.0 / scale as f32;
            // 暗い煙は、明るくして重ねておき、広げるときに戻す。丸めた端数が目立たなくなる
            let boost = if scale == 1 || list.iter().any(|seen| seen.puff.heat > 0.0) {
                1.0
            } else {
                let most = |v: Vec3| v.x.max(v.y).max(v.z);
                let size = |v: Vec3| v3(v.x.abs(), v.y.abs(), v.z.abs());
                let bright = list.iter().fold(most(wash.high), |bright, Seen { puff, .. }| bright.max(most(puff.base + size(puff.right) + size(puff.up))));
                (0.98 / bright.max(0.1)).max(1.0)
            };
            // 粗い画素 (border, border) の真ん中の、画面での位置
            let shift = if scale == 1 { 0.5 } else { 0.0 };
            // 芯を、濃さ share で重ねる
            let fill = |sheet: &mut Sheet, core: &Core, share: f32, last: bool| {
                let back = shift - (border * scale) as f32;
                cpu.run(Fill {
                    core, share, sheet, last,
                    wash: wash.times(boost).moved((left + back, top + back), scale as f32),
                    out: camera.eye - core.at,
                    way: camera.forward + camera.right * ((left + back - wide * 0.5) * pitch) + camera.up * ((tall * 0.5 - top - back) * pitch),
                    right: camera.right * (pitch * scale as f32), down: camera.up * -(pitch * scale as f32),
                });
            };
            if let Some(core) = core && veil > 0.0 {
                fill(drawn, core, veil, false);
            }
            for (layer, &Seen { puff, x, y, size, near, cover }) in list.iter().enumerate() {
                if let Some(core) = core && layer == middle {
                    fill(drawn, core, 1.0, true);
                }
                let (s, c) = (libm::sinf(puff.turn), libm::cosf(puff.turn));
                let size = size * part;
                let (level, step) = level(size);
                let side = SIDE >> level;
                let step = step * side as f32;
                let lanes = |v: Vec3, last: f32| pair(v, v, last);
                let [gain, loss] = flame(puff.heat);
                let place = |at: f32, from: f32| (at - from - shift) * part + border as f32 + 0.5;
                cpu.run(Daub {
                    picture: &props.puffs[first(level) + puff.kind % KINDS * side * side..][..side * side], side, sheet: drawn,
                    at: (place(x, left), place(y, top)), size, step: (c * step, -s * step),
                    base: lanes(puff.base * boost, 1.0), across: lanes((puff.right * c - puff.up * s) * boost, 0.0), up: lanes((puff.right * s + puff.up * c) * boost, 0.0),
                    gain: lanes(gain, 0.0), loss: lanes(loss, 0.0), cover,
                    depth: core.is_none().then_some(near * DEPTH), // 芯があれば、奥行きは芯が決める
                    layer,
                });
            }
            let cover = match core {
                Some(core) => {
                    if middle == list.len() {
                        fill(drawn, core, 1.0, true);
                    }
                    core.cover
                }
                None => {
                    drawn.thick.fill((1.0 / SOFT.0).to_bits());
                    cpu.run(Level { sheet: drawn, middle: deep });
                    1.0
                }
            };
            let (border, scale) = if scale == 8 {
                sheet.clear(width * 2, height * 2);
                cpu.run(Double { from: rough, to: sheet });
                (border * 2, 4)
            } else {
                (border, scale)
            };
            // 薄れていく煙や、小さく映る煙では、向こうの見えない所を探しても割に合わない
            let shut = (cover >= 1.0 && scale > 1).then(|| {
                let len = sheet.width * sheet.rows.len();
                shut.resize(len);
                cpu.run(Shut { sheet, shut, span: 4 / scale });
                &shut[..len]
            });
            line.resize(sheet.width * 4);
            cpu.run(Spread { area, sheet, shut, line, border, scale, cover, code: code(deep), dim: 1.0 / boost });
        }
        self.props = props;
    }
}

// 半径 size 画素に描く塊の、使う絵の段と、1 画素進むごとに絵の上で進む割合。絵の 1 点が、およそ 1 画素になる段を使う
pub fn level(size: f32) -> (usize, f32) {
    let level = (0..STEPS - 1).find(|level| (SIDE >> level) as f32 <= size * 2.8).unwrap_or(STEPS - 1);
    (level, (0.5 - 1.0 / (SIDE >> level) as f32) / size)
}

// 熱さ heat の塊の、火の色を求めるのに、絵の赤に掛ける割合と、引く値
pub fn flame(heat: f32) -> [Vec3; 2] {
    // 1 を超える熱さは、全体を明るくする。割合は 2 まで（Daub は、それより大きな値を持てない）
    let gain = v3(FLAME[0].0, FLAME[1].0, FLAME[2].0);
    let loss = gain * (1.0 - heat).max(0.0) + v3(FLAME[0].1, FLAME[1].1, FLAME[2].1);
    let most = |v: f32| (v * heat.max(1.0)).min(2.0);
    [v3(most(gain.x), most(gain.y), most(gain.z)), loss]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Dice;

    // 幕の張られた所では、どの画素の視線も、幕より手前で完全に隠れていること
    #[test]
    fn screens_never_hide_what_can_be_seen() {
        let mut dice = Dice(0x2b1d_77e3);
        let (width, height, pitch) = (1024, 768, 407.0f32.recip());
        let mut covered = 0;
        for i in 0..600 {
            let mut any = |low: f32, high: f32| low + (high - low) * dice.part();
            let core = Core { at: v3(any(-9.0, 9.0), any(-2.0, 2.0), any(-9.0, 9.0)), radius: any(0.4, 2.8), floor: -3.0, tone: v3(0.4, 0.4, 0.4), cover: 1.0 };
            // 煙から離れた所、すぐそばか中、真ん中のごく近く
            let reach = [0.0, 1.5, 0.3][i % 3];
            let eye = if i % 3 == 0 { v3(0.0, 0.0, 0.0) } else { core.at + v3(any(-reach, reach), any(-reach, reach) * 0.5, any(-reach, reach)) };
            let camera = Camera::new(eye, any(-3.1, 3.1), any(-0.9, 0.9));
            let Some(screen) = core.screen(&camera, width, height, pitch) else { continue };
            assert_eq!(screen.bands.len(), height / TILE);
            for (row, (from, to)) in screen.bands.iter().enumerate() {
                for y in 0..TILE {
                    for x in (*from..*to).step_by(3) {
                        let (x, y) = (x as f32 + 0.5 - width as f32 * 0.5, height as f32 * 0.5 - (row * TILE + y) as f32 - 0.5);
                        let way = camera.forward + camera.right * (x * pitch) + camera.up * (y * pitch);
                        let depth = core.shuts(camera.eye - core.at, way, 1.0);
                        assert!(depth.is_some_and(|depth| depth <= screen.far), "{i}: {depth:?} {}", screen.far);
                        covered += 1;
                    }
                }
            }
        }
        assert!(covered > 100_000);
    }
}
