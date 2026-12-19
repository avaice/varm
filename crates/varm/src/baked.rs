// 焼いた光。面を 2m 四方のまとまりに分け、光がなだらかなまとまりほど点を粗く並べる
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
