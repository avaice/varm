// 角を落とした箱と丸棒を組み合わせて、道具の形を作る
use std::f32::consts::TAU;
use varm::math::{Vec3, v3};
use varm::model::{Corner, Mesh};

#[derive(Default)]
pub struct Solid {
    corners: Vec<Corner>,
    faces: Vec<[u16; 3]>,
    pub level: usize, // 0 が一番細かい
}

// 箱や棒の端。中心と、横と縦の半分の幅
#[derive(Clone, Copy)]
pub struct End {
    pub at: Vec3,
    pub half: (f32, f32),
}

impl Solid {
    pub fn new(level: usize) -> Solid {
        Solid { level, ..Solid::default() }
    }

    pub fn finish(mut self, origin: Vec3) -> Mesh {
        self.corners.iter_mut().for_each(|c| c.at = c.at - origin);
        Mesh::new(self.corners, self.faces)
    }

    fn corner(&mut self, at: Vec3, normal: Vec3, stuff: u8) -> u16 {
        self.corners.push(Corner { at, normal, stuff, shade: 1.0, uv: [0; 2] });
        self.corners.len() as u16 - 1
    }

    // 表が normal の側に向くように、三角形を足す
    fn face(&mut self, [a, b, c]: [u16; 3], normal: Vec3) {
        let [p, q, r] = [a, b, c].map(|i| self.corners[i as usize].at);
        let turn = (q - p).cross(r - p);
        if turn.length() > 1e-9 {
            self.faces.push(if turn.dot(normal) > 0.0 { [a, b, c] } else { [a, c, b] });
        }
    }

    fn quad(&mut self, [a, b, c, d]: [u16; 4], normal: Vec3) {
        self.face([a, b, c], normal);
        self.face([a, c, d], normal);
    }

