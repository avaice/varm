// 距離の場から、三角形の形と、それに貼る模様を作る。一人称の絵と同じ形を、人物が持つ物にも使うため
use super::parallel::parallel;
use super::sheet::{Builder, each_near, fill, picture, short, weights};
use super::simplify::{Net, Simplifier};
use super::tree::{Tree, blend, openness};
use super::unwrap::unwrap;
use std::sync::Arc;
use varm::cast::{ACCENT, GEAR, GUN, TAN};
use varm::math::{Vec3, v3};
use varm::model::{Corner, LEVELS, Mesh, Part};
use varm_tools::arms::finish::look;
use varm_tools::arms::{Finish, NEAR, Scene, Stuff, WAYS, slope, wear};

const FAINT: f32 = 0.42; // 陰のいちばん深い所の明るさ
const STEEL: f32 = 0.55; // 金属は、まわりの景色を映して見える。景色の平均の明るさ
const SOFT: f32 = 0.77; // 向きの差が、これ（cos）より小さい面どうしは、なめらかにつないで見せる

pub struct Mold {
    pub scene: Scene,
    pub low: Vec3, // 形を囲む箱
    pub high: Vec3,
    pub step: f32,                 // 升目の大きさ（m）
    pub label: Option<(Vec3, f32)>, // 人物の色を付ける丸いラベルの、中心と半径
}

// 段階ごとの、減らすときに許すずれ（m）と、模様の大きさ
pub type Steps = [(f32, usize); LEVELS];

// origin は、部位の座標の原点
pub fn carve(mold: &Mold, steps: &Steps, origin: Vec3) -> Part {
    let whole = surface(mold);
    let tree = Tree::new((0..whole.faces.len()).map(|i| whole.corners(i)).collect());
    let mut simplifier = Simplifier::new(whole, 5);
    let mut part = Part::default();
    for (mesh, (limit, size)) in part.iter_mut().zip(steps) {
        simplifier.run(*limit);
        *mesh = dress(mold, simplifier.net(limit * 3.0), &tree, *limit, *size, origin);
    }
    part
}

