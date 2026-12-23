// マップの上に重ねる、動く物の描画。Renderer::draw の後に呼ぶ
use crate::air::code;
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::{cbrt, pack};
use crate::math::{Camera, Vec3, v3};
use crate::motes::Mote;
use crate::render::Renderer;
use crate::sight::{DEPTH, NEAR, SKY, first, stretches};
use crate::work::Workers;
use alloc::vec::Vec;

// 描画で使い回す模様
pub(crate) struct Props {
    cloud: Vec<u32>, // 煙のムラ。上下左右がつながる CLOUD 四方の模様に、つなぎ目の分を足したもの
    flare: Vec<u32>, // 銃口の火。FLARE 四方の、明るさの 3 乗根
    haze: Aligned,   // smoke で使い回す
}

pub const CLOUD: usize = 128;
const CLOUD_WIDE: usize = CLOUD + 4;
pub const FLARE: usize = 128;

impl Props {
    pub fn new() -> Props {
        Props { cloud: cloud(), flare: flare(), haze: Aligned::default() }
    }
}

// 青と緑に、別々のムラを入れる
pub(crate) fn cloud() -> Vec<u32> {
    let hash = |x: usize, y: usize, seed: usize| {
        let v = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ (seed as u32).wrapping_mul(2_147_483_647);
        let v = (v ^ v >> 13).wrapping_mul(1_274_126_177);
        ((v ^ v >> 16) & 255) as f32
    };
    let noise = |x: usize, y: usize, seed: usize| {
        let (mut sum, mut cell, mut share) = (0.0, 32, 0.5);
        while cell > 2 {
            let count = CLOUD / cell;
            let ease = |v: usize| {
                let t = (v % cell) as f32 / cell as f32;
                t * t * (3.0 - 2.0 * t)
            };
            let (ax, ay, fx, fy) = (x / cell, y / cell, ease(x), ease(y));
            let dot = |i: usize, k: usize| hash((ax + i) % count, (ay + k) % count, cell + seed);
            let row = |k: usize| dot(0, k) + (dot(1, k) - dot(0, k)) * fx;
            sum += (row(0) + (row(1) - row(0)) * fy) * share;
            cell /= 2;
            share *= 0.55;
        }
        // 平均に集まるので、広げる
        ((sum - 127.0) * 1.7 + 127.0).clamp(0.0, 255.0) as u32
    };
    (0..CLOUD_WIDE * (CLOUD + 1)).map(|i| {
        let (x, y) = (i % CLOUD_WIDE % CLOUD, i / CLOUD_WIDE % CLOUD);
        noise(x, y, 0) | noise(x, y, 77) << 8
    }).collect()
}

pub fn flare() -> Vec<u32> {
    (0..FLARE * FLARE).map(|i| {
        let part = |v: usize| (v as f32 + 0.5) / (FLARE / 2) as f32 - 1.0;
        let (dx, dy) = (part(i % FLARE) * 1.03, part(i / FLARE) * 1.03);
        let far = libm::sqrtf(dx * dx + dy * dy);
        if far >= 1.0 {
            return 0;
        }
        let angle = libm::atan2f(dy, dx) * 2.5;
        let ray = libm::fabsf(libm::cosf(angle));
        let ray = ray * ray * ray * ray * (0.75 + 0.25 * libm::cosf(angle * 0.8));
        let fade = 1.0 - far;
        let heat = fade * fade * fade * (0.035 / (far * far + 0.02) + ray * 1.3 / (far * 4.0 + 0.4));
        pack(v3(heat * 2.6, heat * (0.5 + heat).min(1.0) * 1.7, heat * heat.min(1.0) * 0.8))
    }).collect()
}

// 塗る範囲の画素と、その奥行き
struct Area<'a> {
    pixels: &'a mut [u32], // 1 行 stride 画素
    stride: usize,
    depth: &'a [u32], // 1 行 across 画素
    across: usize,
    width: usize,
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
}

