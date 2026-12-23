// マップの上に重ねる、動く物の描画。Renderer::draw の後に呼ぶ
use crate::air::{self, code};
use crate::lanes::{Job, Lanes};
use crate::light::{cbrt, pack};
use crate::math::{Camera, Vec3, v3};
use crate::motes::Mote;
use crate::muzzle;
use crate::puff::{self, Heap};
use crate::render::Renderer;
use crate::sight::{DEPTH, NEAR, SKY, first, stretches};
use alloc::vec::Vec;

// 描画で使い回す模様
pub(crate) struct Props {
    pub flare: Vec<u32>, // 銃口の火（muzzle::picture）
    pub puffs: Vec<u32>, // 煙の塊（puff::picture）
    pub heap: Heap,
}

pub const CLOUD: usize = 128;

impl Props {
    pub fn new() -> Props {
        let cloud = cloud();
        Props { puffs: puffs(&cloud), flare: flare(&cloud), heap: Heap::default() }
    }
}

// 煙の塊の絵。ふちは、煙のムラで崩す
pub fn puffs(cloud: &[u32]) -> Vec<u32> {
    puff::picture(|x, y| rough(cloud, x, y))
}

// 銃口の火の絵
pub fn flare(cloud: &[u32]) -> Vec<u32> {
    muzzle::picture(|x, y| rough(cloud, x, y))
}

// 煙の 2 つのムラを、0〜1 で
fn rough(cloud: &[u32], x: usize, y: usize) -> (f32, f32) {
    let spot = cloud[y * CLOUD + x];
    ((spot & 255) as f32 / 255.0, (spot >> 8 & 255) as f32 / 255.0)
}

// 青と緑に、別々のムラを入れる
pub fn cloud() -> Vec<u32> {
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
    (0..CLOUD * CLOUD).map(|i| noise(i % CLOUD, i / CLOUD, 0) | noise(i % CLOUD, i / CLOUD, 77) << 8).collect()
}

// 塗る範囲の画素と、その奥行き
pub(crate) struct Area<'a> {
    pixels: &'a mut [u32], // 1 行 stride 画素
    stride: usize,
    depth: &'a [u32], // 1 行 across 画素
    across: usize,
    width: usize,
    pub left: usize,
    pub right: usize,
    pub top: usize,
    pub bottom: usize,
}

impl Area<'_> {
    // 行ごとに、行の番号と、その行の画素と奥行きの始まりを渡す
    #[inline(always)]
    pub fn rows(&mut self, mut work: impl FnMut(usize, *mut u32, *const u32)) {
        assert!(self.width % 4 == 0 && self.right <= self.width && self.stride >= self.width);
        assert!(self.pixels.len() >= (self.bottom - 1) * self.stride + self.width && self.across >= self.width && self.depth.len() >= self.bottom * self.across);
        for y in self.top..self.bottom {
            unsafe { work(y, self.pixels.as_mut_ptr().add(y * self.stride), self.depth.as_ptr().add(y * self.across)) };
        }
    }

    // 左端から 4 画素ずつの番号。はみ出す所も、行の外には出ない
    #[inline(always)]
    pub fn columns(&self) -> impl Iterator<Item = usize> + Clone + use<> {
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

// 色を、明るさの part 倍（0〜1）にする
#[inline(always)]
fn lit<L: Lanes>(color: L::V, part: L::V) -> L::V {
    // cbrt は 0.2% まで大きめに出る。65535 倍にすると、ちょうど 1 の所で 16 ビットからあふれて、真っ黒になる
    scaled::<L>(color, L::whole(cbrt::<L>(part, 65400.0)))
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
                        L::glow(old, lit::<L>(high, part))
                    } else {
                        let (low, high) = wide::<L>(L::whole(L::mulf(part, all(256.0))));
                        L::mix(old, color, low, high)
                    });
                }
            }
        });
    }
}

