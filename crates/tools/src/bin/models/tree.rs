// 形の三角形から、ある点に一番近い所や、光線に当たる面を速く探す
use varm::math::{Vec3, v3};

const DEPTH: usize = 64; // 枝分かれは半分ずつなので、面が何億あっても足りる

struct Node {
    low: Vec3,
    high: Vec3,
    from: u32,  // 葉なら order の始まり、枝なら子の番号（続く 2 つ）
    count: u32, // 葉の面の数。枝は 0
}

pub struct Tree {
    corners: Vec<[Vec3; 3]>,
    facing: Vec<Vec3>,
    order: Vec<u32>,
    nodes: Vec<Node>,
}

pub struct Hit {
    pub face: usize,
    pub part: [f32; 3], // 3 頂点の重み
    pub far: f32,
}

fn low(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z))
}

fn high(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z))
}

fn axis(v: Vec3, k: usize) -> f32 {
    [v.x, v.y, v.z][k]
}

// 三角形の上で、p に一番近い点の重み
pub fn closest(p: Vec3, [a, b, c]: [Vec3; 3]) -> [f32; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let t = d1 / (d1 - d3).max(1e-20);
        return [1.0 - t, t, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let t = d2 / (d2 - d6).max(1e-20);
        return [1.0 - t, 0.0, t];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let t = (d4 - d3) / (d4 - d3 + d5 - d6).max(1e-20);
        return [0.0, 1.0 - t, t];
    }
    let all = (va + vb + vc).max(1e-30);
    [va / all, vb / all, vc / all]
}

pub fn blend(part: [f32; 3], [a, b, c]: [Vec3; 3]) -> Vec3 {
    a * part[0] + b * part[1] + c * part[2]
}

// from から dir へ進む線が三角形に当たる所までの長さと、2 番目と 3 番目の頂点の重み
fn pierce(from: Vec3, dir: Vec3, [a, b, c]: [Vec3; 3]) -> Option<(f32, f32, f32)> {
    let (ab, ac) = (b - a, c - a);
    let p = dir.cross(ac);
    let det = ab.dot(p);
    if det.abs() < 1e-14 {
        return None;
    }
    let s = from - a;
    let u = s.dot(p) / det;
    let q = s.cross(ab);
    let v = dir.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| (ac.dot(q) / det, u, v))
}

impl Tree {
    pub fn new(corners: Vec<[Vec3; 3]>) -> Tree {
        let facing = corners.iter().map(|[a, b, c]| {
            let turn = (*b - *a).cross(*c - *a);
            turn * (1.0 / turn.length().max(1e-20))
        }).collect();
        let mut tree = Tree { order: (0..corners.len() as u32).collect(), corners, facing, nodes: Vec::new() };
        tree.nodes.push(Node { low: Vec3::default(), high: Vec3::default(), from: 0, count: 0 });
        tree.split(0, 0, tree.order.len());
        tree
    }

    pub fn count(&self) -> usize {
        self.corners.len()
    }

    pub fn corners(&self, face: usize) -> [Vec3; 3] {
        self.corners[face]
    }

    pub fn facing(&self, face: usize) -> Vec3 {
        self.facing[face]
    }

    fn split(&mut self, node: usize, from: usize, to: usize) {
        let points = || self.order[from..to].iter().flat_map(|f| self.corners[*f as usize]);
        let (lowest, highest) = points().fold((v3(9e9, 9e9, 9e9), v3(-9e9, -9e9, -9e9)), |(l, h), p| (low(l, p), high(h, p)));
        self.nodes[node] = Node { low: lowest, high: highest, from: from as u32, count: (to - from) as u32 };
        if to - from <= 4 {
            return;
        }
        let size = highest - lowest;
        let k = if size.x >= size.y && size.x >= size.z { 0 } else if size.y >= size.z { 1 } else { 2 };
        let middle = (from + to) / 2;
        let corners = &self.corners;
        let key = |f: &u32| corners[*f as usize].iter().map(|p| axis(*p, k)).sum::<f32>();
        self.order[from..to].select_nth_unstable_by(middle - from, |a, b| key(a).total_cmp(&key(b)));
        let child = self.nodes.len();
        for _ in 0..2 {
            self.nodes.push(Node { low: Vec3::default(), high: Vec3::default(), from: 0, count: 0 });
        }
        (self.nodes[node].from, self.nodes[node].count) = (child as u32, 0);
        self.split(child, from, middle);
        self.split(child + 1, middle, to);
    }

    // 面の、p に一番近い所と、比べるための遠さ（2 乗）。向きが facing と違う面は、その分だけ遠いとみなす（薄い布の裏側を選ばない）
    fn near(&self, face: u32, p: Vec3, facing: Vec3) -> (f32, Hit) {
        const TURN: f32 = 0.012; // 向きが 90 度違う面は、これだけ遠いとみなす（m）
        let corners = self.corners[face as usize];
        let part = closest(p, corners);
        let d = blend(part, corners) - p;
        let turn = (1.0 - self.facing[face as usize].dot(facing)) * TURN;
        (d.dot(d) + turn * turn, Hit { face: face as usize, part, far: d.length() })
    }

