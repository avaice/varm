// 自分で光る材質（灯りの入った看板、自販機、ネオン、夜の窓）の、光る強さ。模様 1 枚を粗い升に分けて持ち、面の絵を作るときに、
// 焼いた光に足す。焼いた光に入れておくと、窓の 1 つずつの形まで光の点で持つことになり、データが何倍にもなる
use crate::baked::{CELLS, Dot};
use crate::lanes::Lanes;
use crate::math::floor;
use crate::scene::Face;
use alloc::vec::Vec;

const SIDE: usize = 64; // 長い方の辺に並ぶ升の数

pub struct Glow {
    // 横と縦の升の数（2 の累乗）と、強さ（白い所の明るさ）。2 つ目からは、縦横を半分に縮めた段
    pub levels: Vec<(usize, usize, Vec<f32>)>,
}

impl Glow {
    // 横と縦が (wide, tall) 画素の模様を分ける升の数
    pub fn size((wide, tall): (usize, usize)) -> (usize, usize) {
        let long = wide.max(tall);
        let count = |side: usize| (side * SIDE.min(long) / long).max(1);
        (count(wide), count(tall))
    }

    pub fn new((wide, tall): (usize, usize), power: Vec<f32>) -> Glow {
        let mut levels = alloc::vec![(wide, tall, power)];
        while let Some((wide, tall, fine)) = levels.last().filter(|(wide, tall, _)| wide * tall > 1) {
            let (across, down) = (2.min(*wide), 2.min(*tall));
            let (half, low) = (wide / across, tall / down);
            let mean = |i: usize| (0..across * down).map(|k| fine[(i / half * down + k / across) * wide + i % half * across + k % across]).sum::<f32>() / (across * down) as f32;
            levels.push((half, low, (0..half * low).map(mean).collect()));
        }
        Glow { levels }
    }

    // 焼いた光の点の間隔が step m の所で使う段と、その段の升の横と縦の半分（m）
    pub fn level(&self, uv: &[f32; 4], step: f32) -> (usize, [f32; 2]) {
        let (wide, tall) = (self.levels[0].0 as f32 * uv[1].abs(), self.levels[0].1 as f32 * uv[3].abs()); // 1 m に並ぶ升の数
        let many = wide * tall * step * step;
        let level = (0..self.levels.len() - 1).find(|level| many <= (2 << (level * 2)) as f32).unwrap_or(self.levels.len() - 1);
        let (across, down, _) = self.levels[level];
        (level, [(across, uv[1]), (down, uv[3])].map(|(count, scale)| 0.5 / (count as f32 * scale.abs()).max(1e-6)))
    }

    // 面の端の点が、となりの面の模様を読まないように、升の半分だけ内側に寄せる
    pub fn inside(at: f32, half: f32, length: f32) -> f32 {
        at.min(length - half).max(half.min(length * 0.5))
    }

    // 縦か横の、面の上の位置 at にかかる 2 つの升の番号と、2 つ目の割合
    fn place(at: f32, (from, scale): (f32, f32), count: usize) -> (usize, usize, f32) {
        let v = (from + at * scale) * count as f32 - 0.5;
        let whole = floor(v);
        let first = whole as i32 as usize;
        (first & (count - 1), (first.wrapping_add(1)) & (count - 1), v - whole)
    }

    // 面の上の (s, t) m での強さ
    pub fn at(&self, face: &Face, s: f32, t: f32) -> f32 {
        let (level, half) = self.level(&face.uv, 1.0 / CELLS as f32);
        let (wide, tall, power) = &self.levels[level];
        let (a, b, fx) = Glow::place(Glow::inside(s, half[0], face.width), (face.uv[0], face.uv[1]), *wide);
        let (c, d, fy) = Glow::place(Glow::inside(t, half[1], face.height), (face.uv[2], face.uv[3]), *tall);
        let row = |y: usize| power[y * wide + a] * (1.0 - fx) + power[y * wide + b] * fx;
        row(c) * (1.0 - fy) + row(d) * fy
    }

