// 歩ける所の網の目。マップの立体から作り、BOT の道を探す
use crate::math::{Vec3, v3};
use crate::player::{RADIUS, STEP, push_out};
use crate::scene::{Scene, Solid, Spawn};
use alloc::collections::BinaryHeap;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Reverse;

const CELL: f32 = 0.25;
const BIN: f32 = 2.0; // 立体を探しやすいように分ける、区画の大きさ
const NONE: u32 = u32::MAX;
const WAYS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

pub struct Node {
    pub at: Vec3,
    links: [u32; 8], // WAYS の向きの、となりの番号
    patch: u32,      // 6 m 四方ごとに違う値。道の通りにくさを決めるのに使う
}

impl Node {
    // 壁や段差のふちにあるか
    pub fn edge(&self) -> bool {
        self.links.contains(&NONE)
    }
}

pub struct Nav {
    pub nodes: Vec<Node>,
    corner: (f32, f32), // 一番小さい x と z
    size: (i32, i32),
    heads: Vec<u32>, // 升ごとの、最初の番号
    next: Vec<u32>,  // 同じ升の、上下に重なる次の番号
}

struct Bins<'a> {
    solids: &'a [Solid],
    corner: (f32, f32),
    wide: i32,
    tall: i32,
    lists: Vec<Vec<u16>>,
}

impl<'a> Bins<'a> {
    fn new(solids: &'a [Solid], corner: (f32, f32), far: (f32, f32)) -> Bins<'a> {
        let bin = |v: f32, from: f32| crate::math::floor((v - from) / BIN) as i32;
        let (wide, tall) = (bin(far.0, corner.0) + 1, bin(far.1, corner.1) + 1);
        let mut lists = vec![Vec::new(); (wide * tall) as usize];
        for (i, solid) in solids.iter().enumerate() {
            let reach = RADIUS + 0.01;
            for z in bin(solid.min.z - reach, corner.1).max(0)..=bin(solid.max.z + reach, corner.1).min(tall - 1) {
                for x in bin(solid.min.x - reach, corner.0).max(0)..=bin(solid.max.x + reach, corner.0).min(wide - 1) {
                    lists[(z * wide + x) as usize].push(i as u16);
                }
            }
        }
        Bins { solids, corner, wide, tall, lists }
    }

    fn near(&self, x: f32, z: f32) -> impl Iterator<Item = &'a Solid> + '_ {
        let (bx, bz) = (crate::math::floor((x - self.corner.0) / BIN) as i32, crate::math::floor((z - self.corner.1) / BIN) as i32);
        let list: &[u16] = if (0..self.wide).contains(&bx) && (0..self.tall).contains(&bz) { &self.lists[(bz * self.wide + bx) as usize] } else { &[] };
        list.iter().map(|i| &self.solids[*i as usize])
    }

    // y の近くで、一番高い床
    fn floor(&self, x: f32, z: f32, y: f32, reach: f32) -> Option<f32> {
        self.near(x, z).filter_map(|solid| {
            if x < solid.min.x || x > solid.max.x || z < solid.min.z || z > solid.max.z || solid.max.y < y - reach || solid.min.y > y + reach {
                return None;
            }
            // 縦の線が立体の中を通る範囲
            let (mut low, mut high, mut steep) = (f32::MIN, f32::MAX, false);
            for (n, d) in &solid.planes {
                let left = d - n.x * x - n.z * z;
                if n.y > 1e-5 {
                    if left / n.y < high {
                        (high, steep) = (left / n.y, n.y < 0.69);
                    }
                } else if n.y < -1e-5 {
                    low = low.max(left / n.y);
                } else if left < 0.0 {
                    return None;
                }
            }
            (low < high && !steep && (high - y).abs() <= reach).then_some(high)
        }).max_by(f32::total_cmp)
    }

    // 人が立てるか。歩いて上がれる高さの物は気にしない
    fn free(&self, at: Vec3) -> bool {
        self.near(at.x, at.z).all(|solid| [RADIUS + STEP, 1.05, 1.5].into_iter().all(|height| push_out(solid, at + v3(0.0, height, 0.0)).is_none_or(|out| out.length() < 0.02)))
    }
}

impl Nav {
    // 始まる場所から歩いて行ける所を、順に広げて調べる
    pub fn new(scene: &Scene) -> Nav {
        Self::from_parts(&scene.solids, &scene.attack, &scene.defend)
    }

