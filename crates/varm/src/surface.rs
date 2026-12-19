// 面の絵（模様 × 焼いた光 × 凹凸の陰影）を、PAGE 画素四方のページに分けて作る
use crate::baked::{self, CELLS, Light};
use crate::light::{BASIS, MAX, SLOTS, slot, slot_value};
use crate::math::Vec3;
use crate::scene::{Face, Scene, TEXEL, Texture};
use alloc::vec;
use alloc::vec::Vec;

pub const DENSITY: f32 = 128.0; // 一番細かい段の、1m あたりの画素数
pub const LEVELS: usize = 7; // 段が 1 つ上がるごとに、半分の細かさになる
pub const PAGE_BITS: u32 = 7;
pub const PAGE: usize = 1 << PAGE_BITS;
const TILT: usize = 127 * 127;

// 一番細かいページの 1 画素に、uv（Face::uv）で張った size の模様が何画素入るか
pub fn fineness(uv: &[f32; 4], size: usize) -> f32 {
    uv[1].abs().max(uv[3].abs()) * size as f32 / DENSITY
}

// 画素は 0x00RRGGBB（light::encode した値）。隣のページとつながるよう、まわりに 1 画素ずつ余分に持つ
#[derive(Default)]
pub struct Level {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

// 面の中での、ページの場所
#[derive(Clone, Copy)]
pub struct Place {
    pub level: usize,
    pub column: usize,
    pub row: usize,
    pub width: usize, // 余分を除いた大きさ
    pub height: usize,
}

pub struct Painter {
    small: Vec<Vec<Texture>>, // 模様ごとの縮小版。0 番が半分の大きさ
    curve: Vec<u16>,          // 明るさ（light::slot で引く）→ light::encode の値（256 倍）
    tilts: Vec<u16>,          // 法線の x² + y²（127 が 1）→ z（127 * 16 が 1）
    bases: [[i32; 3]; 3],     // BASIS の 4096 倍
}

impl Painter {
    pub fn new(scene: &Scene) -> Painter {
        Painter {
            small: scene.textures.iter().map(shrink).collect(),
            curve: (0..SLOTS).map(|i| (libm::cbrtf((slot_value(i) / MAX).min(1.0)) * 255.0 * 256.0) as u16).collect(),
            tilts: (0..=TILT).map(|i| (libm::sqrtf((TILT - i) as f32) * 16.0 + 0.5) as u16).collect(),
            bases: BASIS.map(|b| [b.x, b.y, b.z].map(|v| libm::roundf(v * 4096.0) as i32)),
        }
    }

