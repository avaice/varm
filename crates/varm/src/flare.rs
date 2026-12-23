// 撃った瞬間の火や爆発で、まわりの面が明るくなる。仕上げの前に、画素の色を、明かりからの距離に応じて何倍かにする。
// 面の向きと元の色は分からないので、CELL 画素四方の升の明るさから見積もる
use crate::air::{Deep, SKY, code, depth};
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::cbrt;
use crate::math::{Camera, Vec3, small};
use crate::post::CELL;
use crate::render::Renderer;
use crate::sight::{self, stretches};
use crate::work::Workers;
use alloc::vec::Vec;

pub const PALE: f32 = 0.35; // 面の反射率の見当
pub const MOST: f32 = 4.0; // 倍率の上限は、1 とこれの和
const ONE: f32 = 4096.0;

impl Renderer {
    // lamp で点いた明かりを、画素と light（升の明るさの平均）に掛ける。deeps は、升ごとの奥行き
    pub(crate) fn flare(&mut self, light: &mut Aligned, deeps: &[Deep], workers: &impl Workers) {
        let Some((camera, _)) = self.past.filter(|_| !self.lamps.is_empty()) else { return };
        let size = (self.width.div_ceil(CELL), self.height.div_ceil(CELL));
        // 升の真ん中の奥行き。空と、手に持った物は変えないので、0 にする
        let mut depth: Vec<f32> = deeps.iter().map(|deep| if deep.middle == 0 { 0.0 } else { depth(deep.middle) }).collect();
        for (y, (line, deeps)) in depth.chunks_mut(size.0).zip(deeps.chunks(size.0)).enumerate() {
            for (from, to, _) in stretches(&self.sight.rows[(y * CELL + CELL / 2).min(self.height - 1)]).filter(|(_, _, face)| *face == sight::SKY as usize) {
                let cells = (from + CELL / 2 - 1) / CELL..(to + CELL / 2 - 1) / CELL;
                line[cells.clone()].iter_mut().zip(&deeps[cells]).filter(|(_, deep)| deep.middle as u32 == code(SKY) >> 24).for_each(|(depth, _)| *depth = 0.0);
            }
        }
        let half = (self.half * self.width as f32 / self.height as f32, self.half);
        let mut gain = core::mem::take(&mut self.gain);
        gain.resize(size.0 * size.1 * 2);
        self.cpu.run(Gain { lamps: &self.lamps, camera: &camera, half, depth: &depth, size, light, gain: &mut gain });
        let (width, height, stride, cpu) = (self.width, self.height, self.stride(), self.cpu);
        workers.each(self.pixels.chunks_mut(stride * CELL).enumerate().take(height.div_ceil(CELL)).collect(), |(band, pixels)| {
            cpu.run(Kindle { gain: &gain, size, width, stride, top: band * CELL, rows: (height - band * CELL).min(CELL), pixels });
        });
        self.gain = gain;
    }
}

// 升ごとの倍率を求める
struct Gain<'a> {
    lamps: &'a [(Vec3, Vec3)],
    camera: &'a Camera,
    half: (f32, f32),
    depth: &'a [f32],
    size: (usize, usize),
    light: &'a mut [u32],
    gain: &'a mut [u32], // 色は 3 乗根で表しているので、倍率も 3 乗根にして、ONE を 1 とする 16 ビットで 青、緑、赤、- の順に入れる
}

