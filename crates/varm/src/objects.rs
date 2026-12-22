// マップの上に重ねる、動く物の描画。Renderer::draw の後に呼ぶ
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::{cbrt, pack};
use crate::math::{Camera, Vec3, v3};
use crate::render::Renderer;
use crate::sight::{DEPTH, NEAR, SKY, first, stretches};
use crate::sprite::{OFF, Sprite};
use crate::work::Workers;
use alloc::vec;
use alloc::vec::Vec;

// 画素の色に掛ける明るさ（256 で等倍）
#[derive(Clone, Copy)]
pub struct Tint([u32; 3]);

impl Tint {
    pub fn factors(self) -> [f32; 3] {
        self.0.map(|v| v as f32 / 256.0)
    }

    // 色は 3 乗根で詰めてあるので、掛ける明るさも 3 乗根にする
    pub fn new(light: Vec3) -> Tint {
        Tint([light.x, light.y, light.z].map(|v| (libm::cbrtf(v.clamp(0.0, 3.0)) * 256.0) as u32))
    }
}

// 描画で使い回す模様
pub(crate) struct Props {
    cloud: Vec<u32>, // 煙のムラ。上下左右がつながる CLOUD 四方の模様に、つなぎ目の分を足したもの
    flare: Vec<u32>, // 銃口の火。FLARE 四方の、明るさの 3 乗根
    haze: Aligned,   // smoke で使い回す
}

const CLOUD: usize = 128;
const CLOUD_WIDE: usize = CLOUD + 4;
const FLARE: usize = 128;

impl Props {
    pub fn new() -> Props {
        Props { cloud: cloud(), flare: flare(), haze: Aligned::default() }
    }
}

// 青と緑に、別々のムラを入れる
fn cloud() -> Vec<u32> {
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

fn flare() -> Vec<u32> {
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
    depth: &'a [u32], // 1 行 width 画素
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
        assert!(self.pixels.len() >= (self.bottom - 1) * self.stride + self.width && self.depth.len() >= self.bottom * self.width);
        for y in self.top..self.bottom {
            unsafe { work(y, self.pixels.as_mut_ptr().add(y * self.stride), self.depth.as_ptr().add(y * self.width)) };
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
fn wide<L: Lanes>(v: L::V) -> (L::V, L::V) {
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
                        L::glow(old, scaled::<L>(high, L::whole(L::mulf(cbrt::<L>(part), all(65535.0)))))
                    } else {
                        let (low, high) = wide::<L>(L::whole(L::mulf(part, all(256.0))));
                        L::mix(old, color, low, high)
                    });
                }
            }
        });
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
                    L::store_a(to, L::glow(L::load_a(to), scaled::<L>(high, L::whole(L::mulf(cbrt::<L>(part), all(65535.0))))));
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
                    let color = L::four(above, below, spot, limit, stride, order);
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
    cover: f32,
    age: f32,
}

impl Job for Smoke<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Smoke { mut area, haze, cloud, camera, pitch, middle, lumps, center, radius, paint, cover, age } = self;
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
                let spot = |fine: f32, drift: (f32, f32)| {
                    let u = L::addf(L::mulf(L::addf(px, L::mulf(pz, all(0.6))), all(fine)), all(age * drift.0 + 512.0));
                    let v = L::addf(L::mulf(L::addf(py, L::mulf(pz, all(0.45))), all(fine)), all(512.0 - age * drift.1));
                    let fixed = |v: L::V| L::and(L::whole(L::mulf(v, all(128.0))), L::all32(CLOUD as i32 * 128 - 1));
                    unsafe { L::four(cloud.as_ptr(), cloud[CLOUD_WIDE..].as_ptr(), L::or(fixed(u), L::shl32::<16>(fixed(v))), limit, stride, order) }
                };
                let rough = L::small(L::and(spot(17.0, (2.0, 3.5)), L::all32(255)));
                let fine = L::small(L::shr32::<8>(spot(39.0, (-3.0, 7.0))));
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
        line(top, below);
        let high = L::low8(zero, L::all32(paint as i32));
        let color = |shade: L::V| {
            let (low, up) = wide::<L>(shade);
            (L::shr16::<8>(L::high16(high, low)), L::shr16::<8>(L::high16(high, up)))
        };
        let (first, second) = (L::setf([0.5, 1.5, 2.5, 3.5]), L::setf([4.5, 5.5, 6.5, 7.5]));
        area.rows(|y, to, depth| unsafe {
            if (y - top) % HAZE == 0 {
                core::mem::swap(&mut above, &mut below);
                line(y + HAZE, below);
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
                    L::store_a(to, L::mix(old, L::pack16(color0, color1), low, up));
                }
            }
        });
    }
}

