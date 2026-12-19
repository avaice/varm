// 仕上げ。にじみ、自動露出、色の調整、粒子を足して、拡大する。にじみと粒子、拡大のなめらかさは、外して軽くできる
use crate::light::{LINEAR_BITS, MAX, decode};
use crate::render::Renderer;
use crate::work::{BAND, Workers};
use alloc::vec;
use alloc::vec::Vec;

const SMALL: usize = 4; // にじみの計算に使う縮小の割合
const LINEAR: usize = 1 << LINEAR_BITS;

#[derive(Clone, Copy)]
pub struct Look {
    pub bloom: f32,
    pub grain: u32,
    pub target: f32, // 画面の明るさの目安
}

impl Default for Look {
    fn default() -> Look { Look { bloom: 0.09, grain: 5, target: 0.17 } }
}

// オープニングの絵に最後に掛けるもの
#[derive(Clone, Copy, Default)]
pub struct Grade {
    pub flash: f32,      // 撃った光で明るくする
    pub mix: f32,        // color へ寄せる割合
    pub color: [f32; 3],
    pub scope: f32,      // スコープの円の大きさ。0 で出さない。1 を超えると十字を消す
}

impl Grade {
    // 周辺を落とし、赤を少し抑え、暗い所は青緑、明るい所は琥珀へ寄せる
    fn paint(&self, line: &mut [u32], y: usize, width: usize, height: usize) {
        let (w, h) = (width as f32, height as f32);
        let dy = y as f32 / h - 0.5;
        let (sy, edge) = (y as f32 - h * 0.5, self.scope * 0.94);
        let thin = 1.2 * h / 1080.0;
        for (x, pixel) in line.iter_mut().enumerate() {
            let dx = x as f32 / w - 0.5;
            let gain = (1.13 + self.flash * 0.22) * (1.0 - 0.62 * dx * dx - 0.5 * dy * dy);
            let mut px = [0.0f32; 3];
            for k in 0..3 {
                let value = (*pixel >> (16 - 8 * k) & 255) as f32;
                px[k] = (value - [13.0, 17.0, 19.0][k]) * gain + [3.0, 6.0, 13.0][k] + self.flash * [22.0, 11.0, 2.0][k];
            }
            let l = (0.3 * px[0] + 0.59 * px[1] + 0.11 * px[2]).clamp(0.0, 255.0);
            let u = l / 255.0;
            let mut cover = 1.0;
            if self.scope > 0.0 {
                // 円の外は黒、縁は少し暗く、細い十字
                let sx = x as f32 - w * 0.5;
                let r = libm::sqrtf(sx * sx + sy * sy) / (h * 0.5);
                cover = ((edge - r) * h * 0.25).clamp(0.0, 1.0) * (1.0 - 0.55 * libm::powf(r / edge.max(0.01), 6.0).min(1.0));
                let thick = if r > 0.45 * self.scope { thin * 3.5 } else { thin };
                if self.scope <= 1.0 && (sx.abs() < thick || sy.abs() < thick) && r < edge {
                    cover *= 0.06;
                }
            }
            let mut out = 0;
            for k in 0..3 {
                let saturation = if k == 0 && px[0] > px[1] { 0.84 } else { 0.92 };
                let tone = [-3.0, 2.0, 5.0][k] * (1.0 - u) * 1.4 + [7.0, 3.0, -5.0][k] * u * u * 1.3;
                let v = (l + (px[k] - l) * saturation + tone).clamp(0.0, 255.0);
                let v = (v * (1.0 - self.mix) + self.color[k] * self.mix) as u32 as f32 * cover;
                out |= (v as u32).min(255) << (16 - 8 * k);
            }
            *pixel = out;
        }
    }
}

