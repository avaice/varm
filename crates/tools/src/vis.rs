// 目のある区画ごとに、見えることのある面を調べる。ゲームと同じ描き方で、区画の中の歩ける所に置いた目から 6 方向を写す
use crate::trace::spread_work;
use varm::math::{Camera, Vec3, v3};
use varm::render::Renderer;
use varm::scene::{ROOM, Scene, Vis};
use varm::nav::Nav;
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

const SIZE: usize = 768; // 写す絵の一辺。1 画素の角度が、ゲームより細かい
const WIDE: f32 = 1.06; // 写す範囲の半分の tan。となりの向きと少し重ねる
const HEIGHTS: [(f32, f32); 3] = [(1.64, 0.5), (0.3, 1.0), (2.34, 1.0)]; // 足元からの目の高さ（立つ、倒れる、跳ぶ）と、その目を置く間隔（m）

// solids は、面ごとの、元になった立体の番号
pub fn bake(scene: &Scene, solids: &[usize]) -> Vis {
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
        return Vis::default();
    }
    let low = |pick: fn(Vec3) -> f32| eyes.iter().map(|eye| pick(*eye)).fold(f32::MAX, f32::min);
    let high = |pick: fn(Vec3) -> f32| eyes.iter().map(|eye| pick(*eye)).fold(f32::MIN, f32::max);
    let vis = Vis { corner: v3(low(|v| v.x), low(|v| v.y), low(|v| v.z)), ..Vis::default() };
    let size = [high(|v| v.x) - vis.corner.x, high(|v| v.y) - vis.corner.y, high(|v| v.z) - vis.corner.z].map(|length| (length / ROOM) as usize + 1);
    let vis = Vis { size, ..vis };
    let mut rooms: BTreeMap<usize, Vec<Vec3>> = BTreeMap::new();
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
    let spare: Mutex<Vec<Renderer>> = Mutex::new(Vec::new());
    let seen: Vec<Vec<u32>> = spread_work(&rooms, |(_, eyes)| {
        let renderer = spare.lock().unwrap().pop();
        let mut renderer = renderer.unwrap_or_else(|| {
            let mut renderer = Renderer::new(scene, SIZE, SIZE, 0);
            renderer.half = WIDE;
            renderer
        });
        let mut bits = vec![0u32; words];
        // 同じ向きを続けて写すと、前の絵で見えた面で奥の面を早く捨てられる
        for (forward, up) in views {
            for eye in eyes {
                renderer.seen(scene, &Camera { eye: *eye, right: up.cross(forward), up, forward }, &mut bits);
            }
        }
        spare.lock().unwrap().push(renderer);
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
    Vis { corner, size, rooms: index, bits }
}
