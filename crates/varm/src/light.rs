// 明るさの 8 ビットへの詰め方。暗い所に多く割り当てるため、3 乗根で持つ
use crate::math::{Vec3, v3};

pub const MAX: f32 = 4.0; // 8 ビットで表せる一番明るい値
pub const LINEAR_BITS: u32 = 14; // 仕上げの計算は、この細かさの整数で行う

// 凹凸に光を当てるための 3 方向（接線、従接線、法線の成分）。焼いた光はこの 3 方向ごとに持つ
pub const BASIS: [Vec3; 3] = [
    v3(0.816_496_6, 0.0, 0.577_350_3),
    v3(-0.408_248_3, 0.707_106_8, 0.577_350_3),
    v3(-0.408_248_3, -0.707_106_8, 0.577_350_3),
];

pub fn encode(value: f32) -> u8 {
    (libm::cbrtf((value / MAX).clamp(0.0, 1.0)) * 255.0 + 0.5) as u8
}

pub fn decode(value: u8) -> f32 {
    let v = value as f32 / 255.0;
    v * v * v * MAX
}

pub fn pack(color: Vec3) -> u32 {
    (encode(color.x) as u32) << 16 | (encode(color.y) as u32) << 8 | encode(color.z) as u32
}

// 空の色
#[derive(Clone, Copy)]
pub struct Sky {
    pub horizon: Vec3,
    pub zenith: Vec3,
    pub glow: Vec3, // 太陽のまわりに足す色
}

impl Sky {
    pub fn color(&self, dir: Vec3, sun: Vec3) -> Vec3 {
        let height = dir.y.clamp(0.0, 1.0);
        let base = self.horizon * (1.0 - height) + self.zenith * height;
        let near = dir.dot(sun).max(0.0);
        let near = near * near;
        let near = near * near;
        base + self.glow * (near * near)
    }
}

// 焼いた光の 1 色。RGB それぞれ 9 ビットと、共通の桁 5 ビット
pub fn squeeze(color: Vec3) -> u32 {
    let top = color.x.max(color.y).max(color.z);
    // top が 511 段に収まる、一番小さい桁
    let place = ((top.max(0.0) / 511.0).to_bits() >> 23).saturating_sub(127 - 25).min(31);
    let part = |v: f32| ((v.max(0.0) / unit(place) + 0.5) as u32).min(511);
    place << 27 | part(color.x) << 18 | part(color.y) << 9 | part(color.z)
}

fn unit(place: u32) -> f32 {
    f32::from_bits((place + 127 - 24) << 23) // 2 の (place - 24) 乗
}

pub fn expand(color: u32) -> [f32; 3] {
    let unit = unit(color >> 27);
    [18, 9, 0].map(|shift| (color >> shift & 511) as f32 * unit)
}

// 明るさ（1/2^24 刻みの整数）から表を引くときの番号。上の 1 のビットの位置と、その下の 8 ビットで決まる
pub(crate) fn slot(v: i64) -> usize {
    let v = v.clamp(1 << 4, 1 << 26) as u32;
    let high = 31 - v.leading_zeros();
    let low = if high >= 8 { v >> (high - 8) } else { v << (8 - high) } & 255;
    (high << 8 | low) as usize
}

pub(crate) const SLOTS: usize = 27 << 8;

// slot の番号に当たる明るさ（区切りの真ん中）
pub(crate) fn slot_value(slot: usize) -> f32 {
    ((256 + (slot & 255)) as f32 + 0.5) * libm::powf(2.0, (slot >> 8) as f32 - 32.0)
}
