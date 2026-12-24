// にじみと霞。どちらも光を足すもので、仕上げ（post::Tone）の途中の暗さ t を、t (1 + rise - bend t) に変えることで表す。
// この 2 つの数を post::CELL 画素四方の升ごとに求めておけば、画素ごとには何度かの掛け算だけで足せる。
// 霞の量は奥行きで決まるので、奥行きの違う物が並ぶ所だけは、一番手前と一番奥の 2 通りを求め、画素の奥行きの番号（air::code）に合わせて間を取る
use crate::air::Mist;
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::{MAX, cbrt};
use crate::post::{SHARE, dim};
use alloc::vec::Vec;

const SEEN: f32 = 1.0 / 256.0; // 奥行きによる霞の差で、t がこれより変わらなければ、升の値を直線でつなぐだけで済ませる
// 光を足した後の t は、直線では表せない。升とまわりの升の、一番暗い明るさの DARK 倍と、一番明るい明るさの BRIGHT 倍で合うようにすれば、間もよく合う
const DARK: f32 = 0.6;
const BRIGHT: f32 = 0.9;

// となり合う 4 つの升の真ん中（左上、右上、左下、右下）を角とする四角の、奥行きで変わる霞
#[derive(Clone, Copy)]
#[repr(C, align(16))]
pub(crate) struct Quad {
    pub near: [[i16; 8]; 4], // 角ごとの、一番手前での rise（青、緑、赤、-）と bend
    pub more: [[i16; 8]; 4], // 一番奥との差
    pub low: u8, // 一番手前の番号
    pub far: u8, // 一番奥の番号。low と同じなら、奥行きで変わらない
    pub curve: i16, // 間の曲がり方。手前から奥までを 0〜1 とする位置 u での割合が u + curve (u^2 - u)
}

#[derive(Default)]
struct Halo {
    size: (usize, usize),
    cells: Aligned, // f32 で 4 つずつ
}

#[derive(Default)]
pub(crate) struct Glows {
    size: (usize, usize), // 升の数
    bare: Aligned,        // 霞を足す前の、升の明るさ（f32 で 青、緑、赤、-）
    halos: Vec<Halo>,     // 升の明るさを、半分ずつ縮めてぼかしたもの
    pub cells: Aligned,   // 升ごとの rise（青、緑、赤、-）と bend。16 ビットで 32768 が 1
    pub places: Vec<u16>, // 四角ごとの、quads の番号 + 1。0 なら、cells を直線でつなぐ。横と縦に、升の数 + 1 個
    pub quads: Vec<Quad>,
}

impl Glows {
    pub fn resize(&mut self, size: (usize, usize)) {
        self.size = size;
        self.bare.resize(size.0 * size.1 * 4);
        self.cells.resize(size.0 * size.1 * 4);
        self.places.clear();
        self.places.resize((size.0 + 1) * (size.1 + 1), 0);
        self.quads.clear();
        self.halos.clear();
        let mut size = size;
        while self.halos.len() < SHARE.len() - 1 && size.0 > 2 && size.1 > 2 {
            size = (size.0.div_ceil(2), size.1.div_ceil(2));
            let mut cells = Aligned::default();
            cells.resize(size.0 * size.1 * 4);
            self.halos.push(Halo { size, cells });
        }
    }

    // 何も足さない
    pub fn clear(&mut self) {
        self.cells.fill(0);
        self.places.fill(0);
    }
}

pub(crate) struct Bleed<'a> {
    pub glows: &'a mut Glows,
    pub light: &'a [u32], // 升の明るさ。霞を足した後のもの
    pub haze: Option<(&'a Mist, &'a [u32])>, // 升の真ん中での、足す光と残る割合
    pub cells: (f32, f32), // 画面の大きさが、升いくつ分か
    pub corner: f32,
    pub bloom: f32, // 元の光に対する、にじみの割合
    pub scale: [f32; 3],
}

