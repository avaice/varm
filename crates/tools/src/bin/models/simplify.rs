// 形の三角形を減らす。辺を、ずれの小さい順に 1 つずつ 1 点へつぶしていく。模様の割り付けは unwrap が作り直す
use super::tree::{blend, closest};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use varm::math::{Vec3, v3};
use varm::model::Mesh;

// 模様の継ぎ目で分かれた頂点を、1 つの点にまとめた形
#[derive(Clone, Default)]
pub struct Net {
    pub places: Vec<Vec3>,
    pub faces: Vec<[u32; 3]>,
    pub marks: Vec<bool>, // 面ごとの印。印の違う面の境目は、なるべく動かさない
    pub needs: Vec<f32>,  // 面ごとの大事さ。1 で普通。めったに見えない面は小さくして、粗くする
    pub roots: Vec<Vec<u32>>, // 面ごとの、代わりをしている元の面（と、そのまわり）の番号。模様や法線を、重なった別の物から拾わないために使う
}

impl Net {
    pub fn new(mesh: &Mesh, mark: &dyn Fn(usize) -> bool, need: &dyn Fn(usize) -> f32) -> Net {
        let mut found = HashMap::new();
        let mut places = Vec::new();
        let whose: Vec<u32> = mesh.corners.iter().map(|c| {
            let key = [c.at.x, c.at.y, c.at.z].map(|v| (v * 20000.0).round() as i32);
            *found.entry(key).or_insert_with(|| {
                places.push(c.at);
                places.len() as u32 - 1
            })
        }).collect();
        let mut net = Net { places, ..Net::default() };
        for (i, face) in mesh.faces.iter().map(|f| f.map(|i| whose[i as usize])).enumerate() {
            let [a, b, c] = face;
            if a != b && b != c && c != a {
                net.faces.push(face);
                net.marks.push(mark(i));
                net.needs.push(need(i));
                net.roots.push(vec![i as u32]);
            }
        }
        net
    }

    pub fn corners(&self, face: usize) -> [Vec3; 3] {
        self.faces[face].map(|p| self.places[p as usize])
    }

    // 向きと面積
    pub fn facing(&self, face: usize) -> (Vec3, f32) {
        let [a, b, c] = self.corners(face);
        let turn = (b - a).cross(c - a);
        let long = turn.length();
        (turn * (1.0 / long.max(1e-12)), long * 0.5)
    }

    // 元の面の番号で選んだ面だけの形
    pub fn only(&self, keep: &dyn Fn(u32) -> bool) -> Net {
        self.pick((0..self.faces.len()).filter(|face| keep(self.roots[*face][0])), |face| self.roots[face].clone())
    }

    // 選んだ面だけの形。roots は、面の代わりをしている元の面
    fn pick(&self, faces: impl Iterator<Item = usize>, roots: impl Fn(usize) -> Vec<u32>) -> Net {
        let mut place = HashMap::new();
        let mut net = Net::default();
        for face in faces {
            net.marks.push(self.marks[face]);
            net.needs.push(self.needs[face]);
            net.roots.push(roots(face));
            net.faces.push(self.faces[face].map(|p| *place.entry(p).or_insert_with(|| {
                net.places.push(self.places[p as usize]);
                net.places.len() as u32 - 1
            })));
        }
        net
    }
}

// 平面の集まりから離れた距離の 2 乗の和（面積の重み付き）
#[derive(Clone, Copy, Default)]
struct Quadric {
    a: [f64; 10],
    weight: f64,
}

fn wide(v: Vec3) -> [f64; 3] {
    [v.x as f64, v.y as f64, v.z as f64]
}

impl Quadric {
    fn plane(normal: Vec3, at: Vec3, weight: f64) -> Quadric {
        let ([x, y, z], at) = (wide(normal), wide(at));
        let d = -(x * at[0] + y * at[1] + z * at[2]);
        Quadric { a: [x * x, x * y, x * z, x * d, y * y, y * z, y * d, z * z, z * d, d * d].map(|v| v * weight), weight }
    }

    fn add(&mut self, other: &Quadric) {
        self.a.iter_mut().zip(other.a).for_each(|(a, b)| *a += b);
        self.weight += other.weight;
    }

    // p が平面からどれだけ離れているか（m、2 乗平均の平方根）
    fn at(&self, p: Vec3) -> f32 {
        let ([x, y, z], a) = (wide(p), &self.a);
        let sum = x * (x * a[0] + 2.0 * (y * a[1] + z * a[2] + a[3])) + y * (y * a[4] + 2.0 * (z * a[5] + a[6])) + z * (z * a[7] + 2.0 * a[8]) + a[9];
        (sum.max(0.0) / self.weight.max(1e-12)).sqrt() as f32
    }

