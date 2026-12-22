// 仕上げ。自動露出、フィルムのような明るさの曲線、にじみ、周辺の暗さ、粒子を、描いた画素の上でそのまま掛ける
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::{MAX, cbrt};
use crate::render::Renderer;
use crate::work::{BAND, Workers};
use alloc::vec::Vec;

const CELL: usize = 8; // にじみと露出は、この大きさの升の平均から求める
const GRAIN: usize = 64; // 粒子の模様の 1 辺

// 明るさの曲線。色の値（明るさの 3 乗根）に露出の 3 乗根を掛けたものを z として、t = 1 - z / TOP から 1 - (CURVE[0] t + CURVE[1] t^2 + …)。
// フィルムの曲線と、画面のガンマ 2.2 をまとめたもの
const TOP: f32 = 0.94;
const CURVE: [f32; 5] = [1.055, -7.221, 18.724, -14.554, 2.986];
const LIFT: [f32; 3] = [0.012, 0.006, 0.0]; // 青、緑、赤の順。一番暗い所の色
const GAIN: [f32; 3] = [0.93, 1.0, 1.04];   // 明るさに掛ける割合。暗い所は青緑、明るい所は橙に寄る
const EXPOSURE: (f32, f32) = (0.4, 4.0);
const VEIL: f32 = 16384.0;

#[derive(Clone, Copy)]
pub struct Look {
    pub bloom: f32,  // にじみとして足す割合
    pub grain: f32,  // 粒子の強さ。1 で、色の 1 段分
    pub target: f32, // 画面の明るさの目安
    pub corner: f32, // 画面の角の暗さ
}

impl Default for Look {
    fn default() -> Look { Look { bloom: 0.10, grain: 1.0, target: 0.17, corner: 0.30 } }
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
    pub look: Look,
    pub glow: bool,   // にじみを足す
    pub smooth: bool, // 拡大するとき、画素の間をなめらかにつなぐ
    pub grade: Option<Grade>,
    exposure: f32,
    size: (usize, usize),  // 升の数
    light: Aligned,        // 升ごとの明るさの平均（f32 で 青、緑、赤、-）
    halos: Vec<Halo>,      // light を半分ずつ縮めてぼかしたもの
    keep: Aligned,         // 升ごとの、にじみで残る暗さの割合（16 ビットで 32768 が 1。青、緑、赤、-）
    veil: Aligned,         // 升ごとの、にじみで黒が浮く量。曲線の 3 乗の係数に足す（16 ビットで VEIL が 1）
    across: Aligned,       // 横の 4 画素ごとの、色に掛ける値（16 ビットで 32768 が 1）
    grain: Aligned,        // 粒子の模様。GRAIN 行。端をつなぐため、横に 2 回並べてある
    grained: f32,          // grain を作ったときの強さ
    seed: u32,
    rows: Vec<u32>, // 横にだけ拡大した行。BAND ごとに 2 行
}

#[derive(Default)]
struct Halo {
    size: (usize, usize),
    cells: Aligned, // f32 で 4 つずつ
}

impl Post {
    pub fn new() -> Post {
        Post {
            look: Look::default(),
            glow: true,
            smooth: true,
            grade: None,
            exposure: 0.0,
            size: (0, 0),
            light: Aligned::default(),
            halos: Vec::new(),
            keep: Aligned::default(),
            veil: Aligned::default(),
            across: Aligned::default(),
            grain: Aligned::default(),
            grained: 0.0,
            seed: 1,
            rows: Vec::new(),
        }
    }

    // renderer の絵を仕上げて、out（縦横が renderer の scale 倍、1 行 stride 画素）に書く
    pub fn finish(&mut self, renderer: &mut Renderer, seconds: f32, out: &mut [u32], stride: usize, scale: usize, workers: &impl Workers) {
        self.develop(renderer, seconds, workers);
        self.enlarge(renderer, out, stride, scale, workers);
    }