impl Job for Bleed<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Bleed { glows: Glows { size, bare, halos, cells, places, quads }, light, haze, cells: (wide, tall), corner, bloom, scale } = self;
        let (size, all) = (*size, L::allf);
        let read = |cells: &[u32], i: usize| unsafe { L::load(cells[i * 4..][..4].as_ptr().cast()) };
        // 明るさを半分ずつ縮めてから、広げながら足していく
        for i in 0..halos.len() {
            let (done, rest) = halos.split_at_mut(i);
            let (from, (wide, tall)) = done.last().map_or((light, size), |halo| (&halo.cells[..], halo.size));
            let (to, (width, _)) = (&mut rest[0].cells, rest[0].size);
            for (k, cell) in to.chunks_exact_mut(4).enumerate() {
                let (x, y) = (k % width * 2, k / width * 2);
                let (right, low) = ((x + 1).min(wide - 1), (y + 1).min(tall - 1));
                let sum = L::addf(L::addf(read(from, y * wide + x), read(from, y * wide + right)), L::addf(read(from, low * wide + x), read(from, low * wide + right)));
                unsafe { L::store(cell.as_mut_ptr().cast(), L::mulf(sum, all(0.25))) };
            }
        }
        // 縦横 2 倍に広げたときの (x, y) の値
        let spread = |cells: &[u32], (width, height): (usize, usize), x: usize, y: usize| {
            let near = |v: usize, size: usize| (v / 2, if v % 2 == 0 { (v / 2).saturating_sub(1) } else { (v / 2 + 1).min(size - 1) });
            let ((x0, x1), (y0, y1)) = (near(x, width), near(y, height));
            let row = |y: usize| L::addf(L::mulf(read(cells, y * width + x0), all(0.75)), L::mulf(read(cells, y * width + x1), all(0.25)));
            L::addf(L::mulf(row(y0), all(0.75)), L::mulf(row(y1), all(0.25)))
        };
        let count = halos.len();
        for i in (0..count).rev() {
            let (fine, rough) = halos.split_at_mut(i + 1);
            let Halo { size, cells } = &mut fine[i];
            let width = size.0;
            // 段が足りなければ、一番粗いものに寄せる
            let share = if i + 1 == count { SHARE[i + 1..].iter().sum() } else { SHARE[i + 1] };
            for (k, cell) in cells.chunks_exact_mut(4).enumerate() {
                let mut v = L::mulf(read(cell, 0), all(share));
                if let Some(rough) = rough.first() {
                    v = L::addf(v, spread(&rough.cells, rough.size, k % width, k / width));
                }
                unsafe { L::store(cell.as_mut_ptr().cast(), v) };
            }
        }

        // 霞を足す前の、升の明るさ
        let last = |v: L::V| {
            let v = L::up32s(v, v);
            L::up64(v, v)
        };
        for (k, bare) in bare.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let own = haze.map_or(read(light, k), |(_, haze)| L::divf(L::subf(read(light, k), read(haze, k)), last(read(haze, k))));
            unsafe { L::store(bare.as_mut_ptr().cast(), L::maxf(L::mulf(own, all(1.0 / MAX)), all(1e-5))) };
        }
        let scale = L::setf([scale[0], scale[1], scale[2], 1.0]);
        quads.clear();
        if let Some((mist, _)) = haze {
            divide::<L>(mist, bare, scale, size, places, quads);
        } else {
            places.fill(0);
        }

        let (one, zero) = (all(1.0), L::zero());
        for (k, cell) in cells.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (k % size.0, k / size.0);
            let ((left, right), (up, down)) = ((x.saturating_sub(1), (x + 1).min(size.0 - 1)), (y.saturating_sub(1), (y + 1).min(size.1 - 1)));
            // 一番細かい段は、まわりの升と混ぜて、升の形が見えないようにする
            let row = |y: usize| {
                let (sides, here) = (L::addf(read(light, y * size.0 + left), read(light, y * size.0 + right)), read(light, y * size.0 + x));
                L::addf(sides, L::addf(here, here))
            };
            let (ends, here) = (L::addf(row(up), row(down)), row(y));
            let own = L::mulf(L::addf(ends, L::addf(here, here)), all(SHARE[0] / 16.0));
            let glow = L::mulf(halos.first().map_or(own, |halo| L::addf(own, spread(&halo.cells, halo.size, x, y))), all(bloom / MAX));
            let around = [(left, y), (right, y), (x, up), (x, down)].map(|(x, y)| read(bare, y * size.0 + x));
            let low = around.iter().fold(read(bare, k), |low, v| L::minf(low, *v));
            let high = around.iter().fold(read(bare, k), |high, v| L::maxf(high, *v));
            // 画面の端では、足した光も一緒に暗くする
            let scale = L::mulf(scale, all(dim(corner, x, wide) * dim(corner, y, tall)));
            // 白く飛ぶ所では、光を足した後に残る割合が決まらないので、その手前で調べる
            let most = L::divf(all(0.9 * 0.9 * 0.9), L::mulf(scale, L::mulf(scale, scale)));
            let dark = |light: L::V| L::subf(one, L::mulf(cbrt::<L>(light, 1.0), scale));
            let ends = [L::minf(L::mulf(low, all(DARK)), most), L::minf(L::mulf(high, all(BRIGHT)), most)];
            let (deep, thin) = (dark(ends[0]), dark(ends[1]));
            let over = |v: L::V| L::over(L::maxf(v, all(0.02)));
            let (per_deep, per_thin, per_gap, per_rest) = (over(deep), over(thin), over(L::subf(deep, thin)), over(L::subf(one, deep)));
            // 霞が v（足す光と残る割合）の所の、rise と bend
            let fit = |v: L::V| {
                let (glow, stay) = (L::addf(glow, L::mulf(v, all(1.0 / MAX))), last(v));
                let left = |own: L::V| L::maxf(dark(L::addf(glow, L::mulf(own, stay))), zero);
                let (first, second) = (L::mulf(left(ends[0]), per_deep), L::mulf(left(ends[1]), per_thin));
                let bend = L::mulf(L::subf(second, first), per_gap);
                // 明るい方が白く飛ぶと、曲がり方が逆になり、暗い画素で値があふれて、赤や緑の点になる。代わりに、真っ黒な所と暗い方とで合わせる
                let wrong = L::moref(zero, bend);
                let bend = if L::signs(wrong) & 7 == 0 { bend } else { L::pick(wrong, L::maxf(L::mulf(L::subf(first, left(zero)), per_rest), zero), bend) };
                (L::subf(L::maxf(L::addf(first, L::mulf(bend, deep)), bend), one), bend)
            };
            let write = |out: *mut u8, (rise, bend): (L::V, L::V)| {
                let whole = |v: L::V| L::whole(L::minf(L::maxf(L::mulf(v, all(32768.0)), all(-32767.0)), all(32767.0)));
                unsafe { L::store_a(out, L::pack32(whole(rise), whole(bend))) };
            };
            // この升を角とする 4 つの四角。どれも奥行きごとに霞を求めるなら、升の値は使わない
            let corners = [0, 1, size.0 + 1, size.0 + 2].map(|i| places[y * (size.0 + 1) + x + i]);
            if corners.contains(&0) {
                write(cell.as_mut_ptr().cast(), fit(haze.map_or(L::setf([0.0, 0.0, 0.0, 1.0]), |(_, haze)| read(haze, k))));
            }

            let Some((mist, _)) = haze else { continue };
            for (i, place) in corners.into_iter().enumerate() {
                if place == 0 {
                    continue;
                }
                let quad = &mut quads[place as usize - 1];
                let near = fit(mist.at::<L>(x, y, quad.low));
                let corner = 3 - i;
                write(quad.near[corner].as_mut_ptr().cast(), near);
                if quad.far != quad.low {
                    let far = fit(mist.at::<L>(x, y, quad.far));
                    write(quad.more[corner].as_mut_ptr().cast(), (L::subf(far.0, near.0), L::subf(far.1, near.1)));
                }
                // 画面の端では、外の角も兼ねる
                let edges = ((x + i % 2) % size.0 == 0) as usize | (((y + i / 2) % size.1 == 0) as usize) << 1;
                for other in (1..4).filter(|other| other & !edges == 0) {
                    (quad.near[corner ^ other], quad.more[corner ^ other]) = (quad.near[corner], quad.more[corner]);
                }
            }
        }
    }
}

