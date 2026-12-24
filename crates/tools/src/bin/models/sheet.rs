// 三角形の形に模様を写して、1 つの形にまとめるための道具
use std::collections::HashMap;
use std::sync::Arc;
use varm::model::{Atlas, Corner, Mesh};

const LARGE: usize = 1536; // 幅がこれ以上の絵は、ゲームが使うときに少しずつ読む（varm の closeup）
const STRIP: usize = 32; // そのための区切りを入れる間隔（行）

pub fn picture(colors: &[[f32; 3]], width: usize, height: usize, quality: u8) -> Atlas {
    let bytes: Vec<u8> = colors.iter().flat_map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8)).collect();
    let mut encoded = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut encoded, quality);
    if width >= LARGE {
        // 符号の 1 まとまりは、色を間引かなければ 8 画素四方
        encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_4_4);
        encoder.set_restart_interval((width.div_ceil(8) * STRIP / 8) as u16);
    }
    encoder.encode(&bytes, width as u16, height as u16, jpeg_encoder::ColorType::Rgb).expect("JPEG にできません");
    Atlas::read(encoded).expect("書いた模様を読めません")
}

pub fn short(v: f32) -> u16 {
    (v * 65536.0).round().clamp(0.0, 65535.0) as u16
}

fn side(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

// 平らな三角形の上での重み。外の点は、辺の延長で表す
pub fn weights(p: [f32; 2], [a, b, c]: [[f32; 2]; 3]) -> [f32; 3] {
    let area = side(a, b, c);
    let area = if area.abs() < 1e-6 { 1e-6 } else { area };
    // 細い三角形では、少し外に出ただけで大きくずれるので、近くに収める
    let part = [side(b, c, p) / area, side(c, a, p) / area, side(a, b, p) / area].map(|v| v.clamp(-0.5, 1.5));
    let sum = part.iter().sum::<f32>();
    if sum < 0.25 { [1.0 / 3.0; 3] } else { part.map(|v| v / sum) }
}

// 三角形の中と、外側へ reach までの画素
pub fn each_near(t: [[f32; 2]; 3], reach: f32, size: usize, mut put: impl FnMut(usize, f32)) {
    let turn = side(t[0], t[1], t[2]).signum();
    let span = |k: usize| {
        let (low, high) = (t[0][k].min(t[1][k]).min(t[2][k]), t[0][k].max(t[1][k]).max(t[2][k]));
        ((low - reach).max(0.0) as usize, ((high + reach).max(0.0) as usize).min(size - 1))
    };
    for y in span(1).0..=span(1).1 {
        for x in span(0).0..=span(0).1 {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let inside = (0..3).all(|k| side(t[k], t[(k + 1) % 3], p) * turn >= 0.0);
            let far = if inside { 0.0 } else {
                (0..3).map(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let (dx, dy, px, py) = (b[0] - a[0], b[1] - a[1], p[0] - a[0], p[1] - a[1]);
                    let s = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
                    (px - dx * s).hypot(py - dy * s)
                }).fold(f32::MAX, f32::min)
            };
            if far < reach {
                put(y * size + x, far);
            }
        }
    }
}

// 何も写らなかった画素を、まわりの色で埋める
pub fn fill(colors: &mut [[f32; 3]], known: &mut [bool], size: usize) {
    for _ in 0..12 {
        let mut next = Vec::new();
        for i in (0..size * size).filter(|i| !known[*i]) {
            let (x, y) = (i % size, i / size);
            let (mut sum, mut count) = ([0.0; 3], 0.0);
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx < size && ny < size && known[ny * size + nx] {
                    (0..3).for_each(|k| sum[k] += colors[ny * size + nx][k]);
                    count += 1.0;
                }
            }
            if count > 0.0 {
                next.push((i, sum.map(|v| v / count)));
            }
        }
        for (i, color) in next {
            (colors[i], known[i]) = (color, true);
        }
    }
    let count = known.iter().filter(|k| **k).count().max(1) as f32;
    let mean = [0, 1, 2].map(|k| colors.iter().zip(&*known).filter(|(_, known)| **known).map(|(c, _)| c[k]).sum::<f32>() / count);
    colors.iter_mut().zip(known).filter(|(_, known)| !**known).for_each(|(c, _)| *c = mean);
}

// 頂点をまとめながら、三角形を足していく
#[derive(Default)]
pub struct Builder {
    found: HashMap<(u32, u8, [u16; 2], [u32; 3]), u16>,
    corners: Vec<Corner>,
    faces: Vec<[u16; 3]>,
}

impl Builder {
    // corner は、面の k 番目の角
    pub fn add(&mut self, points: [u32; 3], corner: impl Fn(usize) -> Corner) {
        let face = [0, 1, 2].map(|k| {
            let corner = corner(k);
            let normal = corner.normal;
            *self.found.entry((points[k], corner.stuff, corner.uv, [normal.x, normal.y, normal.z].map(f32::to_bits))).or_insert_with(|| {
                self.corners.push(corner);
                u16::try_from(self.corners.len() - 1).expect("頂点が多すぎます")
            })
        });
        self.faces.push(face);
    }

    // 模様の近い面が続くように並べる（描くときに、同じ所を続けて読める）
    pub fn finish(self, atlas: &Arc<Atlas>) -> Mesh {
        let Builder { corners, mut faces, .. } = self;
        let spread = |v: u32| (0..16).fold(0u32, |sum, i| sum | (v >> i & 1) << (i * 2));
        faces.sort_by_cached_key(|face| {
            let middle = |k: usize| face.iter().map(|i| corners[*i as usize].uv[k] as u32).sum::<u32>() / 3 >> 10;
            spread(middle(0)) << 1 | spread(middle(1))
        });
        let mut place = HashMap::new();
        let mut sorted = Vec::new();
        let faces = faces.into_iter().map(|face| face.map(|i| *place.entry(i).or_insert_with(|| {
            sorted.push(corners[i as usize]);
            sorted.len() as u16 - 1
        }))).collect();
        Mesh::painted(sorted, faces, atlas.clone())
    }
}