    // renderer の画素を、画面の色（0x00RRGGBB）に直す
    pub fn develop(&mut self, renderer: &mut Renderer, seconds: f32, workers: &impl Workers) {
        let (width, height, stride, cpu) = (renderer.width, renderer.height, renderer.stride(), renderer.cpu);
        self.resize(width, height);
        self.seed = self.seed.wrapping_mul(0x9E37_79B1).wrapping_add(0x85EB_CA6B);

        let (across, _) = self.size;
        let mut light = core::mem::take(&mut self.light);
        let pixels = &renderer.pixels[..];
        workers.each(light.chunks_mut(across * 4).enumerate().collect(), |(row, cells)| {
            cpu.run(Shrink { pixels: &pixels[row * CELL * stride..], stride, width, height: (height - row * CELL).min(CELL), cells });
        });
        self.light = light;
        self.expose(seconds);
        self.prepare(width);
        if self.glow {
            let scale = self.scale();
            let bloom = self.look.bloom / (1.0 - self.look.bloom);
            cpu.run(Bleed { light: &self.light, size: self.size, halos: &mut self.halos, keep: &mut self.keep, veil: &mut self.veil, bloom, scale });
        } else {
            self.keep.fill(0x7FFF_7FFF);
            self.veil.fill(0);
        }

        let post = &*self;
        workers.each(renderer.pixels.chunks_mut(stride * BAND).enumerate().collect(), |(band, pixels)| {
            cpu.run(Tone { post, top: band * BAND, width, height, stride, pixels });
            if let Some(grade) = post.grade {
                for (i, line) in pixels.chunks_mut(stride).enumerate() {
                    grade.paint(&mut line[..width], band * BAND + i, width, height);
                }
            }
        });
    }

    // 仕上げた画素を scale 倍にして out に書く
    pub fn enlarge(&mut self, renderer: &Renderer, out: &mut [u32], stride: usize, scale: usize, workers: &impl Workers) {
        let (width, height, own, cpu) = (renderer.width, renderer.height, renderer.stride(), renderer.cpu);
        let line = |y: usize| &renderer.pixels[y * own..][..width];
        if scale == 1 {
            workers.each(out.chunks_mut(stride).take(height).enumerate().collect(), |(y, out)| out[..width].copy_from_slice(line(y)));
            return;
        }
        let wide = width * scale;
        self.rows.resize(wide * 2 * height.div_ceil(BAND), 0);
        let smooth = self.smooth;
        workers.each(out.chunks_mut(stride * scale * BAND).zip(self.rows.chunks_mut(wide * 2)).enumerate().collect(), |(band, (lines, rows))| {
            let from = band * BAND;
            let lines = lines.chunks_mut(stride * scale).zip(from..height);
            if !smooth {
                let here = &mut rows[..wide];
                for (lines, y) in lines {
                    cpu.repeat(line(y), scale, here);
                    lines.chunks_mut(stride).for_each(|out| out[..wide].copy_from_slice(here));
                }
                return;
            }
            let (mut above, mut here) = rows.split_at_mut(wide);
            cpu.widen(line(from.saturating_sub(1)), scale, above);
            for (lines, y) in lines {
                cpu.widen(line(y), scale, here);
                for (i, out) in lines.chunks_mut(stride).enumerate() {
                    cpu.blend(above, here, ((i + 1) * 16 + scale / 2) / scale, &mut out[..wide]);
                }
                core::mem::swap(&mut above, &mut here);
            }
        });
    }

    fn resize(&mut self, width: usize, height: usize) {
        if self.grain.is_empty() || self.grained != self.look.grain {
            self.grained = self.look.grain;
            self.grain.resize(GRAIN * GRAIN * 2);
            let grains = grains();
            for (i, out) in self.grain.iter_mut().enumerate() {
                let (x, y) = (i % (GRAIN * 2) % GRAIN, i / (GRAIN * 2));
                let value = 128.0 + (grains[y * GRAIN + x] as f32 - 127.5) * self.grained;
                *out = value.clamp(0.0, 255.0) as u32 * 0x0101_0101;
            }
        }
        let size = (width.div_ceil(CELL), height.div_ceil(CELL));
        if size == self.size {
            return;
        }
        self.size = size;
        self.light.resize(size.0 * size.1 * 4);
        self.keep.resize(size.0 * size.1 * 2);
        self.veil.resize(size.0 * size.1 * 2);
        self.halos.clear();
        let mut size = size;
        while self.halos.len() < 5 && size.0 > 2 && size.1 > 2 {
            size = (size.0.div_ceil(2), size.1.div_ceil(2));
            let mut cells = Aligned::default();
            cells.resize(size.0 * size.1 * 4);
            self.halos.push(Halo { size, cells });
        }
        self.across.resize(width);
    }