    pub fn page(&self, scene: &Scene, face: &Face, place: Place) -> Level {
        let (width, height) = (place.width + 2, place.height + 2);
        let density = DENSITY / (1u32 << place.level) as f32;

        // 光の点を、このページの分だけ取り出す。粗い段では間引く
        let step = (CELLS * 2 << place.level) / DENSITY as usize;
        let step = step.max(1);
        let ratio = DENSITY as usize / CELLS * step >> place.level; // 点の間の画素数
        let count = |size: usize| size.div_ceil(ratio) + 3;
        let (wide, tall) = (count(place.width), count(place.height));
        let first = |page: usize| page * PAGE / ratio;
        let glowing = face.emit != Vec3::default();
        let mut lights: Vec<Light> = Vec::new();
        if !glowing {
            lights.reserve(wide * tall);
            for y in 0..tall {
                for x in 0..wide {
                    let at = |page: usize, i: usize| (first(page) + i).saturating_sub(1) * step;
                    lights.push(baked::light(scene, face, at(place.column, x), at(place.row, y)));
                }
            }
        }
        // 画素 i の左（上）にある光の点の番号と、右（下）の点の割合（256 が 1）
        let spot = |i: usize| {
            let at = ((i as i32 * 2 - 1) * 128).div_euclid(ratio as i32) + 256;
            ((at >> 8) as usize, (at & 255) as i64)
        };
        let mut spots = [(0usize, 0i64); PAGE + 2];
        spots.iter_mut().enumerate().for_each(|(i, to)| *to = spot(i));
        let emit = [face.emit.x, face.emit.y, face.emit.z].map(|v| (v.min(256.0) * 65536.0) as i64);

        // 画素より細かすぎない模様を選ぶ
        let (full, small) = (&scene.textures[face.texture], &self.small[face.texture]);
        let fine = face.uv[1].abs().max(face.uv[3].abs()) * full.size as f32 / density;
        let fine = if place.level > 0 { fine * core::f32::consts::SQRT_2 } else { fine };
        let depth = (((fine.max(1.0).to_bits() >> 23) - 127) as usize).min(small.len());
        let texture = if depth == 0 { full } else { &small[depth - 1] };
        let size = texture.size as f32;
        let mask = texture.size - 1;
        let start = |page: usize| (page * PAGE) as f32 - 0.5; // 最初の画素の中心

        // 模様の上の位置は、32.32 の固定小数で進める
        const WHOLE: f32 = 4294967296.0;
        let u = (((face.uv[0] + start(place.column) / density * face.uv[1]) * size) as f64 * WHOLE as f64) as i64;
        let du = ((face.uv[1] / density * size) as f64 * WHOLE as f64) as i64;
        let mut seed = (place.level as u32 + 1).wrapping_mul(0x9E37_79B1) ^ (place.column as u32).wrapping_mul(0x85EB_CA6B) ^ (place.row as u32).wrapping_mul(0xC2B2_AE35) ^ (face.light as u32) << 8 | 1;
        let mut row: Vec<Light> = vec![[0; 9]; wide];
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let t = (start(place.row) + y as f32) / density;
            let tv = libm::floorf((face.uv[2] + t * face.uv[3]) * size) as i32 as usize & mask;
            let texels = &texture.texels[tv * texture.size * TEXEL..][..texture.size * TEXEL];
            if !glowing {
                let (above, part) = spot(y);
                let (a, b) = (&lights[above * wide..][..wide], &lights[(above + 1) * wide..][..wide]);
                for (row, (a, b)) in row.iter_mut().zip(a.iter().zip(b)) {
                    *row = core::array::from_fn(|i| a[i] + (((b[i] - a[i]) as i64 * part) >> 8) as i32);
                }
            }
            let mut u = u;
            for &(left, part) in &spots[..width] {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let tu = (u >> 32) as usize & mask;
                u += du;
                let texel = &texels[tu * TEXEL..][..TEXEL];
                // 1/65536 刻みの明るさ
                let light = if glowing {
                    emit
                } else {
                    let (nx, ny) = (texel[3] as i32 - 128, texel[4] as i32 - 128);
                    let nz = self.tilts[((nx * nx + ny * ny) as usize).min(TILT)] as i32;
                    let (a, b) = (&row[left], &row[left + 1]);
                    let mut sum = [0i64; 3];
                    for (i, basis) in self.bases.iter().enumerate() {
                        let facing = (((nx * basis[0] + ny * basis[1]) * 16 + nz * basis[2]) >> 4) as i64;
                        if facing > 0 {
                            // 向きの重み（65536 が 1）
                            let weight = (facing * facing * 1040) >> 32;
                            for (c, sum) in sum.iter_mut().enumerate() {
                                let k = i * 3 + c;
                                *sum += (a[k] as i64 + (((b[k] - a[k]) as i64 * part) >> 8)) * weight;
                            }
                        }
                    }
                    sum.map(|v| v >> 16)
                };
                // 模様の色（2 乗して 65025 が 1）を掛けて、8 ビットに丸める。段差は、乱数で散らして目立たなくする
                let channel = |c: usize, noise: u32| {
                    let albedo = texel[c] as i64 * texel[c] as i64;
                    (self.curve[slot((light[c] * albedo * 66052) >> 24)] as u32 + noise) >> 8
                };
                pixels.push(channel(0, seed & 255) << 16 | channel(1, seed >> 8 & 255) << 8 | channel(2, seed >> 16 & 255));
            }
        }
        Level { width, height, pixels }
    }
}

// 弾痕。位置と大きさは面の上の m
#[derive(Clone, Copy)]
pub struct Mark {
    pub s: f32,
    pub t: f32,
    pub size: f32,
    pub turn: f32,
}

impl Mark {
    // ページの絵に重ねる
    pub fn stamp(&self, image: &mut Level, place: Place) {
        let density = DENSITY / (1u32 << place.level) as f32;
        let (cx, cy) = (self.s * density - (place.column * PAGE) as f32 + 0.5, self.t * density - (place.row * PAGE) as f32 + 0.5);
        let size = (self.size * density).max(0.35);
        // 1 画素より小さくなる段では、その分薄くする
        let cover = (self.size * density / size).min(1.0);
        let reach = size * 2.2 + 1.0;
        let range = |center: f32, length: usize| libm::ceilf((center - reach).max(0.0)) as usize..((center + reach).max(0.0) as usize + 1).min(length);
        for y in range(cy, image.height) {
            for x in range(cx, image.width) {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let angle = libm::atan2f(dy, dx) + self.turn;
                let edge = 1.0 + libm::sinf(angle * 3.0) * 0.14 + libm::sinf(angle * 7.0 + self.turn * 5.0) * 0.13;
                let far = libm::sqrtf(dx * dx + dy * dy) / (size * edge);
                let soft = 0.5 / size; // 1 画素でぼかす
                let step = |at: f32| ((at - far) / soft + 0.5).clamp(0.0, 1.0);
                let (hole, chip, dirt) = (step(0.48), step(1.0), (1.0 - far / 2.2).clamp(0.0, 1.0));
                // 欠けた所は、光の当たる下側を明るくする
                let rim = 1.08 + dy / (size * edge) * 0.24;
                let shade = 1.0 - dirt * 0.07;
                let shade = shade + (rim - shade) * chip;
                let shade = shade + (0.26 - shade) * hole;
                let k = ((1.0 + (shade - 1.0) * cover) * 256.0) as u32;
                let p = &mut image.pixels[y * image.width + x];
                let channel = |shift: u32| ((*p >> shift & 255) * k >> 8).min(255) << shift;
                *p = channel(16) | channel(8) | channel(0);
            }
        }
    }
}

// 模様を半分ずつ縮めたもの
fn shrink(texture: &Texture) -> Vec<Texture> {
    let mut levels: Vec<Texture> = Vec::new();
    while let Some(next) = levels.last().unwrap_or(texture).half() {
        levels.push(next);
    }
    levels
}
