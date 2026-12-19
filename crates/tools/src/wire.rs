// 読み込み画面で回す、ワイヤーフレームの線
use varm::math::{Vec3, v3};
use crate::map;
use std::collections::BTreeMap;
use std::path::Path;

const STEP: f32 = 2.0; // 外形を拾う間隔（m）
type Heights = BTreeMap<(i32, i32), i32>;

pub type Preview = (Vec<[Vec3; 2]>, varm::nav::Nav);

// map はマップの JSON、materials は textures/materials.json
pub fn preview(map: &Path, materials: &Path) -> Result<Preview, String> {
    let materials = map::materials(materials)?;
    let level = map::load(map, &materials)?;
    // 床より高い、屋根や天井ほどの広さがある立体だけを上から見る。
    let floor = level.areas.iter().map(|(p, _)| p.y).fold(f32::INFINITY, f32::min).ceil();
    let mut roofs = Heights::new();
    let cell = |v: f32| (v / STEP).round() as i32;
    for solid in &level.solids {
        let (a, b) = (solid.min, solid.max);
        let size = b - a;
        if b.y - floor < 2.4 || size.x.min(size.z) < 1.5 || size.x * size.z < 10.0 {
            continue;
        }
        let height = cell(b.y - floor);
        for x in cell(a.x)..cell(b.x) {
            for z in cell(a.z)..cell(b.z) {
                let entry = roofs.entry((x, z)).or_default();
                *entry = height.max(*entry);
            }
        }
    }
    // 2×2 マスに満たない突起や細い塀を落とす。
    let mut buildings = Heights::new();
    for &(x, z) in roofs.keys() {
        let block = [(x, z), (x + 1, z), (x, z + 1), (x + 1, z + 1)];
        let height = block.map(|key| roofs.get(&key).copied().unwrap_or(0));
        let low = height.into_iter().min().unwrap();
        if low > 0 {
            for key in block {
                let entry = buildings.entry(key).or_default();
                *entry = low.max(*entry);
            }
        }
    }
    let nav = varm::nav::Nav::from_parts(&level.solids, &level.attack, &level.defend);
    Ok((outline(if buildings.is_empty() { &roofs } else { &buildings }, true), nav))
}

// 外壁の幅と高さに合わせて、階の境目と窓の枠を描く。
fn facade(edges: &mut Vec<[Vec3; 2]>, [a, b]: [Vec3; 2], height: f32) {
    let floors = (height / 3.5).round().max(1.0) as usize;
    let bays = ((b - a).length() / 2.8).round().max(1.0) as usize;
    let across = (b - a) * (1.0 / bays as f32);
    let up = v3(0.0, height / floors as f32, 0.0);
    // 軒と基礎の縁取り
    for y in [0.22, height - 0.22] {
        edges.push([a, b].map(|p| p + v3(0.0, y, 0.0)));
    }
    for i in 1..floors {
        edges.push([a, b].map(|p| p + up * i as f32));
    }
    if floors >= 4 {
        for i in 1..bays {
            let p = a + across * i as f32;
            edges.push([p, p + up * floors as f32]);
        }
    } else {
        for i in 0..floors {
            for j in 0..bays {
                let p = a + up * i as f32 + across * j as f32;
                let frame = [(0.24, 0.3), (0.76, 0.3), (0.76, 0.8), (0.24, 0.8)]
                    .map(|(x, y)| p + across * x + up * y);
                for k in 0..4 {
                    edges.push([frame[k], frame[(k + 1) % 4]]);
                }
            }
        }
    }
}

fn outline(roofs: &Heights, details: bool) -> Vec<[Vec3; 2]> {
    let mut edges = Vec::new();
    let mut corners = BTreeMap::new();
    // 高さの違う境界だけを拾い、同じ段差が続く間は一本にまとめる。
    for swap in [false, true] {
        let coords = |x, z| if swap { (z, x) } else { (x, z) };
        let at = |x, z| roofs.get(&coords(x, z)).copied().unwrap_or(0);
        for &key in roofs.keys() {
            let (x, z) = coords(key.0, key.1);
            let high = roofs[&key];
            for side in [-1, 1] {
                let low = at(x, z + side);
                let same = |i| at(i, z) == high && at(i, z + side) == low;
                if low >= high || same(x - 1) {
                    continue;
                }
                let mut end = x + 1;
                while same(end) {
                    end += 1;
                }
                let line = z + i32::from(side > 0);
                let ends = [coords(x, line), coords(end, line)];
                for y in [low, high] {
                    edges.push(ends.map(|(x, z)| point(x, y, z)));
                }
                if details {
                    facade(&mut edges, ends.map(|(x, z)| point(x, low, z)), (high - low) as f32 * STEP);
                }
                for key in ends {
                    let (bottom, top) = corners.entry(key).or_insert((low, high));
                    *bottom = low.min(*bottom);
                    *top = high.max(*top);
                }
            }
        }
    }
    for ((x, z), (low, high)) in corners {
        edges.push([point(x, low, z), point(x, high, z)]);
    }
    edges
}

#[test]
fn flat_roof_has_no_internal_edges() {
    let roofs = Heights::from([((0, 0), 2), ((1, 0), 2), ((0, 1), 2), ((1, 1), 2)]);
    let edges = outline(&roofs, false);
    assert_eq!(edges.len(), 12);
    assert!(edges.iter().flatten().all(|p| p.x != STEP && p.z != STEP));
}

#[test]
fn roof_step_stops_at_lower_roof() {
    let edges = outline(&Heights::from([((0, 0), 1), ((1, 0), 3)]), false);
    let mut heights: Vec<_> = edges.iter().filter(|[a, b]| a.x == STEP && b.x == STEP && a.z != b.z)
        .map(|[a, _]| a.y).collect();
    heights.sort_by(f32::total_cmp);
    assert_eq!(heights, [STEP, 3.0 * STEP]);
}

fn point(x: i32, y: i32, z: i32) -> Vec3 {
    v3(x as f32, y as f32, z as f32) * STEP
}