    // 画面の明るさに、目のように少しずつ慣れる
    fn expose(&mut self, seconds: f32) {
        // 明るい窓に引っ張られすぎないよう、上を抑えて平均する
        let sum: f32 = self.light.as_chunks::<4>().0.iter().map(|c| {
            let [blue, green, red, _] = c.map(f32::from_bits);
            (blue * 0.1 + green * 0.6 + red * 0.3).min(0.7)
        }).sum();
        let mean = sum / (self.size.0 * self.size.1) as f32;
        let goal = (self.look.target / mean.max(0.01)).clamp(EXPOSURE.0, EXPOSURE.1);
        if self.exposure == 0.0 {
            self.exposure = goal;
        }
        self.exposure += (goal - self.exposure) * (seconds * 1.8).min(1.0);
    }

    // 色の値に掛けて、z / TOP にする割合（青、緑、赤）。にじみに回した分だけ、元の光は減る
    fn scale(&self) -> [f32; 3] {
        let own = if self.glow { 1.0 - self.look.bloom } else { 1.0 };
        GAIN.map(|gain| libm::cbrtf(self.exposure * own * gain) / TOP)
    }

    // 横の位置ごとの、色に掛ける値を作る
    fn prepare(&mut self, width: usize) {
        let scale = self.scale();
        let groups = self.across.as_chunks_mut::<4>().0;
        let count = width / 4;
        for (x, group) in groups.iter_mut().enumerate() {
            let side = ((x as f32 + 0.5) / count as f32 - 0.5) * 2.0;
            let gain = 1.0 - self.look.corner * 0.5 * side * side * side * side;
            let [blue, green, red] = scale.map(|scale| (scale * gain * 32768.0).min(65535.0) as u32);
            *group = [green << 16 | blue, red, green << 16 | blue, red];
        }
    }
}

// 升の 1 行分の平均を求める
struct Shrink<'a> {
    pixels: &'a [u32],
    stride: usize,
    width: usize,
    height: usize, // この升の行の中にある画素の行の数
    cells: &'a mut [u32],
}

impl Job for Shrink<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Shrink { pixels, stride, width, height, cells } = self;
        assert!(cells.len() >= width.div_ceil(CELL) * 4 && pixels.len() >= (height - 1) * stride + width && width % 4 == 0);
        cells.fill(0);
        let cells = cells.as_mut_ptr();
        // 上下の 2 行を先に平均する。3 乗して明るさに戻し、16 画素分（上下で 32）を足しても 16 ビットに収まるよう小さくする
        let cube = |v: L::V| L::shr16::<4>(L::high16(L::high16(v, v), v));
        let pairs = height.div_ceil(2);
        for pair in 0..pairs {
            let (a, b) = (pair * 2 * stride, (pair * 2 + 1).min(height - 1) * stride);
            for x in (0..width).step_by(CELL) {
                // 幅が升の半分しかなければ、同じ画素を 2 度使う
                let next = if x + 4 < width { x + 4 } else { x };
                unsafe {
                    let four = |x: usize| {
                        let v = L::mean8(L::load(pixels.as_ptr().add(a + x).cast()), L::load(pixels.as_ptr().add(b + x).cast()));
                        L::add16(cube(L::low8(v, v)), cube(L::up8(v, v)))
                    };
                    let cell = cells.add(x / CELL * 4).cast::<u8>();
                    L::store(cell, L::add16(L::load(cell), L::add16(four(x), four(next))));
                }
            }
        }
        // 切り捨てた分の半分を戻す
        let (zero, half) = (L::zero(), L::allf(pairs as f32 * 4.0));
        let unit = L::allf(MAX * 16.0 / 65536.0 / (pairs * CELL) as f32);
        for i in 0..width.div_ceil(CELL) {
            unsafe {
                let cell = cells.add(i * 4).cast::<u8>();
                let sum = L::load(cell);
                let sum = L::addf(L::small(L::low16(sum, zero)), L::small(L::up16(sum, zero)));
                L::store(cell, L::mulf(L::addf(sum, half), unit));
            }
        }
    }
}

