// 焼いた光。面を 2m 四方のまとまりに分け、光がなだらかなまとまりほど点を粗く並べる
use crate::lanes::Lanes;
use crate::scene::{Face, Scene};

pub const CELLS: usize = 16; // 一番細かいまとまりの、1m あたりの点の間隔の数
pub const BLOCK: usize = 32; // まとまりの一辺（間隔の数）
pub const SHIFTS: u32 = 5; // 一番粗いまとまりは、点の間隔が 1 << SHIFTS 倍

// 3 方向 × RGB。1/65536 刻みで、256 まで
pub type Light = [i32; 9];

// 長さ（m）を、点の間隔の数にする
pub fn cells(length: f32) -> usize {
    (libm::ceilf(length * CELLS as f32 - 1e-3) as usize).max(1)
}

// 点の間隔 1 << shift のまとまりに並ぶ点の数。at はまとまりの番号
pub fn points(cells: usize, at: usize, shift: u32) -> usize {
    (cells - at * BLOCK).min(BLOCK).div_ceil(1 << shift) + 1
}

// 面の上の点（間隔の番号）に当たる光
pub fn light(scene: &Scene, face: &Face, x: usize, y: usize) -> Light {
    let (wide, tall) = (cells(face.width), cells(face.height));
    let (x, y) = (x.min(wide), y.min(tall));
    let (column, row) = (x.min(wide - 1) / BLOCK, y.min(tall - 1) / BLOCK);
    let block = scene.blocks[face.light + row * wide.div_ceil(BLOCK) + column];
    let shift = block & 7;
    let count = points(wide, column, shift);
    let (x, y) = (x - column * BLOCK, y - row * BLOCK);
    let first = (block >> 3) as usize + (y >> shift) * count + (x >> shift);
    // 重みは 1/32 刻み
    let part = |v: usize| ((v & ((1 << shift) - 1)) << (5 - shift)) as i64;
    let (fx, fy) = (part(x), part(y));
    let mut sum = [0i64; 9];
    for (at, weight) in [(0, (32 - fx) * (32 - fy)), (1, fx * (32 - fy)), (count, (32 - fx) * fy), (count + 1, fx * fy)] {
        if weight > 0 {
            for (sum, color) in sum.chunks_exact_mut(3).zip(&scene.points[(first + at) * 3..][..3]) {
                // light::expand と同じ値の 2^24 倍
                let place = color >> 27;
                sum[0] += (((color >> 18 & 511) as i64) << place) * weight;
                sum[1] += (((color >> 9 & 511) as i64) << place) * weight;
                sum[2] += (((color & 511) as i64) << place) * weight;
            }
        }
    }
    sum.map(|v| (v >> 18).min(1 << 24) as i32)
}

// 横に skip 個おきに並ぶ点の光を、まとめて求める。start は 0 番の点の番号に skip を足したもの（0 番だけは、面の外に出てもよい）。
// 3 方向それぞれの (赤, 緑, 青, 0) を out に並べる
#[inline(always)]
pub(crate) fn row<L: Lanes>(scene: &Scene, face: &Face, start: usize, skip: usize, y: usize, out: &mut [[f32; 12]]) {
    let (wide, tall) = (cells(face.width), cells(face.height));
    let y = y.min(tall);
    let row = y.min(tall - 1) / BLOCK;
    let y = y - row * BLOCK;
    let columns = wide.div_ceil(BLOCK);
    let blocks = &scene.blocks[face.light + row * columns..][..columns];
    let (mask, place) = (L::set32([511 << 18, 511 << 9, 511, 0]), L::setf([1.0 / 262144.0, 1.0 / 512.0, 1.0, 0.0]));
    // light::expand した値の weight 倍
    let color = |c: u32, weight: f32| {
        let unit = f32::from_bits(((c >> 27) + 127 - 24) << 23) * weight;
        L::mulf(L::small(L::and(L::all32(c as i32), mask)), L::mulf(place, L::allf(unit)))
    };
    let cell = |i: usize| (start + i * skip).saturating_sub(skip).min(wide);
    let part = |v: usize, shift: u32| ((v & ((1 << shift) - 1)) << (5 - shift)) as f32 / 32.0;
    let mut raw = [[0.0f32; 12]; BLOCK + 2]; // まとまりの中の点を、縦だけ混ぜたもの
    let mut i = 0;
    while i < out.len() {
        let column = cell(i).min(wide - 1) / BLOCK;
        let (block, left) = (blocks[column], column * BLOCK);
        let shift = block & 7;
        let count = points(wide, column, shift);
        // まとまりの右端の点までは、このまとまりから求める
        let end = (i..out.len()).find(|i| cell(*i).min(wide - 1) / BLOCK != column).unwrap_or(out.len());
        let (from, to) = ((cell(i) - left) >> shift, (((cell(end - 1) - left) >> shift) + 1).min(count - 1));
        let fy = part(y, shift);
        let above = &scene.points[((block >> 3) as usize + (y >> shift) * count) * 3..][..count * 3];
        let below = if fy > 0.0 { &scene.points[((block >> 3) as usize + ((y >> shift) + 1) * count) * 3..][..count * 3] } else { above };
        for k in from..=to {
            for way in 0..3 {
                let mut v = color(above[k * 3 + way], 1.0 - fy);
                if fy > 0.0 {
                    v = L::addf(v, color(below[k * 3 + way], fy));
                }
                unsafe { L::store(raw[k][way * 4..][..4].as_mut_ptr().cast(), v) };
            }
        }
        for (i, out) in (i..end).zip(&mut out[i..end]) {
            let x = cell(i) - left;
            let fx = part(x, shift);
            let (a, b) = (&raw[x >> shift], &raw[(x >> shift) + 1]);
            for way in 0..3 {
                unsafe {
                    let mut v = L::load(a[way * 4..][..4].as_ptr().cast());
                    if fx > 0.0 {
                        v = L::addf(v, L::mulf(L::subf(L::load(b[way * 4..][..4].as_ptr().cast()), v), L::allf(fx)));
                    }
                    L::store(out[way * 4..][..4].as_mut_ptr().cast(), v);
                }
            }
        }
        i = end;
    }
}
