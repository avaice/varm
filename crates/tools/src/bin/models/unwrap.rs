// 形を、平らに近いまとまり（切れ端）に切り分けて、1 枚の模様の上に並べる
use super::simplify::Net;
use std::collections::{BinaryHeap, HashMap, HashSet};
use varm::math::{Vec3, v3};

const GROW: f32 = 0.60;  // 切れ端の向きとの差が、これ（cos）より小さい面までを足す
const KEEP: f32 = 0.42;  // でき上がった切れ端の向きとの差の限り
const CELL: usize = 4;   // 並べるときの升（画素）。縮めた模様でも、となりの切れ端と色が混ざらない
const MARGIN: f32 = 1.0; // 切れ端のまわりに空ける幅（画素）
const NONE: u32 = u32::MAX;

pub type Spots = [[f32; 2]; 3]; // 三角形の角の、模様の上の位置（画素）

pub struct Chart {
    pub part: usize,
    pub faces: Vec<u32>,
    pub own: Vec<Spots>, // faces ごとの、もとの模様での位置。空でなければ、もとの模様の画素をそのまま写す切れ端
    axes: [Vec3; 2], // 模様の横と縦の向き。1m が 1
    pub at: [f32; 2], // 並べた場所（画素）
    pub low: [f32; 2],
    high: [f32; 2],
    need: f32, // 細かさの割合。めったに見えない所は、粗くする
}

pub struct Layout {
    pub charts: Vec<Chart>,
    pub density: f32, // 1m あたりの画素
}

impl Chart {
    // index 番目の面の角の、模様の上での位置（画素）
    pub fn corners(&self, net: &Net, index: usize, density: f32) -> Spots {
        self.local(net, index, density).map(|p| [p[0] + self.at[0], p[1] + self.at[1]])
    }

    // 切れ端の左上から見た位置
    fn local(&self, net: &Net, index: usize, density: f32) -> Spots {
        match self.own.get(index) {
            Some(own) => own.map(|p| [0, 1].map(|k| p[k] - self.low[k])),
            None => net.corners(self.faces[index] as usize).map(|p| [0, 1].map(|k| (self.axes[k].dot(p) - self.low[k]) * density * self.need)),
        }
    }

    // もとの模様の画素を、向きも大きさも変えずに写す切れ端
    fn copied(part: usize, faces: Vec<u32>, own: Vec<Spots>) -> Chart {
        let points = || own.iter().flatten();
        let low = [0, 1].map(|k| points().map(|p| p[k]).fold(f32::MAX, f32::min).floor());
        let high = [0, 1].map(|k| points().map(|p| p[k]).fold(f32::MIN, f32::max).ceil());
        Chart { part, faces, own, axes: [Vec3::default(); 2], at: [0.0; 2], low, high, need: 1.0 }
    }