// 升の値を直線でつなぐだけでは霞が合わない四角を探し、間の曲がり方を決める
#[inline(always)]
fn divide<L: Lanes>(mist: &Mist, bare: &[u32], scale: L::V, (wide, tall): (usize, usize), places: &mut [u16], quads: &mut Vec<Quad>) {
    let all = L::allf;
    for (i, (range, place)) in mist.ranges.iter().zip(places).enumerate() {
        *place = 0;
        if range.high - range.low < 3 {
            continue;
        }
        let (x, y) = (i % (wide + 1), i / (wide + 1));
        let corner = |x: usize, y: usize| unsafe { L::load(bare[(y.min(tall - 1) * wide + x.min(wide - 1)) * 4..][..4].as_ptr().cast()) };
        let (left, up) = (x.saturating_sub(1), y.saturating_sub(1));
        // 霞の差が一番目立つ、暗い所で比べる
        let own = L::mulf(L::minf(L::minf(corner(left, up), corner(x, up)), L::minf(corner(left, y), corner(x, y))), all(DARK));
        let bright = |code: u8| {
            let v = mist.between::<L>(x, y, code);
            let last = L::up32s(v, v);
            L::mulf(cbrt::<L>(L::addf(L::mulf(own, L::up64(last, last)), L::mulf(v, all(1.0 / MAX))), 1.0), scale)
        };
        let differs = |a: L::V, b: L::V| L::signs(L::moref(L::maxf(L::subf(a, b), L::subf(b, a)), all(SEEN))) & 7 != 0;
        let (a, b) = (bright(range.low), bright(range.high));
        if !differs(a, b) {
            continue;
        }
        let (near, far) = (range.near, range.far);
        let (a, b) = (if near == range.low { a } else { bright(near) }, if far == range.high { b } else { bright(far) });
        let middle = near + (far - near) / 2;
        let mut quad = Quad { near: [[0; 8]; 4], more: [[0; 8]; 4], low: middle, far: middle, curve: 0 };
        if far > near + 1 && differs(a, b) {
            let sum = |v: L::V| L::getf(v)[..3].iter().sum::<f32>();
            let (a, m, b) = (sum(a), sum(bright(middle)), sum(b));
            let u = (middle - near) as f32 / (far - near) as f32;
            let curve = if (b - a).abs() > 1e-3 { ((m - a) / (b - a) - u) / (u * u - u) } else { 0.0 };
            // 1 より曲げると、途中で行き過ぎる
            (quad.low, quad.far, quad.curve) = (near, far, (curve.clamp(-1.0, 1.0) * 32767.0) as i16);
        }
        quads.push(quad);
        *place = quads.len() as u16;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Dice;
    use crate::simd::Cpu;

    // とても明るい所のとなりで値があふれて、暗い物が赤くなったことがある
    #[test]
    fn nothing_overflows_beside_bright_light() {
        let mut dice = Dice(4321);
        for cpu in Cpu::every() {
            for turn in 0..40 {
                let size = (16, 12);
                let mut glows = Glows::default();
                glows.resize(size);
                let mut light = Aligned::default();
                light.resize(size.0 * size.1 * 4);
                // 暗い画面の所々に、火のような、とても明るい所
                for value in light.iter_mut() {
                    let bright = if dice.part() < 0.2 { MAX } else { 0.3 };
                    *value = (dice.part() * dice.part() * bright).to_bits();
                }
                let scale = [0.7, 1.1, 1.7][turn % 3];
                cpu.run(Bleed { glows: &mut glows, light: &light, haze: None, cells: (16.0, 12.0), corner: 0.3, bloom: 0.1 / 0.9, scale: [scale; 3] });
                for (k, cell) in glows.cells.as_chunks::<4>().0.iter().enumerate() {
                    let part = |i: usize| (cell[i / 2] >> (i % 2 * 16)) as u16 as i16;
                    for color in 0..3 {
                        let (rise, bend) = (part(color), part(color + 4));
                        let times = |a: i16, b: i16| ((a as i32 * b as i32 + (1 << 14)) >> 15) as i16;
                        for i in 0..=64 {
                            // post::Film::four と同じ計算
                            let t = (i * 32767 / 64) as i16;
                            let part = rise as i32 - times(bend, t) as i32;
                            let sum = t as i32 + times(t, part as i16) as i32;
                            assert!(part == part as i16 as i32 && (-40..=32767).contains(&sum), "{cpu:?} {k} {color}: {t} {rise} {bend} {sum}");
                        }
                    }
                }
            }
        }
    }
}