    // 2 つの端の間の箱。up は縦の向き、round は落とす角の幅
    pub fn beam(&mut self, from: End, to: End, up: Vec3, round: f32, stuff: u8) {
        let z = (to.at - from.at).unit();
        let x = up.cross(z).unit();
        let y = z.cross(x);
        let round = if self.level < 2 { round } else { 0.0 };
        let sign = |bit: usize| if bit == 0 { -1.0 } else { 1.0 };
        // 角ごとに、3 つの面の頂点を 1 つずつ置く
        let mut points = [[0u16; 3]; 8];
        for (i, own) in points.iter_mut().enumerate() {
            let (sx, sy, sz) = (sign(i & 1), sign(i >> 1 & 1), sign(i >> 2));
            let end = if i >> 2 == 0 { from } else { to };
            let tip = end.at + x * (sx * end.half.0) + y * (sy * end.half.1);
            let (ix, iy, iz) = (x * (-sx * round.min(end.half.0 * 0.9)), y * (-sy * round.min(end.half.1 * 0.9)), z * (-sz * round));
            *own = [
                self.corner(tip + iy + iz, x * sx, stuff),
                self.corner(tip + ix + iz, y * sy, stuff),
                self.corner(tip + ix + iy, z * sz, stuff),
            ];
        }
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let ways = [x, y, z];
            for side in 0..2 {
                let at = |a: usize, b: usize| side << axis | a << u | b << v;
                let normal = ways[axis] * sign(side);
                self.quad([at(0, 0), at(1, 0), at(1, 1), at(0, 1)].map(|i| points[i][axis]), normal);
                if round == 0.0 {
                    continue;
                }
                // となりの面との間の、落とした角
                for other in 0..2 {
                    let (a, b) = (side << axis | other << u, side << axis | other << u | 1 << v);
                    let normal = normal + ways[u] * sign(other);
                    self.quad([points[a][axis], points[b][axis], points[b][u], points[a][u]], normal);
                }
            }
        }
        if round > 0.0 {
            for (i, own) in points.into_iter().enumerate() {
                self.face(own, x * sign(i & 1) + y * sign(i >> 1 & 1) + z * sign(i >> 2));
            }
        }
    }

    // 端を順につないだ、角を落とした管。曲がっていても、つなぎ目に筋が出ない
    pub fn tube(&mut self, path: &[End], up: Vec3, round: f32, stuff: u8) {
        let count = path.len();
        let x = up.cross((path[count - 1].at - path[0].at).unit()).unit();
        let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]; // 1 周の順
        let ways: Vec<Vec3> = (0..count).map(|i| (path[(i + 1).min(count - 1)].at - path[i.saturating_sub(1)].at).unit()).collect();
        // 角ごとに、横の面と縦の面の頂点を 1 つずつ置く
        let rings: Vec<[[u16; 2]; 4]> = path.iter().zip(&ways).map(|(end, z)| {
            let y = z.cross(x);
            corners.map(|(sx, sy)| {
                let (wide, high) = end.half;
                [
                    self.corner(end.at + x * (sx * wide) + y * (sy * (high - round)), x * sx, stuff),
                    self.corner(end.at + x * (sx * (wide - round)) + y * (sy * high), y * sy, stuff),
                ]
            })
        }).collect();
        for (i, pair) in rings.windows(2).enumerate() {
            let y = ways[i].cross(x);
            for (k, (sx, sy)) in corners.into_iter().enumerate() {
                let next = (k + 1) % 4;
                let [own, other] = [k, next].map(|k| [pair[0][k], pair[1][k]]);
                self.quad([own[0][0], own[0][1], own[1][1], own[1][0]], x * sx + y * sy);
                // となりの角とは、横の面か縦の面を 1 枚でつなぐ
                let (side, normal) = if k % 2 == 0 { (1, y * sy) } else { (0, x * sx) };
                self.quad([own[0][side], other[0][side], other[1][side], own[1][side]], normal);
            }
        }
        for (ring, normal) in [(0, ways[0] * -1.0), (count - 1, ways[count - 1])] {
            let around = [(0, 0), (0, 1), (1, 1), (1, 0), (2, 0), (2, 1), (3, 1), (3, 0)].map(|(k, side)| {
                let at = self.corners[rings[ring][k][side] as usize].at;
                self.corner(at, normal, stuff)
            });
            (1..7).for_each(|k| self.face([around[0], around[k], around[k + 1]], normal));
        }
    }

    pub fn block(&mut self, at: Vec3, half: Vec3, round: f32, stuff: u8) {
        let end = |z: f32| End { at: at + v3(0.0, 0.0, z), half: (half.x, half.y) };
        self.beam(end(-half.z), end(half.z), v3(0.0, 1.0, 0.0), round, stuff);
    }

    // 点を結ぶ丸棒。点ごとに太さを変えられる
    pub fn rod(&mut self, path: &[(Vec3, f32)], stuff: u8) {
        let sides = [14, 10, 6, 4][self.level];
        let axis = (path[path.len() - 1].0 - path[0].0).unit();
        let x = axis.cross(if axis.y.abs() < 0.8 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) }).unit();
        let y = axis.cross(x);
        let way = |i: usize| {
            let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
            x * c + y * s
        };
        let mut last: Option<Vec<u16>> = None;
        for (k, (at, wide)) in path.iter().enumerate() {
            let (before, after) = (path[k.saturating_sub(1)], path[(k + 1).min(path.len() - 1)]);
            let slope = (before.1 - after.1) / (after.0 - before.0).length().max(1e-6);
            let ring: Vec<u16> = (0..sides).map(|i| self.corner(*at + way(i) * *wide, (way(i) + axis * slope).unit(), stuff)).collect();
            if let Some(last) = last {
                for i in 0..sides {
                    let next = (i + 1) % sides;
                    self.quad([last[i], last[next], ring[next], ring[i]], way(i) + way(next));
                }
            }
            last = Some(ring);
        }
        for (end, facing) in [(path[0], axis * -1.0), (path[path.len() - 1], axis)] {
            let ring: Vec<u16> = (0..sides).map(|i| self.corner(end.0 + way(i) * end.1, facing, stuff)).collect();
            (1..sides - 1).for_each(|i| self.face([ring[0], ring[i], ring[i + 1]], facing));
        }
    }

    // 横に寝かせた円盤。角を少し落とす
    pub fn disc(&mut self, at: Vec3, wide: f32, low: f32, high: f32, stuff: u8) {
        let sides = [40, 24, 14, 8][self.level];
        let way = |i: usize| {
            let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
            v3(c, 0.0, s)
        };
        let up = v3(0.0, 1.0, 0.0);
        let point = |i: usize, wide: f32, y: f32| v3(at.x, y, at.z) + way(i) * wide;
        let edge = (high - low).min(wide * 0.2) * 0.4;
        let top: Vec<u16> = (0..sides).map(|i| self.corner(point(i, wide - edge, high), up, stuff)).collect();
        let shoulder: Vec<u16> = (0..sides).map(|i| self.corner(point(i, wide, high - edge), way(i), stuff)).collect();
        let foot: Vec<u16> = (0..sides).map(|i| self.corner(point(i, wide, low), way(i), stuff)).collect();
        (1..sides - 1).for_each(|i| self.face([top[0], top[i], top[i + 1]], up));
        for i in 0..sides {
            let next = (i + 1) % sides;
            let out = way(i) + way(next);
            self.quad([top[i], top[next], shoulder[next], shoulder[i]], out + up);
            self.quad([shoulder[i], shoulder[next], foot[next], foot[i]], out);
        }
    }
}