    // 切れ端の向きを決め、囲む四角が一番小さくなるように回す
    fn fit(&mut self, net: &Net, normal: Vec3) {
        let side = if normal.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) };
        let x = side.cross(normal).unit();
        let y = normal.cross(x);
        let mut points: Vec<u32> = self.faces.iter().flat_map(|f| net.faces[*f as usize]).collect();
        points.sort_unstable();
        points.dedup();
        let mut best = f32::MAX;
        for turn in 0..18 {
            let (s, c) = (turn as f32 * 5.0).to_radians().sin_cos();
            let axes = [x * c + y * s, y * c - x * s];
            let span = |axis: Vec3| points.iter().map(|p| axis.dot(net.places[*p as usize])).fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
            let (a, b) = (span(axes[0]), span(axes[1]));
            let area = (a.1 - a.0 + 0.004) * (b.1 - b.0 + 0.004);
            if area < best {
                best = area;
                (self.axes, self.low, self.high) = (axes, [a.0, b.0], [a.1, b.1]);
            }
        }
        // 高さの順に並べるので、縦長にしておく
        if self.high[0] - self.low[0] > self.high[1] - self.low[1] {
            self.axes = [self.axes[1], self.axes[0] * -1.0];
            (self.low, self.high) = ([self.low[1], -self.high[0]], [self.high[1], -self.low[0]]);
        }
    }

    // 占める升
    fn cells(&self, net: &Net, density: f32) -> (usize, usize, Vec<u64>) {
        let scale = if self.own.is_empty() { density * self.need } else { 1.0 };
        let size = [0, 1].map(|k| (((self.high[k] - self.low[k]) * scale + MARGIN * 2.0) / CELL as f32).ceil().max(1.0) as usize);
        let words = size[0].div_ceil(64);
        let mut cells = vec![0u64; words * size[1]];
        for index in 0..self.faces.len() {
            let corners = self.local(net, index, density).map(|p| p.map(|v| v + MARGIN));
            let span = |k: usize| {
                let (low, high) = corners.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[k]), h.max(p[k])));
                ((low - MARGIN).max(0.0) as usize / CELL, ((high + MARGIN) as usize / CELL).min(size[k] - 1))
            };
            let (xs, ys) = (span(0), span(1));
            for y in ys.0..=ys.1 {
                for x in xs.0..=xs.1 {
                    // 升が三角形の外側の余白にも掛からなければ、使わない
                    let middle = [x, y].map(|v| (v as f32 + 0.5) * CELL as f32);
                    let apart = (0..3).map(|k| {
                        let (a, b) = (corners[k], corners[(k + 1) % 3]);
                        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                        ((middle[0] - a[0]) * dy - (middle[1] - a[1]) * dx) / dx.hypot(dy).max(1e-6)
                    });
                    let turn = (corners[1][0] - corners[0][0]) * (corners[2][1] - corners[0][1]) - (corners[2][0] - corners[0][0]) * (corners[1][1] - corners[0][1]);
                    if apart.map(|v| v * turn.signum()).fold(f32::MIN, f32::max) < CELL as f32 * 0.71 + MARGIN {
                        cells[y * words + x / 64] |= 1 << (x % 64);
                    }
                }
            }
        }
        (size[0], size[1], cells)
    }
}