// 0 の面。升目ごとに 1 点を置き、となりの升目とつなぐ。角が丸まらないように、まわりの面の向きに合う点を選ぶ
fn surface(mold: &Mold) -> Net {
    const BLOCK: usize = 8;
    let Mold { scene, low, high, step, label } = *mold;
    let far = |p: Vec3| scene(p).0;
    let size = high - low;
    let [wide, tall, deep] = [size.x, size.y, size.z].map(|v| (v / step).ceil() as usize + 1);
    let at = |x: usize, y: usize, z: usize| low + v3(x as f32, y as f32, z as f32) * step;
    let values = parallel(deep.div_ceil(BLOCK), |slab| {
        let from = slab * BLOCK;
        let rows = BLOCK.min(deep - from);
        let mut out = vec![0.0; wide * tall * rows];
        for y in (0..tall).step_by(BLOCK) {
            for x in (0..wide).step_by(BLOCK) {
                // 面から遠いまとまりは、1 点ずつ調べない
                let half = (BLOCK - 1) as f32 * 0.5;
                let middle = far(at(x, y, from) + v3(half, half, half) * step);
                let skip = middle.abs() > (half * 1.7321 * 1.4 + 2.0) * step;
                for (k, j) in (0..rows).flat_map(|k| (y..(y + BLOCK).min(tall)).map(move |j| (k, j))) {
                    for i in x..(x + BLOCK).min(wide) {
                        out[(k * tall + j) * wide + i] = if skip { middle } else { far(at(i, j, from + k)) };
                    }
                }
            }
        }
        out
    }).concat();
    let index = |x: usize, y: usize, z: usize| (z * tall + y) * wide + x;

    let mut net = Net::default();
    let mut owner = vec![u32::MAX; values.len()];
    let cells = parallel(deep - 1, |z| {
        let mut out = Vec::new();
        for (y, x) in (0..tall - 1).flat_map(|y| (0..wide - 1).map(move |x| (y, x))) {
            let values: [f32; 8] = std::array::from_fn(|k| values[index(x + (k & 1), y + (k >> 1 & 1), z + (k >> 2))]);
            let inside = values.iter().filter(|v| **v < 0.0).count();
            if inside != 0 && inside != 8 {
                out.push((index(x, y, z), point(&far, at(x, y, z), step, &values)));
            }
        }
        out
    }).concat();
    for (cell, mut p) in cells {
        // ラベルの縁は、きれいな円にする
        if let Some((center, radius)) = label {
            let (dx, dz) = (p.x - center.x, p.z - center.z);
            let from = dx.hypot(dz);
            if (p.y - center.y).abs() < step && (from - radius).abs() < step * 0.75 {
                p = v3(center.x + dx * radius / from, p.y, center.z + dz * radius / from);
            }
        }
        owner[cell] = net.places.len() as u32;
        net.places.push(p);
    }
    let stride = [1, wide, wide * tall];
    for (z, y, x) in (1..deep - 1).flat_map(|z| (1..tall - 1).flat_map(move |y| (1..wide - 1).map(move |x| (z, y, x)))) {
        let own = index(x, y, z);
        for k in 0..3 {
            if (values[own] < 0.0) == (values[own + stride[k]] < 0.0) {
                continue;
            }
            let (u, v) = (stride[(k + 1) % 3], stride[(k + 2) % 3]);
            let mut four = [own - u - v, own - v, own, own - u].map(|cell| owner[cell]);
            if values[own] >= 0.0 {
                four.reverse();
            }
            let place = four.map(|i| net.places[i as usize]);
            let facing = |a: usize, b: usize, c: usize| (place[b] - place[a]).cross(place[c] - place[a]).unit();
            // 折れ目の向きに合う方の対角線で分ける
            let flat = |a: Vec3, b: Vec3| a.dot(b);
            let split = if flat(facing(0, 1, 2), facing(0, 2, 3)) >= flat(facing(0, 1, 3), facing(1, 2, 3)) { [[0, 1, 2], [0, 2, 3]] } else { [[0, 1, 3], [1, 2, 3]] };
            for face in split {
                net.faces.push(face.map(|i: usize| four[i]));
            }
        }
    }
    let on_label = |i: usize| label.is_some_and(|(center, radius)| {
        let [a, b, c] = net.corners(i);
        let middle = (a + b + c) * (1.0 / 3.0);
        (middle.y - center.y).abs() < step && (middle.x - center.x).hypot(middle.z - center.z) < radius
    });
    net.marks = (0..net.faces.len()).map(on_label).collect();
    net.needs = vec![1.0; net.faces.len()];
    net.roots = (0..net.faces.len() as u32).map(|i| vec![i]).collect();
    net
}

