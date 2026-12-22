// 模様の一番細かい段。半分に縮めた絵をなめらかに 2 倍にしたものとの、明るさの差だけを 1 画素 4 ビットで持つ。
// 使うのは目の前の面だけなので、色のまま持たずに、面の絵を作るときに戻す。模様 1 枚のメモリが 3 分の 1 になる
use crate::lanes::{Job, Lanes};
use crate::simd::Cpu;
use alloc::vec;
use alloc::vec::Vec;

pub const SPAN: usize = 208; // 一度に戻せる画素の数
const STEPS: [f32; 16] = [-40.0, -28.0, -19.0, -12.5, -8.0, -5.0, -2.8, -1.2, 0.0, 1.2, 2.8, 5.0, 8.0, 12.5, 19.0, 28.0];
const SAME: usize = 8; // STEPS の中の、差のない番号

pub struct Detail {
    pairs: Vec<[u32; 2]>, // marks の値ごとの、左右の画素に足す数。負の差は、バイトごとにあふれさせて引く
    marks: Vec<u8>,       // 左右 2 画素分の STEPS の番号。下の 4 ビットが左
}

impl Detail {
    // full は一辺 size の絵、half はそれを半分に縮めたもの
    pub fn new(full: &[u32], half: &[u32], size: usize) -> Detail {
        assert!(size.is_power_of_two() && full.len() == size * size && half.len() * 4 == size * size);
        Cpu::detect().run(Thin { full, half, size })
    }

    // 行 y の、first（偶数）から count 画素を to に戻す。half は半分の絵で、一辺 side
    #[inline(always)]
    pub fn row<L: Lanes>(&self, half: &[u32], side: usize, y: usize, first: usize, count: usize, to: &mut [u32; SPAN]) {
        let marks = &self.marks[(y & (side * 2 - 1)) * side..][..side];
        // pairs は、1 バイトの値の全部にある
        let pair = |i: usize| unsafe { L::load8(self.pairs.as_ptr().add(marks[(first / 2 + i) & (side - 1)] as usize).cast()) };
        soften::<L>(half, side, y, first, count, to, |i| L::low64(pair(i), pair(i + 1)));
    }
}

// 半分の絵を、近い画素 3、となり 1 の割合で混ぜて 2 倍にする。more は、半分の絵の 2 画素（戻した 4 画素）ごとに足す数
#[inline(always)]
fn soften<L: Lanes>(half: &[u32], side: usize, y: usize, first: usize, count: usize, to: &mut [u32; SPAN], more: impl Fn(usize) -> L::V) {
    assert!(count <= SPAN && half.len() == side * side);
    let mask = side - 1;
    let row = |y: usize| &half[(y & mask) * side..][..side];
    let (near, far) = (row(y / 2), row(y / 2 + if y % 2 == 0 { mask } else { 1 }));
    let three = |v: L::V| L::add16(v, L::shl16::<1>(v));
    // 縦に混ぜたもの。左右に 1 画素ずつ余分に作る
    let mut mid = [[0u16; 4]; SPAN / 2 + 8];
    for i in (0..count.div_ceil(2) + 2).step_by(4) {
        let four = |row: &[u32]| L::set32(core::array::from_fn(|k| row[(first / 2 + mask + i + k) & mask] as i32));
        let (a, b) = (four(near), four(far));
        let (low, up) = (L::add16(three(L::low8(a, L::zero())), L::low8(b, L::zero())), L::add16(three(L::up8(a, L::zero())), L::up8(b, L::zero())));
        let to = mid[i..][..4].as_mut_ptr().cast::<u8>();
        unsafe {
            L::store(to, low);
            L::store(to.add(16), up);
        }
    }
    for i in (0..count.div_ceil(2)).step_by(2) {
        let around = &mid[i..][..4];
        let load = |k: usize| unsafe { L::load8(around[k].as_ptr().cast()) };
        let two = |k: usize| {
            let here = load(k + 1);
            L::shr16::<4>(L::add16(L::add16(three(L::low64(here, here)), L::low64(load(k), load(k + 2))), L::all16(8)))
        };
        let v = L::add8(L::pack16(two(0), two(1)), more(i));
        unsafe { L::store(to[i * 2..][..4].as_mut_ptr().cast(), v) };
    }
}

struct Thin<'a> {
    full: &'a [u32],
    half: &'a [u32],
    size: usize,
}

