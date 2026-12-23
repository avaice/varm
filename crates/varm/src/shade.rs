// 床や壁に落ちる影。残る光の割合の絵を、影の落ちる面の、見えている所に掛ける。
// 日の光を遮る影（sunlit）は人物の形から作る。ここでは、まわりからの柔らかい光を遮る影を、体を太い線（Limb）の集まりとみなして作る
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::cbrt;
use crate::math::{Camera, Vec3, v3};
use crate::render::Renderer;
use crate::sight::{Linear, NEAR, Span, first, stretches};
use crate::simd::Cpu;
use alloc::vec::Vec;

pub const SIDE: usize = 128; // 絵の一辺の上限
pub(crate) const CELL: usize = 8; // 影があるかを覚えておく升の一辺
const ROUND: usize = 48; // 柔らかい影の絵の一辺
const FAR: usize = 32; // 遠くの影の、絵の一辺

// 両端の太さの違う線
#[derive(Clone, Copy)]
pub struct Limb {
    pub from: Vec3,
    pub to: Vec3,
    pub thick: (f32, f32), // from と to での半径
}

#[derive(Default)]
pub struct Shade {
    pub faces: Vec<u16>, // 影の落ちる面
    // 点 p の影は、絵の上の ((p - corner) · across, (p - corner) · down) にある。絵の端が 0 と 1
    pub corner: Vec3,
    pub across: Vec3,
    pub down: Vec3,
    pub size: (usize, usize), // どちらも CELL の倍数で、SIDE まで
    pub keep: Aligned,        // 残る光の 3 乗根（255 で影なし）。赤、緑、青は模様と同じ並び。面の途中で切れない限り、ふちは影がない
    pub(crate) busy: [u16; SIDE / CELL], // 升の行ごとの、影のある升。左の升が下のビット
}

impl Shade {
    // dir は光の来る向き、power は影の濃さ（1 で一番濃い）、fine は近くの影か
    pub fn new(limbs: &[Limb], floor: f32, dir: Vec3, power: f32, faces: Vec<u16>, fine: bool) -> Shade {
        let round = if fine { ROUND } else { FAR };
        // 強い光と、まわりからの柔らかい光を遮る割合。足元のまわりに柔らかく濃い影を置いて、床に立っているように見せる
        let (hard, soft) = (0.60 * power, 0.92 * power);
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
                End { x: p.dot(side), y: (p.dot(up) - floor * up.y) / lean, thick, blur: 0.02 + high * 0.13, low: (1.0 - high * 1.7).max(0.0) }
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
        let (wide, tall) = ((right - left) / (round - 4) as f32, (bottom - top) / (round - 4) as f32);
        let (left, top) = (left - wide * 2.0, top - tall * 2.0);
        // 床から離れた面には、光の向きに沿って写す
        let down = up * (1.0 / lean);
        let mut shade = Shade {
            faces,
            corner: side * left + along * top + v3(0.0, floor, 0.0),
            across: side * (1.0 / (wide * round as f32)),
            down: down * (1.0 / (tall * round as f32)),
            size: (round, round),
            ..Shade::default()
        };
        shade.keep.resize(round * round);
        let mut clear = [[1.0f32; ROUND * 2]; ROUND]; // 行ごとに、強い光と柔らかい光の残り
        let cpu = Cpu::detect();
        for (a, b) in lines {
            cpu.run(Cover { a, b, corner: (left, top), step: (wide, tall), lean: lean.abs(), clear: &mut clear, round, around: AROUND });
        }
        cpu.run(Settle { clear: &clear, round, hard, soft, keep: &mut shade.keep, busy: &mut shade.busy });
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
    clear: &'a mut [[f32; ROUND * 2]; ROUND],
    round: usize,
    around: f32,
}

impl Job for Cover<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Cover { a, b, corner, step, lean, clear, round, around } = self;
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        let reach = (a.thick + a.blur.max(around)).max(b.thick + b.blur.max(around));
        let range = |low: f32, high: f32, corner: f32, step: f32| (((low - corner) / step).max(0.0) as usize, (((high - corner) / step).max(0.0) as usize + 1).min(round));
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
                for (k, dark) in [(0, hard), (ROUND, soft)] {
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
    clear: &'a [[f32; ROUND * 2]; ROUND],
    round: usize,
    hard: f32,
    soft: f32,
    keep: &'a mut [u32],
    busy: &'a mut [u16; SIDE / CELL],
}

impl Job for Settle<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Settle { clear, round, hard, soft, keep, busy } = self;
        let all = L::allf;
        for (y, (row, out)) in clear.iter().zip(keep.chunks_exact_mut(round)).enumerate() {
            for x in (0..round).step_by(4) {
                let left = |k: usize, part: f32| unsafe { L::addf(all(1.0 - part), L::mulf(L::load(row[k + x..][..4].as_ptr().cast()), all(part))) };
                let v = L::whole(L::addf(cbrt::<L>(L::mulf(left(0, hard), left(ROUND, soft)), 255.0), all(0.5)));
                let v = L::or(L::or(v, L::shl32::<8>(v)), L::or(L::shl32::<16>(v), L::all32(!0 << 24)));
                unsafe { L::store(out[x..][..4].as_mut_ptr().cast(), v) };
                busy[y / CELL] |= ((L::signs(L::same32(v, L::all32(!0))) != 15) as u16) << (x / CELL);
            }
        }
    }
}

