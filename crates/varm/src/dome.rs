// 空の絵。立方体の横の 4 面と上の面を、縦に並べた 1 枚の JPEG で、マップのデータの末尾に付く（varm-tools の bake が書く）
use crate::math::{Vec3, small, v3};
use alloc::vec::Vec;

const MAGIC: u32 = 0x3159_4B53; // "SKY1"
pub const SIDE: usize = 768; // 面の横の点の数。画面の真ん中で、1024x768 の 1 画素とほぼ同じ細かさになる
pub const TALL: usize = 408; // 横の面の縦の点の数。上の端が 45 度で、真ん中の少し下（地平線の 3.6 度下）までで切る
pub const HIGH: usize = TALL * 4 + SIDE; // 絵の縦の点の数

// 面ごとの、外と、絵の右と、絵の下の向き。横の 4 面、上の面の順
pub const FACES: [[Vec3; 3]; 5] = [
    [v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0), v3(0.0, -1.0, 0.0)],
    [v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0)],
    [v3(-1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(0.0, -1.0, 0.0)],
    [v3(0.0, 0.0, -1.0), v3(-1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0)],
    [v3(0.0, 1.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0)],
];

// 面の、絵の中での縦の点の数
pub fn tall(face: usize) -> usize {
    if face < 4 { TALL } else { SIDE }
}

// 面の絵の (x, y) の向き。点の真ん中は +0.5。長さは 1 ではない
pub fn toward(face: usize, x: f32, y: f32) -> Vec3 {
    let [out, right, down] = FACES[face];
    let at = |v: f32| v * (2.0 / SIDE as f32) - 1.0;
    out + right * at(x) + down * at(y)
}

// 向きの先の面と、その絵の上の位置
pub fn place(dir: Vec3) -> (usize, f32, f32) {
    let (x, z) = (libm::fabsf(dir.x), libm::fabsf(dir.z));
    let face = if dir.y > x.max(z) { 4 } else if x > z { if dir.x > 0.0 { 0 } else { 2 } } else if dir.z > 0.0 { 1 } else { 3 };
    let [out, right, down] = FACES[face];
    let at = |axis: Vec3| (dir.dot(axis) / dir.dot(out).max(1e-6) + 1.0) * (SIDE as f32 / 2.0);
    (face, at(right), at(down))
}

// マップのデータを、本体と末尾の空の絵（JPEG）に分ける
pub fn split(data: &[u8]) -> (&[u8], &[u8]) {
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    if data.len() < 8 || word(data.len() - 4) != MAGIC {
        return (data, &[]);
    }
    let end = data.len() - 8;
    match end.checked_sub(word(end) as usize) {
        Some(start) => (&data[..start], &data[start..end]),
        None => (data, &[]),
    }
}

// マップのデータの末尾に付けるもの
pub fn tail(jpeg: &[u8]) -> Vec<u8> {
    let mut data = jpeg.to_vec();
    data.extend_from_slice(&(jpeg.len() as u32).to_le_bytes());
    data.extend_from_slice(&MAGIC.to_le_bytes());
    data
}

// 面ごとの、半分ずつ縮めた絵。画素は 0x00RRGGBB（色は light::encode した値）
pub struct Dome {
    levels: Vec<[Vec<u32>; 5]>,
}

impl Dome {
    // levels は、縮める段の数
    pub fn open(jpeg: &[u8], levels: usize) -> Option<Dome> {
        let image = image::decode(jpeg, None).ok()?;
        if image.width as usize != SIDE || image.height as usize != HIGH {
            return None;
        }
        let mut dome = Dome { levels: Vec::with_capacity(levels) };
        dome.levels.push(core::array::from_fn(|face| {
            let start = TALL * face * SIDE;
            image.pixels[start..start + tall(face) * SIDE].iter().map(|p| p & 0xFF_FFFF).collect()
        }));
        for level in 1..levels {
            let next = core::array::from_fn(|face| {
                let (wide, high) = Dome::size(face, level);
                let (from, (w, h)) = (&dome.levels[level - 1][face], Dome::size(face, level - 1));
                (0..wide * high).map(|i| {
                    let (x, y) = (i % wide * 2, i / wide * 2);
                    let sum = |shift: u32| [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(dx, dy)| from[(y + dy).min(h - 1) * w + (x + dx).min(w - 1)] >> shift & 255).sum::<u32>();
                    (sum(16) + 2) / 4 << 16 | (sum(8) + 2) / 4 << 8 | (sum(0) + 2) / 4
                }).collect()
            });
            dome.levels.push(next);
        }
        Some(dome)
    }

    pub fn size(face: usize, level: usize) -> (usize, usize) {
        (SIDE.div_ceil(1 << level), tall(face).div_ceil(1 << level))
    }

    // 段 level の点。面の外は、となりの面の点
    pub fn texel(&self, face: usize, level: usize, x: i32, y: i32) -> u32 {
        let (wide, high) = Dome::size(face, level);
        if x >= 0 && y >= 0 && (x as usize) < wide && (y as usize) < high {
            return self.levels[level][face][y as usize * wide + x as usize];
        }
        let scale = small(1 << level);
        let (face, x, y) = place(toward(face, (x as f32 + 0.5) * scale, (y as f32 + 0.5) * scale));
        let (wide, high) = Dome::size(face, level);
        let near = |v: f32, size: usize| ((v / scale).max(0.0) as usize).min(size - 1);
        self.levels[level][face][near(y, high) * wide + near(x, wide)]
    }
}