    // 選んだ面の中で、p の代わりになる所。p を通って面に垂直な線が、out だけ外から deep だけ中までの間で当たる、一番外の所。なければ一番近い所。
    // 減らした形の表面は、元の表面より奥にあることがあり、一番近い所を選ぶと、すぐ内側に隠れている物（前髪の裏など）の色を拾う
    pub fn stand_in(&self, faces: &[u32], p: Vec3, facing: Vec3, out: f32, deep: f32) -> Option<Hit> {
        let from = p + facing * out;
        let outer = faces.iter().filter(|face| self.facing[**face as usize].dot(facing) > 0.3).filter_map(|face| {
            let (far, u, v) = pierce(from, facing * -1.0, self.corners[*face as usize])?;
            (far > 0.0 && far < out + deep).then(|| Hit { face: *face as usize, part: [1.0 - u - v, u, v], far })
        }).min_by(|a, b| a.far.total_cmp(&b.far)).map(|hit| Hit { far: (hit.far - out).abs(), ..hit });
        outer.or_else(|| faces.iter().map(|face| self.near(*face, p, facing)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, hit)| hit))
    }

    // p に一番近い所
    pub fn nearest(&self, p: Vec3, facing: Vec3) -> Option<Hit> {
        let apart = |node: &Node| {
            let d = high(high(node.low - p, p - node.high), Vec3::default());
            d.dot(d)
        };
        let mut best: Option<Hit> = None;
        let mut limit = f32::MAX;
        let mut stack = [(0u32, 0.0f32); DEPTH];
        let mut left = 1;
        while left > 0 {
            left -= 1;
            let (at, far) = stack[left];
            if far >= limit {
                continue;
            }
            let node = &self.nodes[at as usize];
            if node.count == 0 {
                let [a, b] = [node.from, node.from + 1].map(|child| (child, apart(&self.nodes[child as usize])));
                (stack[left], stack[left + 1]) = if a.1 < b.1 { (b, a) } else { (a, b) };
                left += 2;
                continue;
            }
            for face in &self.order[node.from as usize..(node.from + node.count) as usize] {
                let (far, hit) = self.near(*face, p, facing);
                if far < limit {
                    (limit, best) = (far, Some(hit));
                }
            }
        }
        best
    }

    // from から dir へ、far までの間に面があるか
    pub fn blocked(&self, from: Vec3, dir: Vec3, far: f32) -> bool {
        self.first(from, dir, far, true) < far
    }

    // from から dir へ、最初の面までの距離。なければ far。any なら、どれか 1 つ見つけた所でやめる
    pub fn first(&self, from: Vec3, dir: Vec3, mut far: f32, any: bool) -> f32 {
        let turn = |v: f32| 1.0 / if v.abs() < 1e-9 { 1e-9 } else { v };
        let inverse = v3(turn(dir.x), turn(dir.y), turn(dir.z));
        let mut stack = [0u32; DEPTH];
        let mut left = 1;
        while left > 0 {
            left -= 1;
            let node = &self.nodes[stack[left] as usize];
            let (a, b) = ((node.low - from) * inverse, (node.high - from) * inverse);
            let (near, end) = (low(a, b), high(a, b));
            let (near, end) = (near.x.max(near.y).max(near.z).max(0.0), end.x.min(end.y).min(end.z).min(far));
            if near > end {
                continue;
            }
            if node.count == 0 {
                (stack[left], stack[left + 1]) = (node.from, node.from + 1);
                left += 2;
                continue;
            }
            for face in &self.order[node.from as usize..(node.from + node.count) as usize] {
                if let Some((t, ..)) = pierce(from, dir, self.corners[*face as usize]).filter(|hit| hit.0 > 0.0 && hit.0 < far) {
                    far = t;
                    if any {
                        return far;
                    }
                }
            }
        }
        far
    }
}

// 点のまわりの、reach（m）までの空き具合を、rays 本の光線で調べる。向きは、点ごとに回してばらつかせる
pub fn openness(tree: &Tree, at: Vec3, normal: Vec3, index: usize, rays: usize, reach: f32) -> f32 {
    let side = if normal.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) };
    let x = side.cross(normal).unit();
    let y = normal.cross(x);
    let spin = (index as u32).wrapping_mul(0x9E37_79B9) as f32 / 4_294_967_296.0;
    let from = at + normal * 0.0015;
    let open = (0..rays).filter(|i| {
        let far = ((*i as f32 + 0.5) / rays as f32).sqrt();
        let (s, c) = (*i as f32 * 2.399_963 + spin * std::f32::consts::TAU).sin_cos();
        !tree.blocked(from, x * (far * c) + y * (far * s) + normal * (1.0 - far * far).sqrt(), reach)
    }).count();
    open as f32 / rays as f32
}