pub struct Post {
    width: usize, // 縮小した絵の大きさ
    height: usize,
    pub look: Look,
    pub glow: bool,   // にじみと粒子を足す
    pub smooth: bool, // 拡大するとき、画素の間をなめらかにつなぐ
    pub grade: Option<Grade>,
    exposure: f32,
    linear: [u16; 256],   // 8 ビットの色 → 明るさ
    kept: [u32; 256],     // にじみで薄まった分を引いた明るさ（256 倍）
    tones: [Vec<u8>; 3],  // 明るさ → 画面の色
    plain: [[u8; 256]; 3], // 8 ビットの色 → 画面の色。にじみと粒子を足さないときに使う
    toned: f32,           // tones を作ったときの露出
    small: Vec<[u32; 3]>, // 縮小した絵。shrink の後は明るさの 4 倍、glow の後は足す明るさの 256 倍
    wide: Vec<[u32; 3]>,
    spare: Vec<[u32; 3]>,
    seed: u32,
    tonal: Vec<u32>, // 拡大する前の、仕上げた色
    rows: Vec<u32>,  // 横にだけ拡大した行。BAND ごとに 2 行
}

// 映画のフィルムに近い明るさの曲線
fn film(v: f32) -> f32 {
    ((v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14)).clamp(0.0, 1.0)
}

impl Post {
    pub fn new() -> Post {
        Post {
            width: 0,
            height: 0,
            look: Look::default(),
            glow: true,
            smooth: true,
            grade: None,
            exposure: 0.0,
            linear: core::array::from_fn(|v| (decode(v as u8) / MAX * (LINEAR - 1) as f32) as u16),
            kept: [0; 256],
            tones: [(); 3].map(|_| vec![0; LINEAR]),
            plain: [[0; 256]; 3],
            toned: 0.0,
            small: Vec::new(),
            wide: Vec::new(),
            spare: Vec::new(),
            seed: 1,
            tonal: Vec::new(),
            rows: Vec::new(),
        }
    }

    // renderer の絵を仕上げて、out（縦横が renderer の scale 倍、1 行 stride 画素）に書く。縦横は 4 の倍数
    pub fn finish(&mut self, renderer: &mut Renderer, seconds: f32, out: &mut [u32], stride: usize, scale: usize, workers: &impl Workers) {
        let (width, height) = (renderer.width, renderer.height);
        if (width / SMALL, height / SMALL) != (self.width, self.height) {
            (self.width, self.height) = (width / SMALL, height / SMALL);
            for image in [&mut self.small, &mut self.wide, &mut self.spare] {
                image.resize(self.width * self.height, [0; 3]);
            }
            self.tonal.resize(width * height, 0);
        }
        self.shrink(&renderer.pixels);
        self.expose(seconds);
        if self.glow {
            self.glow();
        }
        self.seed = self.seed.wrapping_add(1);
        let keep = ((1.0 - self.look.bloom) * 256.0) as u32;
        self.kept = self.linear.map(|v| v as u32 * keep);
        let mut tonal = core::mem::take(&mut self.tonal);
        workers.each(tonal.chunks_mut(width * BAND).enumerate().collect(), |(band, lines)| {
            for (i, line) in lines.chunks_mut(width).enumerate() {
                let y = band * BAND + i;
                let from = &renderer.pixels[y * width..][..width];
                if self.glow { self.tone(y, from, line) } else { self.tone_plain(from, line) }
            }
        });
        renderer.smooth(&mut tonal);
        if let Some(grade) = self.grade {
            workers.each(tonal.chunks_mut(width * BAND).enumerate().collect(), |(band, lines)| {
                for (i, line) in lines.chunks_mut(width).enumerate() {
                    grade.paint(line, band * BAND + i, width, height);
                }
            });
        }
        let cpu = renderer.cpu;
        let wide = width * scale;
        self.rows.resize(wide * 2 * height.div_ceil(BAND), 0);
        let smooth = self.smooth;
        workers.each(out.chunks_mut(stride * scale * BAND).zip(self.rows.chunks_mut(wide * 2)).enumerate().collect(), |(band, (lines, rows))| {
            let from = band * BAND;
            if !smooth {
                let here = &mut rows[..wide];
                for (line, lines) in tonal[from * width..].chunks_exact(width).zip(lines.chunks_mut(stride * scale)) {
                    cpu.repeat(line, scale, here);
                    lines.chunks_mut(stride).for_each(|out| out[..wide].copy_from_slice(here));
                }
                return;
            }
            let (mut above, mut here) = rows.split_at_mut(wide);
            cpu.widen(&tonal[from.saturating_sub(1) * width..][..width], scale, above);
            for (line, lines) in tonal[from * width..].chunks_exact(width).zip(lines.chunks_mut(stride * scale)) {
                cpu.widen(line, scale, here);
                for (i, out) in lines.chunks_mut(stride).enumerate() {
                    cpu.blend(above, here, ((i + 1) * 16 + scale / 2) / scale, &mut out[..wide]);
                }
                core::mem::swap(&mut above, &mut here);
            }
        });
        self.tonal = tonal;
    }

