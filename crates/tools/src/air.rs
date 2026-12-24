// 空気の明るさを焼く。空間の升ごとに、まわりから届く光の平均と、日の当たる割合を求める
use crate::level::Steam;
use crate::trace::{Glow, Random, Tracer, spread_work};
use varm::air::{Air, ROOF, SHAFT};
use varm::light::encode;
use varm::math::{Vec3, v3};

const CELL: f32 = 0.5; // 升の一辺（m）
const MOST: f32 = 1.0e6; // 升の数の目安。広いマップでは、升の方を大きくする
const SCENERY: f32 = 120.0; // これより広い areas は、遠くの景色のためのものとみなして外す
const HIGH: f32 = 22.0; // 一番低い所から、この高さまで

// 屋内の埃に散る光は、日の筋と照明の明るみを強め、照り返しと空の光を弱めて、筋を目立たせる
const AROUND: f32 = 0.4;
const LAMPS: f32 = 1.5;
const AREA: f32 = 3.0; // 屋内か屋外かを決めるときに、空の見え方を平均する範囲（m）
const LEVELS: usize = 4; // 半分ずつ縮めたものも含めた段の数

// 升 1 つ。立体の中や、人の目が届かない所は None
#[derive(Clone, Copy)]
struct Cell {
    around: Vec3, // 照り返しと空の光
    lamps: Vec3,
    sunny: f32, // 日の当たる割合
    open: f32,  // 上を見たときに、空が見える割合
}

// 光の量（赤、緑、青、日の当たる割合に、霞の濃さを掛けたもの）と、混ぜるときの重み
type Mote = ([f32; 4], f32);

