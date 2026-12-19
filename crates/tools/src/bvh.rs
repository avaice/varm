// 光の線に当たりそうな立体だけを選ぶための、箱の木
use varm::math::{Vec3, v3};
use varm::scene::Solid;

const LEAF: usize = 3; // 1 つの箱に残す立体の数

struct Node {
    min: Vec3,
    max: Vec3,
    from: usize, // 葉なら order の始まり、枝なら 2 つ目の子の番号（1 つ目は自分の次）
    count: usize, // 葉の立体の数。枝なら 0
    axis: usize, // 枝を分けた向き
}

pub struct Tree {
    nodes: Vec<Node>,
    order: Vec<usize>,
    boxes: Vec<(Vec3, Vec3)>, // 立体ごとの、少し広げた箱
}

pub struct Ray {
    from: Vec3,
    inverse: Vec3,
    back: [bool; 3], // 向きごとに、線が負の側へ進むか
}

impl Ray {
    pub fn new(from: Vec3, dir: Vec3) -> Ray {
        Ray { from, inverse: v3(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z), back: [dir.x < 0.0, dir.y < 0.0, dir.z < 0.0] }
    }

    fn meets(&self, min: Vec3, max: Vec3, limit: f32) -> bool {
        let (a, b) = ((min - self.from) * self.inverse, (max - self.from) * self.inverse);
        let near = a.x.min(b.x).max(a.y.min(b.y)).max(a.z.min(b.z));
        let end = a.x.max(b.x).min(a.y.max(b.y)).min(a.z.max(b.z));
        near <= end && end >= 0.0 && near <= limit
    }
}

impl Tree {
    pub fn new(solids: &[Solid]) -> Tree {
        let pad = v3(1e-3, 1e-3, 1e-3);
        let mut tree = Tree { nodes: Vec::new(), order: (0..solids.len()).collect(), boxes: solids.iter().map(|s| (s.min - pad, s.max + pad)).collect() };
        if !solids.is_empty() {
            tree.split(solids, 0, solids.len());
        }
        tree
    }

    fn split(&mut self, solids: &[Solid], from: usize, to: usize) {
        let mut bounds = (v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9));
        for &i in &self.order[from..to] {
            let (a, b) = (solids[i].min, solids[i].max);
            bounds.0 = v3(bounds.0.x.min(a.x), bounds.0.y.min(a.y), bounds.0.z.min(a.z));
            bounds.1 = v3(bounds.1.x.max(b.x), bounds.1.y.max(b.y), bounds.1.z.max(b.z));
        }
        let index = self.nodes.len();
        self.nodes.push(Node { min: bounds.0, max: bounds.1, from, count: to - from, axis: 0 });
        if to - from <= LEAF {
            return;
        }
        // 3 つの向きに並べてみて、箱の表面積と立体の数の積が一番小さくなる所で分ける
        let axis = |v: Vec3, axis: usize| [v.x, v.y, v.z][axis];
        let sort = |order: &mut [usize], way: usize| order.sort_by(|a, b| axis(solids[*a].min + solids[*a].max, way).total_cmp(&axis(solids[*b].min + solids[*b].max, way)));
        let areas = |list: &mut dyn Iterator<Item = usize>| -> Vec<f32> {
            let (mut min, mut max) = (v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9));
            list.map(|i| {
                let (a, b) = (solids[i].min, solids[i].max);
                (min, max) = (v3(min.x.min(a.x), min.y.min(a.y), min.z.min(a.z)), v3(max.x.max(b.x), max.y.max(b.y), max.z.max(b.z)));
                let size = max - min;
                size.x * size.y + size.y * size.z + size.z * size.x
            }).collect()
        };
        let count = to - from;
        let mut best = (f32::MAX, 0, 0);
        for way in 0..3 {
            sort(&mut self.order[from..to], way);
            let order = &self.order[from..to];
            let (left, right) = (areas(&mut order.iter().copied()), areas(&mut order.iter().rev().copied()));
            for i in 1..count {
                let cost = left[i - 1] * i as f32 + right[count - i - 1] * (count - i) as f32;
                if cost < best.0 {
                    best = (cost, way, i);
                }
            }
        }
        sort(&mut self.order[from..to], best.1);
        let middle = from + best.2;
        self.split(solids, from, middle);
        let second = self.nodes.len();
        self.split(solids, middle, to);
        (self.nodes[index].from, self.nodes[index].count, self.nodes[index].axis) = (second, 0, best.1);
    }

    // 点 p を含む箱の立体に、test が成り立つものがあるか
    pub fn any(&self, p: Vec3, test: impl Fn(usize) -> bool) -> bool {
        let holds = |node: &Node| p.x >= node.min.x && p.x <= node.max.x && p.y >= node.min.y && p.y <= node.max.y && p.z >= node.min.z && p.z <= node.max.z;
        let mut stack = [0usize; 64];
        let mut depth = !self.nodes.is_empty() as usize;
        while depth > 0 {
            depth -= 1;
            let index = stack[depth];
            let node = &self.nodes[index];
            if !holds(node) {
                continue;
            }
            if node.count > 0 {
                if self.order[node.from..node.from + node.count].iter().any(|solid| test(*solid)) {
                    return true;
                }
                continue;
            }
            (stack[depth], stack[depth + 1]) = (node.from, index + 1);
            depth += 2;
        }
        false
    }

    // 箱 min〜max に重なる箱の立体に、test が成り立つものがあるか
    pub fn touching(&self, min: Vec3, max: Vec3, test: impl Fn(usize) -> bool) -> bool {
        let holds = |node: &Node| min.x <= node.max.x && max.x >= node.min.x && min.y <= node.max.y && max.y >= node.min.y && min.z <= node.max.z && max.z >= node.min.z;
        let mut stack = [0usize; 64];
        let mut depth = !self.nodes.is_empty() as usize;
        while depth > 0 {
            depth -= 1;
            let index = stack[depth];
            let node = &self.nodes[index];
            if !holds(node) {
                continue;
            }
            if node.count > 0 {
                if self.order[node.from..node.from + node.count].iter().any(|solid| test(*solid)) {
                    return true;
                }
                continue;
            }
            (stack[depth], stack[depth + 1]) = (node.from, index + 1);
            depth += 2;
        }
        false
    }

    // 線が箱に当たる立体を visit に渡す。visit は、次から調べる距離の上限を返す（負なら終わり）
    pub fn each(&self, ray: &Ray, mut limit: f32, mut visit: impl FnMut(usize, f32) -> f32) {
        let mut stack = [0usize; 64];
        let mut depth = !self.nodes.is_empty() as usize;
        while depth > 0 {
            depth -= 1;
            let index = stack[depth];
            let node = &self.nodes[index];
            if !ray.meets(node.min, node.max, limit) {
                continue;
            }
            if node.count == 0 {
                // 線の進む側の子を先に調べる
                (stack[depth], stack[depth + 1]) = if ray.back[node.axis] { (index + 1, node.from) } else { (node.from, index + 1) };
                depth += 2;
                continue;
            }
            for &solid in &self.order[node.from..node.from + node.count] {
                let (min, max) = self.boxes[solid];
                if !ray.meets(min, max, limit) {
                    continue;
                }
                limit = visit(solid, limit);
                if limit < 0.0 {
                    return;
                }
            }
        }
    }
}