impl Job for Thin<'_> {
    type Out = Detail;
    #[inline(always)]
    fn run<L: Lanes>(self) -> Detail {
        let Thin { full, half, size } = self;
        let wide = size.min(SPAN / 16 * 16);
        // full の一番上の 8 ビットは、明るさ（Texture::new）
        let bright = |p: u32| ((p >> 16 & 255) * 77 + (p >> 8 & 255) * 150 + (p & 255) * 29 >> 8) as i32;
        // 絵の全部を、(行、左端、元の画素、なめらかにした画素) に分けて渡す
        let scan = |every: usize, each: &mut dyn FnMut(usize, usize, &[u32], &[u32])| {
            let mut soft = [0u32; SPAN];
            for y in (0..size).step_by(every) {
                for x in (0..size).step_by(wide) {
                    let count = wide.min(size - x);
                    soften::<L>(half, size / 2, y, x, count, &mut soft, |_| L::zero());
                    each(y, x, &full[y * size + x..][..count], &soft[..count]);
                }
            }
        };
        // 大きい方から 0.7% の差が、一番上の段になるようにする
        let (mut sizes, mut total) = ([0u32; 256], 0);
        scan(5, &mut |_, _, full, soft| {
            for (a, b) in full.iter().zip(soft) {
                sizes[((a >> 24) as i32 - bright(*b)).unsigned_abs() as usize & 255] += 1;
            }
            total += full.len() as u32;
        });
        let mut over = 0;
        let most = (0..256).rev().find(|i| {
            over += sizes[*i];
            over * 140 > total
        }).unwrap_or(0);
        let scale = (most as f32 / STEPS[15]).max(0.35);
        let steps = STEPS.map(|v| libm::roundf(v * scale).clamp(-127.0, 127.0) as i32);
        let nearest: Vec<u8> = (-255..=255).map(|gap: i32| (0..16u8).min_by_key(|i| (gap - steps[*i as usize]).abs()).unwrap_or(0)).collect();
        let mut marks = vec![0u8; size * size / 2];
        scan(1, &mut |y, x, full, soft| {
            let to = &mut marks[(y * size + x) / 2..][..full.len() / 2];
            for (i, (a, b)) in full.iter().zip(soft).enumerate() {
                let mut mark = nearest[((a >> 24) as i32 - bright(*b) + 255) as usize] as usize;
                // どの成分も 0〜255 に収まる差にする
                let parts = b.to_le_bytes();
                let (low, high) = (parts.into_iter().min().unwrap_or(0) as i32, parts.into_iter().max().unwrap_or(0) as i32);
                while steps[mark] < -low {
                    mark += 1;
                }
                while steps[mark] > 255 - high {
                    mark -= 1;
                }
                to[i / 2] |= (mark as u8) << (i % 2 * 4);
            }
        });
        let one = |mark: usize| steps[mark] as u8 as u32 * 0x0101_0101;
        debug_assert!(steps[SAME] == 0);
        Detail { pairs: (0..256).map(|byte| [one(byte & 15), one(byte >> 4)]).collect(), marks }
    }
}

#[cfg(test)]
mod tests {
    use crate::scene::{Skin, Texture};

    // 戻した絵が元に近く、端がつながり、途中から戻しても同じになること
    #[test]
    fn near_the_original() {
        let size = 256;
        let color = |i: usize| {
            let (x, y) = (i % size, i / size);
            let wave = |v: f32| libm::sinf(v * core::f32::consts::TAU / size as f32);
            let light = 0.55 + 0.2 * wave(x as f32 * 3.0 + y as f32) + 0.12 * wave(y as f32 * 40.0) * wave(x as f32 * 31.0) + if (x / 32 + y / 32) % 2 == 0 { 0.1 } else { 0.0 };
            [light, light * 0.8, light * 0.5].map(|v| (v * 255.0) as u8)
        };
        let texture = Texture::new(size, 1.0, Skin::default(), (0..size * size).map(color));
        let full = texture.texels.clone();
        let thin = texture.thin();
        assert_eq!((thin.size, thin.texels.len()), (size / 2, size * size / 4));
        let (whole, texels) = thin.finest();
        assert_eq!(whole, size);
        let gap = |a: u32, b: u32| a.to_le_bytes().iter().zip(b.to_le_bytes()).map(|(a, b)| a.abs_diff(b) as u64).sum::<u64>();
        let sum: u64 = full.iter().zip(&texels).map(|(a, b)| gap(*a, *b)).sum();
        assert!(sum < (size * size * 4) as u64 * 3, "平均の差 {}", sum as f32 / (size * size * 4) as f32);
        let mut part = [0u32; super::SPAN];
        thin.detail.as_ref().unwrap().row::<crate::lanes::Plain>(&thin.texels, thin.size, 7, 250, 20, &mut part);
        assert!((0..20).all(|i| part[i] == texels[7 * size + (250 + i) % size]));
    }
}