// 影の絵を、面の見えている所に掛ける
struct Lay<'a> {
    keep: &'a [u32],
    size: (usize, usize),
    busy: &'a [u16; SIDE / CELL],
    pixels: &'a mut [u32],
    stride: usize,
    spans: &'a [Vec<Span>],
    face: usize,
    rows: (usize, usize),
    // 画面の上で直線的に変わる、1/z と、絵の上の位置（1/128 画素）/z
    w: Linear,
    u: Linear,
    v: Linear,
}

const FINE: f32 = 128.0; // Lanes::four に渡す位置の細かさ
const STEP: usize = 16; // 位置を割り算で求める間隔（画素）。間は直線とみなす

// 区間の両端の位置の差に掛ける割合（32768 が 1）。区間の長さ（4、8、12、16 画素）ごとの、4 画素それぞれの分と、次の 4 画素へ進む分
#[repr(align(16))]
struct Parts([[i16; 8]; 8]);
static PARTS: Parts = Parts({
    let mut parts = [[0; 8]; 8];
    let mut n = 0;
    while n < 4 {
        let mut i = 0;
        while i < 8 {
            parts[n][i] = (i as i32 / 2 * 8192 / (n as i32 + 1)) as i16;
            parts[n + 4][i] = if n == 0 { 0 } else { (32768 / (n as i32 + 1)) as i16 };
            i += 1;
        }
        n += 1;
    }
    parts
});

impl Job for Lay<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Lay { keep, size: (wide, tall), busy, pixels, stride, spans, face, rows, w, u, v } = self;
        assert!(wide % CELL == 0 && tall % CELL == 0 && wide <= SIDE && tall <= SIDE && wide > 0 && tall > 0 && keep.len() >= wide * tall);
        assert!(rows.0 < rows.1 && rows.1 <= spans.len() && pixels.len() + stride >= rows.1 * stride);
        let all = L::allf;
        let (zero, one, half, tiny, order) = (L::zero(), all(1.0), all(FINE * 0.5), all(1e-6), L::order());
        let (limit, across) = (L::all32((tall as i32 - 2) << 16 | (wide as i32 - 2)), L::all32((wide as i32) << 16 | 1));
        let last = (wide as f32 * FINE, tall as f32 * FINE);
        // 絵の点の真ん中を 0 とした位置の、上限
        let most = [wide, tall].map(|side| all((side - 1) as f32 * FINE - 1.0));
        let ends = L::setf([1.0, 2.0, 3.0, 4.0].map(|i| i * STEP as f32));
        let alpha = L::all32(!0 << 24);
        for y in rows.0..rows.1 {
            let ((w0, wx), (u0, ux), (v0, vx)) = (w.row(y), u.row(y), v.row(y));
            // 絵の中に入る所だけを調べる。u - 0 * w >= 0 のような、x の一次の条件が 4 つある
            let at = L::setf([u0, w0 * last.0 - u0, v0, w0 * last.1 - v0]);
            let step = L::setf([ux, wx * last.0 - ux, vx, wx * last.1 - vx]);
            let cross = L::divf(L::subf(zero, at), step);
            let (rises, falls) = (L::moref(step, all(1e-12)), L::moref(all(-1e-12), step));
            if L::signs(L::or(L::or(rises, falls), L::moref(at, zero))) != 15 {
                continue;
            }
            let from = L::getf(L::and(rises, cross)).into_iter().fold(0.0, f32::max);
            let to = L::getf(L::pick(falls, cross, all(stride as f32))).into_iter().fold(stride as f32, f32::min);
            if to <= from {
                continue;
            }
            let (left, right) = (from as usize, to as usize + 1);
            // 画素 x での、絵の上の位置。32 ビットの下の半分に横、上の半分に縦
            let place = |x: L::V| {
                let z = L::divf(one, L::maxf(L::addf(all(w0), L::mulf(x, all(wx))), tiny));
                let one = |at: f32, step: f32, most: L::V| L::whole(L::minf(L::maxf(L::subf(L::mulf(L::addf(all(at), L::mulf(x, all(step))), z), half), zero), most));
                L::or(one(u0, ux, most[0]), L::shl32::<16>(one(v0, vx, most[1])))
            };
            for (from, to, _) in stretches(&spans[y]).filter(|(_, _, other)| *other == face) {
                let (from, to) = (from.max(left), to.min(right).min(stride));
                if from >= to {
                    continue;
                }
                let end = to.next_multiple_of(4);
                let mut start = from & !3;
                let mut here = place(all(start as f32));
                while start < end {
                    // STEP 画素ごとの位置。最後は、区間の終わりで止める
                    let next = place(L::minf(L::addf(all(start as f32), ends), all(end as f32)));
                    let before = L::slide(here, next);
                    here = next;
                    // 通る升の範囲
                    let low = L::get32(L::shr16::<10>(L::min16(before, next)));
                    let high = L::get32(L::shr16::<10>(L::add16(L::max16(before, next), L::all16(FINE as i16))));
                    let (heads, tails) = (L::get32(before), L::get32(next));
                    for i in 0..4 {
                        let head = start + i * STEP;
                        if head >= end {
                            break;
                        }
                        // 通る升のどれにも影がなければ、読まない
                        let ((a, c), (b, d)) = ((low[i] & 15, low[i] as usize >> 16 & 15), (high[i] & 15, high[i] as usize >> 16 & 15));
                        let mut near = busy[c] | busy[d];
                        for row in c + 1..d {
                            near |= busy[row];
                        }
                        if near as u32 & ((2 << b) - (1 << a)) == 0 {
                            continue;
                        }
                        let stop = (head + STEP).min(end);
                        let n = (stop - head) / 4 - 1 & 3;
                        let part = |i: usize| unsafe { L::load_a(PARTS.0[i].as_ptr().cast()) };
                        let (head_at, gap) = (L::all32(heads[i] as i32), L::sub16(L::all32(tails[i] as i32), L::all32(heads[i] as i32)));
                        let mut at = L::add16(head_at, L::mulr16(gap, part(n)));
                        let step = L::mulr16(gap, part(n + 4));
                        for x in (head..stop).step_by(4) {
                            unsafe {
                                let mut keep = L::four(keep.as_ptr(), keep.as_ptr().add(wide), at, limit, across, order, None);
                                at = L::add16(at, step);
                                if x < from || x + 4 > to {
                                    // 区間の外の画素は変えない
                                    let place = L::add32(L::all32(x as i32), L::set32([0, 1, 2, 3]));
                                    keep = L::or(keep, L::or(L::more32(L::all32(from as i32), place), L::more32(place, L::all32(to as i32 - 1))));
                                }
                                // 一番上の 8 ビット（つやの強さか、奥行きの番号）は変えない
                                let keep = L::or(keep, alpha);
                                let to = pixels.as_mut_ptr().add(y * stride + x).cast();
                                let old = L::load_a(to);
                                let times = |old: L::V, keep: L::V| L::shr16::<8>(L::high16(old, keep));
                                L::store_a(to, L::pack16(times(L::low8(old, old), L::low8(keep, keep)), times(L::up8(old, old), L::up8(keep, keep))));
                            }
                        }
                    }
                    start += 4 * STEP;
                }
            }
        }
    }
}

