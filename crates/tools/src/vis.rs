// 目のある区画ごとに、見えることのある面を調べる。ゲームと同じ描き方で、区画の中の歩ける所に置いた目から 6 方向を写す
use crate::trace::spread_work;
use varm::baked::{BLOCK, CELLS, blocks};
use varm::math::{Camera, Vec3, v3};
use varm::render::Scout;
use varm::scene::{ROOM, Scene, Vis};
use varm::nav::Nav;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

const SIZE: usize = 768; // 写す絵の一辺。1 画素の角度が、ゲームより細かい
const WIDE: f32 = 1.06; // 写す範囲の半分の tan。となりの向きと少し重ねる
const HEIGHTS: [(f32, f32); 3] = [(1.64, 0.5), (0.3, 1.0), (2.34, 1.0)]; // 足元からの目の高さ（立つ、倒れる、跳ぶ）と、その目を置く間隔（m）
const BESIDE: f32 = 3.0; // 面の横に立つ目から、この距離（m）までの光のまとまりは、見えるものとする

// solids は、面ごとの、元になった立体の番号。
// 光のまとまり（baked::blocks）ごとの、どこかの目から見えるかも返す。並びは、面の順に、まとまりの番号の順
pub fn bake(scene: &Scene, solids: &[usize]) -> (Vis, Vec<bool>) {
    let firsts: Vec<usize> = scene.faces.iter().scan(0, |next, face| { let (wide, tall) = blocks(face); Some(std::mem::replace(next, *next + wide * tall)) }).collect();
    let count = scene.faces.iter().map(|face| { let (wide, tall) = blocks(face); wide * tall }).sum();
    // 歩いて行ける所に、目を置く
    let nav = Nav::new(scene);
    let mut taken = HashSet::new();
    let mut eyes: Vec<Vec3> = Vec::new();
    for node in &nav.nodes {
        for (i, (height, gap)) in HEIGHTS.into_iter().enumerate() {
            let eye = node.at + v3(0.0, height, 0.0);
            if taken.insert((i, [eye.x, eye.y, eye.z].map(|v| (v / gap).floor() as i32))) {
                eyes.push(eye);
            }
        }
    }
    if eyes.is_empty() {
        return (Vis::default(), vec![true; count]);
    }
    let low = |pick: fn(Vec3) -> f32| eyes.iter().map(|eye| pick(*eye)).fold(f32::MAX, f32::min);
    let high = |pick: fn(Vec3) -> f32| eyes.iter().map(|eye| pick(*eye)).fold(f32::MIN, f32::max);
    let vis = Vis { corner: v3(low(|v| v.x), low(|v| v.y), low(|v| v.z)), ..Vis::default() };
    let size = [high(|v| v.x) - vis.corner.x, high(|v| v.y) - vis.corner.y, high(|v| v.z) - vis.corner.z].map(|length| (length / ROOM) as usize + 1);
    let vis = Vis { size, ..vis };
    let mut rooms: BTreeMap<usize, Vec<Vec3>> = BTreeMap::new();
    let cell = |at: Vec3| [at.x, at.y, at.z].map(|v| (v / BESIDE).floor() as i32);
    let mut stands: HashMap<[i32; 3], Vec<Vec3>> = HashMap::new();
    eyes.iter().for_each(|eye| stands.entry(cell(*eye)).or_default().push(*eye));
    for eye in eyes {
        rooms.entry(vis.room(eye).expect("目が範囲の外にあります")).or_default().push(eye);
    }
    let rooms: Vec<(usize, Vec<Vec3>)> = rooms.into_iter().collect();
    let corner = vis.corner;

    let views = [(v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0)), (v3(0.0, 0.0, -1.0), v3(0.0, 1.0, 0.0)), (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)), (v3(-1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)), (v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)), (v3(0.0, -1.0, 0.0), v3(0.0, 0.0, 1.0))];
    let words = Vis::words(scene.faces.len());
    // 立体ごとの面の印
    let mut groups = vec![vec![0u32; words]; solids.iter().max().map_or(0, |last| last + 1)];
    solids.iter().enumerate().for_each(|(face, solid)| groups[*solid][face / 32] |= 1 << (face % 32));
    let spare: Mutex<Vec<Scout>> = Mutex::new(Vec::new());
    let shown = Mutex::new(vec![false; count]);
    let seen: Vec<Vec<u32>> = spread_work(&rooms, |(_, eyes)| {
        let scout = spare.lock().unwrap().pop();
        let mut scout = scout.unwrap_or_else(|| Scout::new(scene, SIZE, SIZE, WIDE));
        let mut bits = vec![0u32; words];
        let mut here = vec![false; count];
        // 同じ向きを続けて写すと、前の絵で見えた面で奥の面を早く捨てられる
        for (forward, up) in views {
            for eye in eyes {
                scout.seen(scene, &Camera { eye: *eye, right: up.cross(forward), up, forward }, &mut bits, |index, s, t| {
                    let face = &scene.faces[index];
                    let ((wide, tall), size) = (blocks(face), (BLOCK / CELLS) as f32);
                    here[firsts[index] + ((t.max(0.0) / size) as usize).min(tall - 1) * wide + ((s.max(0.0) / size) as usize).min(wide - 1)] = true;
                });
            }
        }
        spare.lock().unwrap().push(scout);
        shown.lock().unwrap().iter_mut().zip(here).for_each(|(all, here)| *all |= here);
        // 細い立体の面は、ごく狭い範囲の目からしか見えないことがある。1 つでも見えた立体は、面を全部入れる
        for (face, solid) in solids.iter().enumerate() {
            if bits[face / 32] >> (face % 32) & 1 != 0 {
                bits.iter_mut().zip(&groups[*solid]).for_each(|(bits, group)| *bits |= group);
            }
        }
        bits
    });

    // 目は区画の中を動くので、となりの区画から見える面も足す
    let mut index = vec![u32::MAX; size[0] * size[1] * size[2]];
    rooms.iter().enumerate().for_each(|(i, (room, _))| index[*room] = i as u32);
    let mut bits = Vec::with_capacity(rooms.len() * words);
    for (room, _) in &rooms {
        let at = [room % size[0], room / size[0] % size[1], room / size[0] / size[1]];
        let mut all = vec![0u32; words];
        for step in 0..27 {
            let near: [usize; 3] = std::array::from_fn(|axis| (at[axis] + step / [1, 3, 9][axis] % 3).wrapping_sub(1));
            if (0..3).all(|axis| near[axis] < size[axis]) {
                let other = index[(near[2] * size[1] + near[1]) * size[0] + near[0]];
                if other != u32::MAX {
                    all.iter_mut().zip(&seen[other as usize]).for_each(|(all, seen)| *all |= seen);
                }
            }
        }
        bits.extend(all);
    }

    // 面とほぼ同じ平面にある目は、少しずれるだけで、見えなかった面が見えるようになる
    let beside = |at: Vec3, normal: Vec3| {
        let near = cell(at);
        (0..27).filter_map(|step| stands.get(&std::array::from_fn(|axis| near[axis] + step / [1, 3, 9][axis] % 3 - 1))).flatten().any(|eye| {
            let gap = *eye - at;
            (-0.3..0.5).contains(&gap.dot(normal)) && gap.dot(gap) < BESIDE * BESIDE
        })
    };
    // 目と目の間や、間引いた画素の間からしか見えない所もあるので、見えるまとまりのとなりも足す
    let shown = shown.into_inner().unwrap();
    let mut near = Vec::with_capacity(count);
    for (face, first) in scene.faces.iter().zip(firsts) {
        let (wide, tall) = blocks(face);
        near.extend((0..wide * tall).map(|i| {
            let (x, y) = (i % wide, i / wide);
            let middle = |i: usize, length: f32| ((i as f32 + 0.5) * (BLOCK / CELLS) as f32).min(length);
            (y.saturating_sub(1)..(y + 2).min(tall)).any(|y| (x.saturating_sub(1)..(x + 2).min(wide)).any(|x| shown[first + y * wide + x]))
                || beside(face.origin + face.s * middle(x, face.width) + face.t * middle(y, face.height), face.normal)
        }));
    }
    (Vis { corner, size, rooms: index, bits }, near)
}