impl Area<'_> {
    // 行ごとに、行の番号と、その行の画素と奥行きの始まりを渡す
    #[inline(always)]
    fn rows(&mut self, mut work: impl FnMut(usize, *mut u32, *const u32)) {
        assert!(self.width % 4 == 0 && self.right <= self.width && self.stride >= self.width);
        assert!(self.pixels.len() >= (self.bottom - 1) * self.stride + self.width && self.across >= self.width && self.depth.len() >= self.bottom * self.across);
        for y in self.top..self.bottom {
            unsafe { work(y, self.pixels.as_mut_ptr().add(y * self.stride), self.depth.as_ptr().add(y * self.across)) };
        }
    }

    // 左端から 4 画素ずつの番号。はみ出す所も、行の外には出ない
    #[inline(always)]
    fn columns(&self) -> impl Iterator<Item = usize> + Clone + use<> {
        (self.left & !3..self.right).step_by(4)
    }
}

// 32 ビットに 0〜65535 を 4 つ並べたものを、4 色の分に広げる（2 画素ずつ）
#[inline(always)]
pub(crate) fn wide<L: Lanes>(v: L::V) -> (L::V, L::V) {
    let v = L::or(v, L::shl32::<16>(v));
    (L::low32s(v, v), L::up32s(v, v))
}

// 色（16 ビットずつ 2 画素の同じ色で、上の 8 ビットが値）を part 倍（65536 で 1）にする
#[inline(always)]
fn scaled<L: Lanes>(color: L::V, part: L::V) -> L::V {
    let (low, high) = wide::<L>(part);
    L::pack16(L::shr16::<8>(L::high16(color, low)), L::shr16::<8>(L::high16(color, high)))
}

// ふちのぼけた丸
struct Blot<'a> {
    area: Area<'a>,
    at: (f32, f32),
    size: f32,
    near: f32, // 奥行きの表と同じ尺度の 1/z
    fade: f32, // 面との奥行きの差に掛けると、見える割合になる
    color: u32,
    cover: f32,
    light: bool,
}

impl Job for Blot<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Blot { mut area, at, size, near, fade, color, cover, light } = self;
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        let (color, scale) = (L::all32(color as i32), 1.0 / size);
        let high = L::low8(zero, color);
        let columns = area.columns();
        let ramp = L::mulf(L::setf([0.5, 1.5, 2.5, 3.5]), all(scale));
        let start = ((area.left & !3) as f32 - at.0) * scale;
        area.rows(|y, line, depth| {
            let dy = (y as f32 + 0.5 - at.1) * scale;
            let rest = all(1.0 - dy * dy);
            let mut dx = L::addf(all(start), ramp);
            for x in columns.clone() {
                let part = L::maxf(L::subf(rest, L::mulf(dx, dx)), zero);
                dx = L::addf(dx, all(scale * 4.0));
                unsafe {
                    let seen = L::mulf(L::subf(all(near), L::small(L::load_a(depth.add(x).cast()))), all(fade));
                    let part = L::mulf(L::mulf(L::mulf(part, part), all(cover)), L::minf(L::maxf(seen, zero), one));
                    if L::signs(L::moref(part, all(0.002))) == 0 {
                        continue;
                    }
                    let to = line.add(x).cast();
                    let old = L::load_a(to);
                    L::store_a(to, if light {
                        L::glow(old, scaled::<L>(high, L::whole(cbrt::<L>(part, 65535.0))))
                    } else {
                        let (low, high) = wide::<L>(L::whole(L::mulf(part, all(256.0))));
                        L::mix(old, color, low, high)
                    });
                }
            }
        });
    }
}

// 画面の上の、雪か埃の 1 粒
struct Speck {
    at: (f32, f32),
    size: f32,
    color: u32,
    cover: f32,
    light: bool,
}

pub const LEAST: f32 = 1.4; // 粒の半径の下限（画素）

struct Specks<'a> {
    specks: &'a [Speck],
    width: usize,
    height: usize,
    stride: usize,
    pixels: &'a mut [u32],
}