// にじみ。明るさを半分ずつ縮めてから、広げながら足していく
struct Bleed<'a> {
    light: &'a [u32],
    size: (usize, usize),
    halos: &'a mut [Halo],
    keep: &'a mut [u32],
    veil: &'a mut [u32],
    bloom: f32, // 元の光に対する、にじみの割合
    scale: [f32; 3],
}

impl Job for Bleed<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Bleed { light, size, halos, keep, veil, bloom, scale } = self;
        // 半径の小さい順の、足す割合。段が足りなければ、一番粗いものに寄せる
        const SHARE: [f32; 5] = [0.24, 0.26, 0.22, 0.16, 0.12];
        let read = |cells: &[u32], i: usize| unsafe { L::load(cells[i * 4..][..4].as_ptr().cast()) };
        for i in 0..halos.len() {
            let (done, rest) = halos.split_at_mut(i);
            let (from, (wide, tall)) = done.last().map_or((light, size), |halo| (&halo.cells[..], halo.size));
            let (to, (width, _)) = (&mut rest[0].cells, rest[0].size);
            for (k, cell) in to.chunks_exact_mut(4).enumerate() {
                let (x, y) = (k % width * 2, k / width * 2);
                let (right, low) = ((x + 1).min(wide - 1), (y + 1).min(tall - 1));
                let sum = L::addf(L::addf(read(from, y * wide + x), read(from, y * wide + right)), L::addf(read(from, low * wide + x), read(from, low * wide + right)));
                unsafe { L::store(cell.as_mut_ptr().cast(), L::mulf(sum, L::allf(0.25))) };
            }
        }
        // 縦横 2 倍に広げたときの (x, y) の値
        let spread = |cells: &[u32], (width, height): (usize, usize), x: usize, y: usize| {
            let near = |v: usize, size: usize| (v / 2, if v % 2 == 0 { (v / 2).saturating_sub(1) } else { (v / 2 + 1).min(size - 1) });
            let ((x0, x1), (y0, y1)) = (near(x, width), near(y, height));
            let row = |y: usize| L::addf(L::mulf(read(cells, y * width + x0), L::allf(0.75)), L::mulf(read(cells, y * width + x1), L::allf(0.25)));
            L::addf(L::mulf(row(y0), L::allf(0.75)), L::mulf(row(y1), L::allf(0.25)))
        };
        let count = halos.len();
        for i in (0..count).rev() {
            let (fine, rough) = halos.split_at_mut(i + 1);
            let Halo { size, cells } = &mut fine[i];
            let width = size.0;
            let share = if i + 1 == count { SHARE[i..].iter().sum() } else { SHARE[i] };
            for (k, cell) in cells.chunks_exact_mut(4).enumerate() {
                let mut v = L::mulf(read(cell, 0), L::allf(share));
                if let Some(rough) = rough.first() {
                    v = L::addf(v, spread(&rough.cells, rough.size, k % width, k / width));
                }
                unsafe { L::store(cell.as_mut_ptr().cast(), v) };
            }
        }
        // 光を足したときの明るくなり方を、中くらいの明るさでは keep、暗い所では veil で合わせる（どちらも z / TOP）
        const MIDDLE: f32 = 0.48;
        const DARK: f32 = 0.13;
        let scale = L::setf([scale[0], scale[1], scale[2], 0.0]);
        let (one, zero) = (L::allf(1.0), L::zero());
        let cube = |v: f32| {
            let own = L::divf(L::allf(v), L::maxf(scale, L::allf(1e-3)));
            L::mulf(L::mulf(own, own), own)
        };
        let (middle, dark) = (cube(MIDDLE), cube(DARK));
        // 曲線の、1 から引く方
        let shade = |t: L::V| CURVE.iter().rev().fold(zero, |sum, c| L::mulf(L::addf(sum, L::allf(*c)), t));
        for (k, (keep, veil)) in keep.chunks_exact_mut(2).zip(veil.chunks_exact_mut(2)).enumerate().take(size.0 * size.1) {
            let glow = match halos.first() {
                Some(halo) => L::mulf(spread(&halo.cells, halo.size, k % size.0, k / size.0), L::allf(bloom / MAX)),
                None => zero,
            };
            let left = |own: L::V| L::maxf(L::subf(one, L::mulf(cbrt::<L>(L::addf(glow, own)), scale)), zero);
            let kept = L::mulf(left(middle), L::allf(1.0 / (1.0 - MIDDLE)));
            let t = L::mulf(kept, L::allf(1.0 - DARK));
            let lift = L::divf(L::subf(shade(t), shade(left(dark))), L::maxf(L::mulf(L::mulf(t, t), t), L::allf(1e-3)));
            let write = |out: &mut [u32], v: L::V, unit: f32| {
                let v = L::whole(L::minf(L::maxf(L::mulf(v, L::allf(unit)), zero), L::allf(32767.0)));
                unsafe { L::store8(out.as_mut_ptr().cast(), L::pack32(v, v)) };
            };
            write(keep, kept, 32767.0);
            write(veil, lift, VEIL);
        }
    }
}