    fn shrink(&mut self, pixels: &[u32]) {
        let (width, linear) = (self.width, &self.linear);
        for (i, small) in self.small.iter_mut().enumerate() {
            let (x, y) = (i % width * SMALL, i / width * SMALL);
            let mut sum = [0u32; 3];
            for dy in [0, 2] {
                for p in pixels[(y + dy) * width * SMALL + x..][..SMALL].iter().step_by(2) {
                    for (sum, shift) in sum.iter_mut().zip([16, 8, 0]) {
                        *sum += linear[(p >> shift & 255) as usize] as u32;
                    }
                }
            }
            *small = sum;
        }
    }

    // 画面の明るさに、目のように少しずつ慣れる
    fn expose(&mut self, seconds: f32) {
        let unit = MAX / (LINEAR - 1) as f32;
        // 明るい窓に引っ張られすぎないよう、上を抑えて平均する
        let top = (0.7 / unit * 4.0) as u32;
        let sum: u64 = self.small.iter().map(|c| ((c[0] * 77 + c[1] * 154 + c[2] * 25) >> 8).min(top) as u64).sum();
        let mean = sum as f32 * unit * 0.25 / (self.width * self.height) as f32;
        let goal = (self.look.target / mean.max(0.01)).clamp(0.4, 4.0);
        if self.exposure == 0.0 {
            self.exposure = goal;
        }
        self.exposure += (goal - self.exposure) * (seconds * 1.8).min(1.0);
        if (self.exposure / self.toned.max(1e-6) - 1.0).abs() < 0.01 {
            return;
        }
        self.toned = self.exposure;
        // 暗い所は青緑、明るい所は橙に寄せる
        let grade = [(0.000, 1.04), (0.006, 1.0), (0.012, 0.93)];
        for (tone, (lift, gain)) in self.tones.iter_mut().zip(grade) {
            for (i, tone) in tone.iter_mut().enumerate() {
                let v = film(i as f32 * unit * self.exposure * gain);
                let v = libm::powf(v, 1.0 / 2.2);
                *tone = ((v + lift * (1.0 - v)) * 255.0 + 0.5) as u8;
            }
        }
        self.plain = core::array::from_fn(|c| self.linear.map(|v| self.tones[c][v as usize]));
    }

    fn glow(&mut self) {
        blur(&mut self.small, &mut self.spare, self.width, 2);
        self.wide.copy_from_slice(&self.small);
        blur(&mut self.wide, &mut self.spare, self.width, 8);
        // 2 つの平均に bloom を掛けて、明るさの 256 倍にする（縮小した絵は 4 倍なので、256 / 4 / 2 を掛ける）
        let part = (self.look.bloom * 32.0 * 256.0) as u32;
        for (small, wide) in self.small.iter_mut().zip(&self.wide) {
            for (s, w) in small.iter_mut().zip(wide) {
                *s = (*s + *w) * part >> 8;
            }
        }
    }