    // 光の点の列 dots に、面が自分で出す光を足す。列の並び方は baked::row と同じ
    #[inline(always)]
    pub(crate) fn add<L: Lanes>(&self, face: &Face, start: usize, skip: usize, y: usize, dots: &mut [Dot]) {
        let step = 1.0 / CELLS as f32;
        let (level, half) = self.level(&face.uv, step * skip as f32);
        let (wide, tall, power) = &self.levels[level];
        let (c, d, fy) = Glow::place(Glow::inside(y as f32 * step, half[1], face.height), (face.uv[2], face.uv[3]), *tall);
        let (above, below) = (&power[c * wide..][..*wide], &power[d * wide..][..*wide]);
        for (i, dot) in dots.iter_mut().enumerate() {
            let s = (start + i * skip).saturating_sub(skip) as f32 * step;
            let (a, b, fx) = Glow::place(Glow::inside(s, half[0], face.width), (face.uv[0], face.uv[1]), *wide);
            let mix = |x: usize| above[x] + (below[x] - above[x]) * fy;
            let (left, right) = (mix(a), mix(b));
            let more = L::allf(left + (right - left) * fx);
            for way in &mut dot.0 {
                let at = way.as_mut_ptr().cast();
                unsafe { L::store_a(at, L::addf(L::load_a(at), more)) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Vec3, v3};
    use alloc::vec;

    fn face(width: f32, height: f32, uv: [f32; 4]) -> Face {
        Face { points: Vec::new(), normal: v3(0.0, 0.0, 1.0), distance: 0.0, origin: Vec3::default(), s: v3(1.0, 0.0, 0.0), t: v3(0.0, -1.0, 0.0), width, height, texture: 0, uv, emit: Vec3::default(), light: 0 }
    }

    #[test]
    fn levels_keep_the_mean_and_the_shape() {
        assert_eq!((Glow::size((1024, 256)), Glow::size((16, 16)), Glow::size((64, 512))), ((64, 16), (16, 16), (8, 64)));
        let glow = Glow::new((8, 2), (0..16).map(|i| i as f32).collect());
        assert_eq!(glow.levels.iter().map(|(wide, tall, _)| (*wide, *tall)).collect::<Vec<_>>(), [(8, 2), (4, 1), (2, 1), (1, 1)]);
        assert!(glow.levels.iter().all(|(_, _, power)| (power.iter().sum::<f32>() / power.len() as f32 - 7.5).abs() < 1e-5));
    }

    // 列にまとめて足した光が、1 点ずつ調べた強さと同じこと。面の端では、模様の反対の端の光が混ざらないこと
    #[test]
    fn rows_match_single_points() {
        let glow = Glow::new((16, 8), (0..128).map(|i| if i % 16 == 15 { 9.0 } else { (i % 5) as f32 }).collect());
        let face = face(1.0, 0.5, [0.0, 1.0, 0.0, 2.0]);
        let mut dots = vec![Dot([[1.0; 4]; 3]); 18];
        for y in [0, 3, 8] {
            dots.fill(Dot([[1.0; 4]; 3]));
            crate::simd::Cpu::detect().run(Row { glow: &glow, face: &face, y, dots: &mut dots });
            for (i, dot) in dots.iter().enumerate().skip(1).take(17) {
                let want = 1.0 + glow.at(&face, (i - 1) as f32 / CELLS as f32, y as f32 / CELLS as f32);
                assert!(dot.0.iter().flatten().all(|v| (v - want).abs() < 1e-4), "{i} {y}");
            }
        }
        assert!(glow.at(&face, 0.0, 0.25) < 5.0 && glow.at(&face, 1.0, 0.25) > 8.0);
    }

    struct Row<'a> {
        glow: &'a Glow,
        face: &'a Face,
        y: usize,
        dots: &'a mut [Dot],
    }

    impl crate::lanes::Job for Row<'_> {
        type Out = ();
        #[inline(always)]
        fn run<L: Lanes>(self) {
            self.glow.add::<L>(self.face, 0, 1, self.y, self.dots);
        }
    }
}