// 帯の画素を、画面の色に直す
struct Tone<'a> {
    post: &'a Post,
    top: usize,
    width: usize,
    height: usize,
    stride: usize,
    pixels: &'a mut [u32],
}

impl Job for Tone<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Tone { post, top, width, height, stride, pixels } = self;
        let (across, down) = post.size;
        assert!(width % 4 == 0 && width <= across * CELL && post.across.len() >= width && post.keep.len() >= across * down * 2 && post.veil.len() >= across * down * 2);
        // 曲線の係数を、10 ビットの小数で持つ。最後の 2 は、8 ビットに直すときの四捨五入
        let all = |v: [f32; 3]| {
            let [blue, green, red] = v.map(|v| (v * 1024.0 + if v < 0.0 { -0.5 } else { 0.5 }) as i16 as u16 as i32);
            L::set32([green << 16 | blue, red, green << 16 | blue, red])
        };
        let curve = CURVE.map(|c| all(LIFT.map(|lift| -c * (1.0 - lift))));
        let white = all([1.0 + 2.0 / 1024.0; 3]);
        let one = L::all16(32767);
        let (grain, seed) = (&post.grain[..], post.seed);
        for (i, line) in pixels.chunks_mut(stride).enumerate() {
            let y = top + i;
            if y >= height {
                break;
            }
            let line = line[..width].as_mut_ptr();
            let rise = ((y as f32 + 0.5) / height as f32 - 0.5) * 2.0;
            let dim = L::all16(((1.0 - post.look.corner * 0.5 * rise * rise * rise * rise) * 65535.0) as u16 as i16);
            // 粒子の模様は、1 枚ごとに違う所から始める
            let noise = grain[((y + (seed >> 8) as usize) % GRAIN) * GRAIN * 2 + (seed >> 20) as usize % (GRAIN / 4) * 4..][..GRAIN].as_ptr();
            // 上下の升の間での位置
            let at = (y * 2 + 1) as i32 * 16 / CELL as i32 - 16; // 32 で 1 升
            let above = (at.max(0) / 32) as usize;
            let part = if at < 0 { 0 } else { at % 32 };
            let part = L::all16((part * 1024) as i16);
            let below = (above + 1).min(down - 1);
            let rows = |cells: &[u32]| [above, below].map(|row| cells[row * across * 2..][..across * 2].as_ptr());
            let (keep, veil) = (rows(&post.keep), rows(&post.veil));
            unsafe {
                let cell = |[above, below]: [*const u32; 2], i: usize| {
                    let (a, b) = (L::load8(above.add(i * 2).cast()), L::load8(below.add(i * 2).cast()));
                    L::add16(a, L::mulr16(L::sub16(b, a), part))
                };
                let group = |x: usize, keep: [L::V; 2], veil: [L::V; 2]| {
                    let p = L::load_a(line.add(x).cast());
                    let noise = L::load_a(noise.add(x % GRAIN).cast());
                    let scale = L::high16(L::load_a(post.across.as_ptr().add(x).cast()), dim);
                    let half = |v: L::V, keep: L::V, veil: L::V| {
                        let t = L::mulr16(L::subs16(one, L::high16(v, scale)), keep);
                        let sum = L::add16(L::mulr16(curve[4], t), curve[3]);
                        let sum = L::add16(L::add16(L::mulr16(sum, t), curve[2]), L::sar16::<4>(veil));
                        let sum = L::add16(L::mulr16(sum, t), curve[1]);
                        let sum = L::add16(L::mulr16(sum, t), curve[0]);
                        L::sar16::<2>(L::add16(L::mulr16(sum, t), white))
                    };
                    L::store_a(line.add(x).cast(), L::pack16(half(L::low8(noise, p), keep[0], veil[0]), half(L::up8(noise, p), keep[1], veil[1])));
                };
                // 升の真ん中から次の升の真ん中までの 8 画素を、直線でつなぐ
                let between = |here: L::V, next: L::V| {
                    let step = L::sar16::<3>(L::sub16(next, here));
                    let start = L::add16(here, L::sar16::<1>(step));
                    let start = L::low64(start, L::add16(start, step));
                    let two = L::add16(step, step);
                    let two = L::low64(two, two);
                    let (b, c) = (L::add16(start, two), L::add16(two, two));
                    [[start, b], [L::add16(start, c), L::add16(b, c)]]
                };
                let mut here = [cell(keep, 0), cell(veil, 0)];
                let first = here.map(|v| L::low64(v, v));
                group(0, [first[0]; 2], [first[1]; 2]);
                for i in 0..across - 1 {
                    let next = [cell(keep, i + 1), cell(veil, i + 1)];
                    let (keep, veil) = (between(here[0], next[0]), between(here[1], next[1]));
                    group(i * CELL + 4, keep[0], veil[0]);
                    group(i * CELL + 8, keep[1], veil[1]);
                    here = next;
                }
                if width % CELL == 0 {
                    let last = here.map(|v| L::low64(v, v));
                    group(width - 4, [last[0]; 2], [last[1]; 2]);
                }
            }
        }
    }
}