// つながった面を、向きの近い順に足していく。own は面ごとの、もとの模様をそのまま写すときの位置
fn charts(part: usize, net: &Net, own: &[Option<Spots>]) -> Vec<Chart> {
    let own = |face: u32| own.get(face as usize).copied().flatten();
    let facing: Vec<(Vec3, f32)> = (0..net.faces.len()).map(|i| net.facing(i)).collect();
    let mut edges: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for (i, face) in net.faces.iter().enumerate().filter(|(i, _)| !net.marks[*i]) {
        for k in 0..3 {
            let (a, b) = (face[k], face[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i as u32);
        }
    }
    let mut across = vec![[NONE; 3]; net.faces.len()];
    for (i, face) in net.faces.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (face[k], face[(k + 1) % 3]);
            if let Some(&[x, y]) = edges.get(&(a.min(b), a.max(b))).map(|v| &v[..]) {
                across[i][k] = if x == i as u32 { y } else { x };
            }
        }
    }
    let mut owner = vec![NONE; net.faces.len()];
    // もとの模様を写す面は、もとの模様の上でもつながっている物どうしでまとめる
    let mut copied: Vec<Chart> = Vec::new();
    for seed in (0..net.faces.len() as u32).filter(|i| own(*i).is_some()) {
        let mut faces = Vec::new();
        let mut left = vec![seed];
        while let Some(face) = left.pop() {
            if owner[face as usize] != NONE {
                continue;
            }
            owner[face as usize] = 0;
            faces.push(face);
            let spots = |face: u32| net.faces[face as usize].into_iter().zip(own(face).unwrap());
            left.extend(across[face as usize].into_iter().filter(|n| *n != NONE && owner[*n as usize] == NONE && own(*n).is_some()).filter(|next| {
                spots(face).all(|(p, a)| spots(*next).filter(|(q, _)| *q == p).all(|(_, b)| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 0.1))
            }));
        }
        if !faces.is_empty() {
            let own = faces.iter().filter_map(|f| own(*f)).collect();
            copied.push(Chart::copied(part, faces, own));
        }
    }
    owner.fill(NONE);
    let mut made: Vec<(Vec<u32>, Vec3)> = Vec::new();
    let mut order: Vec<u32> = (0..net.faces.len() as u32).filter(|i| !net.marks[*i as usize] && own(*i).is_none()).collect();
    order.sort_by(|a, b| facing[*b as usize].1.total_cmp(&facing[*a as usize].1));
    let mut left = order;
    while !left.is_empty() {
        for seed in &left {
            if owner[*seed as usize] != NONE {
                continue;
            }
            let id = made.len() as u32;
            let (mut faces, mut sum) = (Vec::new(), facing[*seed as usize].0 * 1e-9);
            let mut heap = BinaryHeap::from([(i32::MAX, *seed)]);
            while let Some((_, face)) = heap.pop() {
                let (normal, area) = facing[face as usize];
                if owner[face as usize] != NONE || normal.dot(sum.unit()) < GROW && !faces.is_empty() {
                    continue;
                }
                owner[face as usize] = id;
                faces.push(face);
                sum = sum + normal * area.max(1e-9);
                for next in across[face as usize].into_iter().filter(|n| *n != NONE && owner[*n as usize] == NONE && own(*n).is_none()) {
                    heap.push(((facing[next as usize].0.dot(sum.unit()) * 1000.0) as i32, next));
                }
            }
            made.push((faces, sum.unit()));
        }
        // 後から向きがずれて、裏に近くなった面は、切り離してやり直す
        left.clear();
        for (faces, normal) in &mut made {
            if faces.len() > 1 {
                faces.retain(|f| {
                    let keep = facing[*f as usize].0.dot(*normal) >= KEEP;
                    if !keep {
                        owner[*f as usize] = NONE;
                        left.push(*f);
                    }
                    keep
                });
            }
        }
    }
    // 小さい切れ端は、向きの合うとなりへ足す
    let mut small: Vec<usize> = (0..made.len()).collect();
    small.sort_by_key(|i| made[*i].0.len());
    for i in small {
        let faces = made[i].0.clone();
        if faces.is_empty() || faces.len() > 24 {
            continue;
        }
        let mut votes: HashMap<u32, usize> = HashMap::new();
        for next in faces.iter().flat_map(|f| across[*f as usize]).filter(|n| *n != NONE && own(*n).is_none()) {
            *votes.entry(owner[next as usize]).or_default() += 1;
        }
        let fits = |id: &u32| *id != i as u32 && faces.iter().all(|f| facing[*f as usize].0.dot(made[*id as usize].1) >= KEEP);
        if let Some(id) = votes.iter().filter(|(id, _)| fits(id)).max_by_key(|(id, count)| (**count, **id)).map(|(id, _)| *id) {
            faces.iter().for_each(|f| owner[*f as usize] = id);
            made[i].0.clear();
            made[id as usize].0.extend(faces);
        }
    }
    made.into_iter().filter(|(faces, _)| !faces.is_empty()).flat_map(|(faces, normal)| {
        // 平らにすると重なる面は、別の切れ端にする
        let mut out = Vec::new();
        let mut rest = faces;
        while !rest.is_empty() {
            let mut chart = Chart { part, faces: Vec::new(), own: Vec::new(), axes: [Vec3::default(); 2], at: [0.0; 2], low: [0.0; 2], high: [0.0; 2], need: 1.0 };
            chart.faces = rest.clone();
            chart.fit(net, normal);
            let mut used: HashSet<(i32, i32)> = HashSet::new();
            let mut over = Vec::new();
            chart.faces.retain(|face| {
                const FINE: f32 = 700.0; // 重なりを調べる細かさ（1m あたり）
                let p = net.corners(*face as usize).map(|p| [0, 1].map(|k| chart.axes[k].dot(p) * FINE));
                let (xs, ys) = ([p[0][0], p[1][0], p[2][0]], [p[0][1], p[1][1], p[2][1]]);
                let span = |v: [f32; 3]| (v[0].min(v[1]).min(v[2]).ceil() as i32, v[0].max(v[1]).max(v[2]).floor() as i32);
                let side = |a: [f32; 2], b: [f32; 2], x: f32, y: f32| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
                let turn = side(p[0], p[1], p[2][0], p[2][1]);
                let mut spots = Vec::new();
                for y in span(ys).0..=span(ys).1 {
                    for x in span(xs).0..=span(xs).1 {
                        if (0..3).all(|k| side(p[k], p[(k + 1) % 3], x as f32, y as f32) * turn.signum() > 0.0) {
                            spots.push((x, y));
                        }
                    }
                }
                let clash = spots.iter().filter(|s| used.contains(s)).count();
                if clash > 0 {
                    over.push(*face);
                    return false;
                }
                used.extend(spots);
                true
            });
            chart.fit(net, normal);
            let (sum, area) = chart.faces.iter().map(|f| (net.needs[*f as usize], net.facing(*f as usize).1 + 1e-9)).fold((0.0, 0.0), |(s, a), (need, area)| (s + need * area, a + area));
            chart.need = sum / area;
            rest = over;
            out.push(chart);
        }
        out
    }).chain(copied).collect()
}