impl Job for Specks<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Specks { specks, width, height, stride, pixels } = self;
        assert!(width % 4 == 0 && stride >= width && pixels.len() >= (height - 1) * stride + width);
        let all = L::allf;
        let zero = L::zero();
        for Speck { at: (x, y), size, color, cover, light } in specks {
            let (left, right) = (first(x - size, width) & !3, first(x + size, width));
            let (top, bottom) = (first(y - size, height), first(y + size, height));
            let (scale, color) = (1.0 / size, L::all32(*color as i32));
            let high = L::low8(zero, color);
            for row in top..bottom {
                let dy = (row as f32 + 0.5 - y) * scale;
                for column in (left..right).step_by(4) {
                    let dx = L::mulf(L::addf(all(column as f32 - x), L::setf([0.5, 1.5, 2.5, 3.5])), all(scale));
                    let part = L::maxf(L::subf(all(1.0 - dy * dy), L::mulf(dx, dx)), zero);
                    let part = L::mulf(L::mulf(part, part), all(*cover));
                    unsafe {
                        let to = pixels.as_mut_ptr().add(row * stride + column).cast();
                        let old = L::load_a(to);
                        L::store_a(to, if *light {
                            L::glow(old, scaled::<L>(high, L::whole(cbrt::<L>(part, 65535.0))))
                        } else {
                            let (low, high) = wide::<L>(L::whole(L::mulf(part, all(256.0))));
                            L::mix(old, color, low, high)
                        });
                    }
                }
            }
        }
    }
}

// 光る線
struct Trail<'a> {
    area: Area<'a>,
    from: (f32, f32, f32), // 画面の上の位置と、奥行きの表と同じ尺度の 1/z
    to: (f32, f32, f32),
    half: f32, // 太さの半分
    color: u32,
}

impl Job for Trail<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Trail { mut area, from, to, half, color } = self;
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        let high = L::low8(zero, L::all32(color as i32));
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let long = 1.0 / (dx * dx + dy * dy).max(1e-3);
        let (left, right) = (area.left, area.right);
        let ramp = L::setf([0.5, 1.5, 2.5, 3.5]);
        area.rows(|y, line, depth| {
            // この行で線に近い所だけを調べる
            let py = y as f32 + 0.5 - from.1;
            let (mut start, mut end) = (left, right);
            if dy.abs() > 1.0 {
                let middle = from.0 + py / dy * dx;
                let reach = half * libm::sqrtf(1.0 / long) / dy.abs() + 1.0;
                (start, end) = (start.max((middle - reach).max(0.0) as usize), end.min((middle + reach).max(0.0) as usize + 1));
            }
            for x in (start & !3..end).step_by(4) {
                let px = L::addf(all(x as f32 - from.0), ramp);
                let t = L::mulf(L::addf(L::mulf(px, all(dx)), all(py * dy)), all(long));
                let t = L::minf(L::maxf(t, zero), one);
                let (ex, ey) = (L::subf(px, L::mulf(t, all(dx))), L::subf(all(py), L::mulf(t, all(dy))));
                let far = L::mulf(L::addf(L::mulf(ex, ex), L::mulf(ey, ey)), all(1.0 / (half * half)));
                let part = L::maxf(L::subf(one, far), zero);
                unsafe {
                    let near = L::addf(all(from.2), L::mulf(t, all(to.2 - from.2)));
                    let part = L::and(part, L::moref(near, L::small(L::load_a(depth.add(x).cast()))));
                    if L::signs(L::moref(part, zero)) == 0 {
                        continue;
                    }
                    let to = line.add(x).cast();
                    L::store_a(to, L::glow(L::load_a(to), scaled::<L>(high, L::whole(cbrt::<L>(part, 65535.0)))));
                }
            }
        });
    }
}

// 銃口の火の絵を、回して足す
struct Flare<'a> {
    area: Area<'a>,
    at: (f32, f32),
    step: (f32, f32), // 右へ 1 画素進むごとに、絵の上で進む量（点の数）
    picture: &'a [u32],
    power: f32, // 明るさの 3 乗根
}

