// 汚れとむら。焼いた光に掛けて、並べて貼る模様の繰り返しを目立たなくする。描くときの手間は増えない
use crate::level::Round;
use crate::trace::{Grid, Tracer, normal, spread_work, wanted};
use varm::baked::CELLS;
use varm::math::{Vec3, v3};
use varm::scene::Face;

const UP: Vec3 = v3(0.0, 1.0, 0.0);
const WHITE: Vec3 = v3(1.0, 1.0, 1.0);
const NEAR: f32 = 0.5; // 床の、壁ぎわの汚れを調べる範囲（m）

// なめらかなでこぼこ（およそ -1〜1）。1 くらいの間隔で山と谷が並ぶ
fn noise(p: Vec3) -> f32 {
    const WAYS: [[f32; 3]; 12] = [
        [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0], [1.0, -1.0, 0.0], [-1.0, -1.0, 0.0], [1.0, 0.0, 1.0], [-1.0, 0.0, 1.0],
        [1.0, 0.0, -1.0], [-1.0, 0.0, -1.0], [0.0, 1.0, 1.0], [0.0, -1.0, 1.0], [0.0, 1.0, -1.0], [0.0, -1.0, -1.0],
    ];
    let p = [p.x, p.y, p.z];
    let (low, part) = (p.map(f32::floor), p.map(|v| v - v.floor()));
    let ease = part.map(|v| v * v * v * (v * (v * 6.0 - 15.0) + 10.0));
    (0..8).map(|corner| {
        let side: [f32; 3] = std::array::from_fn(|i| (corner >> i & 1) as f32);
        let seed = (0..3).fold(0x9E37_79B9u32, |seed, i| (seed ^ (low[i] + side[i]) as i32 as u32).wrapping_mul(0x85EB_CA6B).rotate_left(13).wrapping_mul(0xC2B2_AE35));
        let way = WAYS[(seed ^ seed >> 15) as usize % WAYS.len()];
        (0..3).map(|i| if side[i] > 0.0 { ease[i] } else { 1.0 - ease[i] }).product::<f32>() * (0..3).map(|i| way[i] * (part[i] - side[i])).sum::<f32>()
    }).sum()
}

// 大小のでこぼこを重ねたもの
fn cloud(p: Vec3) -> f32 {
    noise(p) + noise(p * 2.03 + v3(17.3, 5.1, 9.7)) * 0.5 + noise(p * 4.11 + v3(3.9, 31.7, 14.2)) * 0.25
}

