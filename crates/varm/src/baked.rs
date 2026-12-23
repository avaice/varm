// 焼いた光。面を 2m 四方のまとまりに分け、光がなだらかなまとまりほど点を粗く並べる
use crate::lanes::Lanes;
use crate::light::expand;
use crate::math::small;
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

// 面のまとまりの、横と縦の数
pub fn blocks(face: &Face) -> (usize, usize) {
    (cells(face.width).div_ceil(BLOCK), cells(face.height).div_ceil(BLOCK))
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

// 面の上の場所（点の間隔を 1 とする）の光に、面が自分で出す光を足したもの。3 方向それぞれの赤、緑、青
pub fn blend(scene: &Scene, face: &Face, x: f32, y: f32) -> [[f32; 3]; 3] {
    let own = scene.textures[face.texture].glow.as_ref().map_or(0.0, |glow| glow.at(face, x / CELLS as f32, y / CELLS as f32));
    let (wide, tall) = (cells(face.width), cells(face.height));
    let (x, y) = (x.clamp(0.0, wide as f32), y.clamp(0.0, tall as f32));
    let (column, row) = ((x as usize).min(wide - 1) / BLOCK, (y as usize).min(tall - 1) / BLOCK);
    let block = scene.blocks[face.light + row * wide.div_ceil(BLOCK) + column];
    let shift = block & 7;
    let (across, down) = (points(wide, column, shift), points(tall, row, shift));
    let place = |v: f32, at: usize, count: usize| {
        let v = (v - (at * BLOCK) as f32) / (1 << shift) as f32;
        let whole = (v as usize).min(count - 2);
        (whole, (v - whole as f32).min(1.0))
    };
    let ((x, fx), (y, fy)) = (place(x, column, across), place(y, row, down));
    let first = (block >> 3) as usize + y * across + x;
    let mut sum = [[own; 3]; 3];
    for (at, weight) in [(0, (1.0 - fx) * (1.0 - fy)), (1, fx * (1.0 - fy)), (across, (1.0 - fx) * fy), (across + 1, fx * fy)] {
        for (sum, color) in sum.iter_mut().zip(&scene.points[(first + at) * 3..][..3]) {
            sum.iter_mut().zip(expand(*color)).for_each(|(sum, part)| *sum += part * weight);
        }
    }
    sum
}

// blend の、3 方向の平均。(赤, 緑, 青, 0)。面の色に掛けると、見える色になる。wide と tall は、面の点の間隔の数（cells）
#[inline(always)]
pub(crate) fn mean<L: Lanes>(scene: &Scene, face: &Face, (wide, tall): (usize, usize), s: f32, t: f32) -> L::V {
    let all = L::allf;
    let (column, row) = ((s as usize).min(wide - 1) / BLOCK, (t as usize).min(tall - 1) / BLOCK);
    let block = scene.blocks[face.light + row * wide.div_ceil(BLOCK) + column];
    let shift = block & 7;
    let (across, down) = (points(wide, column, shift), points(tall, row, shift));
    let place = |v: f32, at: usize, count: usize| {
        let v = (v - small(at * BLOCK)) * f32::from_bits((127 - shift) << 23);
        let whole = (v as usize).min(count - 2);
        (whole, (v - small(whole)).min(1.0))
    };
    let ((x, u), (y, v)) = (place(s, column, across), place(t, row, down));
    let first = (block >> 3) as usize + y * across + x;
    let points = &scene.points[first * 3..(first + across + 2) * 3];
    let low = L::all32(511);
    let mut sum = [L::zero(); 3]; // 赤、緑、青の、3 方向ごとの和
    for (at, weight) in [(0, (1.0 - u) * (1.0 - v)), (1, u * (1.0 - v)), (across, (1.0 - u) * v), (across + 1, u * v)] {
        // 3 方向の色。最後の点でも、後ろへはみ出して読まない
        let color = unsafe { L::low64(L::load8(points[at * 3..][..2].as_ptr().cast()), L::all32(points[at * 3 + 2] as i32)) };
        // light::expand と同じ
        let scale = L::mulf(L::shl32::<23>(L::add32(L::shr32::<27>(color), L::all32(127 - 24))), all(weight));
        for (sum, part) in sum.iter_mut().zip([L::shr32::<18>(color), L::shr32::<9>(color), color]) {
            *sum = L::addf(*sum, L::mulf(L::small(L::and(part, low)), scale));
        }
    }
    // 3 方向（4 つ目は、3 つ目と同じ値）を足し合わせて、色を並べる
    let [red, green, blue] = sum;
    let (a, b) = (L::low32s(red, green), L::low32s(blue, L::zero()));
    let last = L::low64(L::up32s(red, green), L::up32s(blue, L::zero()));
    let light = L::mulf(L::addf(L::addf(L::low64(a, b), L::up64(a, b)), last), all(1.0 / 3.0));
    match &scene.textures[face.texture].glow {
        Some(glow) => {
            let own = glow.at(face, s / CELLS as f32, t / CELLS as f32);
            L::addf(light, L::setf([own, own, own, 0.0]))
        }
        None => light,
    }
}

// 1 つの点の光。3 方向それぞれの (赤, 緑, 青, 0)
#[derive(Clone, Copy)]
#[repr(C, align(16))]
pub(crate) struct Dot(pub [[f32; 4]; 3]);

const NEAR: usize = 4; // 点の行を取っておく、横に並ぶまとまりの数

// 取り出した点の行。となりの行を求めるときに、もう一度使う
pub(crate) struct Kept {
    marks: [[(usize, usize); 2]; NEAR], // まとまりごとに 2 行。scene.points の中の、始まりの点の番号と、点の数
    rows: [[[Dot; BLOCK + 1]; 2]; NEAR],
    mixed: [Dot; BLOCK + 1], // その 2 行を混ぜたもの
}

// 横に skip 個おきに並ぶ点の光を、まとめて求める。start は 0 番の点の番号に skip を足したもの（0 番だけは、面の外に出てもよい）
#[inline(always)]
pub(crate) fn row<L: Lanes>(scene: &Scene, face: &Face, start: usize, skip: usize, y: usize, kept: &mut Kept, out: &mut [Dot]) {
    let (wide, tall) = (cells(face.width), cells(face.height));
    let y = y.min(tall);
    let row = y.min(tall - 1) / BLOCK;
    let y = y - row * BLOCK;
    let columns = wide.div_ceil(BLOCK);
    let blocks = &scene.blocks[face.light + row * columns..][..columns];
    let (mask, place) = (L::set32([511 << 18, 511 << 9, 511, 0]), L::setf([1.0 / 262144.0, 1.0 / 512.0, 1.0, 0.0]));
    let cell = |i: usize| (start + i * skip).saturating_sub(skip).min(wide);
    let part = |v: usize, shift: u32| ((v & ((1 << shift) - 1)) << (5 - shift)) as f32 / 32.0;
    let first = cell(0).min(wide - 1) / BLOCK;
    let mut i = 0;
    while i < out.len() {
        let column = cell(i).min(wide - 1) / BLOCK;
        let (block, left) = (blocks[column], column * BLOCK);
        let shift = block & 7;
        let count = points(wide, column, shift);
        // まとまりの右端の点までは、このまとまりから求める
        let end = (i..out.len()).find(|i| cell(*i).min(wide - 1) / BLOCK != column).unwrap_or(out.len());
        let (from, to) = ((cell(i) - left) >> shift, (((cell(end - 1) - left) >> shift) + 1).min(count - 1));
        let (marks, rows) = (&mut kept.marks[(column - first) % NEAR], &mut kept.rows[(column - first) % NEAR]);
        let fy = part(y, shift);
        // 上下の点の行を取り出す
        let at = |row: usize| ((block >> 3) as usize + row * count + from, to + 1 - from);
        let wants = [at(y >> shift), at((y >> shift) + (fy > 0.0) as usize)];
        let mut slots = [0; 2];
        for k in 0..2 {
            if let Some(found) = marks.iter().position(|mark| *mark == wants[k]) {
                slots[k] = found;
                continue;
            }
            slots[k] = (marks[0] == wants[1 - k]) as usize;
            marks[slots[k]] = wants[k];
            for (from, to) in scene.points[wants[k].0 * 3..][..wants[k].1 * 3].chunks_exact(3).zip(&mut rows[slots[k]]) {
                // 3 方向の色を、light::expand した値にする
                let colors = unsafe { L::low64(L::load8(from.as_ptr().cast()), L::set32([from[2] as i32, 0, 0, 0])) };
                let units = L::shl32::<23>(L::add32(L::shr32::<27>(colors), L::all32(127 - 24)));
                let ways = [(L::lane::<0>(colors), L::lane::<0>(units)), (L::lane::<1>(colors), L::lane::<1>(units)), (L::lane::<2>(colors), L::lane::<2>(units))];
                for (to, (color, unit)) in to.0.iter_mut().zip(ways) {
                    unsafe { L::store_a(to.as_mut_ptr().cast(), L::mulf(L::small(L::and(color, mask)), L::mulf(place, unit))) };
                }
            }
        }
        // 縦に混ぜてから、横に混ぜる
        let load = |dot: &Dot, way: usize| unsafe { L::load_a(dot.0[way].as_ptr().cast()) };
        let mut line = &rows[slots[0]];
        if fy > 0.0 {
            for ((above, below), to) in rows[slots[0]].iter().zip(&rows[slots[1]]).zip(&mut kept.mixed).take(to + 1 - from) {
                for way in 0..3 {
                    let (a, b) = (load(above, way), load(below, way));
                    unsafe { L::store_a(to.0[way].as_mut_ptr().cast(), L::addf(a, L::mulf(L::subf(b, a), L::allf(fy)))) };
                }
            }
            line = &kept.mixed;
        }
        for (i, out) in (i..end).zip(&mut out[i..end]) {
            let x = cell(i) - left;
            let at = (x >> shift) - from;
            let fx = L::allf(part(x, shift));
            for way in 0..3 {
                let (a, b) = (load(&line[at], way), load(&line[(at + 1).min(to - from)], way));
                unsafe { L::store_a(out.0[way].as_mut_ptr().cast(), L::addf(a, L::mulf(L::subf(b, a), fx))) };
            }
        }
        i = end;
    }
}
