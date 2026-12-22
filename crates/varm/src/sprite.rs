// 前もって描いておいた、手に持った銃の絵
use alloc::vec::Vec;

const MAGIC: u32 = 0x3147_504B; // "KPG1"
const DISC: u32 = 0x3144_504B; // "KPD1"。後ろに回るラベルが続く
pub const OFF: u16 = u16::MAX; // ラベルでない画素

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
    pub pixels: Vec<u32>,   // 0xAARRGGBB（色は light::encode した値）
    pub disc: Option<Disc>,
}

impl Sprite {
    pub fn read(data: &[u8]) -> Option<Sprite> {
        let (head, rest) = data.split_at_checked(32)?;
        let word = |i: usize| u32::from_le_bytes([head[i * 4], head[i * 4 + 1], head[i * 4 + 2], head[i * 4 + 3]]);
        let value = |i: usize| f32::from_bits(word(i));
        let (width, height) = (word(1) as usize, word(2) as usize);
        let size = width.checked_mul(height)?.checked_mul(4)?;
        if word(0) != MAGIC || rest.len() < size || size == 0 {
            return None;
        }
        let (rest, tail) = rest.split_at(size);
        let pixels = rest.chunks_exact(4).map(|p| u32::from_le_bytes([p[0], p[1], p[2], p[3]])).collect();
        let disc = if tail.is_empty() { None } else { Some(Disc::read(tail)?) };
        Some(Sprite { width, height, unit: value(3), at: (value(4), value(5)), muzzle: (value(6), value(7)), pixels, disc })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(32 + self.pixels.len() * 4);
        for word in [MAGIC, self.width as u32, self.height as u32] {
            data.extend_from_slice(&word.to_le_bytes());
        }
        for value in [self.unit, self.at.0, self.at.1, self.muzzle.0, self.muzzle.1] {
            data.extend_from_slice(&value.to_le_bytes());
        }
        self.pixels.iter().for_each(|p| data.extend_from_slice(&p.to_le_bytes()));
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
