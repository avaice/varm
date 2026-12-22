// 人物の元データ（cast/detail.py が、大きさを合わせて腕を構えさせた、数百万の三角形）。色と、細かい凹凸の陰を読む
use super::parallel::parallel;
use super::tree::{Tree, blend};
use std::path::Path;
use varm::math::{Vec3, v3};
use varm::model::{Atlas, Bone, Mesh};

pub struct Scan {
    tree: Tree,
    faces: Vec<[u32; 3]>,
    normals: Vec<Vec3>,
    open: Vec<f32>, // まわりの空き具合。0 で全部ふさがっている
    uv: Vec<[f32; 2]>,
    image: Paint,
    rims: Vec<bool>, // 開いた縁のすぐ近くの点
}

// 色の絵。<名前> に画素を RGB で、<名前>.size に幅と高さを書いておく
pub struct Paint {
    pub width: usize,
    pub height: usize,
    bytes: Vec<u8>,
}

impl Paint {
    pub fn read(dir: &Path, name: &str) -> Option<Paint> {
        let size: Vec<usize> = std::fs::read_to_string(dir.join(format!("{name}.size"))).ok()?.split_whitespace().map(|v| v.parse().unwrap()).collect();
        let bytes = std::fs::read(dir.join(name)).ok()?;
        assert_eq!(bytes.len(), size[0] * size[1] * 3, "{name} の大きさが合いません");
        Some(Paint { width: size[0], height: size[1], bytes })
    }

    pub fn of(atlas: &Atlas) -> Paint {
        Paint { width: atlas.width, height: atlas.height, bytes: atlas.levels[0].iter().flat_map(|p| [p >> 16, p >> 8, *p].map(|v| v as u8)).collect() }
    }

    pub fn sample(&self, uv: [f32; 2]) -> [f32; 3] {
        let Paint { width, height, bytes } = self;
        let at = [(uv[0], *width), (uv[1], *height)].map(|(v, size)| (v.rem_euclid(1.0) * size as f32 - 0.5).clamp(0.0, size as f32 - 1.001));
        let (x, y) = (at[0] as usize, at[1] as usize);
        let (s, t) = (at[0] - x as f32, at[1] - y as f32);
        [0, 1, 2].map(|k| {
            let row = |y: usize| bytes[(y * width + x) * 3 + k] as f32 * (1.0 - s) + bytes[(y * width + x + 1) * 3 + k] as f32 * s;
            row(y) * (1.0 - t) + row(y + 1) * t
        })
    }

    // その点のまわり 3×3 画素にある色の、一番小さい値と大きい値
    pub fn range(&self, uv: [f32; 2]) -> [(f32, f32); 3] {
        let Paint { width, height, bytes } = self;
        let [x, y] = [(uv[0], *width), (uv[1], *height)].map(|(v, size)| ((v.rem_euclid(1.0) * size as f32) as usize).clamp(1, size - 2));
        [0, 1, 2].map(|k| {
            (0..9).map(|i| bytes[((y + i / 3 - 1) * width + x + i % 3 - 1) * 3 + k] as f32).fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v), high.max(v)))
        })
    }
}

// 今の形から元データへの、なめらかなずれ。粗い升目から順に求めて、足し合わせる
pub struct Warp {
    bone: Bone,
    fields: Vec<Field>,
}

struct Field {
    low: Vec3,
    cell: f32,
    size: [usize; 3],
    moves: Vec<(Vec3, f32)>,
}

impl Field {
    // 点のまわりの 8 つの角の番号と、重み
    fn around(&self, p: Vec3) -> [(usize, f32); 8] {
        let q = (p - self.low) * (1.0 / self.cell);
        let at = [q.x, q.y, q.z];
        let from = [0, 1, 2].map(|k| (at[k].max(0.0) as usize).min(self.size[k] - 2));
        std::array::from_fn(|i| {
            let step = [i & 1, i >> 1 & 1, i >> 2];
            let index = [0, 1, 2].map(|k| from[k] + step[k]);
            let part = [0, 1, 2].map(|k| {
                let t = (at[k] - from[k] as f32).clamp(0.0, 1.0);
                if step[k] == 1 { t } else { 1.0 - t }
            });
            ((index[2] * self.size[1] + index[1]) * self.size[0] + index[0], part[0] * part[1] * part[2])
        })
    }
}

impl Warp {
    // 部位の座標の点の、元データの中での位置
    pub fn place(&self, p: Vec3) -> Vec3 {
        let shift = self.fields.iter().fold(Vec3::default(), |sum, field| field.around(p).into_iter().fold(sum, |sum, (i, part)| sum + field.moves[i].0 * part));
        self.bone.place(p) + shift
    }

    pub fn turn(&self, v: Vec3) -> Vec3 {
        self.bone.turn(v)
    }
}

// 元データの 1 点
pub struct Spot {
    pub color: [f32; 3],
    pub normal: Vec3,
    pub open: f32,
    pub far: f32,
    pub rim: f32, // 開いた縁への近さ（0〜1）
}