// 全部の切れ端を、大きい順に、空いている一番上の左へ置く
fn pack(charts: &mut [Chart], nets: &[Net], density: f32, size: usize) -> bool {
    let wide = size / CELL;
    let words = wide.div_ceil(64);
    let mut used = vec![0u64; words * wide];
    let mut shapes: Vec<(usize, usize, usize, Vec<u64>)> = charts.iter().enumerate().map(|(i, chart)| {
        let (w, h, cells) = chart.cells(&nets[chart.part], density);
        (i, w, h, cells)
    }).collect();
    shapes.sort_by_key(|(i, w, h, _)| (std::cmp::Reverse((*h, *w)), *i));
    let mut lowest: HashMap<(usize, usize), usize> = HashMap::new(); // 同じ大きさの物は、前に置けた段より上には入らない
    for (i, w, h, cells) in &shapes {
        if *w > wide || *h > wide {
            return false;
        }
        let own = w.div_ceil(64);
        let from = lowest.get(&(*w, *h)).copied().unwrap_or(0);
        let fits = |x: usize, y: usize| (0..*h).all(|row| (0..own).all(|k| {
            let bits = cells[row * own + k];
            let line = &used[(y + row) * words..][..words];
            let at = x / 64 + k;
            bits << (x % 64) & line[at] == 0 && (x % 64 == 0 || at + 1 >= words || bits >> (64 - x % 64) & line[at + 1] == 0)
        }));
        let Some((x, y)) = (from..=wide - h).find_map(|y| (0..=wide - w).find(|x| fits(*x, y)).map(|x| (x, y))) else { return false };
        lowest.insert((*w, *h), y);
        for row in 0..*h {
            for k in 0..own {
                let bits = cells[row * own + k];
                let at = (y + row) * words + x / 64 + k;
                used[at] |= bits << (x % 64);
                if x % 64 != 0 && x / 64 + k + 1 < words {
                    used[at + 1] |= bits >> (64 - x % 64);
                }
            }
        }
        charts[*i].at = [x, y].map(|v| (v * CELL) as f32 + MARGIN);
    }
    true
}

// 印のある面は、並べない。own は、部位の面ごとの、もとの模様をそのまま写すときの位置
pub fn unwrap(nets: &[Net], own: &[Vec<Option<Spots>>], size: usize) -> Layout {
    let mut charts: Vec<Chart> = nets.iter().enumerate().flat_map(|(part, net)| charts(part, net, &own[part])).collect();
    let area: f32 = charts.iter().filter(|c| c.own.is_empty()).map(|c| (c.high[0] - c.low[0]) * (c.high[1] - c.low[1]) * c.need * c.need).sum();
    let mut density = size as f32 / area.sqrt() * 1.25;
    while !pack(&mut charts, nets, density, size) {
        density *= 0.96;
    }
    Layout { charts, density }
}
