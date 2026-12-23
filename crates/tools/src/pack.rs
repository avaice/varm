// 焼いた光を、なだらかな所ほど点を減らして詰める
use crate::trace::{Cover, Grid};
use varm::baked::{BLOCK, SHIFTS, points};
use varm::light::squeeze;
use varm::math::Vec3;
use varm::scene::Face;

const ROUGH: f32 = 0.025; // 点を減らしてよい、元の光との違い（明るさに対する割合）
const STAIN: f32 = 0.045; // 汚れを掛けた後の光で、点を減らしてよい違い。汚れは、少しぼけても目立たない
const DARK: f32 = 0.03; // これより暗い所の違いは、この明るさと比べる

type Light = [Vec3; 3];

fn mix(parts: impl Iterator<Item = (Light, f32)>) -> Light {
    parts.fold(Light::default(), |sum, (light, weight)| std::array::from_fn(|i| sum[i] + light[i] * weight))
}

// 点の間隔を倍にする。ざらつきが残らないよう、まわりの点となじませる
fn halve(from: &Grid) -> Grid {
    let (width, height) = ((from.width - 1).div_ceil(2) + 1, (from.height - 1).div_ceil(2) + 1);
    let around = |v: usize, size: usize| [(v as isize * 2 - 1, 0.25), (v as isize * 2, 0.5), (v as isize * 2 + 1, 0.25)].map(|(v, weight)| (v.clamp(0, size as isize - 1) as usize, weight));
    let light = (0..width * height).map(|i| {
        let (xs, ys) = (around(i % width, from.width), around(i / width, from.height));
        mix(ys.into_iter().flat_map(|(y, b)| xs.into_iter().map(move |(x, a)| (from.light[y * from.width + x], a * b))))
    }).collect();
    Grid { width, height, light }
}

// stained は、light に汚れを掛けたもの。汚れがなければ None。shown は、まとまりごとの、見えることがあるか。見えない所は、一番粗くする
pub fn pack(face: &Face, light: Grid, stained: Option<Grid>, shown: &[bool], blocks: &mut Vec<u32>, out: &mut Vec<u32>) {
    let cover = Cover::new(face);
    let shrink = |grid: Grid| {
        let mut levels = vec![grid];
        (0..SHIFTS).for_each(|i| levels.push(halve(&levels[i as usize])));
        levels
    };
    let (clean, stained) = (shrink(light), stained.map(shrink));
    let levels = stained.as_ref().unwrap_or(&clean);
    let (wide, tall) = (levels[0].width - 1, levels[0].height - 1);
    for row in 0..tall.div_ceil(BLOCK) {
        for column in 0..wide.div_ceil(BLOCK) {
            let near = |shift: u32| close(&clean, &cover, shift, column, row, ROUGH) && stained.as_ref().is_none_or(|stained| close(stained, &cover, shift, column, row, STAIN));
            let shift = (0..=SHIFTS).rev().find(|shift| *shift == 0 || !shown[row * wide.div_ceil(BLOCK) + column] || near(*shift)).unwrap();
            let level = &levels[shift as usize];
            blocks.push((out.len() / 3) as u32 * 8 | shift);
            let first = |at: usize| at * BLOCK >> shift;
            for y in 0..points(tall, row, shift) {
                for x in 0..points(wide, column, shift) {
                    out.extend(level.light[(first(row) + y) * level.width + first(column) + x].map(squeeze));
                }
            }
        }
    }
}

// まとまりの光が、粗い点でも十分に近いか。面の外の点の違いは見ない。limit は、許す違い
fn close(levels: &[Grid], cover: &Cover, shift: u32, column: usize, row: usize, limit: f32) -> bool {
    let (fine, rough) = (&levels[0], &levels[shift as usize]);
    let end = |at: usize, size: usize| ((at + 1) * BLOCK).min(size - 1);
    let (mut sum, mut count) = (0.0, 0.0);
    for y in row * BLOCK..=end(row, fine.height) {
        for x in (column * BLOCK..=end(column, fine.width)).filter(|x| cover.near(*x, y, 1.0)) {
            let part = |v: usize, size: usize| {
                let f = (v & ((1 << shift) - 1)) as f32 / (1u32 << shift) as f32;
                [(v >> shift, 1.0 - f), (((v >> shift) + 1).min(size - 1), f)]
            };
            let (xs, ys) = (part(x, rough.width), part(y, rough.height));
            let near = mix(ys.into_iter().flat_map(|(y, b)| xs.into_iter().map(move |(x, a)| (rough.light[y * rough.width + x], a * b))));
            for (a, b) in fine.light[y * fine.width + x].iter().zip(near) {
                let (a, b) = (a.x + a.y + a.z, b.x + b.y + b.z);
                let gap = (a - b).abs() / a.max(DARK * 3.0);
                if gap > limit * 5.0 {
                    return false;
                }
                (sum, count) = (sum + gap * gap, count + 1.0);
            }
        }
    }
    sum <= count * limit * limit
}