    // 光を焼く前でも、歩ける所をミニマップにできる。
    pub fn from_parts(solids: &[Solid], attack: &[Spawn], defend: &[Spawn]) -> Nav {
        let mut corner = (f32::MAX, f32::MAX);
        let mut far = (f32::MIN, f32::MIN);
        for solid in solids {
            corner = (corner.0.min(solid.min.x), corner.1.min(solid.min.z));
            far = (far.0.max(solid.max.x), far.1.max(solid.max.z));
        }
        let bins = Bins::new(solids, corner, far);
        let size = (((far.0 - corner.0) / CELL) as i32 + 1, ((far.1 - corner.1) / CELL) as i32 + 1);
        let mut nav = Nav { nodes: Vec::new(), corner, size, heads: vec![NONE; (size.0 * size.1) as usize], next: Vec::new() };
        let mut waiting = Vec::new();
        for spawn in attack.iter().chain(defend) {
            let (x, z) = nav.cell(spawn.at);
            // 真下の升がふさがっていても、となりから始める
            for (dx, dz) in [(0, 0)].into_iter().chain(WAYS) {
                if let Some(i) = nav.visit(&bins, x + dx, z + dz, spawn.at.y, 0.4, &mut waiting) {
                    waiting.push(i);
                    break;
                }
            }
        }
        while let Some(i) = waiting.pop() {
            let at = nav.nodes[i as usize].at;
            let (x, z) = nav.cell(at);
            for (way, (dx, dz)) in WAYS.into_iter().enumerate() {
                let reach = if dx != 0 && dz != 0 { 0.50 } else { 0.36 };
                if let Some(other) = nav.visit(&bins, x + dx, z + dz, at.y, reach, &mut waiting) {
                    nav.nodes[i as usize].links[way] = other;
                }
            }
        }
        // 角を斜めに通り抜けないようにし、片方からしか行けないつながりも外す
        let keep: Vec<[u32; 8]> = nav.nodes.iter().enumerate().map(|(i, node)| core::array::from_fn(|way| {
            let other = node.links[way];
            let sides = way % 2 == 0 || node.links[way - 1] != NONE && node.links[(way + 1) % 8] != NONE;
            if other != NONE && sides && nav.nodes[other as usize].links[(way + 4) % 8] == i as u32 { other } else { NONE }
        })).collect();
        nav.nodes.iter_mut().zip(keep).for_each(|(node, links)| node.links = links);
        nav
    }

    fn cell(&self, p: Vec3) -> (i32, i32) {
        (crate::math::floor((p.x - self.corner.0) / CELL) as i32, crate::math::floor((p.z - self.corner.1) / CELL) as i32)
    }

    fn column(&self, x: i32, z: i32) -> impl Iterator<Item = u32> + '_ {
        let inside = (0..self.size.0).contains(&x) && (0..self.size.1).contains(&z);
        let mut at = if inside { self.heads[(z * self.size.0 + x) as usize] } else { NONE };
        core::iter::from_fn(move || {
            let here = at;
            (here != NONE).then(|| {
                at = self.next[here as usize];
                here
            })
        })
    }

    // その升に立てれば番号を返す。初めての所は waiting に足す
    fn visit(&mut self, bins: &Bins, x: i32, z: i32, y: f32, reach: f32, waiting: &mut Vec<u32>) -> Option<u32> {
        if !(0..self.size.0).contains(&x) || !(0..self.size.1).contains(&z) {
            return None;
        }
        if let Some(i) = self.column(x, z).find(|i| (self.nodes[*i as usize].at.y - y).abs() <= reach) {
            return Some(i);
        }
        let (px, pz) = (self.corner.0 + (x as f32 + 0.5) * CELL, self.corner.1 + (z as f32 + 0.5) * CELL);
        let at = v3(px, bins.floor(px, pz, y, reach)?, pz);
        if !bins.free(at) {
            return None;
        }
        let index = self.nodes.len() as u32;
        let head = &mut self.heads[(z * self.size.0 + x) as usize];
        self.next.push(core::mem::replace(head, index));
        let patch = (crate::math::floor(at.x / 6.0) as i32 as u32).wrapping_mul(73_856_093) ^ (crate::math::floor(at.z / 6.0) as i32 as u32).wrapping_mul(19_349_663);
        self.nodes.push(Node { at, links: [NONE; 8], patch });
        waiting.push(index);
        Some(index)
    }

    // p に一番近い、立てる所
    pub fn nearest(&self, p: Vec3) -> Option<u32> {
        let (x, z) = self.cell(p);
        let gap = |i: u32| {
            let d = self.nodes[i as usize].at - p;
            d.x * d.x + d.z * d.z + d.y * d.y * 4.0
        };
        (0..12).find_map(|ring: i32| {
            let cells = (-ring..=ring).flat_map(move |dz| (-ring..=ring).filter(move |dx| dx.abs().max(dz.abs()) == ring).map(move |dx| (dx, dz)));
            cells.flat_map(|(dx, dz)| self.column(x + dx, z + dz)).filter(|i| (self.nodes[*i as usize].at.y - p.y).abs() < 1.2).min_by(|a, b| gap(*a).total_cmp(&gap(*b)))
        })
    }

    // まっすぐ歩いて行けるか
    fn straight(&self, from: u32, to: u32) -> bool {
        let ((x0, z0), (x1, z1)) = (self.cell(self.nodes[from as usize].at), self.cell(self.nodes[to as usize].at));
        let count = (x1 - x0).abs().max((z1 - z0).abs());
        let (mut at, mut here) = (from, (x0, z0));
        for i in 1..=count {
            let between = |a: i32, b: i32| a + libm::roundf((b - a) as f32 * i as f32 / count as f32) as i32;
            let next = (between(x0, x1), between(z0, z1));
            let way = WAYS.iter().position(|way| *way == (next.0 - here.0, next.1 - here.1));
            let Some(way) = way else { return false };
            at = self.nodes[at as usize].links[way];
            if at == NONE {
                return false;
            }
            here = next;
        }
        at == to
    }

