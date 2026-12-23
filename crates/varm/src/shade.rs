// 床に落ちる影。体を太い線（Limb）の集まりとみなし、光の向きに床へ写して、床の四角に貼る暗さの絵にする
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::cbrt;
use crate::math::{Camera, Vec3, v3};
use crate::render::Renderer;
use crate::sight::{DEPTH, NEAR, first};
use crate::simd::Cpu;

pub const SIDE: usize = 64; // 絵の一辺

// 両端の太さの違う線
#[derive(Clone, Copy)]
pub struct Limb {
    pub from: Vec3,
    pub to: Vec3,
    pub thick: (f32, f32), // from と to での半径
}

pub struct Shade {
    pub corner: Vec3, // 床の四角の角と、2 つの辺
    pub s: Vec3,
    pub t: Vec3,
    pub keep: Aligned, // SIDE 四方。残る光の 3 乗根（255 で影なし）を、赤、緑、青に同じだけ入れたもの。ふちは影がない
}

impl Shade {
    // dir は強い光の来る向き。sunny なら日の光で、影はくっきりする
    pub fn new(limbs: &[Limb], floor: f32, dir: Vec3, sunny: bool) -> Shade {
        // 強い光と、まわりからの柔らかい光を遮る割合。日なたでは、日の光がほとんどを占める。
        // 日陰では、足元のまわりに柔らかく濃い影を置いて、床に立っているように見せる
        let (hard, soft) = if sunny { (0.72, 0.50) } else { (0.60, 0.92) };
        let (edge, spread) = if sunny { (0.035, 0.035) } else { (0.02, 0.13) }; // 影のふちのぼけと、床から 1 m 高くなるごとに増える分
        // 低い光では、影が伸びすぎないようにする
        let dir = v3(dir.x, dir.y.max(0.55), dir.z).unit();
        let flat = v3(dir.x, 0.0, dir.z);
        let along = if flat.length() < 0.05 { v3(0.0, 0.0, 1.0) } else { flat.unit() };
        let side = v3(along.z, 0.0, -along.x);
        // 光に垂直な面の上で計れば、太さはそのまま半径になる
        let up = dir.cross(side);
        let lean = along.dot(up);
        let lines = limbs.iter().map(|limb| {
            let end = |p: Vec3, thick: f32| {
                let high = (p.y - floor).max(0.0);
                End { x: p.dot(side), y: (p.dot(up) - floor * up.y) / lean, thick, blur: edge + high * spread, low: (1.0 - high * 1.7).max(0.0) }
            };
            (end(limb.from, limb.thick.0), end(limb.to, limb.thick.1))
        });
        const AROUND: f32 = 0.14; // 柔らかい光の影が広がる幅
        let (mut left, mut right, mut top, mut bottom) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for end in lines.clone().flat_map(|(a, b)| [a, b]) {
            let reach = end.thick + end.blur.max(AROUND);
            let tall = reach / lean.abs();
            (left, right, top, bottom) = (left.min(end.x - reach), right.max(end.x + reach), top.min(end.y - tall), bottom.max(end.y + tall));
        }
        // ふちの 1 点ずつには、影が掛からないようにする
        let (wide, tall) = ((right - left) / (SIDE - 4) as f32, (bottom - top) / (SIDE - 4) as f32);
        let (left, top) = (left - wide * 2.0, top - tall * 2.0);
        let mut shade = Shade { corner: side * left + along * top + v3(0.0, floor, 0.0), s: side * (wide * SIDE as f32), t: along * (tall * SIDE as f32), keep: Aligned::default() };
        shade.keep.resize(SIDE * SIDE);
        let mut clear = [[1.0f32; SIDE * 2]; SIDE]; // 行ごとに、強い光と柔らかい光の残り
        let cpu = Cpu::detect();
        for (a, b) in lines {
            cpu.run(Cover { a, b, corner: (left, top), step: (wide, tall), lean: lean.abs(), clear: &mut clear, around: AROUND });
        }
        cpu.run(Settle { clear: &clear, hard, soft, keep: &mut shade.keep });
        shade
    }
}

// 光に垂直な面に写した、線の端
#[derive(Clone, Copy)]
struct End {
    x: f32,
    y: f32, // 床の上での長さ。光に垂直な面では lean 倍
    thick: f32,
    blur: f32, // 影のふちのぼけ。床から高いほど広い
    low: f32,  // 床に近いほど 1
}

// 線 1 本の分の影を重ねる
struct Cover<'a> {
    a: End,
    b: End,
    corner: (f32, f32),
    step: (f32, f32),
    lean: f32,
    clear: &'a mut [[f32; SIDE * 2]; SIDE],
    around: f32,
}