fn numbers(path: &Path) -> Vec<f32> {
    std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
}

impl Scan {
    pub fn read(dir: &Path) -> Scan {
        let places: Vec<Vec3> = numbers(&dir.join("posed")).chunks_exact(3).map(|p| v3(p[0], p[1], p[2])).collect();
        let uv: Vec<[f32; 2]> = numbers(&dir.join("uv")).chunks_exact(2).map(|p| [p[0], p[1]]).collect();
        let faces: Vec<[u32; 3]> = numbers(&dir.join("kept")).chunks_exact(3).map(|f| [f[0], f[1], f[2]].map(f32::to_bits)).collect();
        let image = Paint::read(dir, "color").expect("color がありません");
        // 模様の継ぎ目で分かれた頂点は、同じ場所のものをまとめて法線を計る
        let key = |p: Vec3| [p.x, p.y, p.z].map(|v| (v * 100_000.0).round() as i32);
        let mut sums = std::collections::HashMap::new();
        for face in &faces {
            let [a, b, c] = face.map(|i| places[i as usize]);
            let turn = (b - a).cross(c - a);
            for p in [a, b, c] {
                let sum = sums.entry(key(p)).or_insert(Vec3::default());
                *sum = *sum + turn;
            }
        }
        let normals: Vec<Vec3> = places.iter().map(|p| sums.get(&key(*p)).map_or(v3(0.0, 1.0, 0.0), |sum| *sum * (1.0 / sum.length().max(1e-20)))).collect();
        let tree = Tree::new(faces.iter().map(|f| f.map(|i| places[i as usize])).collect());
        const PIECE: usize = 4096;
        let open = parallel(places.len().div_ceil(PIECE), |piece| {
            (piece * PIECE..((piece + 1) * PIECE).min(places.len())).map(|i| openness(&tree, places[i], normals[i], i, 16, 0.25)).collect::<Vec<f32>>()
        }).concat();
        let rims = rims(&places, &faces);
        Scan { tree, faces, normals, open, uv, image, rims }
    }

    // 部位の形を、なめらかに曲げて元データに重ねる。返すのは、残ったずれ（真ん中の値、m）も
    pub fn warp(&self, mesh: &Mesh, bone: Bone) -> (Warp, f32) {
        let (low, high) = mesh.corners.iter().fold((mesh.corners[0].at, mesh.corners[0].at), |(l, h), c| {
            (v3(l.x.min(c.at.x), l.y.min(c.at.y), l.z.min(c.at.z)), v3(h.x.max(c.at.x), h.y.max(c.at.y), h.z.max(c.at.z)))
        });
        let mut warp = Warp { bone, fields: Vec::new() };
        let gap = |warp: &Warp, i: usize| {
            let p = warp.place(mesh.corners[i].at);
            let hit = self.tree.nearest(p, warp.turn(mesh.corners[i].normal)).expect("面のない元データです");
            (blend(hit.part, self.tree.corners(hit.face)) - p, self.tree.facing(hit.face), hit.far)
        };
        for (cell, limit, rounds) in [(0.16, 0.030, 3), (0.08, 0.020, 3), (0.04, 0.012, 3), (0.02, 0.007, 3)] {
            for _ in 0..rounds {
                let size = [high.x - low.x, high.y - low.y, high.z - low.z].map(|v| (v / cell) as usize + 2);
                let mut field = Field { low, cell, size, moves: vec![(Vec3::default(), 0.0); size[0] * size[1] * size[2]] };
                for i in 0..mesh.corners.len() {
                    let (offset, normal, far) = gap(&warp, i);
                    if far > limit || warp.turn(mesh.corners[i].normal).dot(normal) < 0.5 {
                        continue;
                    }
                    for (at, part) in field.around(mesh.corners[i].at) {
                        field.moves[at].0 = field.moves[at].0 + offset * part;
                        field.moves[at].1 += part;
                    }
                }
                field.moves.iter_mut().for_each(|(sum, weight)| *sum = *sum * (1.0 / (*weight + 1.0)));
                warp.fields.push(field);
            }
        }
        let mut left: Vec<f32> = (0..mesh.corners.len()).map(|i| gap(&warp, i).2).collect();
        left.sort_by(f32::total_cmp);
        let middle = left[left.len() / 2];
        (warp, middle)
    }

    pub fn spot(&self, p: Vec3, facing: Vec3) -> Option<Spot> {
        let hit = self.tree.nearest(p, facing)?;
        let face = self.faces[hit.face];
        let uv = [0, 1].map(|k| (0..3).map(|i| self.uv[face[i] as usize][k] * hit.part[i]).sum::<f32>());
        let normal = blend(hit.part, face.map(|i| self.normals[i as usize]));
        Some(Spot {
            color: self.image.sample(uv),
            normal: normal * (1.0 / normal.length().max(1e-6)),
            open: (0..3).map(|i| self.open[face[i] as usize] * hit.part[i]).sum(),
            far: hit.far,
            rim: (0..3).filter(|i| self.rims[face[*i] as usize]).map(|i| hit.part[i]).sum(),
        })
    }

