// 前もって描いておいた、手に持った物の絵。光の来る向きごとに分けて描いてあり、その場の明るさに合わせて混ぜて使う
use crate::math::Vec3;
use alloc::vec::Vec;

const MAGIC: u32 = 0x3247_504B; // "KPG2"
const DISC: u32 = 0x3144_504B; // "KPD1"。後ろに回るラベルが続く
pub const OFF: u16 = u16::MAX; // ラベルでない画素

pub const LOBES: usize = 6; // 光の来る向きの数。目から見て、右、左、上、下、前、後ろ
pub const LAYERS: usize = LOBES + 1; // 最後の 1 枚は、物に付いた明かり（銃口の火やランプ）に照らされた絵

// 目から見た向き dir から来る光を、6 つの向きに分ける割合。足すと 1 になる
#[inline(always)]
pub fn lobes(dir: Vec3) -> [f32; LOBES] {
    let part = |v: f32| [v.max(0.0) * v, (-v).max(0.0) * -v];
    let ([right, left], [up, down], [front, back]) = (part(dir.x), part(dir.y), part(dir.z));
    [right, left, up, down, front, back]
}

// 絵の中で回るレコードのラベル。spots は left, top から width × height の範囲の画素ごとの、ラベルの上の位置。
// 上の 8 ビットが角度（1 周 256、上から見て反時計回り）、下の 8 ビットが半径（縁で 255）
#[derive(Clone)]
pub struct Disc {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
    pub spots: Vec<u16>,
}

pub struct Sprite {
    pub width: usize,
    pub height: usize,
    pub unit: f32,          // 画面の高さにあたる画素数
    pub at: (f32, f32),     // 画面の中心から見た、左上の位置（画素）
    pub muzzle: (f32, f32), // 同じく、銃口の位置
    pub cover: Vec<u8>,     // 透け具合
    pub lights: Vec<Vec<u32>>, // その向きからだけ光が来たときの絵（0x00RRGGBB、色は light::encode した値）。LAYERS 枚。透けた所にも、まわりの色を広げてある
    pub disc: Option<Disc>,
}

impl Sprite {
    pub fn read(data: &[u8]) -> Option<Sprite> {
        let (head, mut rest) = data.split_at_checked(32)?;
        let word = |i: usize| u32::from_le_bytes([head[i * 4], head[i * 4 + 1], head[i * 4 + 2], head[i * 4 + 3]]);
        let value = |i: usize| f32::from_bits(word(i));
        let (width, height) = (word(1) as usize, word(2) as usize);
        let count = width.checked_mul(height)?;
        if word(0) != MAGIC || count == 0 {
            return None;
        }
        let mut next = || -> Option<&[u8]> {
            let (size, tail) = rest.split_at_checked(4)?;
            let part;
            (part, rest) = tail.split_at_checked(u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize)?;
            Some(part)
        };
        // 透け具合は、同じ値の続く数と、その値
        let mut cover = Vec::with_capacity(count);
        for run in next()?.chunks_exact(2) {
            cover.resize((cover.len() + run[0] as usize).min(count), run[1]);
        }
        let mut lights = Vec::with_capacity(LAYERS);
        for _ in 0..LAYERS {
            let image = image::decode(next()?, None).ok()?;
            if (image.width as usize, image.height as usize) != (width, height) {
                return None;
            }
            lights.push(image.pixels);
        }
        let disc = if rest.is_empty() { None } else { Some(Disc::read(rest)?) };
        (cover.len() == count).then_some(Sprite { width, height, unit: value(3), at: (value(4), value(5)), muzzle: (value(6), value(7)), cover, lights, disc })
    }

    // pack は、幅と高さと画素から JPEG を作る
    pub fn write(&self, pack: impl Fn(usize, usize, &[u32]) -> Vec<u8>) -> Vec<u8> {
        let mut data = Vec::new();
        for word in [MAGIC, self.width as u32, self.height as u32] {
            data.extend_from_slice(&word.to_le_bytes());
        }
        for value in [self.unit, self.at.0, self.at.1, self.muzzle.0, self.muzzle.1] {
            data.extend_from_slice(&value.to_le_bytes());
        }
        let runs: Vec<u8> = self.cover.chunk_by(|a, b| a == b).flat_map(|run| run.chunks(255)).flat_map(|run| [run.len() as u8, run[0]]).collect();
        for part in core::iter::once(runs).chain(self.lights.iter().map(|light| pack(self.width, self.height, light))) {
            data.extend_from_slice(&(part.len() as u32).to_le_bytes());
            data.extend_from_slice(&part);
        }
        if let Some(disc) = &self.disc {
            for word in [DISC, disc.left as u32, disc.top as u32, disc.width as u32, disc.height as u32] {
                data.extend_from_slice(&word.to_le_bytes());
            }
            disc.spots.iter().for_each(|s| data.extend_from_slice(&s.to_le_bytes()));
        }
        data
    }
}

impl Disc {
    fn read(data: &[u8]) -> Option<Disc> {
        let (head, rest) = data.split_at_checked(20)?;
        let word = |i: usize| u32::from_le_bytes([head[i * 4], head[i * 4 + 1], head[i * 4 + 2], head[i * 4 + 3]]) as usize;
        let (left, top, width, height) = (word(1), word(2), word(3), word(4));
        if word(0) != DISC as usize || rest.len() != width.checked_mul(height)?.checked_mul(2)? {
            return None;
        }
        let spots = rest.chunks_exact(2).map(|s| u16::from_le_bytes([s[0], s[1]])).collect();
        Some(Disc { left, top, width, height, spots })
    }

    pub fn spot(&self, x: usize, y: usize) -> u16 {
        let (x, y) = (x.wrapping_sub(self.left), y.wrapping_sub(self.top));
        if x < self.width && y < self.height { self.spots[y * self.width + x] } else { OFF }
    }

    // 半分に縮めた絵のためのもの。縮めた 1 画素には、元の左上の画素の位置を使う
    pub fn half(&self) -> Disc {
        let (left, top) = (self.left / 2, self.top / 2);
        let (width, height) = ((self.left + self.width).div_ceil(2) - left, (self.top + self.height).div_ceil(2) - top);
        let spots = (0..width * height).map(|i| self.spot((left + i % width) * 2, (top + i / width) * 2)).collect();
        Disc { left, top, width, height, spots }
    }
}
