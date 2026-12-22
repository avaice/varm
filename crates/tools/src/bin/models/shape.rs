// 断面をつないで服や毛束を作る。造形中は mm、書き出し時に関節からの m に直す。
use varm::math::{Vec3, v3};
use varm::model::{Corner, Mesh};
use std::f32::consts::{PI, TAU};

pub struct Shape {
    pub mesh: Mesh,
    pub level: usize,
    pub n: usize,
}

impl Shape {
    pub fn new(level: usize) -> Self {
        Self { mesh: Mesh::default(), level, n: [16, 10, 7, 5][level] }
    }

    pub fn finish(mut self, joint: Vec3) -> Mesh {
        for v in &mut self.mesh.corners {
            v.at = v.at * 0.001 - joint;
        }
        Mesh::new(self.mesh.corners, self.mesh.faces)
    }

    pub fn point(&mut self, at: Vec3, normal: Vec3, stuff: u8, shade: f32) -> u16 {
        let index = u16::try_from(self.mesh.corners.len()).unwrap();
        self.mesh.corners.push(Corner { at, normal, stuff, shade, uv: [0; 2] });
        index
    }

    // 上から下に並んだ輪。隣り合う断面の接線から、傾きに沿った法線を求める。
    pub fn rings(&mut self, mat: u8, count: usize, steps: usize, pos: impl Fn(usize, f32) -> Vec3) {
        let point = |j, i| pos(j, TAU * i as f32 / steps as f32);
        let start = self.mesh.corners.len() as u16;
        let id = |j, i| start + (j * steps + i % steps) as u16;
        for j in 0..count {
            for i in 0..steps {
                let p = point(j, i);
                let tangent = point(j, i + 1) - point(j, i + steps - 1);
                let along = point((j + 1).min(count - 1), i) - point(j.saturating_sub(1), i);
                let normal = along.cross(tangent).unit();
                self.point(p, normal, mat, 0.92 + normal.y * 0.08);
                if j > 0 {
                    let (a, b, c, d) = (id(j - 1, i), id(j, i), id(j, i + 1), id(j - 1, i + 1));
                    self.mesh.faces.extend([[a, b, c], [a, c, d]]);
                }
            }
        }
        for i in 1..steps - 1 {
            let j = count - 1;
            self.mesh.faces.extend([[id(0, 0), id(0, i), id(0, i + 1)], [id(j, 0), id(j, i + 1), id(j, i)]]);
        }
    }

    // (中心 x, 高さ, 中心 z, 横半径, 奥行き半径)
    pub fn loft(&mut self, mat: u8, rows: &[[f32; 5]]) {
        self.rings(mat, rows.len(), self.n, |j, angle| {
            let [x, y, z, w, d] = rows[j];
            v3(x + w * angle.sin(), y, z + d * angle.cos())
        });
    }

    pub fn ball(&mut self, mat: u8, p: Vec3, size: Vec3) {
        let n = [10, 7, 5, 4][self.level];
        let rows = [7, 5, 4, 3][self.level];
        self.rings(mat, rows, n, |j, a| {
            let (s, c) = (PI * (j as f32 + 0.22) / (rows as f32 - 0.56)).sin_cos();
            p + size * v3(s * a.sin(), c, s * a.cos())
        });
    }

    // 任意の向きの管。断面の半径を途中で変えられる。
    pub fn tube(&mut self, mat: u8, path: &[(Vec3, f32)]) {
        let axis = (path.last().unwrap().0 - path[0].0).unit();
        let guide = if axis.x.abs() < 0.8 { v3(1., 0., 0.) } else { v3(0., 1., 0.) };
        let front = axis.cross(guide).unit();
        let right = front.cross(axis);
        let steps = [10, 8, 6, 4][self.level];
        self.rings(mat, path.len(), steps, |j, a| {
            let (p, r) = path[j];
            p + (right * a.sin() + front * a.cos()) * r
        });
    }

    pub fn ribbon(&mut self, p: Vec3, size: f32, cloth: u8, jewel: u8) {
        for s in [-1., 1.] {
            if self.level >= 2 {
                self.tube(cloth, &[(p, size * 0.17), (p + v3(s, 0.29, 0.) * size, size * 0.55)]);
                continue;
            }
            // 結び目で絞り、中央に折れ目のある輪と平たい端に分ける。
            let rows = [(0., 0.17), (0.33, 0.32), (0.82, 0.55), (1.04, 0.49), (1.12, 0.32)];
            self.rings(cloth, rows.len(), 12, |j, a| {
                let (x, h) = rows[j];
                let y = h * a.sin();
                p + v3(s * x, y + 0.29 * x, s * (0.42 * h * a.cos() - 0.08 * (3. * a).cos())) * size
            });
            self.loft(
                cloth,
                &[
                    [p.x, p.y, p.z, 0.17 * size, 0.13 * size],
                    [p.x + s * 0.43 * size, p.y - 0.53 * size, p.z, 0.23 * size, 0.12 * size],
                    [p.x + s * 0.66 * size, p.y - 1.21 * size, p.z + size * 0.08, 0.27 * size, 0.06 * size],
                ],
            );
        }
        self.ball(jewel, p, v3(0.34, 0.36, 0.37) * size);
    }
}

// 断面の中心と径を Catmull-Rom 補間する。細い毛先もコントロール点を必ず通る。
pub fn spline<const N: usize>(keys: &[[f32; N]], t: f32) -> [f32; N] {
    let last = keys.len() - 1;
    let i = (t as usize).min(last - 1);
    let u = t - i as f32;
    std::array::from_fn(|k| {
        let a = keys[i.saturating_sub(1)][k];
        let b = keys[i][k];
        let c = keys[i + 1][k];
        let d = keys[(i + 2).min(last)][k];
        b + 0.5 * u * ((c - a) + u * ((2. * a - 5. * b + 4. * c - d) + u * (3. * (b - c) + d - a)))
    })
}

impl Shape {
    // 毛束に沿った細い溝と、束ごとに位相をずらした光沢。
    pub fn lock(&mut self, mat: u8, rows: &[[f32; 5]]) {
        let steps = [3, 2, 1, 1][self.level];
        let n = [12, 9, 6, 5][self.level];
        let from = self.mesh.corners.len();
        self.rings(mat, 1 + (rows.len() - 1) * steps, n, |j, a| {
            let [x, y, z, w, d] = spline(rows, j as f32 / steps as f32);
            let groove = 1. + 0.042 * (3. * a + y * 0.013).cos();
            v3(x + w.max(0.8) * a.sin() * groove, y, z + d.max(0.8) * a.cos() * groove)
        });
        self.hair_shade(from);
    }

    pub fn hair_shade(&mut self, from: usize) {
        for c in &mut self.mesh.corners[from..] {
            let p = c.at;
            let y = p.y + 0.0012 * p.x * p.x + 5. * (p.x * 0.11).sin();
            let shine = (1. - ((y - 1738.) / 25.).abs()).max(0.);
            let strand = (p.x * 0.17 + p.z * 0.12 + p.y * 0.026).sin();
            let rim = (1. - c.normal.z.abs()).powi(2);
            c.shade = (0.63 + 0.09 * strand - 0.26 * rim + shine * 0.46 + 0.1 * c.normal.y).clamp(0.23, 1.);
        }
    }
}