impl Job for Gain<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Gain { lamps, camera, half, depth, size: (wide, tall), light, gain } = self;
        assert!(depth.len() >= wide * tall && light.len() >= wide * tall * 4 && gain.len() >= wide * tall * 2);
        let all = L::allf;
        for k in 0..wide * tall {
            let part = |i: usize, count: usize| (small(i) + 0.5) * 2.0 / small(count) - 1.0;
            let mut more = L::setf([1.0; 4]);
            if depth[k] > 0.0 {
                let way = camera.forward + camera.right * (part(k % wide, wide) * half.0) - camera.up * (part(k / wide, tall) * half.1);
                let at = camera.eye + way * depth[k];
                let sum = lamps.iter().fold(Vec3::default(), |sum, (lamp, power)| {
                    let gap = at - *lamp;
                    sum + *power * (1.0 / (gap.dot(gap) + 0.25))
                });
                // 色ごとに割ると、どの面も明かりの色に近づいてしまう。明るさで割って、面の色を残す
                let own = [0, 1, 2].map(|i| f32::from_bits(light[k * 4 + i])).iter().sum::<f32>();
                let sum = sum * (PALE * 3.0 / (own + 0.012));
                let sum = sum * (MOST / sum.x.max(sum.y).max(sum.z).max(MOST));
                more = L::addf(more, L::setf([sum.z, sum.y, sum.x, 0.0]));
            }
            unsafe {
                let at = light.as_mut_ptr().add(k * 4).cast();
                L::store(at, L::mulf(L::load(at), more));
                let root = L::whole(L::mulf(cbrt::<L>(more), all(ONE)));
                L::store8(gain.as_mut_ptr().add(k * 2).cast(), L::pack32(root, root));
            }
        }
    }
}

// 画素の色に、升の間をなめらかにつないだ倍率を掛ける
struct Kindle<'a> {
    gain: &'a [u32],
    size: (usize, usize),
    width: usize,
    stride: usize,
    top: usize,
    rows: usize,
    pixels: &'a mut [u32],
}

impl Job for Kindle<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Kindle { gain, size: (wide, tall), width, stride, top, rows, pixels } = self;
        assert!(gain.len() >= wide * tall * 2 && width <= wide * CELL && stride % 4 == 0 && pixels.len() >= (rows - 1) * stride + width);
        let zero = L::zero();
        let one = L::all16(ONE as i16);
        for y in 0..rows {
            let at = ((top + y) * 2 + 1) as i32 - CELL as i32; // CELL * 2 で 1 升
            let (above, part) = (at.max(0) as usize / (CELL * 2), at.max(0) as usize % (CELL * 2));
            let below = (above + 1).min(tall - 1);
            let part = L::all16((part * 32768 / (CELL * 2)) as i16);
            let read = |i: usize| unsafe {
                let row = |row: usize| L::load8(gain.as_ptr().add((row * wide + i.min(wide - 1)) * 2).cast());
                let (a, b) = (row(above), row(below));
                let v = L::add16(a, L::mulr16(L::sub16(b, a), part));
                L::low64(v, v)
            };
            // 升の真ん中から、次の升の真ん中まで
            let mut here = read(0);
            for i in 0..=wide {
                let next = read(i);
                let (left, right) = ((i * CELL).saturating_sub(CELL / 2), (i * CELL + CELL / 2).min(width));
                if L::signs(L::same32(here, one)) != 15 || L::signs(L::same32(next, one)) != 15 {
                    let step = L::sub16(next, here);
                    for x in (left..right).step_by(4) {
                        let ramp = |k: usize| {
                            let at = |k: usize| ((x + k + CELL / 2 - i * CELL) * 2 + 1) as i32 * 32768 / (CELL as i32 * 2);
                            let (a, b) = (at(k), at(k + 1));
                            L::add16(here, L::mulr16(step, L::set32([a << 16 | a, a << 16 | a, b << 16 | b, b << 16 | b])))
                        };
                        unsafe {
                            let to = pixels.as_mut_ptr().add(y * stride + x).cast();
                            let old = L::load_a(to);
                            let times = |v: L::V, by: L::V| L::high16(L::shl16::<4>(v), by);
                            L::store_a(to, L::pack16(times(L::low8(old, zero), ramp(0)), times(L::up8(old, zero), ramp(2))));
                        }
                    }
                }
                here = next;
            }
        }
    }
}