// 画面の上の、雪か埃か電球の 1 粒
struct Speck {
    at: (f32, f32),
    size: f32,
    color: u32,
    cover: f32,
    light: bool,
    front: i32, // 奥行きの番号がこれより小さい画素には、粒の手前に人物か枝先がある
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
        for Speck { at: (x, y), size, color, cover, light, front } in specks {
            let (left, right) = (first(x - size, width) & !3, first(x + size, width));
            let (top, bottom) = (first(y - size, height), first(y + size, height));
            let (scale, color, front) = (1.0 / size, L::all32(*color as i32), L::all32(*front));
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
                        let part = L::without(part, L::more32(front, L::shr32::<24>(old)));
                        L::store_a(to, if *light {
                            L::glow(old, lit::<L>(high, part))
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
                    L::store_a(to, L::glow(L::load_a(to), lit::<L>(high, part)));
                }
            }
        });
    }
}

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
    pub(crate) fn area(&mut self, (left, right): (f32, f32), (top, bottom): (f32, f32)) -> Option<Area<'_>> {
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
        if size > 6.0 {
            self.veil([x - size, x + size, y - size, y + size], w * 1.05);
        }
        let (cpu, near, fade) = (self.cpu, w * DEPTH, 1.0 / (w * w * DEPTH * soft));
        let Some(area) = self.area((x - size, x + size), (y - size, y + size)) else { return };
        // 光は足すだけで、奥行きの番号は変えない
        let color = pack(color) | if light { 0 } else { code(1.0 / w) };
        cpu.run(Blot { area, at: (x, y), size, near: near + 0.3 / fade, fade, color, cover, light });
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
                // 空の画素の番号は SKY なので、それより遠い粒も SKY とみなす
                let front = (code((1.0 / w).min(air::SKY)) >> 24) as i32 - 1;
                specks.push(Speck { at: (x, y), size: size.max(LEAST), color, cover, light: mote.light, front });
            }
        }
        cpu.run(Specks { specks: &specks, width, height, stride, pixels: &mut self.pixels });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lanes::Aligned;
    use crate::simd::Cpu;

    struct Lit([f32; 4]);

    impl Job for Lit {
        type Out = [u32; 4];
        #[inline(always)]
        fn run<L: Lanes>(self) -> [u32; 4] {
            let mut out = [0; 4];
            let white = L::low8(L::zero(), L::all32(0xFF_FFFF));
            unsafe { L::store(out.as_mut_ptr().cast(), lit::<L>(white, L::setf(self.0))) };
            out
        }
    }

    // 粒の手前に人物が立っている画素には、粒を描かない
    #[test]
    fn specks_stay_behind_people() {
        let speck = |light| Speck { at: (4.0, 4.0), size: 3.0, color: 0x80_8080, cover: 1.0, light, front: (code(3.0) >> 24) as i32 - 1 };
        for cpu in Cpu::every() {
            for light in [false, true] {
                let mut pixels = Aligned::default();
                pixels.resize(8 * 8);
                pixels.chunks_exact_mut(8).for_each(|row| {
                    row[..4].fill(code(4.0));
                    row[4..].fill(code(2.0));
                });
                cpu.run(Specks { specks: &[speck(light)], width: 8, height: 8, stride: 8, pixels: &mut pixels });
                assert!(pixels[4 * 8 + 3] & 0xFF_FFFF != 0 && pixels[4 * 8 + 4] == code(2.0), "{cpu:?} {light}");
            }
        }
    }

    // 一番明るい所で値があふれて、黒い点になったことがある
    #[test]
    fn light_never_wraps_around() {
        for cpu in Cpu::every() {
            for i in 0..=5000 {
                let part = i as f32 / 5000.0;
                let parts = [part, 1.0 - part, part * 0.5, 1.0];
                for (pixel, part) in cpu.run(Lit(parts)).into_iter().zip(parts) {
                    let wish = libm::cbrtf(part) * 254.0;
                    for shift in [0, 8, 16] {
                        let value = (pixel >> shift & 255) as f32;
                        assert!((value - wish).abs() < 2.0, "{part}: {value} {wish}");
                    }
                }
            }
        }
    }
}