pub fn bake(tracer: &Tracer, glows: &[Glow], samples: usize) -> Air {
    let level = tracer.level;
    let near: Vec<_> = level.areas.iter().filter(|(min, max)| max.x - min.x <= SCENERY && max.z - min.z <= SCENERY).collect();
    let areas = if near.is_empty() { level.areas.iter().collect() } else { near };
    let (min, max) = areas.iter().fold((v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9)), |(a, b), (min, max)| {
        (v3(a.x.min(min.x), a.y.min(min.y), a.z.min(min.z)), v3(b.x.max(max.x), b.y.max(max.y), b.z.max(max.z)))
    });
    let wide = v3(max.x - min.x, (max.y - min.y).min(HIGH), max.z - min.z);
    let cell = CELL.max((wide.x * wide.y * wide.z / MOST).cbrt());
    let size = [wide.x, wide.y, wide.z].map(|v| ((v / cell).ceil() as usize).max(2));
    let corner = min + v3(cell, cell, cell) * 0.5;

    let order: Vec<usize> = (0..size[0] * size[1] * size[2]).collect();
    let center = |i: usize| corner + v3((i % size[0]) as f32, (i / size[0] % size[1]) as f32, (i / (size[0] * size[1])) as f32) * cell;
    let mut cells: Vec<Option<Cell>> = spread_work(&order, |i| {
        let p = center(*i);
        if !level.playable(p) || tracer.inside(p) {
            return None;
        }
        let mut rng = Random::new(*i as u64 ^ 0xA1A1_0000_0000);
        let mut near = || {
            let q = p + v3(rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5) * cell;
            if tracer.inside(q) { p } else { q }
        };
        // 直接届く光。升の中の何か所かで調べて、影のふちをなめらかにする
        let places: Vec<Vec3> = (0..samples.clamp(8, 24)).map(|_| near()).collect();
        let (mut lamps, mut sunny) = (Vec3::default(), 0.0);
        for light in tracer.lights(p, cell, None) {
            let mut rng = Random::new((*i as u64) << 16 ^ light as u64);
            let part = 1.0 / places.len() as f32;
            for q in &places {
                let toward = if light == 0 { level.sun } else { (level.lamps[light - 1].center - *q).unit() };
                let Some((dir, color, far)) = tracer.shine(light, *q, toward, rng.next(), rng.next()) else { continue };
                if tracer.blocked(*q, dir, far) {
                    continue;
                }
                match light {
                    0 => sunny += part,
                    _ => lamps = lamps + color * (part * 0.25), // どの向きにも同じだけ散る光の、見える明るさ
                }
            }
        }
        let count = samples * 2;
        let (turn, rise) = (rng.next(), rng.next());
        let (mut around, mut open) = (Vec3::default(), 0);
        for k in 0..count {
            // 球の上に、むらなく並べた向き
            let y = 1.0 - (k as f32 + rise) * 2.0 / count as f32;
            let angle = (k as f32 * 0.618_034 + turn).fract() * std::f32::consts::TAU;
            let side = (1.0 - y * y).max(0.0).sqrt();
            let dir = v3(angle.cos() * side, y, angle.sin() * side);
            let hit = tracer.hit(p, dir);
            open += (hit.is_none() && y > 0.0) as usize;
            around = around + tracer.light(glows, p, dir, hit);
        }
        around = around * (1.0 / count as f32);
        tracer.beams(p, None, |_, color| around = around + color * 0.25); // どの向きにも同じだけ散る光の、見える明るさ
        Some(Cell { around, lamps, sunny, open: open as f32 * 2.0 / count as f32 })
    });

    // 照り返しは滑らかなので、となりとならして、ざらつきを消す
    let steps = [1, size[0], size[0] * size[1]];
    for axis in 0..3 {
        cells = order.iter().map(|&i| {
            let own = cells[i]?;
            let at = i / steps[axis] % size[axis];
            let sides = [(at > 0).then(|| i - steps[axis]), (at + 1 < size[axis]).then(|| i + steps[axis])];
            let sum = sides.into_iter().flatten().filter_map(|j| cells[j]).fold((own.around * 2.0, own.open * 2.0, 2.0), |sum, side| (sum.0 + side.around, sum.1 + side.open, sum.2 + 1.0));
            Some(Cell { around: sum.0 * (1.0 / sum.2), open: sum.1 / sum.2, ..own })
        }).collect();
    }
    // 屋内か屋外かは、まわり数 m の空の見え方で決める。天井の穴の真下は屋内、建物に挟まれた狭い道は屋外になる
    let open: Vec<Option<f32>> = cells.iter().map(|cell| cell.map(|cell| cell.open)).collect();
    let reach = (AREA / cell).round() as usize;
    let open = [(0, reach), (2, reach), (1, 1), (0, reach), (2, reach)].into_iter().fold(open, |open, (axis, reach)| spread(&open, size, axis, reach));
    // 湯気は、箱の横の端と上へ向かって薄くなる。漂う霞は、上まで同じ濃さ
    let steam = |p: Vec3| -> f32 {
        level.steam.iter().map(|Steam { min, max, haze, puffs }| {
            let edge = |v: f32, min: f32, max: f32| ((v - min).min(max - v) / 1.0).clamp(0.0, 1.0);
            let rise = ((max.y - p.y) / (max.y - min.y)).clamp(0.0, 1.0);
            let tall = if p.y < min.y - cell || p.y > max.y + cell { 0.0 } else if *puffs { rise * rise } else { 1.0 };
            haze * edge(p.x, min.x, max.x) * edge(p.z, min.z, max.z) * tall
        }).sum()
    };
    let thick = level.steam.iter().map(|steam| steam.haze).fold(level.haze.max(level.dust).max(1e-6), f32::max);
    let known: Vec<Option<Mote>> = cells.into_iter().zip(open).enumerate().map(|(i, (cell, open))| cell.map(|cell| {
        let outside = ((open.unwrap_or(1.0) - 0.05) / 0.12).clamp(0.0, 1.0);
        let steam = steam(center(i));
        let mix = |inside: f32, outer: f32| ((level.dust * inside * (1.0 - outside) + level.haze * outer * outside) + steam * outer) / thick;
        let light = cell.around * mix(AROUND, 0.6) + cell.lamps * mix(LAMPS, 1.0);
        ([light.x, light.y, light.z, cell.sunny * mix(1.0, 1.0 / SHAFT)], (1.0 - outside).powi(4).max(1e-3))
    })).collect();
    let mut levels = Vec::new();
    let mut known = (known, size);
    for _ in 0..LEVELS {
        let (cells, size) = known;
        let texels = fill(&cells, size).into_iter().map(|[r, g, b, sunny]| {
            ((sunny.clamp(0.0, 1.0) * 255.0 + 0.5) as u32) << 24 | (encode(r) as u32) << 16 | (encode(g) as u32) << 8 | encode(b) as u32
        }).collect();
        levels.push((size, texels));
        if size.iter().any(|v| *v < 4) {
            break;
        }
        known = halve(&cells, size);
    }
    // 空から見て一番高い所。升の中の何か所かの、一番高いもの
    let columns: Vec<usize> = (0..size[0] * size[2]).collect();
    let roof = spread_work(&columns, |i| {
        let p = corner + v3((i % size[0]) as f32 * cell, 0.0, (i / size[0]) as f32 * cell);
        let high = [(0.0, 0.0), (-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(x, z)| {
            let top = v3(p.x + x * cell, 200.0, p.z + z * cell);
            tracer.hit(top, v3(0.0, -1.0, 0.0)).map_or(0.0, |(far, _)| top.y - far - corner.y)
        });
        (high.into_iter().fold(0.0, f32::max) / ROOF).ceil().min(255.0) as u8
    });
    Air { corner, cell, haze: thick, fade: level.haze, sun: level.sunlight * (0.25 * SHAFT), snow: level.snow, roof, steam: level.steam.iter().filter(|steam| steam.puffs).map(|steam| (steam.min, steam.max)).collect(), bulbs: level.bulbs.clone(), twigs: Default::default(), levels }
}