impl Job for Flare<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Flare { mut area, at, step, picture, power } = self;
        assert!(picture.len() == FLARE * FLARE);
        let all = L::allf;
        let order = L::order();
        let (limit, stride) = (L::all32((FLARE as i32 - 2) << 16 | (FLARE as i32 - 2)), L::all32((FLARE as i32) << 16 | 1));
        let (above, below) = (picture.as_ptr(), picture[FLARE..].as_ptr());
        let columns = area.columns();
        let ramp = L::setf([0.5, 1.5, 2.5, 3.5]);
        let power = L::all16((power * 65535.0) as u16 as i16);
        let middle = FLARE as f32 * 0.5 - 0.5;
        area.rows(|y, line, _| {
            let py = y as f32 + 0.5 - at.1;
            let (u, v) = (middle - py * step.1, middle + py * step.0);
            for x in columns.clone() {
                let px = L::addf(all(x as f32 - at.0), ramp);
                // 絵の外は、ふちの点（黒）で止まる
                let fixed = |start: f32, step: f32| L::whole(L::mulf(L::addf(all(start), L::mulf(px, all(step))), all(128.0)));
                let (u, v) = (fixed(u, step.0), fixed(v, step.1));
                let spot = L::or(L::and(u, L::all32(0xFFFF)), L::shl32::<16>(v));
                unsafe {
                    let color = L::four(above, below, spot, limit, stride, order, None);
                    let color = L::pack16(L::high16(L::low8(color, L::zero()), power), L::high16(L::up8(color, L::zero()), power));
                    let to = line.add(x).cast();
                    L::store_a(to, L::glow(L::load_a(to), color));
                }
            }
        });
    }
}

// 煙を作る球。目から見た位置、目からの距離の 2 乗 - 半径の 2 乗、濃さ、明るさ
#[derive(Clone, Copy, Default)]
struct Lump {
    out: Vec3,
    gap: f32,
    dense: f32,
    shade: f32,
}

const HAZE: usize = 8; // 煙は、この大きさの升の角だけで計り、間をつなぐ

// 煙
struct Smoke<'a> {
    area: Area<'a>, // left と top は HAZE の倍数
    haze: &'a mut Aligned,
    cloud: &'a [u32],
    camera: &'a Camera,
    pitch: f32,
    middle: (f32, f32), // 画面の中心
    lumps: &'a [Lump],
    center: Vec3, // 煙の真ん中から見た目の位置
    radius: f32,
    paint: u32,
    code: u32, // 奥行きの番号（air::code）
    cover: f32,
    age: f32,
}