impl Renderer {
    pub fn shade(&mut self, camera: &Camera, shade: &Shade) {
        let (pitch, middle, center) = (self.pitch(), self.width as f32 * 0.5, self.height as f32 * 0.5);
        // 画素 (x, y) の先の点は eye + ray / w。ray は x, y の一次式
        let along = |axis: Vec3| {
            let (x, y) = (axis.dot(camera.right) * pitch, -axis.dot(camera.up) * pitch);
            Linear { x, y, at: axis.dot(camera.forward) - x * middle - y * center }
        };
        let Shade { corner, across, down, size, .. } = *shade;
        let (cpu, stride) = (self.cpu, self.stride());
        for &face in shade.faces.iter().filter(|face| self.sight.shows(**face as usize)) {
            let face = face as usize;
            let Some(slab) = self.shapes.plane(face) else { continue };
            // 絵の四隅に当たる、面の上の点
            let (normal, distance) = slab;
            let turned = across.cross(down);
            let volume = turned.dot(normal);
            if volume.abs() < 1e-9 {
                continue;
            }
            let high = distance - normal.dot(corner);
            let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(a, b)| {
                let p = corner + (down.cross(normal) * a + normal.cross(across) * b + turned * high) * (1.0 / volume) - camera.eye;
                v3(p.dot(camera.right), p.dot(camera.up), p.dot(camera.forward))
            });
            // 四角を手前の面で切ってから、画面に写す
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
            if rows.0 >= rows.1 || left >= self.width as f32 || right <= 0.0 {
                continue;
            }
            let w = self.sight.setups[face].w;
            let mapped = |axis: Vec3, size: usize| {
                let axis = axis * (size as f32 * FINE);
                let (l, k) = (along(axis), axis.dot(camera.eye - corner));
                Linear { x: l.x + w.x * k, y: l.y + w.y * k, at: l.at + w.at * k }
            };
            let (u, v) = (mapped(across, size.0), mapped(down, size.1));
            cpu.run(Lay { keep: &shade.keep, size, busy: &shade.busy, pixels: &mut self.pixels, stride, spans: &self.sight.rows, face, rows, w, u, v });
        }
    }
}