const LUMPS: [(Vec3, f32, f32); 5] = [
    (v3(0.55, -0.10, 0.20), 0.62, 0.92), (v3(-0.45, 0.05, 0.40), 0.66, 1.05), (v3(-0.15, 0.00, -0.55), 0.64, 0.96),
    (v3(0.15, 0.45, 0.05), 0.60, 1.14), (v3(0.0, 0.0, 0.0), 0.94, 1.0),
];

impl Renderer {
    // min と max を角とする箱が、マップの面に全部隠れているか。draw の後に呼ぶ
    pub fn hidden(&self, camera: &Camera, min: Vec3, max: Vec3) -> bool {
        let (mut left, mut right, mut top, mut bottom, mut near) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN, 0.0f32);
        for i in 0..8 {
            let pick = |bit: usize, a: f32, b: f32| if i >> bit & 1 == 0 { a } else { b };
            let Some((x, y, w)) = self.project(camera, v3(pick(0, min.x, max.x), pick(1, min.y, max.y), pick(2, min.z, max.z))) else { return false };
            (left, right, top, bottom, near) = (left.min(x), right.max(x), top.min(y), bottom.max(y), near.max(w));
        }
        let (from, to) = (first(left, self.width), first(right, self.width));
        (first(top, self.height)..first(bottom, self.height)).all(|y| {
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
        Some(Area { pixels: &mut self.pixels, stride, depth: &self.sight.depth, width: self.width, left, right, top, bottom })
    }

    // ふちのぼけた丸。light なら光として足す
    pub fn disc(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, light: bool) {
        let Some((x, y, w)) = self.project(camera, at) else { return };
        let size = (radius * w / self.pitch()).clamp(0.7, self.height as f32);
        // 壁や床にめり込む所は、だんだん薄くする
        let soft = radius.min(0.5) * if light { 0.5 } else { 0.25 };
        let (cpu, near, fade) = (self.cpu, w * DEPTH, 1.0 / (w * w * DEPTH * soft));
        let Some(area) = self.area((x - size, x + size), (y - size, y + size)) else { return };
        cpu.run(Blot { area, at: (x, y), size, near: near + 0.3 / fade, fade, color: pack(color), cover, light });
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
            cpu.run(Smoke { area, haze: &mut props.haze, cloud: &props.cloud, camera, pitch, middle, lumps: &lumps[..count], center: camera.eye - at, radius, paint, cover, age });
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

    // 手に持った物を描く。shift は画面の高さに対する割合でのずれ、zoom は大きさ。turn は、絵の中のレコードが回った角度（1 周 256）
    pub fn held(&mut self, gun: &Held, shift: (f32, f32), zoom: f32, tint: Tint, turn: u8) {
        let tall = self.height as f32;
        let place = |at: f32, shift: f32, size: usize| size as f32 * 0.5 + at * tall * zoom / gun.sprite.unit + shift * tall;
        let (left, top) = (place(gun.sprite.at.0, shift.0, self.width), place(gun.sprite.at.1, shift.1, self.height));
        // 絵の 1 画素が、画面で何画素になるか。縮めすぎない段を選ぶ
        let (mut scale, mut level) = (tall * zoom / gun.sprite.unit, 0);
        while scale < 0.71 && level + 1 < gun.layers.len() {
            (scale, level) = (scale * 2.0, level + 1);
        }
        let layer = &gun.layers[level];
        self.stamp(layer, (left, top), scale, tint);
        if let Some(label) = &gun.labels.get(level) {
            // ラベルの画素は、回った分だけずらした模様の色にする
            let Label { left: x, top: y, wide, spots } = label;
            let pixels: Vec<u32> = spots.iter().enumerate().map(|(i, spot)| {
                if *spot == OFF { return 0; }
                let p = layer.pixels[(y + 1 + i / wide) * layer.stride + PAD + x + i % wide];
                paint(p, gun.label[((spot >> 8) as u8).wrapping_add(turn) as usize * 32 + (spot & 255) as usize / 8])
            }).collect();
            let part = Layer::new(&pixels, *wide, spots.len() / wide, false);
            self.stamp(&part, (left + *x as f32 * scale, top + *y as f32 * scale), scale, tint);
        }
    }

    fn stamp(&mut self, layer: &Layer, (left, top): (f32, f32), scale: f32, tint: Tint) {
        let (wide, rows, own) = (layer.stride - PAD * 2, layer.spans.len() - 2, self.stride());
        let bottom = if layer.deep { self.height } else { first(top + rows as f32 * scale + scale, self.height) };
        let (from, to) = (first(left - scale, self.width), first(left + (wide + 1) as f32 * scale, self.width));
        let from_y = first(top - scale, self.height);
        if from < to && from_y < bottom {
            self.cpu.run(Stamp { layer, left, top, scale, tint, pixels: &mut self.pixels, stride: own, columns: (from, to), rows: (from_y, bottom) });
        }
    }
}

const PAD: usize = 8; // 絵の左右に足す余白。はみ出して読んでもよいようにする

// 手に持った物の絵の 1 段。色には透け具合を掛けてあり、そのまま混ぜられる
struct Layer {
    stride: usize, // 1 行の画素の数。左右に PAD ずつの余白を含む
    pixels: Vec<u32>, // 上に透明な 1 行、下に 1 行の余分がある
    spans: Vec<(u16, u16)>, // 行ごとの、透けていない範囲（余白を含めた番号）
    deep: bool, // 絵の下が、画面の外に続いている
}

impl Layer {
    // pixels は色に透け具合を掛けたもの
    fn new(pixels: &[u32], width: usize, height: usize, deep: bool) -> Layer {
        let stride = (width + PAD * 2).next_multiple_of(4);
        let mut out = vec![0; stride * (height + 2)];
        for (y, row) in pixels.chunks_exact(width).enumerate() {
            out[(y + 1) * stride + PAD..][..width].copy_from_slice(row);
        }
        if deep {
            // 下にはみ出したら、一番下の行を繰り返す
            out.copy_within(height * stride..(height + 1) * stride, (height + 1) * stride);
        }
        let spans = out.chunks_exact(stride).map(|row| {
            let from = row.iter().position(|p| *p != 0).unwrap_or(stride);
            (from as u16, row.iter().rposition(|p| *p != 0).map_or(from, |last| last + 1) as u16)
        }).collect();
        Layer { stride, pixels: out, spans, deep }
    }
}

// 絵を拡大か縮小して重ねる
struct Stamp<'a> {
    layer: &'a Layer,
    left: f32,
    top: f32,
    scale: f32,
    tint: Tint,
    pixels: &'a mut [u32],
    stride: usize,
    columns: (usize, usize),
    rows: (usize, usize),
}

impl Job for Stamp<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Stamp { layer, left, top, scale, tint, pixels, stride, columns, rows } = self;
        let (own, last) = (layer.stride, layer.spans.len() as i32 - 2);
        assert!(layer.pixels.len() == own * layer.spans.len() && last >= 0 && scale >= 0.5);
        assert!(columns.1 <= stride && stride % 4 == 0 && pixels.len() >= (rows.1 - 1) * stride + columns.1.next_multiple_of(4));
        let zero = L::zero();
        let order = L::order();
        let step = 65536.0 / scale;
        let ramp = L::set32([0, 1, 2, 3].map(|i| (step * i as f32) as i32 >> 9));
        let (limit, across) = (L::all32(511), L::all32((own as i32) << 16 | 1));
        let [red, green, blue] = tint.0;
        let tint = L::set32([(green << 16 | blue) as i32, (256 << 16 | red) as i32, (green << 16 | blue) as i32, (256 << 16 | red) as i32]);
        // 絵の上の位置（余白を含めた番号、65536 倍）
        let spot = |pixel: usize, edge: f32, pad: usize| (((pixel as f32 + 0.5 - edge) / scale - 0.5 + pad as f32) * 65536.0) as i32;
        for y in rows.0..rows.1 {
            let v = spot(y, top, 1).clamp(0, last << 16);
            let row = (v >> 16) as usize;
            let (a, b) = (layer.spans[row], layer.spans[row + 1]);
            // 透けていない範囲に掛かる画素
            let edge = |at: u16| (at as f32 - PAD as f32) * scale + left;
            let from = (first(edge(a.0.min(b.0)) - scale, columns.1)).max(columns.0) & !3;
            let to = first(edge(a.1.max(b.1)) + scale, columns.1);
            let down = L::all32((v >> 9 & 127) << 16);
            unsafe {
                let line = pixels.as_mut_ptr().add(y * stride);
                let texels = layer.pixels.as_ptr().add(row * own);
                for x in (from..to).step_by(4) {
                    let u = spot(x, left, PAD);
                    let base = (u >> 16).clamp(0, own as i32 - PAD as i32) as usize;
                    let at = L::or(L::add32(L::all32(u >> 9 & 127), ramp), down);
                    let color = L::four(texels.add(base), texels.add(base + own), at, limit, across, order);
                    let cover = L::shr32::<24>(color);
                    let (low, up) = wide::<L>(L::sub32(L::all32(256), L::add32(cover, L::shr32::<7>(cover))));
                    let to = line.add(x).cast();
                    let old = L::load_a(to);
                    let blend = |old: L::V, color: L::V, keep: L::V| L::add16(L::shr16::<8>(L::mul16(old, keep)), L::high16(color, tint));
                    L::store_a(to, L::pack16(blend(L::low8(old, zero), L::low8(zero, color), low), blend(L::up8(old, zero), L::up8(zero, color), up)));
                }
            }
        }
    }
}