impl Job for Smoke<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Smoke { mut area, haze, cloud, camera, pitch, middle, lumps, center, radius, paint, code, cover, age } = self;
        assert!(cloud.len() == CLOUD_WIDE * (CLOUD + 1));
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        let order = L::order();
        let (limit, stride) = (L::all32((CLOUD as i32 - 1) << 16 | (CLOUD as i32 - 1)), L::all32((CLOUD_WIDE as i32) << 16 | 1));
        let (left, right, top) = (area.left, area.right, area.top);
        let count = (right - left).div_ceil(HAZE) + 1;
        let long = count.next_multiple_of(4) * 4;
        haze.resize(long * 3);
        // 升の角 1 列分の（濃さ、明るさ、手前の端までの奥行き、1 / 厚み）を求める
        let far = center.length() - radius; // 煙のない所で使う、手前の端
        let line = |y: usize, out: *mut u32| {
            let up = (middle.1 - y as f32) * pitch;
            let row = camera.forward + camera.up * up;
            for i in (0..count).step_by(4) {
                let x = [0, 1, 2, 3].map(|k| ((left + (i + k) * HAZE) as f32 - middle.0) * pitch);
                let over = L::setf(x);
                let long = L::addf(all(1.0 + up * up), L::mulf(over, over));
                let flat = L::divf(one, long);
                let (mut front, mut back) = (all(1e9), zero);
                let mut lengths = [zero; LUMPS.len()];
                for (length, lump) in lengths.iter_mut().zip(lumps) {
                    let b = L::addf(all(row.dot(lump.out)), L::mulf(over, all(camera.right.dot(lump.out))));
                    let root = L::sqrtf(L::maxf(L::subf(L::mulf(b, b), L::mulf(long, all(lump.gap))), zero));
                    let near = L::maxf(L::mulf(L::subf(L::subf(zero, b), root), flat), zero);
                    let end = L::mulf(L::subf(root, b), flat);
                    let through = L::maxf(L::subf(end, near), zero);
                    let hit = L::moref(through, zero);
                    front = L::minf(front, L::pick(hit, near, all(1e9)));
                    back = L::maxf(back, L::and(end, hit));
                    *length = L::mulf(L::mulf(L::mulf(through, through), long), all(lump.dense));
                }
                let none = L::moref(front, all(1e8));
                front = L::pick(none, all(far.max(0.0)), front);
                back = L::pick(none, all(far.max(0.0) + radius), back);
                // 入る所の高さとムラで、明るさと濃さを変える
                let point = |k: fn(&Vec3) -> f32| L::addf(all(k(&center)), L::mulf(L::addf(all(k(&row)), L::mulf(over, all(k(&camera.right)))), front));
                let (px, py, pz) = (point(|v| v.x), point(|v| v.y), point(|v| v.z));
                let mut spots = [zero; 2];
                for (spot, (fine, across, up)) in spots.iter_mut().zip([(17.0, 2.0, 3.5), (39.0, -3.0, 7.0)]) {
                    let u = L::addf(L::mulf(L::addf(px, L::mulf(pz, all(0.6))), all(fine)), all(age * across + 512.0));
                    let v = L::addf(L::mulf(L::addf(py, L::mulf(pz, all(0.45))), all(fine)), all(512.0 - age * up));
                    let [u, v] = [u, v].map(|v| L::and(L::whole(L::mulf(v, all(128.0))), L::all32(CLOUD as i32 * 128 - 1)));
                    *spot = unsafe { L::four(cloud.as_ptr(), cloud[CLOUD_WIDE..].as_ptr(), L::or(u, L::shl32::<16>(v)), limit, stride, order, None) };
                }
                let rough = L::small(L::and(spots[0], L::all32(255)));
                let fine = L::small(L::shr32::<8>(spots[1]));
                let spot = L::mulf(L::addf(L::mulf(rough, all(0.68)), L::mulf(fine, all(0.32))), all(1.0 / 255.0));
                let grain = L::addf(all(0.12), L::mulf(L::mulf(spot, spot), all(3.2)));
                let (mut through, mut lit, mut sum) = (one, zero, all(1e-6));
                for (length, lump) in lengths.iter().zip(lumps) {
                    let dense = L::mulf(*length, grain);
                    through = L::mulf(through, L::addf(one, dense));
                    lit = L::addf(lit, L::mulf(dense, all(lump.shade)));
                    sum = L::addf(sum, dense);
                }
                let part = L::minf(L::mulf(L::subf(one, L::divf(one, through)), all(1.08)), one);
                let part = L::mulf(part, all(cover * 256.0));
                let shade = L::addf(L::addf(all(0.66), L::mulf(py, all(0.16 / radius))), L::mulf(spot, all(0.34)));
                let shade = L::minf(L::maxf(shade, all(0.2)), all(1.1));
                let shade = L::pick(none, all(0.8), L::divf(L::mulf(shade, lit), sum));
                let shade = L::mulf(shade, all(65535.0 / 1.4));
                let thick = L::divf(all(2.2), L::maxf(L::subf(back, front), all(0.05)));
                // 角ごとに 4 つ並べる
                let (a, b, c, d) = (L::low32s(part, shade), L::up32s(part, shade), L::low32s(front, thick), L::up32s(front, thick));
                for (k, v) in [L::low64(a, c), L::up64(a, c), L::low64(b, d), L::up64(b, d)].into_iter().enumerate() {
                    unsafe { L::store_a(out.add((i + k) * 4).cast(), v) };
                }
            }
        };
        let lines = haze.as_mut_ptr();
        // 上の角の列、下の角の列、その間の、今の行の値
        let [mut above, mut below, here] = [0, 1, 2].map(|i| unsafe { lines.add(i * long) });
        let mut next = top; // 次に求める角の列
        let (high, code) = (L::low8(zero, L::all32(paint as i32)), L::all32(code as i32));
        let color = |shade: L::V| {
            let (low, up) = wide::<L>(shade);
            (L::shr16::<8>(L::high16(high, low)), L::shr16::<8>(L::high16(high, up)))
        };
        let (first, second) = (L::setf([0.5, 1.5, 2.5, 3.5]), L::setf([4.5, 5.5, 6.5, 7.5]));
        area.rows(|y, to, depth| unsafe {
            // line を呼ぶ所は 1 つにする。2 つあると、コンパイラが別の関数に分け、CPU の新しい命令を使えなくなる
            while next <= y - (y - top) % HAZE + HAZE {
                core::mem::swap(&mut above, &mut below);
                line(next, below);
                next += HAZE;
            }
            let part = all((y % HAZE) as f32 / HAZE as f32 + 0.5 / HAZE as f32);
            for i in 0..count {
                let a = L::load_a(above.add(i * 4).cast());
                L::store_a(here.add(i * 4).cast(), L::addf(a, L::mulf(L::subf(L::load_a(below.add(i * 4).cast()), a), part)));
            }
            for (i, x) in (left..right).step_by(HAZE).enumerate() {
                if f32::from_bits(*here.add(i * 4)) + f32::from_bits(*here.add(i * 4 + 4)) < 1.0 {
                    continue;
                }
                let (a, b) = (L::load_a(here.add(i * 4).cast()), L::load_a(here.add(i * 4 + 4).cast()));
                let step = L::mulf(L::subf(b, a), all(1.0 / HAZE as f32));
                let spread = |v: L::V| {
                    let (low, up) = (L::low32s(v, v), L::up32s(v, v));
                    [L::low64(low, low), L::up64(low, low), L::low64(up, up), L::up64(up, up)]
                };
                let (a, step) = (spread(a), spread(step));
                for (x, ramp) in [(x, first), (x + 4, second)] {
                    if x >= right {
                        break;
                    }
                    let [part, shade, front, thick]: [L::V; 4] = core::array::from_fn(|k| L::addf(a[k], L::mulf(step[k], ramp)));
                    // 面が煙の中にあれば、そこまでの分だけ濃くする
                    let wall = L::divf(all(DEPTH), L::maxf(L::small(L::load_a(depth.add(x).cast())), one));
                    let seen = L::minf(L::maxf(L::mulf(L::subf(wall, front), thick), zero), one);
                    let (low, up) = wide::<L>(L::whole(L::mulf(part, seen)));
                    let (color0, color1) = color(L::whole(shade));
                    let to = to.add(x).cast();
                    let old = L::load_a(to);
                    L::store_a(to, L::mix(old, L::or(L::pack16(color0, color1), code), low, up));
                }
            }
        });
    }
}