fn step(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// 壁の上の端から上の様子
#[derive(Clone, Copy)]
struct Crest {
    above: f32, // 面の上の端から、壁の続く高さ
    rain: bool, // 雨が当たる
}

impl Tracer<'_> {
    // grids（level.parts の順）の光に、汚れとむらを掛けたもの。shown は bake と同じ
    pub fn wear(&self, grids: &[Option<Grid>], shown: &[Vec<bool>]) -> Vec<Option<Grid>> {
        let amount = self.level.wear;
        if amount <= 0.0 {
            return grids.iter().map(|_| None).collect();
        }
        let rows: Vec<(usize, usize, usize)> = grids.iter().enumerate().flat_map(|(i, grid)| grid.iter().flat_map(move |grid| (0..grid.height).map(move |y| (i, y, grid.width)))).collect();
        let crests = spread_work(&(0..grids.len()).collect::<Vec<_>>(), |index| {
            let (part, count) = (&self.level.parts[*index], grids[*index].as_ref().map_or(0, |grid| grid.width));
            (0..count).map(|x| self.crest(&part.face, part.round, x)).collect::<Vec<_>>()
        });
        let shades = spread_work(&rows, |&(index, y, width)| {
            let part = &self.level.parts[index];
            // 磨いた面は薄く、水面には付けない
            let gloss = self.level.settings(part.face.texture).map_or(0.0, |material| material.gloss);
            let amount = amount * ((0.5 - gloss) / 0.35).clamp(0.0, 1.0);
            (0..width).map(|x| {
                if !wanted(&part.face, &shown[index], x, y) {
                    return WHITE;
                }
                let p = self.place(&part.face, x as f32, y as f32);
                WHITE + (self.shade(p, normal(part, p), y as f32 / CELLS as f32, crests[index][x]) - WHITE) * amount
            }).collect::<Vec<Vec3>>()
        });
        let mut worn: Vec<Option<Grid>> = grids.iter().map(|grid| grid.as_ref().map(|grid| Grid { width: grid.width, height: grid.height, light: Vec::with_capacity(grid.light.len()) })).collect();
        for ((index, y, width), shades) in rows.into_iter().zip(shades) {
            let (Some(from), Some(to)) = (&grids[index], &mut worn[index]) else { continue };
            to.light.extend(from.light[y * width..].iter().zip(shades).map(|(light, shade)| light.map(|v| v * shade)));
        }
        worn
    }

    // 壁の、横の番号 x の列の上の端
    fn crest(&self, face: &Face, round: Option<Round>, x: usize) -> Crest {
        if face.normal.y.abs() > 0.7 || round.is_some() {
            return Crest { above: 0.0, rain: false };
        }
        let top = self.place(face, x as f32, 0.0);
        let mut at = top - face.normal * 0.03 + UP * 0.04;
        // 上に積まれた立体を、順にたどる
        for _ in 0..8 {
            let Some(height) = self.height(at) else { break };
            at = at + UP * (height + 0.02);
        }
        Crest { above: (at.y - top.y - 0.04).max(0.0), rain: !self.blocked(v3(top.x, at.y, top.z) + face.normal * 0.15, UP, 200.0) }
    }

    // 点 p での、色ごとの明るさの割合。down は、壁の面の上の端からの距離
    fn shade(&self, p: Vec3, n: Vec3, down: f32, crest: Crest) -> Vec3 {
        let warm = cloud(p * (1.0 / 5.0) + v3(71.0, 0.0, 0.0)) * 0.05;
        let mut dirt = 0.0;
        let mut light = 1.0;
        if n.y.abs() > 0.7 {
            let bent = p + v3(noise(p * 0.7), 0.0, noise(p * 0.7 + v3(0.0, 0.0, 40.0))) * 0.9;
            light += cloud(p * (1.0 / 3.1)) * 0.24;
            if n.y > 0.0 {
                // 水や油の染み
                dirt += step(0.10, 0.42, cloud(bent * (1.0 / 2.3) + v3(0.0, 11.0, 0.0))) * 0.26;
                let wall = self.wall(p);
                if wall < NEAR {
                    let near = (1.0 - wall / (NEAR * (0.75 + 0.45 * noise(p * 2.3)))).max(0.0);
                    dirt += near * near * 0.45;
                }
            }
        } else {
            let along = v3(n.z, 0.0, -n.x).dot(p);
            let flat = |wide: f32, tall: f32| v3(along / wide, p.y / tall, n.x * 3.0 + n.z * 7.0 + (n.x + n.z) * 0.37);
            light += cloud(flat(2.7, 3.6)) * 0.22;
            let drop = down + crest.above;
            let ground = self.gap(p + n * 0.05, v3(0.0, -1.0, 0.0), 2.2).unwrap_or(2.2);
            let tall = (drop + ground).min(2.2);
            let near = (1.0 - ground / (tall * 0.24 * (1.0 + 0.8 * noise(flat(0.55, 4.0))))).max(0.0);
            dirt += near * near * 0.5;
            if crest.rain && drop + ground > 1.7 {
                // 上の端から垂れる雨だれ
                let line = noise(flat(0.32, 3.0)) * 0.8 + noise(flat(0.8, 5.0)) * 0.6;
                let reach = 0.7 + 1.5 * (noise(flat(0.9, 40.0)) + 0.4).max(0.0);
                dirt += step(-0.05, 0.6, line) * (-drop / reach).exp() * 0.62;
            }
        }
        let dirt = dirt * light;
        v3(light * (1.0 + warm) - dirt, light - dirt * 1.07, light * (1.0 - warm) - dirt * 1.2)
    }

    // 床の点から、一番近い壁までの距離。NEAR より遠ければ NEAR
    fn wall(&self, p: Vec3) -> f32 {
        let (min, max) = (p + v3(-NEAR, 0.06, -NEAR), p + v3(NEAR, 0.3, NEAR));
        if !self.crowded(min, max) {
            return NEAR;
        }
        (0..12).fold(NEAR, |near, i| {
            let (sin, cos) = (i as f32 * std::f32::consts::TAU / 12.0).sin_cos();
            self.gap(p + UP * 0.12, v3(sin, 0.0, cos), near).unwrap_or(near)
        })
    }
}