    // 部位の形を、元データにぴったり重ねる向きと位置を、rounds 回かけて求める。返すのは、それと残ったずれ
    pub fn align(&self, mesh: &Mesh, origin: Vec3, rounds: usize) -> (Bone, f32) {
        let mut bone = Bone { at: origin, right: v3(1.0, 0.0, 0.0), up: v3(0.0, 1.0, 0.0), forward: v3(0.0, 0.0, 1.0), mirror: false };
        let step = (mesh.corners.len() / 1500).max(1);
        let mut error = 0.0;
        for round in 0..=rounds {
            // 面に垂直なずれが減る、小さな回転と移動を、最小二乗で求める
            let limit = if round < rounds / 3 { 0.03 } else { 0.004 };
            let (mut a, mut b, mut sum, mut count) = ([[0.0f64; 6]; 6], [0.0f64; 6], 0.0, 0.0);
            for c in mesh.corners.iter().step_by(step) {
                let (p, facing) = (bone.place(c.at), bone.turn(c.normal));
                let Some(hit) = self.tree.nearest(p, facing).filter(|hit| hit.far < limit) else { continue };
                let q = blend(hit.part, self.tree.corners(hit.face));
                let n = self.tree.facing(hit.face);
                let arm = (p - bone.at).cross(n);
                let row = [arm.x, arm.y, arm.z, n.x, n.y, n.z].map(|v| v as f64);
                let off = (q - p).dot(n) as f64;
                for i in 0..6 {
                    (0..6).for_each(|j| a[i][j] += row[i] * row[j]);
                    b[i] += row[i] * off;
                }
                sum += hit.far;
                count += 1.0;
            }
            error = sum / f32::max(count, 1.0);
            if round == rounds {
                break;
            }
            (0..6).for_each(|i| a[i][i] += 1e-6 * count as f64 + 1e-9);
            let move_by = solve(a, b).map(|v| v as f32);
            let turn = v3(move_by[0], move_by[1], move_by[2]);
            let rotate = |v: Vec3| v + turn.cross(v);
            bone.right = rotate(bone.right).unit();
            bone.up = rotate(bone.up);
            bone.up = (bone.up - bone.right * bone.up.dot(bone.right)).unit();
            bone.forward = bone.right.cross(bone.up);
            bone.at = bone.at + v3(move_by[3], move_by[4], move_by[5]);
        }
        (bone, error)
    }
}

// 連立方程式を、大きい数から順に消して解く
fn solve(mut a: [[f64; 6]; 6], mut b: [f64; 6]) -> [f64; 6] {
    for i in 0..6 {
        let big = (i..6).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs())).unwrap();
        a.swap(i, big);
        b.swap(i, big);
        for row in i + 1..6 {
            let k = a[row][i] / a[i][i];
            (i..6).for_each(|j| a[row][j] -= k * a[i][j]);
            b[row] -= k * b[i];
        }
    }
    let mut x = [0.0; 6];
    for i in (0..6).rev() {
        x[i] = (b[i] - (i + 1..6).map(|j| a[i][j] * x[j]).sum::<f64>()) / a[i][i];
    }
    x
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

// 点ごとの、開いた縁のすぐ近くか。体に触れていた物（鞄や、離した腕）を取り除いた所の縁には、触れていた物の色が染みている
fn rims(places: &[Vec3], faces: &[[u32; 3]]) -> Vec<bool> {
    const NEAR: f32 = 0.005;
    use std::collections::{HashMap, HashSet};
    let mut ids = HashMap::new();
    let own: Vec<u32> = places.iter().map(|p| {
        let next = ids.len() as u32;
        *ids.entry([p.x, p.y, p.z].map(|v| (v * 100_000.0).round() as i32)).or_insert(next)
    }).collect();
    // 向きが逆の辺を持つ面がない辺が、縁になる
    let mut sides: HashSet<(u32, u32)> = HashSet::new();
    let edges = |face: &[u32; 3]| [0, 1, 2].map(|k| (own[face[k] as usize], own[face[(k + 1) % 3] as usize], face[k] as usize));
    faces.iter().flat_map(edges).filter(|(a, b, _)| a != b).for_each(|(a, b, _)| { sides.insert((a, b)); });
    let cell = |p: Vec3| [p.x, p.y, p.z].map(|v| (v / NEAR).floor() as i32);
    let mut cells: HashMap<[i32; 3], Vec<Vec3>> = HashMap::new();
    for (a, b, at) in faces.iter().flat_map(edges) {
        if a != b && !sides.contains(&(b, a)) {
            cells.entry(cell(places[at])).or_default().push(places[at]);
        }
    }
    places.iter().map(|p| {
        let [x, y, z] = cell(*p);
        (0..27).filter_map(|i| cells.get(&[x + i % 3 - 1, y + i / 3 % 3 - 1, z + i / 9 - 1])).flatten().any(|q| (*q - *p).length() < NEAR)
    }).collect()
}