    // 一番離れていない点。平らで決まらない向きは、near に近い所にする
    fn best(&self, near: Vec3) -> Vec3 {
        let (a, soft, near) = (&self.a, self.weight * 0.004, wide(near));
        let (xx, yy, zz, xy, xz, yz) = (a[0] + soft, a[4] + soft, a[7] + soft, a[1], a[2], a[5]);
        let b = [soft * near[0] - a[3], soft * near[1] - a[6], soft * near[2] - a[8]];
        let (p, q, r) = (yy * zz - yz * yz, xz * yz - xy * zz, xy * yz - xz * yy);
        let det = xx * p + xy * q + xz * r;
        let (s, t, u) = (xx * zz - xz * xz, xy * xz - xx * yz, xx * yy - xy * xy);
        let solve = [p * b[0] + q * b[1] + r * b[2], q * b[0] + s * b[1] + t * b[2], r * b[0] + t * b[1] + u * b[2]].map(|v| (v / det.max(1e-300)) as f32);
        v3(solve[0], solve[1], solve[2])
    }
}

// 辺 (a, b) を place へつぶす候補。ずれの小さい順に取り出す
struct Fold {
    cost: f32,
    ends: (u32, u32),
    made: (u32, u32), // 作ったときの、2 点の版
}

impl PartialEq for Fold {
    fn eq(&self, other: &Fold) -> bool { self.cmp(other) == Ordering::Equal }
}
impl Eq for Fold {}
impl PartialOrd for Fold {
    fn partial_cmp(&self, other: &Fold) -> Option<Ordering> { Some(self.cmp(other)) }
}
impl Ord for Fold {
    fn cmp(&self, other: &Fold) -> Ordering {
        other.cost.total_cmp(&self.cost).then_with(|| other.ends.cmp(&self.ends))
    }
}

pub struct Simplifier {
    net: Net,
    alive: Vec<bool>,
    around: Vec<Vec<u32>>, // 点ごとの、まわりの面
    quadrics: Vec<Quadric>,
    seeds: Vec<(Vec3, f32, Vec<u32>)>, // 元の頂点と、大事さと、まわりの元の面
    crowds: Vec<Vec<u32>>, // 面ごとの、その面が表している元の頂点の番号
    versions: Vec<u32>,
    heap: BinaryHeap<Fold>,
}

