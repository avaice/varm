// 焼いた光を、なだらかな所ほど点を減らして詰める
use crate::threads::Threads;
use crate::trace::{Cover, Grid};
use varm::baked::{BLOCK, SHIFTS, points};
use varm::light::squeeze;
use varm::math::Vec3;
use varm::scene::Face;
use varm::work::Workers;

const ROUGH: f32 = 0.025; // 点を減らしてよい、元の光との違い（明るさに対する割合）
const STAIN: f32 = 0.045; // 汚れを掛けた後の光で、点を減らしてよい違い。汚れは、少しぼけても目立たない
const DARK: f32 = 0.03; // これより暗い所の違いは、この明るさと比べる
const PEAK: f32 = 5.0; // 1 点の違いは、平均のこの倍まで許す
// 1 つのマップの点の数の上限。1 点に 12 byte を使う。Kingy OS で 1 つのアプリが使えるメモリは 384MiB までで、病院のマップは、そのままでは光だけで 114MB になる
const MOST: usize = 3_400_000;
const WORST: f32 = 16.0; // 上限に収めるために、許す違いを広げてよい倍率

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

// 面 1 つ分の、焼いた光
pub struct Baked<'a> {
    pub face: &'a Face,
    pub light: Grid,
    pub stained: Option<Grid>, // light に汚れを掛けたもの。汚れがなければ None
    pub shown: &'a [bool],     // まとまりごとの、見えることがあるか。見えない所は、一番粗くする
}

// まとまり 1 つの、点の間隔を 2 倍から 1 << SHIFTS 倍にしたときの、元の光との違い。許す違いを 1 とする
type Gaps = [f32; SHIFTS as usize];

// 点の間隔を 2 倍から 1 << SHIFTS 倍にしたもの
fn shrink(grid: &Grid) -> Vec<Grid> {
    let mut levels = vec![halve(grid)];
    (1..SHIFTS as usize).for_each(|i| levels.push(halve(&levels[i - 1])));
    levels
}

// 許す違いを loose 倍にしたときの、点の間隔（1 << 返す値）
fn shift(gaps: &Gaps, loose: f32) -> u32 {
    (1..=SHIFTS).rev().find(|shift| gaps[*shift as usize - 1] <= loose).unwrap_or(0)
}

impl Baked<'_> {
    // 面の横と縦の、点の間隔の数
    fn cells(&self) -> (usize, usize) {
        (self.light.width - 1, self.light.height - 1)
    }

    fn gaps(&self) -> Vec<Gaps> {
        let ((wide, tall), cover) = (self.cells(), Cover::new(self.face));
        let columns = wide.div_ceil(BLOCK);
        let grids: Vec<(&Grid, Vec<Grid>, f32)> = [(Some(&self.light), ROUGH), (self.stained.as_ref(), STAIN)].into_iter().filter_map(|(grid, limit)| grid.map(|grid| (grid, shrink(grid), limit))).collect();
        (0..columns * tall.div_ceil(BLOCK)).map(|i| {
            let mut gaps = [0.0f32; SHIFTS as usize];
            for shift in (1..=SHIFTS).take_while(|_| self.shown[i]) {
                let gap = grids.iter().map(|(fine, rough, limit)| gap(fine, &rough[shift as usize - 1], &cover, shift, (i % columns, i / columns), *limit)).fold(0.0, f32::max);
                gaps[shift as usize - 1] = gap;
                if gap == f32::MAX {
                    gaps[shift as usize..].fill(f32::MAX);
                    break;
                }
            }
            gaps
        }).collect()
    }

    // まとまりごとの点の間隔で、点を並べる。まとまりの中の番号は、この面の最初の点から数える
    fn write(&self, shifts: impl Iterator<Item = u32>) -> (Vec<u32>, Vec<u32>) {
        let (wide, tall) = self.cells();
        let (fine, columns) = (self.stained.as_ref().unwrap_or(&self.light), wide.div_ceil(BLOCK));
        let rough = shrink(fine);
        let (mut blocks, mut out) = (Vec::new(), Vec::new());
        for (i, shift) in shifts.enumerate() {
            let (column, row) = (i % columns, i / columns);
            let level = if shift == 0 { fine } else { &rough[shift as usize - 1] };
            blocks.push((out.len() / 3) as u32 * 8 | shift);
            let first = |at: usize| at * BLOCK >> shift;
            for y in 0..points(tall, row, shift) {
                for x in 0..points(wide, column, shift) {
                    out.extend(level.light[(first(row) + y) * level.width + first(column) + x].map(squeeze));
                }
            }
        }
        (blocks, out)
    }
}

// 詰めた光。firsts は、面ごとの最初のまとまりの番号（face.light）。loose は、許した違いの倍率
pub struct Packed {
    pub firsts: Vec<usize>,
    pub blocks: Vec<u32>,
    pub points: Vec<u32>,
    pub loose: f32,
}

pub fn pack(list: &[Baked]) -> Packed {
    let threads = Threads::new();
    let mut gaps: Vec<Vec<Gaps>> = list.iter().map(|_| Vec::new()).collect();
    threads.each(list.iter().zip(&mut gaps).collect(), |(baked, gaps)| *gaps = baked.gaps());
    let total = |loose: f32| list.iter().zip(&gaps).map(|(baked, gaps)| {
        let ((wide, tall), columns) = (baked.cells(), baked.cells().0.div_ceil(BLOCK));
        gaps.iter().enumerate().map(|(i, gaps)| points(wide, i % columns, shift(gaps, loose)) * points(tall, i / columns, shift(gaps, loose))).sum::<usize>()
    }).sum::<usize>();
    // 点が多すぎるときは、収まるまで、許す違いを広げる。違いの目立たない所から粗くなる
    let mut loose = 1.0;
    while total(loose) > MOST && loose < WORST {
        loose *= 1.04;
    }
    let mut parts: Vec<(Vec<u32>, Vec<u32>)> = list.iter().map(|_| Default::default()).collect();
    threads.each(list.iter().zip(&gaps).zip(&mut parts).collect(), |((baked, gaps), part)| *part = baked.write(gaps.iter().map(|gaps| shift(gaps, loose))));
    let mut packed = Packed { firsts: Vec::new(), blocks: Vec::new(), points: Vec::new(), loose };
    for (blocks, points) in parts {
        packed.firsts.push(packed.blocks.len());
        let first = (packed.points.len() / 3) as u32 * 8;
        packed.blocks.extend(blocks.into_iter().map(|block| block + first));
        packed.points.extend(points);
    }
    packed
}

// まとまりの光を粗い点で表したときの、元との違い。許す違い（limit）を 1 とする。面の外の点の違いは見ない。WORST を超えたら MAX
fn gap(fine: &Grid, rough: &Grid, cover: &Cover, shift: u32, (column, row): (usize, usize), limit: f32) -> f32 {
    let end = |at: usize, size: usize| ((at + 1) * BLOCK).min(size - 1);
    let (mut most, mut sum, mut count) = (0.0f32, 0.0, 0.0);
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
                (most, sum, count) = (most.max(gap), sum + gap * gap, count + 1.0);
            }
        }
        if most > limit * PEAK * WORST {
            return f32::MAX;
        }
    }
    // 1 点だけなら、平均より大きく違ってもよい
    (most / (limit * PEAK)).max((sum / f32::max(count, 1.0)).sqrt() / limit)
}