// 升目の中の、面が通る所のまわりの平面に、一番よく合う点
fn point(far: &impl Fn(Vec3) -> f32, low: Vec3, step: f32, values: &[f32; 8]) -> Vec3 {
    let corner = |k: usize| low + v3((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32) * step;
    let mut found: Vec<(Vec3, Vec3)> = Vec::new();
    for (a, axis) in (0..8usize).flat_map(|a| [1, 2, 4].map(|axis| (a, axis))).filter(|(a, axis)| a & axis == 0) {
        let (from, to) = (values[a], values[a | axis]);
        if (from < 0.0) == (to < 0.0) {
            continue;
        }
        let (start, way) = (corner(a), corner(a | axis) - corner(a));
        // 一度見当を付けてから、もう一度詰める
        let t = from / (from - to);
        let middle = far(start + way * t);
        let t = if (middle < 0.0) == (from < 0.0) { t + (1.0 - t) * middle / (middle - to) } else { t * from / (from - middle) };
        let p = start + way * t.clamp(0.0, 1.0);
        found.push((p, slope(WAYS.map(|w| far(p + w * NEAR))).unit()));
    }
    let middle = found.iter().fold(Vec3::default(), |sum, (p, _)| sum + *p) * (1.0 / found.len() as f32);
    // 平らで決まらない向きは、真ん中に近い所にする
    let soft = 0.04 * found.len() as f32;
    let (mut a, mut b) = ([soft, soft, soft, 0.0, 0.0, 0.0], [0.0; 3]);
    for (p, n) in &found {
        let off = n.dot(*p - middle);
        a.iter_mut().zip([n.x * n.x, n.y * n.y, n.z * n.z, n.x * n.y, n.x * n.z, n.y * n.z]).for_each(|(a, v)| *a += v);
        b.iter_mut().zip([n.x, n.y, n.z]).for_each(|(b, v)| *b += v * off);
    }
    let [xx, yy, zz, xy, xz, yz] = a;
    let (p, q, r) = (yy * zz - yz * yz, xz * yz - xy * zz, xy * yz - xz * yy);
    let (s, t, u) = (xx * zz - xz * xz, xy * xz - xx * yz, xx * yy - xy * xy);
    let part = 1.0 / (xx * p + xy * q + xz * r);
    let best = middle + v3(p * b[0] + q * b[1] + r * b[2], q * b[0] + s * b[1] + t * b[2], r * b[0] + t * b[1] + u * b[2]) * part;
    let high = corner(7);
    v3(best.x.clamp(low.x, high.x), best.y.clamp(low.y, high.y), best.z.clamp(low.z, high.z))
}

// 場の面の上の、p に一番近い所。n は、減らした形の面の向き
fn settle(scene: Scene, p: Vec3, n: Vec3, limit: f32) -> (Vec3, Stuff) {
    let reach = limit * 2.5 + 0.0012;
    let mut t = 0.0;
    for _ in 0..40 {
        let q = p + n * (reach - t);
        let (d, stuff) = scene(q);
        if d < 0.00006 {
            return (q, stuff);
        }
        t += d * 0.8;
        if t > reach * 2.0 {
            break;
        }
    }
    let (d, stuff) = scene(p);
    (p - slope(WAYS.map(|w| scene(p + w * NEAR).0)).unit() * d, stuff)
}

// 照り返しの強さを選ぶ、材質の番号
fn kind(stuff: &Stuff) -> u8 {
    match stuff.finish {
        Finish::Label => ACCENT,
        _ if stuff.metal > 0.5 => GUN,
        Finish::Wood | Finish::Bakelite => TAN,
        _ => GEAR,
    }
}

// 減らした形に、場から写した模様を貼る
fn dress(mold: &Mold, mut net: Net, tree: &Tree, limit: f32, size: usize, origin: Vec3) -> Mesh {
    let scene = mold.scene;
    let on_label = std::mem::replace(&mut net.marks, vec![false; net.faces.len()]);
    let layout = unwrap(&[net.clone()], &[Vec::new()], size);
    let facing: Vec<(Vec3, f32)> = (0..net.faces.len()).map(|i| net.facing(i)).collect();
    // 頂点の法線は、折れ目をはさまない面だけで平均する
    let mut around = vec![Vec::new(); net.places.len()];
    net.faces.iter().enumerate().for_each(|(i, face)| face.iter().for_each(|p| around[*p as usize].push(i)));
    let normal = |face: usize, point: u32| {
        let own = facing[face].0;
        around[point as usize].iter().filter(|f| facing[**f].0.dot(own) > SOFT).fold(Vec3::default(), |sum, f| {
            // 広い面ほど、また角度の大きい面ほど、強く効かせる
            let ends: Vec<Vec3> = net.faces[*f].iter().filter(|p| **p != point).map(|p| (net.places[*p as usize] - net.places[point as usize]).unit()).collect();
            let angle = ends[0].dot(ends[1]).clamp(-1.0, 1.0).acos();
            sum + facing[*f].0 * (angle * facing[*f].1.sqrt())
        }).unit()
    };

    let mut nearest = vec![(f32::MAX, 0u32, 0u32); size * size];
    for (id, chart) in layout.charts.iter().enumerate() {
        for index in 0..chart.faces.len() {
            each_near(chart.corners(&net, index, layout.density), 1.6, size, |pixel, far| {
                if far < nearest[pixel].0 {
                    nearest[pixel] = (far, id as u32, index as u32);
                }
            });
        }
    }
    let mut known: Vec<bool> = nearest.iter().map(|n| n.0 < f32::MAX).collect();
    let rows = parallel(size, |y| (0..size).map(|x| {
        let (far, id, index) = nearest[y * size + x];
        if far == f32::MAX {
            return ([0.0; 3], 0.0);
        }
        let chart = &layout.charts[id as usize];
        let (face, spots) = (chart.faces[index as usize] as usize, chart.corners(&net, index as usize, layout.density));
        let mut sum = Vec3::default();
        // 1 画素を 4 点に分けて、細かい部品の色を平均する
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let part = weights([x as f32 + dx, y as f32 + dy], spots);
            let (p, stuff) = settle(scene, blend(part, net.corners(face)), facing[face].0, limit);
            let out = slope(WAYS.map(|w| scene(p + w * NEAR).0));
            let steep = out.length().max(1e-3);
            let flat = out * (1.0 / steep);
            let (edge, hollow) = wear(|p| scene(p).0, p, flat, steep);
            let seen = look(p, flat, &stuff, edge, hollow);
            sum = sum + seen.color * (1.0 - seen.metal * (1.0 - STEEL)) * (1.0 - hollow * 0.35);
        }
        let part = weights([x as f32 + 0.5, y as f32 + 0.5], spots);
        let open = openness(tree, blend(part, net.corners(face)) + facing[face].0 * limit, facing[face].0, y * size + x, 24, 0.12);
        ([sum.x * 0.25, sum.y * 0.25, sum.z * 0.25], open)
    }).collect::<Vec<_>>()).concat();
    let mut colors: Vec<[f32; 3]> = (0..size * size).map(|i| {
        // 陰は、となりの画素とならして、粒を消す
        let (x, y, id) = (i % size, i / size, nearest[i].1);
        let near = (0..9).map(|k| (x + k % 3, y + k / 3)).filter(|(x, y)| (1..=size).contains(x) && (1..=size).contains(y)).map(|(x, y)| (y - 1) * size + x - 1).filter(|k| known[*k] && nearest[*k].1 == id);
        let (sum, count) = near.fold((0.0, 0.0), |(s, c), k| (s + rows[k].1, c + 1.0));
        let shade = FAINT + (1.0 - FAINT) * sum / f32::max(count, 1.0);
        rows[i].0.map(|v| (v * shade).clamp(0.0, 1.0).cbrt() * 255.0)
    }).collect();
    fill(&mut colors, &mut known, size);
    let atlas = Arc::new(picture(&colors, size, size, 92));

    let mut builder = Builder::default();
    for chart in &layout.charts {
        for (index, face) in chart.faces.iter().map(|f| *f as usize).enumerate() {
            let spots = chart.corners(&net, index, layout.density);
            let [a, b, c] = net.corners(face);
            let stuff = if on_label[face] { ACCENT } else { kind(&settle(scene, (a + b + c) * (1.0 / 3.0), facing[face].0, limit).1) };
            let points = net.faces[face];
            builder.add(points, |k| Corner { at: net.places[points[k] as usize] - origin, normal: normal(face, points[k]), uv: spots[k].map(|v| short(v / size as f32)), stuff, shade: 1.0 });
        }
    }
    builder.finish(&atlas)
}
