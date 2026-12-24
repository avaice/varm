// 触れていた手などを取り除いたときに開いた、形の穴をふさぐ
use std::collections::HashMap;
use varm::math::{Vec3, v3};
use varm::model::{Corner, Mesh};

const ROUNDS: usize = 300; // ふさぐ面をなだらかにする回数

// 穴の縁を回る頂点の番号。ふさぐ面が、まわりの面と同じ側を向く順に並べる
pub fn rims(mesh: &Mesh) -> Vec<Vec<usize>> {
    let mut found = HashMap::new();
    let whose: Vec<usize> = mesh.corners.iter().enumerate().map(|(i, c)| *found.entry([c.at.x, c.at.y, c.at.z].map(|v| (v * 20000.0).round() as i32)).or_insert(i)).collect();
    let sides = || mesh.faces.iter().flat_map(|f| (0..3).map(|k| (whose[f[k] as usize], whose[f[(k + 1) % 3] as usize]))).filter(|(a, b)| a != b);
    let mut count: HashMap<(usize, usize), i32> = HashMap::new();
    sides().for_each(|side| *count.entry(side).or_default() += 1);
    // 向こう側に面のない辺を、逆の向きにつなぐ
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    sides().filter(|(a, b)| !count.contains_key(&(*b, *a))).for_each(|(a, b)| next.entry(b).or_default().push(a));
    let mut starts: Vec<usize> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut out = Vec::new();
    for start in starts {
        while let Some(mut at) = next.get_mut(&start).and_then(Vec::pop) {
            let mut rim = vec![start];
            // 途中で同じ頂点に戻ったら、そこまでを 1 つの穴とする
            loop {
                if let Some(back) = rim.iter().position(|i| *i == at) {
                    let ring = rim.split_off(back);
                    if ring.len() > 2 {
                        out.push(ring);
                    }
                    if rim.is_empty() {
                        break;
                    }
                }
                rim.push(at);
                let Some(on) = next.get_mut(&at).and_then(Vec::pop) else { break };
                at = on;
            }
        }
    }
    out
}

// 縁の長さが most（m）より短く、縁が全部 inside の中に入っている穴を、ふさぐ。返すのは、ふさいだ数
pub fn close(mesh: &mut Mesh, most: f32, inside: impl Fn(Vec3) -> bool) -> usize {
    let long = |rim: &[usize]| (0..rim.len()).map(|i| (mesh.corners[rim[i]].at - mesh.corners[rim[(i + 1) % rim.len()]].at).length()).sum::<f32>();
    let rims: Vec<Vec<usize>> = rims(mesh).into_iter().filter(|rim| long(rim) < most && rim.iter().all(|i| inside(mesh.corners[*i].at))).collect();
    for rim in &rims {
        fill(mesh, rim, 0.0);
    }
    rims.len()
}

// 縁の一部だけが inside に入っている所（裾や腰まわりの縁までつながった、大きな切れ込み）を、入っている両端をまっすぐ結んで、ふさぐ。
// 平らな膜では、奥の脚が突き抜けて見えるので、真ん中を puff（m）だけ外へふくらませる
pub fn patch(mesh: &mut Mesh, puff: f32, inside: impl Fn(Vec3) -> bool) -> usize {
    let mut cuts: Vec<Vec<usize>> = Vec::new();
    for rim in rims(mesh) {
        let within: Vec<bool> = rim.iter().map(|i| inside(mesh.corners[*i].at)).collect();
        let Some(start) = within.iter().position(|m| !*m) else { continue };
        let turned: Vec<(usize, bool)> = (0..rim.len()).map(|i| (start + i) % rim.len()).map(|i| (rim[i], within[i])).collect();
        cuts.extend(turned.split(|(_, m)| !*m).filter(|cut| cut.len() > 3).map(|cut| cut.iter().map(|(i, _)| *i).collect()));
    }
    for cut in &cuts {
        fill(mesh, cut, puff);
    }
    cuts.len()
}