impl Job for Cover<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Cover { a, b, corner, step, lean, clear, around } = self;
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        let reach = (a.thick + a.blur.max(around)).max(b.thick + b.blur.max(around));
        let range = |low: f32, high: f32, corner: f32, step: f32| (((low - corner) / step).max(0.0) as usize, (((high - corner) / step).max(0.0) as usize + 1).min(SIDE));
        let (left, right) = range(a.x.min(b.x) - reach, a.x.max(b.x) + reach, corner.0, step.0);
        let (top, bottom) = range(a.y.min(b.y) - reach / lean, a.y.max(b.y) + reach / lean, corner.1, step.1);
        let (dx, dy) = (b.x - a.x, (b.y - a.y) * lean);
        let long = 1.0 / (dx * dx + dy * dy).max(1e-6);
        let ramp = L::mulf(L::setf([0.5, 1.5, 2.5, 3.5]), all(step.0));
        for (y, row) in clear.iter_mut().enumerate().take(bottom).skip(top) {
            let py = (corner.1 + (y as f32 + 0.5) * step.1 - a.y) * lean;
            for x in (left & !3..right).step_by(4) {
                let px = L::addf(all(corner.0 + x as f32 * step.0 - a.x), ramp);
                let t = L::minf(L::maxf(L::mulf(L::addf(L::mulf(px, all(dx)), all(py * dy)), all(long)), zero), one);
                let (ex, ey) = (L::subf(px, L::mulf(t, all(dx))), L::subf(all(py), L::mulf(t, all(dy))));
                let far = L::sqrtf(L::addf(L::mulf(ex, ex), L::mulf(ey, ey)));
                let between = |a: f32, b: f32| L::addf(all(a), L::mulf(t, all(b - a)));
                let (thick, blur) = (between(a.thick, b.thick), between(a.blur, b.blur));
                let soften = |v: L::V| {
                    let v = L::minf(L::maxf(v, zero), one);
                    L::mulf(L::mulf(v, v), L::subf(all(3.0), L::addf(v, v)))
                };
                let gap = L::subf(thick, far);
                let hard = soften(L::divf(L::addf(gap, blur), L::addf(blur, blur)));
                let soft = L::mulf(soften(L::mulf(L::addf(gap, all(around)), all(0.5 / around))), between(a.low, b.low));
                for (k, dark) in [(0, hard), (SIDE, soft)] {
                    unsafe {
                        let at = row[k + x..][..4].as_mut_ptr().cast::<u8>();
                        L::store(at, L::mulf(L::load(at), L::subf(one, dark)));
                    }
                }
            }
        }
    }
}

// 残る光を、8 ビットに詰める
struct Settle<'a> {
    clear: &'a [[f32; SIDE * 2]; SIDE],
    hard: f32,
    soft: f32,
    keep: &'a mut [u32],
}

impl Job for Settle<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Settle { clear, hard, soft, keep } = self;
        let all = L::allf;
        for (row, out) in clear.iter().zip(keep.chunks_exact_mut(SIDE)) {
            for x in (0..SIDE).step_by(4) {
                let left = |k: usize, part: f32| unsafe { L::addf(all(1.0 - part), L::mulf(L::load(row[k + x..][..4].as_ptr().cast()), all(part))) };
                let v = L::whole(L::addf(cbrt::<L>(L::mulf(left(0, hard), left(SIDE, soft)), 255.0), all(0.5)));
                let v = L::or(L::or(v, L::shl32::<8>(v)), L::or(L::shl32::<16>(v), L::all32(!0 << 24)));
                unsafe { L::store(out[x..][..4].as_mut_ptr().cast(), v) };
            }
        }
    }
}

// 影の絵を、床に掛ける
struct Lay<'a> {
    keep: &'a [u32],
    pixels: &'a mut [u32],
    stride: usize,
    depth: &'a [u32], // 1 行 across 個
    across: usize,
    width: usize,
    rows: (usize, usize),
    // 画面の上で直線的に変わる、1/z（奥行きの表と同じ尺度）と、絵の上の位置（点の数）/z: (横, 縦, 左上の画素)
    w: (f32, f32, f32),
    u: (f32, f32, f32),
    v: (f32, f32, f32),
}