    fn tone_plain(&self, from: &[u32], to: &mut [u32]) {
        let [red, green, blue] = &self.plain;
        for (p, to) in from.iter().zip(to) {
            *to = (red[(p >> 16 & 255) as usize] as u32) << 16 | (green[(p >> 8 & 255) as usize] as u32) << 8 | blue[(p & 255) as usize] as u32;
        }
    }

    fn tone(&self, y: usize, from: &[u32], to: &mut [u32]) {
        // 縮小した絵の上での縦の位置（256 倍）
        let at = ((y as i32 * 2 - 3) * 32).clamp(0, (self.height as i32 - 1) * 256 - 1) as usize;
        let (row, part) = (at >> 8, (at & 255) as u32);
        let (a, b) = (&self.small[row * self.width..][..self.width], &self.small[(row + 1) * self.width..][..self.width]);
        let glow = |x: usize| core::array::from_fn::<i32, 3, _>(|c| ((a[x][c] * (256 - part) + b[x][c] * part) >> 8) as i32);
        let (linear, tones, grain) = (LINEAR - 1, [&self.tones[0][..LINEAR], &self.tones[1][..LINEAR], &self.tones[2][..LINEAR]], self.look.grain);
        // 粒子は行ごとに違う種から始める
        let mut seed = (self.seed.wrapping_mul(0x85EB_CA6B) ^ (y as u32 + 1).wrapping_mul(0x9E37_79B1)) | 1;
        let mut here = glow(0);
        for (x, (from, to)) in from.chunks_exact(SMALL).zip(to.chunks_exact_mut(SMALL)).enumerate() {
            let next = glow((x + 1).min(self.width - 1));
            // 4 画素の間は、直線でつなぐ
            let step: [i32; 3] = core::array::from_fn(|c| (next[c] - here[c]) / SMALL as i32);
            let mut add = here;
            for (p, to) in from.iter().zip(to) {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let grain = 2048 - 32 * grain + (seed & 63) * grain; // 0.5 を中心に明るさを揺らす
                let channel = |c: usize, shift: u32| {
                    let light = (self.kept[(p >> shift & 255) as usize] + add[c] as u32) >> 8;
                    (tones[c][((light * grain >> 11) as usize).min(linear)] as u32) << shift
                };
                *to = channel(0, 16) | channel(1, 8) | channel(2, 0);
                add = [add[0] + step[0], add[1] + step[1], add[2] + step[2]];
            }
            here = next;
        }
    }
}

// 横と縦に、幅 radius * 2 + 1 の平均を 2 回ずつかける
fn blur(image: &mut [[u32; 3]], spare: &mut [[u32; 3]], width: usize, radius: usize) {
    for _ in 0..2 {
        for (from, to) in image.chunks_exact(width).zip(spare.chunks_exact_mut(width)) {
            average(from, to, 0, 1, width, radius);
        }
        for x in 0..width {
            average(spare, image, x, width, spare.len() / width, radius);
        }
    }
}

fn average(from: &[[u32; 3]], to: &mut [[u32; 3]], start: usize, step: usize, count: usize, radius: usize) {
    let at = |i: isize| from[start + i.clamp(0, count as isize - 1) as usize * step];
    let r = radius as isize;
    let mut sum = [0u32; 3];
    for i in -r..=r {
        let v = at(i);
        (0..3).for_each(|c| sum[c] += v[c]);
    }
    let scale = ((1u64 << 32) / (radius as u64 * 2 + 1)) + 1; // 割り算の代わりに掛ける
    for i in 0..count as isize {
        to[start + i as usize * step] = sum.map(|v| (v as u64 * scale >> 32) as u32);
        let (add, sub) = (at(i + r + 1), at(i - r));
        (0..3).for_each(|c| sum[c] = sum[c] + add[c] - sub[c]);
    }
}