    // from から、すべての所まで歩く距離。行けない所は f32::MAX
    pub fn spread(&self, from: Vec3) -> Vec<f32> {
        let mut costs = vec![f32::MAX; self.nodes.len()];
        let Some(start) = self.nearest(from) else { return costs };
        let mut heap = BinaryHeap::new();
        costs[start as usize] = 0.0;
        heap.push(Reverse((0u32, start)));
        while let Some(Reverse((rank, i))) = heap.pop() {
            let cost = costs[i as usize];
            if rank > (cost * 256.0) as u32 + 1 {
                continue;
            }
            for (way, &other) in self.nodes[i as usize].links.iter().enumerate() {
                let total = cost + if way % 2 == 0 { CELL } else { CELL * core::f32::consts::SQRT_2 };
                if other != NONE && total < costs[other as usize] {
                    costs[other as usize] = total;
                    heap.push(Reverse(((total * 256.0) as u32, other)));
                }
            }
        }
        costs
    }

    // 曲がる所だけを並べた道。seed が違うと、別の道を選びやすい
    pub fn path(&self, from: Vec3, to: Vec3, seed: u32) -> Option<Vec<Vec3>> {
        let (start, goal) = (self.nearest(from)?, self.nearest(to)?);
        let end = self.nodes[goal as usize].at;
        let mut costs = vec![f32::MAX; self.nodes.len()];
        let mut before = vec![NONE; self.nodes.len()];
        let mut heap = BinaryHeap::new();
        let key = |cost: f32, i: u32| Reverse(((cost * 256.0) as u32, i));
        costs[start as usize] = 0.0;
        heap.push(key(0.0, start));
        while let Some(Reverse((rank, i))) = heap.pop() {
            if i == goal {
                break;
            }
            let node = &self.nodes[i as usize];
            let cost = costs[i as usize];
            if rank > ((cost + (end - node.at).length()) * 256.0) as u32 + 1 {
                continue; // もっと近い道が、先に見つかっている
            }
            for (way, &other) in node.links.iter().enumerate() {
                if other == NONE {
                    continue;
                }
                let next = &self.nodes[other as usize];
                let step = if way % 2 == 0 { CELL } else { CELL * core::f32::consts::SQRT_2 };
                // 6 m 四方ごとに、通りにくさを変える
                let place = next.patch ^ seed.wrapping_mul(83_492_791);
                let place = (place ^ place >> 13).wrapping_mul(1_274_126_177) >> 24;
                let rough = if seed == 0 { 1.0 } else { 1.0 + place as f32 / 255.0 * 0.9 };
                let total = cost + step * (rough + next.edge() as i32 as f32 * 0.6);
                if total < costs[other as usize] {
                    costs[other as usize] = total;
                    before[other as usize] = i;
                    heap.push(key(total + (end - next.at).length(), other));
                }
            }
        }
        if costs[goal as usize] == f32::MAX {
            return None;
        }
        let mut all = vec![goal];
        while let Some(&i) = all.last().filter(|i| **i != start) {
            all.push(before[i as usize]);
        }
        all.reverse();
        let mut path = vec![self.nodes[start as usize].at];
        let mut at = 0;
        while at + 1 < all.len() {
            let mut next = at + 1;
            while next + 1 < all.len() && next - at < 60 && self.straight(all[at], all[next + 1]) {
                next += 1;
            }
            path.push(self.nodes[all[next] as usize].at);
            at = next;
        }
        Some(path)
    }
}

// 立つ所 at から watch を見張るとき、1 歩横にずれれば隠れられるか
pub fn covered(scene: &Scene, at: Vec3, watch: Vec3) -> bool {
    let eye = at + v3(0.0, 1.5, 0.0);
    let way = v3(watch.x - at.x, 0.0, watch.z - at.z).unit();
    let side = v3(way.z, 0.0, -way.x) * 1.2;
    // ずれた所のすぐ前に、壁や箱があるか
    [side, -side].into_iter().any(|side| sees(scene, eye, eye + side) && scene.trace(eye + side, way, 2.5).is_some())
}

// 手の届く所に、背丈ほどの壁があるか
pub fn walled(scene: &Scene, at: Vec3) -> bool {
    let chest = at + v3(0.0, 1.3, 0.0);
    [v3(1.0, 0.0, 0.0), v3(-1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(0.0, 0.0, -1.0)].into_iter().any(|way| scene.trace(chest, way, 1.6).is_some())
}

// 2 点の間に立体がないか
pub fn sees(scene: &Scene, from: Vec3, to: Vec3) -> bool {
    let way = to - from;
    let far = way.length();
    far < 0.01 || scene.cast(from, way * (1.0 / far), far, true).is_none()
}