// 縁から真ん中へ、だんだん小さくなる輪を並べて、間に三角形を張る。それから、縁に張った膜のように、なだらかにならす
fn fill(mesh: &mut Mesh, rim: &[usize], puff: f32) {
    let edge: Vec<Corner> = rim.iter().map(|i| mesh.corners[*i]).collect();
    let count = edge.len();
    let middle = edge.iter().fold(Vec3::default(), |sum, c| sum + c.at) * (1.0 / count as f32);
    let long: Vec<f32> = (0..count).map(|i| (edge[(i + 1) % count].at - edge[i].at).length()).collect();
    let around: f32 = long.iter().sum();
    let step = around / count as f32;
    let depth = edge.iter().map(|c| (c.at - middle).length()).sum::<f32>() / count as f32;
    let rings = ((depth / step).round() as usize).clamp(1, 20);
    // 縁の上を、1 周を 1 として測った位置
    let mut sum = 0.0;
    let marks: Vec<f32> = long.iter().map(|l| (sum, sum += l).0 / around).collect();
    let on = |t: f32| {
        let i = marks.partition_point(|m| *m <= t) - 1;
        let part = ((t - marks[i]) * around / long[i].max(1e-9)).min(1.0);
        edge[i].at + (edge[(i + 1) % count].at - edge[i].at) * part
    };
    let mut places: Vec<Vec3> = edge.iter().map(|c| c.at).collect();
    let mut last: Vec<(usize, f32)> = marks.iter().copied().enumerate().collect();
    let mut faces: Vec<[usize; 3]> = Vec::new();
    for ring in 1..=rings {
        let part = ring as f32 / rings as f32;
        let some = if ring == rings { 1 } else { ((count as f32 * (1.0 - part)).round() as usize).max(3) };
        let new: Vec<(usize, f32)> = (0..some).map(|i| {
            let t = i as f32 / some as f32;
            places.push(on(t) + (middle - on(t)) * part);
            (places.len() - 1, t)
        }).collect();
        // 2 つの輪の間を、位置の進んでいない方から順に張る
        let (mut a, mut b) = (0, 0);
        while a < last.len() || b < new.len() {
            let at = |ring: &[(usize, f32)], i: usize| (ring[i % ring.len()].0, ring[i % ring.len()].1 + (i / ring.len()) as f32);
            let (next_a, next_b) = (at(&last, a + 1), at(&new, b + 1));
            if a < last.len() && (b >= new.len() || new.len() == 1 || next_a.1 <= next_b.1) {
                faces.push([at(&last, a).0, next_a.0, at(&new, b).0]);
                a += 1;
                if new.len() == 1 && a == last.len() {
                    break;
                }
            } else {
                faces.push([at(&new, b).0, at(&last, a).0, next_b.0]);
                b += 1;
            }
        }
        last = new;
    }
    faces.retain(|f| f[0] != f[1] && f[1] != f[2] && f[2] != f[0]);
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); places.len()];
    faces.iter().for_each(|f| (0..3).for_each(|k| near[f[k]].extend([f[(k + 1) % 3], f[(k + 2) % 3]])));
    for _ in 0..ROUNDS {
        for i in count..places.len() {
            places[i] = near[i].iter().fold(Vec3::default(), |sum, n| sum + places[*n]) * (1.0 / near[i].len().max(1) as f32);
        }
    }
    if puff > 0.0 {
        // 縁の輪が向いている側へ、縁から離れた所ほど大きく動かす
        let facing = (0..count).fold(Vec3::default(), |sum, i| sum + (places[i] - middle).cross(places[(i + 1) % count] - middle));
        let away: Vec<f32> = places.iter().map(|p| (0..count).map(|i| (*p - places[i]).length()).fold(f32::MAX, f32::min)).collect();
        let far = away.iter().copied().fold(1e-6, f32::max);
        for i in count..places.len() {
            let t = (away[i] / far * 2.0).min(1.0);
            places[i] = places[i] + facing * (puff * t * (2.0 - t) / facing.length().max(1e-12));
        }
    }
    let mut normals = vec![Vec3::default(); places.len()];
    for f in &faces {
        let turn = (places[f[1]] - places[f[0]]).cross(places[f[2]] - places[f[0]]);
        f.iter().for_each(|i| normals[*i] = normals[*i] + turn);
    }
    // 縁の法線は、まわりの面とそろえる
    let from = mesh.corners.len();
    assert!(from + places.len() <= u16::MAX as usize, "頂点が多すぎます");
    mesh.corners.extend(places.iter().zip(&normals).enumerate().map(|(i, (at, normal))| {
        let normal = if i < count { edge[i].normal } else { *normal * (1.0 / normal.length().max(1e-12)) };
        Corner { at: *at, normal, shade: 1.0, ..edge[0] }
    }));
    mesh.faces.extend(faces.iter().map(|f| f.map(|i| (from + i) as u16)));
}

// 部位の座標での、腕の跡の指示の囲み（角度と高さ）の中か
pub fn within(area: &[[f32; 2]], origin: Vec3, axis: f32) -> impl Fn(Vec3) -> bool + '_ {
    move |p| {
        let p = p + origin - v3(0.0, 0.0, axis);
        let (x, y) = (p.x.atan2(p.z).to_degrees(), p.y);
        (0..area.len()).filter(|i| {
            let (a, b) = (area[*i], area[(i + 1) % area.len()]);
            (a[1] <= y) != (b[1] <= y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        }).count() % 2 == 1
    }
}