impl Simplifier {
    // every 点に 1 点を、面からのずれを測る点にする。細かい升目から作った形では、全部の点を調べなくても分かる
    pub fn new(net: Net, every: usize) -> Simplifier {
        let count = net.places.len();
        let mut s = Simplifier { alive: vec![true; net.faces.len()], around: vec![Vec::new(); count], quadrics: vec![Quadric::default(); count], seeds: Vec::new(), crowds: vec![Vec::new(); net.faces.len()], versions: vec![0; count], heap: BinaryHeap::new(), net };
        let mut edges: HashMap<(u32, u32), [u32; 2]> = HashMap::new(); // 辺ごとの、印のない面と、ある面の数
        let ends = |face: [u32; 3], k: usize| (face[k], face[(k + 1) % 3]);
        for (i, face) in s.net.faces.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = ends(*face, k);
                edges.entry((a.min(b), a.max(b))).or_default()[s.net.marks[i] as usize] += 1;
                s.around[a as usize].push(i as u32);
            }
        }
        for (i, face) in s.net.faces.iter().enumerate() {
            let (normal, area) = s.net.facing(i);
            let need = s.net.needs[i] as f64;
            let own = Quadric { weight: area as f64, ..Quadric::plane(normal, s.net.places[face[0] as usize], area as f64 * need * need) };
            face.iter().for_each(|p| s.quadrics[*p as usize].add(&own));
            // 向こう側に面のない辺と、印の境目は、辺に沿ってだけ動かす
            for (p, q) in (0..3).map(|k| ends(*face, k)).filter(|(p, q)| edges[&(*p.min(q), *p.max(q))].contains(&1)) {
                let (a, b) = (s.net.places[p as usize], s.net.places[q as usize]);
                let long = (b - a).length() as f64;
                let wall = Quadric { weight: 0.0, ..Quadric::plane((b - a).cross(normal).unit(), a, long * long * 2.0) };
                s.quadrics[p as usize].add(&wall);
                s.quadrics[q as usize].add(&wall);
            }
        }
        for (i, (at, around)) in s.net.places.iter().zip(&s.around).enumerate() {
            let need = around.iter().map(|f| s.net.needs[*f as usize]).fold(0.0, f32::max);
            s.seeds.push((*at, need, around.iter().flat_map(|f| s.net.roots[*f as usize].iter().copied()).collect()));
            if let Some(first) = around.first().filter(|_| i % every == 0) {
                s.crowds[*first as usize].push(i as u32);
            }
        }
        for (a, b) in edges.into_keys() {
            s.offer(a, b);
        }
        s
    }

    // 点のまわりの点と、つながる面の数
    fn neighbours(&self, point: u32) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        for p in self.around[point as usize].iter().flat_map(|f| self.net.faces[*f as usize]).filter(|p| *p != point) {
            match out.iter_mut().find(|(q, _)| *q == p) {
                Some((_, count)) => *count += 1,
                None => out.push((p, 1)),
            }
        }
        out
    }

    // 辺をつぶしてよければ、ずれと、つぶした先。平面からのずれだけでは、細い毛先が短くなっても 0 のままなので、
    // 元の頂点が、新しい面からどれだけ離れるかも調べる
    fn price(&self, a: u32, b: u32) -> Option<(f32, Vec3)> {
        const APART: f32 = 0.7; // 一番離れた頂点の距離を、平均のずれと比べるときに掛ける数
        let (mine, theirs) = (self.neighbours(a), self.neighbours(b));
        let shared = mine.iter().find(|(p, _)| *p == b)?.1;
        let edge = |near: &[(u32, u32)]| near.iter().any(|(_, count)| *count == 1);
        let (p, q) = (self.net.places[a as usize], self.net.places[b as usize]);
        let near = match (edge(&mine), edge(&theirs)) {
            (true, true) if shared == 2 => return None,
            (true, false) => vec![p],
            (false, true) => vec![q],
            _ => vec![(p + q) * 0.5, p, q],
        };
        let mut quadric = self.quadrics[a as usize];
        quadric.add(&self.quadrics[b as usize]);
        let best = quadric.best(near[0]);
        let best = ((best - near[0]).length() < (p - q).length()).then_some(best);
        // つぶした後に残る面と、動く頂点の番号
        let around = || self.around[a as usize].iter().chain(&self.around[b as usize]);
        let left: Vec<[u32; 3]> = around().map(|f| self.net.faces[*f as usize]).filter(|f| !(f.contains(&a) && f.contains(&b))).collect();
        let faces: Vec<([Vec3; 3], usize)> = left.iter().map(|f| {
            (f.map(|p| self.net.places[p as usize]), f.iter().position(|p| *p == a || *p == b).expect("離れた面です"))
        }).collect();
        // 薄い毛先では、表と裏が同じ 3 点を使うようになることがある。そうなった面は merge が消すので、残らないとみなす
        let after: Vec<[u32; 3]> = left.iter().map(|f| f.map(|p| if p == b { a } else { p })).collect();
        let stays: Vec<bool> = (0..after.len()).map(|i| !(0..after.len()).any(|k| k != i && after[i].iter().all(|p| after[k].contains(p)))).collect();
        let mut found: Option<(f32, Vec3)> = None;
        for place in best.into_iter().chain(near) {
            let limit = found.map_or(f32::MAX, |(cost, _)| cost);
            let cost = quadric.at(place);
            if cost >= limit {
                continue;
            }
            let moved = |(corners, k): &([Vec3; 3], usize)| std::array::from_fn(|i| if i == *k { place } else { corners[i] });
            // 裏返る面と、細くつぶれる面を作らない
            let bad = faces.iter().any(|face| {
                let turn = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a);
                let long = |t: [Vec3; 3]| (0..3).map(|k| t[(k + 1) % 3] - t[k]).map(|v| v.dot(v)).fold(0.0, f32::max);
                let (was, now) = (face.0, moved(face));
                let (before, after) = (turn(was), turn(now));
                let (from, to) = (before.length(), after.length());
                after.dot(before) < 0.2 * from * to || to < 0.04 * long(now) && to * long(was) < from * long(now)
            });
            if bad {
                continue;
            }
            let now: Vec<[Vec3; 3]> = faces.iter().zip(&stays).filter(|(_, stays)| **stays).map(|(face, _)| moved(face)).collect();
            let far = around().flat_map(|f| &self.crowds[*f as usize]).map(|i| {
                let (at, need, _) = &self.seeds[*i as usize];
                now.iter().map(|corners| (blend(closest(*at, *corners), *corners) - *at).length()).fold(f32::MAX, f32::min) * need
            }).try_fold(cost, |most, far| (far * APART < limit).then_some(most.max(far * APART)));
            if let Some(cost) = far {
                found = Some((cost, place));
            }
        }
        found
    }

    // 細い管や小さな穴がつぶれて、同じ 3 点を使う面が重なったら、片付ける。裏表なら両方、同じ向きなら片方を消す
    fn merge(&mut self, point: u32) {
        let mut i = 0;
        while let Some(&face) = self.around[point as usize].get(i) {
            let [a, b, c] = self.net.faces[face as usize];
            let twin = self.around[point as usize][i + 1..].iter().copied().find(|other| self.net.faces[*other as usize].iter().all(|p| [a, b, c].contains(p)));
            let Some(twin) = twin else {
                i += 1;
                continue;
            };
            let other = self.net.faces[twin as usize];
            let start = other.iter().position(|p| *p == a).unwrap_or(0);
            let same = other[(start + 1) % 3] == b;
            for gone in [Some(twin), (!same).then_some(face)].into_iter().flatten() {
                self.alive[gone as usize] = false;
                [a, b, c].iter().for_each(|p| self.around[*p as usize].retain(|f| *f != gone));
            }
            i = 0;
        }
    }

    fn offer(&mut self, a: u32, b: u32) {
        if let Some((cost, _)) = self.price(a, b) {
            self.heap.push(Fold { cost, ends: (a, b), made: (self.versions[a as usize], self.versions[b as usize]) });
        }
    }

    // ずれが limit（m）までのつぶし方を、全部する
    pub fn run(&mut self, limit: f32) {
        while self.heap.peek().is_some_and(|next| next.cost <= limit) {
            let Some(Fold { cost: before, ends: (a, b), made }) = self.heap.pop() else { return };
            if (self.versions[a as usize], self.versions[b as usize]) != made {
                continue;
            }
            // 2 点が同じ版でも、まわりの点が動いて、ずれが大きくなっていることがある
            let Some((cost, place)) = self.price(a, b) else { continue };
            if cost > before * 1.01 + 1e-7 {
                self.heap.push(Fold { cost, ends: (a, b), made });
                continue;
            }
            let faces: Vec<u32> = self.around[a as usize].iter().chain(&self.around[b as usize]).copied().collect();
            let crowd: Vec<u32> = faces.into_iter().flat_map(|f| std::mem::take(&mut self.crowds[f as usize])).collect();
            for face in std::mem::take(&mut self.around[b as usize]) {
                let points = self.net.faces[face as usize];
                if points.contains(&a) {
                    self.alive[face as usize] = false;
                    points.iter().for_each(|p| self.around[*p as usize].retain(|f| *f != face));
                } else {
                    self.net.faces[face as usize] = points.map(|p| if p == b { a } else { p });
                    self.around[a as usize].push(face);
                }
            }
            self.merge(a);
            self.net.places[a as usize] = place;
            for i in crowd {
                let at = self.seeds[i as usize].0;
                let far = |f: &u32| {
                    let corners = self.net.corners(*f as usize);
                    (blend(closest(at, corners), corners) - at).length()
                };
                if let Some(face) = self.around[a as usize].iter().copied().min_by(|f, g| far(f).total_cmp(&far(g))) {
                    self.crowds[face as usize].push(i);
                }
            }
            let moved = self.quadrics[b as usize];
            self.quadrics[a as usize].add(&moved);
            self.versions[a as usize] += 1;
            self.versions[b as usize] += 1;
            for (near, _) in self.neighbours(a) {
                self.offer(a, near);
            }
        }
    }

    // 残っている形。差し渡しが dust（m）より小さい離れ島は捨てる
    pub fn net(&self, dust: f32) -> Net {
        let mut root: Vec<u32> = (0..self.net.places.len() as u32).collect();
        fn find(root: &mut [u32], mut i: u32) -> u32 {
            while root[i as usize] != i {
                root[i as usize] = root[root[i as usize] as usize];
                i = root[i as usize];
            }
            i
        }
        let faces: Vec<usize> = (0..self.net.faces.len()).filter(|i| self.alive[*i]).collect();
        for [a, b, c] in faces.iter().map(|i| self.net.faces[*i]) {
            for p in [b, c] {
                let (x, y) = (find(&mut root, a), find(&mut root, p));
                root[x as usize] = y;
            }
        }
        let mut boxes: HashMap<u32, (Vec3, Vec3)> = HashMap::new();
        for p in faces.iter().flat_map(|i| self.net.faces[*i]) {
            let at = self.net.places[p as usize];
            let (low, high) = boxes.entry(find(&mut root, p)).or_insert((at, at));
            *low = v3(low.x.min(at.x), low.y.min(at.y), low.z.min(at.z));
            *high = v3(high.x.max(at.x), high.y.max(at.y), high.z.max(at.z));
        }
        let kept = faces.into_iter().filter(|i| {
            let (low, high) = boxes[&find(&mut root, self.net.faces[*i][0])];
            (high - low).length() >= dust
        });
        self.net.pick(kept, |face| {
            let near = self.net.faces[face].into_iter().flat_map(|p| &self.around[p as usize]);
            let mut roots: Vec<u32> = near.flat_map(|f| &self.crowds[*f as usize]).flat_map(|i| &self.seeds[*i as usize].2).copied().collect();
            roots.sort_unstable();
            roots.dedup();
            roots
        })
    }
}