impl Job for Lay<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Lay { keep, pixels, stride, depth, across: wide, width, rows, w, u, v } = self;
        assert!(keep.len() == SIDE * SIDE && width % 4 == 0 && width <= stride && width <= wide && rows.0 < rows.1);
        assert!(pixels.len() >= (rows.1 - 1) * stride + width && depth.len() >= rows.1 * wide);
        let all = L::allf;
        let (zero, order) = (L::zero(), L::order());
        let (limit, across) = (L::all32((SIDE as i32 - 2) << 16 | (SIDE as i32 - 2)), L::all32((SIDE as i32) << 16 | 1));
        let ramp = L::setf([0.0, 1.0, 2.0, 3.0]);
        for y in rows.0..rows.1 {
            let row = |l: (f32, f32, f32)| l.2 + l.1 * y as f32;
            let (w0, u0, v0) = (row(w), row(u), row(v));
            // 絵の上の位置が 0〜SIDE に入る所だけを調べる。u - 0 * w >= 0 のような、x の一次の条件になる
            let (mut from, mut to) = (0.0f32, width as f32);
            for (at, step) in [(w0 - 1.0, w.0), (u0, u.0), (w0 * SIDE as f32 / DEPTH - u0, w.0 * SIDE as f32 / DEPTH - u.0), (v0, v.0), (w0 * SIDE as f32 / DEPTH - v0, w.0 * SIDE as f32 / DEPTH - v.0)] {
                let cross = -at / step;
                if step > 1e-12 { from = from.max(cross) } else if step < -1e-12 { to = to.min(cross) } else if at < 0.0 { to = -1.0 }
            }
            if to <= from {
                continue;
            }
            for x in (from as usize & !3..(to as usize + 1).min(width)).step_by(4) {
                let at = |l: (f32, f32, f32), start: f32| L::addf(all(start + l.0 * x as f32), L::mulf(all(l.0), ramp));
                let near = at(w, w0);
                unsafe {
                    let wall = L::small(L::load_a(depth.as_ptr().add(y * wide + x).cast()));
                    // 床と同じ奥行きの所だけに落とす
                    let seen = L::and(L::moref(L::mulf(near, all(1.012)), wall), L::moref(wall, L::mulf(near, all(0.97))));
                    if L::signs(seen) == 0 {
                        continue;
                    }
                    let z = L::divf(all(DEPTH * 128.0), near);
                    let spot = |l: (f32, f32, f32), start: f32| L::whole(L::minf(L::maxf(L::subf(L::mulf(at(l, start), z), all(64.0)), zero), all((SIDE - 1) as f32 * 128.0 - 1.0)));
                    let at = L::or(spot(u, u0), L::shl32::<16>(spot(v, v0)));
                    let keep = L::four(keep.as_ptr(), keep.as_ptr().add(SIDE), at, limit, across, order, None);
                    // 一番上の 8 ビット（つやの強さか、奥行きの番号）は変えない
                    let keep = L::or(L::or(keep, L::xor(seen, L::all32(!0))), L::all32(!0 << 24));
                    let to = pixels.as_mut_ptr().add(y * stride + x).cast();
                    let old = L::load_a(to);
                    let times = |old: L::V, keep: L::V| L::shr16::<8>(L::high16(old, keep));
                    L::store_a(to, L::pack16(times(L::low8(old, old), L::low8(keep, keep)), times(L::up8(old, old), L::up8(keep, keep))));
                }
            }
        }
    }
}

impl Renderer {
    pub fn shade(&mut self, camera: &Camera, shade: &Shade) {
        // 四角を手前の面で切ってから、画面に写す
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(s, t)| {
            let p = shade.corner + shade.s * s + shade.t * t - camera.eye;
            v3(p.dot(camera.right), p.dot(camera.up), p.dot(camera.forward))
        });
        let (pitch, middle, center) = (self.pitch(), self.width as f32 * 0.5, self.height as f32 * 0.5);
        let (mut left, mut right, mut top, mut bottom) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            let mut add = |p: Vec3| {
                let (x, y) = (middle + p.x / p.z / pitch, center - p.y / p.z / pitch);
                (left, right, top, bottom) = (left.min(x), right.max(x), top.min(y), bottom.max(y));
            };
            if a.z >= NEAR {
                add(a);
            }
            if (a.z >= NEAR) != (b.z >= NEAR) {
                add(a + (b - a) * ((NEAR - a.z) / (b.z - a.z)));
            }
        }
        let rows = (first(top, self.height), first(bottom, self.height));
        let away = camera.eye.y - shade.corner.y;
        if rows.0 >= rows.1 || left >= self.width as f32 || right <= 0.0 || away < 1e-3 {
            return;
        }
        // 画素 (x, y) の先の床の点は eye + ray / w。w と、その上の位置 × w は x, y の一次式
        let along = |axis: Vec3| {
            let (x, y) = (axis.dot(camera.right) * pitch, -axis.dot(camera.up) * pitch);
            (x, y, axis.dot(camera.forward) + x * (0.5 - middle) + y * (0.5 - center))
        };
        let n = along(v3(0.0, -1.0 / away, 0.0));
        let offset = camera.eye - shade.corner;
        let mapped = |axis: Vec3| {
            let axis = axis * (SIDE as f32 / axis.dot(axis));
            let (l, k) = (along(axis), axis.dot(offset));
            (l.0 + n.0 * k, l.1 + n.1 * k, l.2 + n.2 * k)
        };
        let (u, v) = (mapped(shade.s), mapped(shade.t));
        let (cpu, stride) = (self.cpu, self.stride());
        (rows.0..rows.1).for_each(|y| self.sight.sound(cpu, y));
        let w = (n.0 * DEPTH, n.1 * DEPTH, n.2 * DEPTH);
        cpu.run(Lay { keep: &shade.keep, pixels: &mut self.pixels, stride, depth: &self.sight.depth, across: self.sight.across(), width: self.width, rows, w, u, v });
    }
}