// 煙を作る球の、真ん中から見た位置と半径（どちらも煙の半径に対する割合）、明るさ
pub const LUMPS: [(Vec3, f32, f32); 5] = [
    (v3(0.55, -0.10, 0.20), 0.62, 0.92), (v3(-0.45, 0.05, 0.40), 0.66, 1.05), (v3(-0.15, 0.00, -0.55), 0.64, 0.96),
    (v3(0.15, 0.45, 0.05), 0.60, 1.14), (v3(0.0, 0.0, 0.0), 0.94, 1.0),
];

impl Renderer {
    // min と max を角とする箱が収まる、画面の上の範囲（左、右、上、下）と、一番手前の 1/z。目の近くか後ろまであれば None
    fn frame(&self, camera: &Camera, min: Vec3, max: Vec3) -> Option<([usize; 4], f32)> {
        let (mut left, mut right, mut top, mut bottom, mut near) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN, 0.0f32);
        for i in 0..8 {
            let pick = |bit: usize, a: f32, b: f32| if i >> bit & 1 == 0 { a } else { b };
            let (x, y, w) = self.project(camera, v3(pick(0, min.x, max.x), pick(1, min.y, max.y), pick(2, min.z, max.z)))?;
            (left, right, top, bottom, near) = (left.min(x), right.max(x), top.min(y), bottom.max(y), near.max(w));
        }
        Some(([first(left, self.width), first(right, self.width), first(top, self.height), first(bottom, self.height)], near))
    }

    // 面 face の、min と max を角とする箱に入る所が、見えているか。draw の後に呼ぶ
    pub fn shows(&self, camera: &Camera, face: usize, min: Vec3, max: Vec3) -> bool {
        if !self.sight.shows(face) {
            return false;
        }
        let [from, to, top, bottom] = self.frame(camera, min, max).map_or([0, self.width, 0, self.height], |(sides, _)| sides);
        (top..bottom).any(|y| stretches(&self.sight.rows[y]).any(|(start, end, other)| other == face && start < to && end > from))
    }

    // min と max を角とする箱が、マップの面に全部隠れているか。draw の後に呼ぶ
    pub fn hidden(&self, camera: &Camera, min: Vec3, max: Vec3) -> bool {
        let Some(([from, to, top, bottom], near)) = self.frame(camera, min, max) else { return false };
        (top..bottom).all(|y| {
            stretches(&self.sight.rows[y]).all(|(start, end, face)| {
                let (a, b) = (start.max(from), end.min(to));
                let (at, step) = self.sight.setups[face].w.row(y);
                a >= b || face != SKY as usize && at + step * a as f32 > near && at + step * (b - 1) as f32 > near
            })
        })
    }

    // 画面の上の位置と 1/z。目の近くか後ろなら None
    pub fn project(&self, camera: &Camera, p: Vec3) -> Option<(f32, f32, f32)> {
        let p = p - camera.eye;
        let z = p.dot(camera.forward);
        if z < NEAR {
            return None;
        }
        let scale = 1.0 / (z * self.pitch());
        Some((self.width as f32 * 0.5 + p.dot(camera.right) * scale, self.height as f32 * 0.5 - p.dot(camera.up) * scale, 1.0 / z))
    }

    // 画面の上の範囲（左、右、上、下）に掛かる画素。その行の奥行きの表も用意する
    fn area(&mut self, (left, right): (f32, f32), (top, bottom): (f32, f32)) -> Option<Area<'_>> {
        let (left, right, top, bottom) = (first(left, self.width), first(right, self.width), first(top, self.height), first(bottom, self.height));
        if left >= right || top >= bottom {
            return None;
        }
        (top..bottom).for_each(|y| self.sight.sound(self.cpu, y));
        let stride = self.stride();
        Some(Area { pixels: &mut self.pixels, stride, depth: &self.sight.depth, across: self.sight.across(), width: self.width, left, right, top, bottom })
    }

    // ふちのぼけた丸。light なら光として足す
    pub fn disc(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, light: bool) {
        let Some((x, y, w)) = self.project(camera, at) else { return };
        let size = (radius * w / self.pitch()).clamp(0.7, self.height as f32);
        // 壁や床にめり込む所は、だんだん薄くする
        let soft = radius.min(0.5) * if light { 0.5 } else { 0.25 };
        let (cpu, near, fade) = (self.cpu, w * DEPTH, 1.0 / (w * w * DEPTH * soft));
        let Some(area) = self.area((x - size, x + size), (y - size, y + size)) else { return };
        // 光は足すだけで、奥行きの番号は変えない
        let color = pack(color) | if light { 0 } else { code(1.0 / w) };
        cpu.run(Blot { area, at: (x, y), size, near: near + 0.3 / fade, fade, color, cover, light });
    }

    // 煙。いくつかの球を重ね、目から見て通り抜ける長さだけ濃くする
    pub fn smoke(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, age: f32, _workers: &impl Workers) {
        // 中にいるときは、真ん中の球だけで画面が埋まる
        let inside = (camera.eye - at).length() < radius * 0.7;
        let pitch = self.pitch();
        let middle = (self.width as f32 * 0.5, self.height as f32 * 0.5);
        let (mut left, mut right, mut top, mut bottom) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        let mut lumps = [Lump::default(); LUMPS.len()];
        let mut count = 0;
        for (place, size, shade) in LUMPS.into_iter().skip(if inside { 4 } else { 0 }) {
            let size = size * radius;
            let out = camera.eye - (at + place * radius);
            let ahead = -out.dot(camera.forward);
            if ahead < -size {
                continue;
            }
            if ahead > size * 1.2 {
                // 球の端は、真ん中の距離で計るより少し外に映る
                let reach = size / (ahead - size) / pitch;
                let (x, y) = (middle.0 - out.dot(camera.right) / ahead / pitch, middle.1 + out.dot(camera.up) / ahead / pitch);
                (left, right, top, bottom) = (left.min(x - reach), right.max(x + reach), top.min(y - reach), bottom.max(y + reach));
            } else {
                (left, right, top, bottom) = (0.0, self.width as f32, 0.0, self.height as f32);
            }
            lumps[count] = Lump { out, gap: out.dot(out) - size * size, dense: 9.0 / (size * size), shade };
            count += 1;
        }
        let cpu = self.cpu;
        let mut props = core::mem::take(&mut self.props);
        if let (Some(props), Some(mut area)) = (&mut props, self.area((left, right), (top, bottom))) {
            (area.left, area.top) = (area.left / HAZE * HAZE, area.top / HAZE * HAZE);
            let paint = pack(color * (1.4 * 1.4 * 1.4));
            // 霞は、煙の手前の側までの分を掛ける
            let code = code(((at - camera.eye).dot(camera.forward) - radius * 0.5).max(0.0));
            cpu.run(Smoke { area, haze: &mut props.haze, cloud: &props.cloud, camera, pitch, middle, lumps: &lumps[..count], center: camera.eye - at, radius, paint, code, cover, age });
        }
        self.props = props;
    }

    // 光る線。太さは画面の高さに対する割合
    pub fn streak(&mut self, camera: &Camera, from: Vec3, to: Vec3, width: f32, color: Vec3) {
        // 手前の面で切る
        let depth = |p: Vec3| (p - camera.eye).dot(camera.forward) - NEAR * 1.01;
        let (mut from, mut to) = (from, to);
        let (a, b) = (depth(from), depth(to));
        if a <= 0.0 && b <= 0.0 {
            return;
        }
        if a < 0.0 {
            from = from + (to - from) * (a / (a - b));
        } else if b < 0.0 {
            to = to + (from - to) * (b / (b - a));
        }
        let (Some(a), Some(b)) = (self.project(camera, from), self.project(camera, to)) else { return };
        let (cpu, half) = (self.cpu, (width * self.height as f32).max(1.1));
        let Some(area) = self.area((a.0.min(b.0) - half, a.0.max(b.0) + half), (a.1.min(b.1) - half, a.1.max(b.1) + half)) else { return };
        cpu.run(Trail { area, from: (a.0, a.1, a.2 * DEPTH), to: (b.0, b.1, b.2 * DEPTH), half, color: pack(color) });
    }

    // 雪や埃。小さいので、真ん中の 1 点だけで、物の裏に隠れるかを決める
    pub fn motes(&mut self, camera: &Camera, motes: &[Mote]) {
        let (width, height, stride, cpu) = (self.width, self.height, self.stride(), self.cpu);
        let mut specks = Vec::with_capacity(motes.len());
        for mote in motes {
            let Some((x, y, w)) = self.project(camera, mote.at) else { continue };
            if !(x >= 0.0 && y >= 0.0 && x < width as f32 && y < height as f32) || self.sight.nearest(x as usize, y as usize) > w {
                continue;
            }
            // 1 画素より小さいものは、大きさの代わりに薄くする
            let size = mote.radius * w / self.pitch();
            let cover = mote.cover * (size * size * (1.0 / (LEAST * LEAST))).min(1.0);
            if cover > 0.01 {
                let color = pack(mote.color) | if mote.light { 0 } else { code(1.0 / w) };
                specks.push(Speck { at: (x, y), size: size.max(LEAST), color, cover, light: mote.light });
            }
        }
        cpu.run(Specks { specks: &specks, width, height, stride, pixels: &mut self.pixels });
    }

    // 銃口の火。at は画面の中心からの位置、size は半径（どちらも画面の高さに対する割合）
    pub fn flash(&mut self, at: (f32, f32), size: f32, turn: f32, power: f32) {
        let tall = self.height as f32;
        let (x, y, size) = (self.width as f32 * 0.5 + at.0 * tall, tall * 0.5 + at.1 * tall, size * tall);
        let cpu = self.cpu;
        let props = core::mem::take(&mut self.props);
        if let (Some(props), Some(area)) = (&props, self.area((x - size, x + size), (y - size, y + size))) {
            let step = FLARE as f32 * 0.5 / size;
            cpu.run(Flare { area, at: (x, y), step: (libm::cosf(turn) * step, libm::sinf(turn) * step), picture: &props.flare, power: libm::cbrtf(power.clamp(0.0, 1.0)) });
        }
        self.props = props;
    }
}