// 分かっている升だけを、軸の向きに前後 reach 個まで平均する
fn spread(cells: &[Option<f32>], size: [usize; 3], axis: usize, reach: usize) -> Vec<Option<f32>> {
    let step = [1, size[0], size[0] * size[1]][axis];
    (0..cells.len()).map(|i| {
        cells[i]?;
        let at = i / step % size[axis];
        let near = (at.saturating_sub(reach)..=(at + reach).min(size[axis] - 1)).filter_map(|to| cells[i + to * step - at * step]);
        let (sum, count) = near.fold((0.0, 0.0), |(sum, count), v| (sum + v, count + 1.0));
        Some(sum / count)
    }).collect()
}

// 縦横高さを半分に縮める。屋内と屋外にまたがる升は、屋内の側だけを平均して、外の光が天井や壁の裏ににじまないようにする
fn halve(known: &[Option<Mote>], size: [usize; 3]) -> (Vec<Option<Mote>>, [usize; 3]) {
    let half = size.map(|v| v.div_ceil(2));
    let cells = (0..half[0] * half[1] * half[2]).map(|i| {
        let at = [i % half[0], i / half[0] % half[1], i / (half[0] * half[1])];
        let near = |axis: usize, step: usize| Some(at[axis] * 2 + step).filter(|v| *v < size[axis]);
        let eight = (0..8).filter_map(|k| known[(near(2, k >> 2)? * size[1] + near(1, k >> 1 & 1)?) * size[0] + near(0, k & 1)?]);
        let (sum, all, most) = eight.fold(([0.0f32; 4], 0.0, 0.0f32), |(sum, all, most), (light, weight)| {
            (std::array::from_fn(|k| sum[k] + light[k] * weight), all + weight, most.max(weight))
        });
        (all > 0.0).then(|| (sum.map(|v| v / all), most))
    }).collect();
    (cells, half)
}

// 分からない升を、まわりの升で埋める。半分に縮めたものから、粗く埋めた値をもらう
fn fill(known: &[Option<Mote>], size: [usize; 3]) -> Vec<[f32; 4]> {
    if known.iter().all(Option::is_some) || size.iter().all(|v| *v == 1) {
        return known.iter().map(|v| v.map_or([0.0; 4], |v| v.0)).collect();
    }
    let (rough, half) = halve(known, size);
    let rough = fill(&rough, half);
    known.iter().enumerate().map(|(i, v)| {
        let at = [i % size[0] / 2, i / size[0] % size[1] / 2, i / (size[0] * size[1]) / 2];
        v.map_or(rough[(at[2] * half[1] + at[1]) * half[0] + at[0]], |v| v.0)
    }).collect()
}