pub struct Held {
    pub sprite: Sprite,
    layers: Vec<Layer>, // 半分ずつ縮めたもの。0 番が元の大きさ
    labels: Vec<Label>, // 段ごとの、レコードのラベルの所
    label: Vec<u32>, // レコードのラベルの模様。角度 256 × 半径 32 の、色に掛ける割合（0x00RRGGBB、256 で 1）
}

// 絵の中の、ラベルの画素。spots は sprite::Disc と同じ
struct Label {
    left: usize,
    top: usize,
    wide: usize,
    spots: Vec<u16>,
}

impl Held {
    // GPU では回転したラベルの矩形だけを差し替える。
    #[cfg(feature = "overlay")]
    pub fn label_pixels(&self, turn: u8, out: &mut Vec<u32>) {
        let Some(d) = &self.sprite.disc else { return };
        out.clear();
        for (i, &spot) in d.spots.iter().enumerate() {
            let p = self.sprite.pixels[(d.top + i / d.width) * self.sprite.width + d.left + i % d.width];
            out.push(if spot == OFF { p } else {
                paint(p, self.label[((spot >> 8) as u8).wrapping_add(turn) as usize * 32 + (spot & 255) as usize / 8])
            });
        }
    }

    pub fn new(sprite: Sprite) -> Held {
        let (mut width, mut height) = (sprite.width, sprite.height);
        let mut pixels: Vec<u32> = sprite.pixels.iter().map(|p| {
            let cover = p >> 24;
            let channel = |shift: u32| ((p >> shift & 255) * cover + 127) / 255 << shift;
            cover << 24 | channel(16) | channel(8) | channel(0)
        }).collect();
        let (mut layers, mut labels) = (Vec::new(), Vec::new());
        let mut disc = sprite.disc.clone();
        loop {
            layers.push(Layer::new(&pixels, width, height, true));
            if let Some(disc) = &mut disc {
                labels.push(Label { left: disc.left, top: disc.top, wide: disc.width, spots: disc.spots.clone() });
                *disc = disc.half();
            }
            if width.min(height) < 32 {
                break;
            }
            let (wide, tall) = (width / 2, height / 2);
            pixels = (0..wide * tall).map(|i| {
                let at = i / wide * 2 * width + i % wide * 2;
                let four = [pixels[at], pixels[at + 1], pixels[at + width], pixels[at + width + 1]];
                let channel = |shift: u32| (four.iter().map(|p| p >> shift & 255).sum::<u32>() + 2) / 4 << shift;
                channel(24) | channel(16) | channel(8) | channel(0)
            }).collect();
            (width, height) = (wide, tall);
        }
        let label = (0..256 * 32).map(|i| label(i >> 5, i & 31)).collect();
        Held { sprite, layers, labels, label }
    }
}

// ラベルの模様。回っているのが分かるように、片側に印刷を寄せる
fn label(angle: usize, radius: usize) -> u32 {
    const ORANGE: u32 = 0xFF_6A_1C;
    const CREAM: u32 = 0xFF_F2_D8;
    const INK: u32 = 0x34_2A_24;
    let r = radius as f32 / 31.0;
    let inside = |from: usize, to: usize, near: f32, far: f32| (from..to).contains(&angle) && r > near && r < far;
    if r > 0.93 || inside(8, 72, 0.34, 0.80) {
        CREAM
    } else if inside(104, 150, 0.56, 0.64) || inside(110, 140, 0.70, 0.76) || inside(150, 176, 0.40, 0.48) {
        INK
    } else if inside(196, 222, 0.50, 0.72) {
        0x80_14_0C
    } else {
        ORANGE
    }
}

// 色に割合を掛ける。透け具合はそのまま
fn paint(p: u32, f: u32) -> u32 {
    let channel = |shift: u32| ((p >> shift & 255) * (f >> shift & 255) >> 8) << shift;
    p & 0xFF00_0000 | channel(16) | channel(8) | channel(0)
}