// 粒子の模様。近くに同じ明るさが集まらないように散らした、0〜255 の値。上下左右がつながる
fn grains() -> Vec<u8> {
    let mut seed = 0x2545_F491u32;
    let mut values: Vec<f32> = (0..GRAIN * GRAIN).map(|_| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32
    }).collect();
    let mut order: Vec<u16> = (0..(GRAIN * GRAIN) as u16).collect();
    for round in 0..4 {
        // 値を順位に直して、全部の明るさが同じ数だけ出るようにする
        order.sort_by(|a, b| values[*a as usize].total_cmp(&values[*b as usize]));
        for (rank, i) in order.iter().enumerate() {
            values[*i as usize] = rank as f32;
        }
        if round == 3 {
            break;
        }
        // まわりの平均を引く
        let old = values.clone();
        for (i, value) in values.iter_mut().enumerate() {
            let (x, y) = (i % GRAIN, i / GRAIN);
            let mut sum = 0.0;
            for (dy, row) in [[1.0, 2.0, 3.0, 2.0, 1.0], [2.0, 5.0, 8.0, 5.0, 2.0], [3.0, 8.0, 0.0, 8.0, 3.0], [2.0, 5.0, 8.0, 5.0, 2.0], [1.0, 2.0, 3.0, 2.0, 1.0f32]].iter().enumerate() {
                for (dx, weight) in row.iter().enumerate() {
                    sum += old[(y + dy + GRAIN - 2) % GRAIN * GRAIN + (x + dx + GRAIN - 2) % GRAIN] * weight;
                }
            }
            *value -= sum / 84.0;
        }
    }
    values.iter().map(|rank| (*rank / (GRAIN * GRAIN / 256) as f32) as u8).collect()
}
