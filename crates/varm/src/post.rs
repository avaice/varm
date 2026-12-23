// 仕上げ。自動露出、フィルムのような明るさの曲線、にじみ、周辺の暗さ、粒子を、描いた画素の上でそのまま掛ける
use crate::lanes::{Aligned, Job, Lanes, Step};
use crate::light::{MAX, cbrt};
use crate::render::Renderer;
use crate::work::{BAND, Workers};
use alloc::vec::Vec;

pub const CELL: usize = 16; // にじみと露出と、空気に散る光は、この大きさの升ごとに求める
pub const GRAIN: usize = 64; // 粒子の模様の 1 辺

// 明るさの曲線。色の値（明るさの 3 乗根）に露出の 3 乗根を掛けたものを z として、t = 1 - z / TOP から 1 - (CURVE[0] t + CURVE[1] t^2 + …)。
// フィルムの曲線と、画面のガンマ 2.2 をまとめたもの
pub const TOP: f32 = 0.94;
pub const CURVE: [f32; 4] = [0.799, -4.873, 12.008, -6.947];
pub const LIFT: [f32; 3] = [0.012, 0.006, 0.0]; // 青、緑、赤の順。一番暗い所の色
pub const GAIN: [f32; 3] = [0.93, 1.0, 1.04];   // 明るさに掛ける割合。暗い所は青緑、明るい所は橙に寄る
pub const EXPOSURE: (f32, f32) = (0.4, 4.0);
pub const SHARE: [f32; 5] = [0.24, 0.26, 0.22, 0.16, 0.12]; // にじみの、半径の小さい順の、足す割合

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
    pub grade: Option<Grade>,
    exposure: f32,
    size: (usize, usize),  // 升の数
    light: Aligned,        // 升ごとの明るさの平均（f32 で 青、緑、赤、-）
    haze: Aligned,         // 升ごとの、空気に散って足される光（青、緑、赤）と、奥の光が残る割合（f32）
    bare: Aligned,         // 霞を足す前の light。Bleed で使う
    halos: Vec<Halo>,      // light を半分ずつ縮めてぼかしたもの
    rise: Aligned,         // にじみと霞で明るくなる分を、升ごとに t (1 + rise - bend t) で表したもの（16 ビットで 32768 が 1。青、緑、赤、-）
    bend: Aligned,
    across: Aligned,       // 横の 4 画素ごとの、色に掛ける値（16 ビットで 32768 が 1）
    grain: Aligned,        // 粒子の模様。GRAIN 行。端をつなぐため、横に 2 回並べてある
    grained: f32,          // grain を作ったときの強さ
    seed: u32,
    wider: (usize, usize), // steps を作ったときの、元の幅と広げた幅
    steps: Vec<Step>,
    rows: Aligned, // 横にだけ広げた行。BAND ごとに 2 行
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
            grade: None,
            exposure: 0.0,
            size: (0, 0),
            light: Aligned::default(),
            haze: Aligned::default(),
            bare: Aligned::default(),
            halos: Vec::new(),
            rise: Aligned::default(),
            bend: Aligned::default(),
            across: Aligned::default(),
            grain: Aligned::default(),
            grained: 0.0,
            seed: 1,
            wider: (0, 0),
            steps: Vec::new(),
            rows: Aligned::default(),
        }
    }

    // renderer の絵を仕上げて、out（size の大きさ、1 行 stride 画素）に書く
    pub fn finish(&mut self, renderer: &mut Renderer, seconds: f32, out: &mut [u32], stride: usize, size: (usize, usize), workers: &impl Workers) {
        self.develop(renderer, seconds, workers);
        self.enlarge(renderer, out, stride, size, workers);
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
        let hazy = renderer.haze(&mut self.haze);
        if hazy {
            cpu.run(Veil { light: &mut self.light, haze: &self.haze });
        }
        self.expose(seconds);
        self.prepare(width);
        renderer.flare(&mut self.light, workers);
        if self.glow || hazy {
            let scale = self.scale();
            let bloom = if self.glow { self.look.bloom / (1.0 - self.look.bloom) } else { 0.0 };
            let haze = hazy.then_some(&self.haze[..]);
            let cells = (width as f32 / CELL as f32, height as f32 / CELL as f32);
            cpu.run(Bleed { light: &self.light, haze, size: self.size, cells, corner: self.look.corner, bare: &mut self.bare, halos: &mut self.halos, rise: &mut self.rise, bend: &mut self.bend, bloom, scale });
        } else {
            self.rise.fill(0);
            self.bend.fill(0);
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

    // 仕上げた画素を、size の大きさに広げて out に書く
    pub fn enlarge(&mut self, renderer: &Renderer, out: &mut [u32], stride: usize, (wide, tall): (usize, usize), workers: &impl Workers) {
        let (width, height, own, cpu) = (renderer.width, renderer.height, renderer.stride(), renderer.cpu);
        if (wide, tall) == (width, height) {
            workers.each(out.chunks_mut(stride).take(height).enumerate().collect(), |(y, out)| out[..width].copy_from_slice(&renderer.pixels[y * own..][..width]));
            return;
        }
        if self.wider != (width, wide) {
            self.wider = (width, wide);
            self.steps = Step::new(width, wide);
        }
        let line = wide.next_multiple_of(4);
        self.rows.resize(line * 2 * tall.div_ceil(BAND));
        let steps = &self.steps[..];
        workers.each(out.chunks_mut(stride * BAND).zip(self.rows.chunks_mut(line * 2)).enumerate().take(tall.div_ceil(BAND)).collect(), |(band, (out, rows))| {
            cpu.run(Widen { pixels: &renderer.pixels, own, size: (width, height), steps, rows, out, stride, to: (wide, tall), top: band * BAND });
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
        self.bare.resize(size.0 * size.1 * 4);
        self.rise.resize(size.0 * size.1 * 2);
        self.bend.resize(size.0 * size.1 * 2);
        self.halos.clear();
        let mut size = size;
        while self.halos.len() < SHARE.len() - 1 && size.0 > 2 && size.1 > 2 {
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
            let gain = dim(self.look.corner, x, count as f32);
            let [blue, green, red] = scale.map(|scale| (scale * gain * 32768.0).min(65535.0) as u32);
            *group = [green << 16 | blue, red, green << 16 | blue, red];
        }
    }
}

// 端から端までを count に分けた i 番目の、角の暗さによる明るさの割合。縦と横の分を掛けて使う
#[inline(always)]
fn dim(corner: f32, i: usize, count: f32) -> f32 {
    let side = ((i as f32 + 0.5) / count).min(1.0) * 2.0 - 1.0;
    1.0 - corner * 0.5 * side * side * side * side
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
        assert!(cells.len() >= width.div_ceil(CELL) * 4 && pixels.len() >= (height - 1) * stride + width && width % 4 == 0 && stride % 4 == 0);
        cells.fill(0);
        let (pixels, cells) = (pixels.as_ptr(), cells.as_mut_ptr());
        // 縦の 4 行を先に平均する。3 乗して明るさに戻し、升の全部を足しても 16 ビットに収まるよう小さくする
        let cube = |v: L::V| L::shr16::<5>(L::high16(L::high16(v, v), v));
        let fours = height.div_ceil(4);
        for four in 0..fours {
            let rows = [0, 1, 2, 3].map(|i| (four * 4 + i).min(height - 1) * stride);
            for left in (0..width).step_by(CELL) {
                let mut sum = L::zero();
                for x in (left..left + CELL).step_by(4) {
                    // 升がはみ出す所は、右端の画素を繰り返す
                    let x = x.min(width - 4);
                    let [a, b, c, d] = rows.map(|row| unsafe { L::load_a(pixels.add(row + x).cast()) });
                    let v = L::mean8(L::mean8(a, b), L::mean8(c, d));
                    sum = L::add16(sum, L::add16(cube(L::low8(v, v)), cube(L::up8(v, v))));
                }
                unsafe {
                    let cell = cells.add(left / CELL * 4).cast::<u8>();
                    L::store(cell, L::add16(L::load(cell), sum));
                }
            }
        }
        // 切り捨てた分の半分を戻す
        let count = (fours * CELL) as f32;
        let (zero, half, unit) = (L::zero(), L::allf(count * 0.5), L::allf(MAX * 32.0 / 65536.0 / count));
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

// 升の明るさに、空気に散る光を足す
struct Veil<'a> {
    light: &'a mut [u32],
    haze: &'a [u32],
}

impl Job for Veil<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        for (light, haze) in self.light.as_chunks_mut::<4>().0.iter_mut().zip(self.haze.as_chunks::<4>().0) {
            unsafe {
                let air = L::load(haze.as_ptr().cast());
                let v = L::addf(L::mulf(L::load(light.as_ptr().cast()), L::allf(f32::from_bits(haze[3]))), air);
                L::store(light.as_mut_ptr().cast(), v);
            }
        }
    }
}

// にじみ。明るさを半分ずつ縮めてから、広げながら足していく
struct Bleed<'a> {
    light: &'a [u32],
    haze: Option<&'a [u32]>,
    size: (usize, usize),
    cells: (f32, f32), // 画面の大きさが、升いくつ分か
    corner: f32,
    bare: &'a mut [u32],
    halos: &'a mut [Halo],
    rise: &'a mut [u32],
    bend: &'a mut [u32],
    bloom: f32, // 元の光に対する、にじみの割合
    scale: [f32; 3],
}

impl Job for Bleed<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Bleed { light, haze, size, cells: (wide, tall), corner, bare, halos, rise, bend, bloom, scale } = self;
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
            // 段が足りなければ、一番粗いものに寄せる
            let share = if i + 1 == count { SHARE[i + 1..].iter().sum() } else { SHARE[i + 1] };
            for (k, cell) in cells.chunks_exact_mut(4).enumerate() {
                let mut v = L::mulf(read(cell, 0), L::allf(share));
                if let Some(rough) = rough.first() {
                    v = L::addf(v, spread(&rough.cells, rough.size, k % width, k / width));
                }
                unsafe { L::store(cell.as_mut_ptr().cast(), v) };
            }
        }
        // 霞を足す前の、升の明るさ
        let count = size.0 * size.1;
        for (k, bare) in bare.chunks_exact_mut(4).enumerate().take(count) {
            let own = haze.map_or(read(light, k), |haze| L::divf(L::subf(read(light, k), read(haze, k)), L::allf(f32::from_bits(haze[k * 4 + 3]))));
            unsafe { L::store(bare.as_mut_ptr().cast(), L::maxf(L::mulf(own, L::allf(1.0 / MAX)), L::allf(1e-5))) };
        }
        // 光を足すと、暗さ t は 1 - cbrt(明るさ + 光) に変わる。これを t (1 + rise - bend t) で表す。
        // その升と、上下左右の升の、一番暗い明るさの DARK 倍と、一番明るい明るさの BRIGHT 倍で合うようにすれば、間もよく合う
        const DARK: f32 = 0.6;
        const BRIGHT: f32 = 0.9;
        let scale = L::setf([scale[0], scale[1], scale[2], 1.0]);
        let (one, zero) = (L::allf(1.0), L::zero());
        for (k, (rise, bend)) in rise.chunks_exact_mut(2).zip(bend.chunks_exact_mut(2)).enumerate().take(count) {
            let (x, y) = (k % size.0, k / size.0);
            let ((left, right), (up, down)) = ((x.saturating_sub(1), (x + 1).min(size.0 - 1)), (y.saturating_sub(1), (y + 1).min(size.1 - 1)));
            // 一番細かい段は、まわりの升と混ぜて、升の形が見えないようにする
            let row = |y: usize| {
                let (sides, here) = (L::addf(read(light, y * size.0 + left), read(light, y * size.0 + right)), read(light, y * size.0 + x));
                L::addf(sides, L::addf(here, here))
            };
            let (ends, here) = (L::addf(row(up), row(down)), row(y));
            let own = L::mulf(L::addf(ends, L::addf(here, here)), L::allf(SHARE[0] / 16.0));
            let glow = L::mulf(halos.first().map_or(own, |halo| L::addf(own, spread(&halo.cells, halo.size, x, y))), L::allf(bloom / MAX));
            let (glow, stay) = haze.map_or((glow, one), |haze| (L::addf(glow, L::mulf(read(haze, k), L::allf(1.0 / MAX))), L::allf(f32::from_bits(haze[k * 4 + 3]))));
            let around = [(left, y), (right, y), (x, up), (x, down)].map(|(x, y)| read(bare, y * size.0 + x));
            let low = around.iter().fold(read(bare, k), |low, v| L::minf(low, *v));
            let high = around.iter().fold(read(bare, k), |high, v| L::maxf(high, *v));
            // 画面の端では、足した光も一緒に暗くする
            let scale = L::mulf(scale, L::allf(dim(corner, x, wide) * dim(corner, y, tall)));
            let most = L::divf(L::allf(0.9 * 0.9 * 0.9), L::mulf(scale, L::mulf(scale, scale)));
            // 明るさが own の所の、元の t と、光を足しても残る割合。白く飛ぶ所では割合が決まらないので、その手前で調べる
            let rate = |own: L::V| {
                let own = L::minf(own, most);
                let t = L::subf(one, L::mulf(cbrt::<L>(own), scale));
                let left = L::subf(one, L::mulf(cbrt::<L>(L::addf(glow, L::mulf(own, stay))), scale));
                (t, L::divf(L::maxf(left, zero), t))
            };
            let ((deep, dark), (thin, bright)) = (rate(L::mulf(low, L::allf(DARK))), rate(L::mulf(high, L::allf(BRIGHT))));
            let slope = L::divf(L::subf(bright, dark), L::maxf(L::subf(deep, thin), L::allf(0.02)));
            let all = L::maxf(L::addf(dark, L::mulf(slope, deep)), L::maxf(slope, zero));
            let write = |out: &mut [u32], v: L::V| {
                let v = L::whole(L::minf(L::maxf(L::mulf(v, L::allf(32768.0)), L::allf(-32767.0)), L::allf(32767.0)));
                unsafe { L::store8(out.as_mut_ptr().cast(), L::pack32(v, v)) };
            };
            write(rise, L::subf(all, one));
            write(bend, slope);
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
        assert!(width % 4 == 0 && width <= across * CELL && post.across.len() >= width && post.rise.len() >= across * down * 2 && post.bend.len() >= across * down * 2);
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
            let dim = L::all16((dim(post.look.corner, y, height as f32) * 65535.0) as u16 as i16);
            // 粒子の模様は、1 枚ごとに違う所から始める
            let noise = grain[((y + (seed >> 8) as usize) % GRAIN) * GRAIN * 2 + (seed >> 20) as usize % (GRAIN / 4) * 4..][..GRAIN].as_ptr();
            // 上下の升の間での位置
            let at = (y * 2 + 1) as i32 - CELL as i32; // CELL * 2 で 1 升
            let (above, part) = (at.max(0) as usize / (CELL * 2), at.max(0) as usize % (CELL * 2));
            let part = L::all16((part * 16384 / CELL) as i16);
            let below = (above + 1).min(down - 1);
            let rows = |cells: &[u32]| [above, below].map(|row| cells[row * across * 2..][..across * 2].as_ptr());
            let (rises, bends) = (rows(&post.rise), rows(&post.bend));
            unsafe {
                let cell = |[above, below]: [*const u32; 2], i: usize| {
                    let (a, b) = (L::load8(above.add(i * 2).cast()), L::load8(below.add(i * 2).cast()));
                    L::add16(a, L::mulr16(L::sub16(b, a), part))
                };
                let group = |x: usize, rise: [L::V; 2], bend: [L::V; 2]| {
                    let p = L::load_a(line.add(x).cast());
                    let noise = L::load_a(noise.add(x % GRAIN).cast());
                    let scale = L::high16(L::load_a(post.across.as_ptr().add(x).cast()), dim);
                    let half = |v: L::V, rise: L::V, bend: L::V| {
                        let t = L::subs16(one, L::high16(v, scale));
                        let t = L::add16(t, L::mulr16(t, L::sub16(rise, L::mulr16(bend, t))));
                        let sum = L::add16(L::mulr16(curve[3], t), curve[2]);
                        let sum = L::add16(L::mulr16(sum, t), curve[1]);
                        let sum = L::add16(L::mulr16(sum, t), curve[0]);
                        L::sar16::<2>(L::add16(L::mulr16(sum, t), white))
                    };
                    L::store_a(line.add(x).cast(), L::pack16(half(L::low8(noise, p), rise[0], bend[0]), half(L::up8(noise, p), rise[1], bend[1])));
                };
                // 升の真ん中から次の升の真ん中までを、直線でつなぐ。2 画素ずつの値と、その進み方
                let ramp = |here: L::V, next: L::V| {
                    let step = L::sar16::<4>(L::sub16(next, here));
                    let start = L::add16(here, L::sar16::<1>(step));
                    let two = L::add16(step, step);
                    (L::low64(start, L::add16(start, step)), L::low64(two, two))
                };
                let mut here = [cell(rises, 0), cell(bends, 0)];
                let first = here.map(|v| L::low64(v, v));
                (0..CELL / 2).step_by(4).for_each(|x| group(x, [first[0]; 2], [first[1]; 2]));
                for i in 0..across {
                    let next = if i + 1 < across { [cell(rises, i + 1), cell(bends, i + 1)] } else { here };
                    let ((mut rise, up), (mut bend, by)) = (ramp(here[0], next[0]), ramp(here[1], next[1]));
                    let from = i * CELL + CELL / 2;
                    for x in (from..(from + CELL).min(width)).step_by(4) {
                        let (next, more) = (L::add16(rise, up), L::add16(bend, by));
                        group(x, [rise, next], [bend, more]);
                        (rise, bend) = (L::add16(next, up), L::add16(more, by));
                    }
                    here = next;
                }
            }
        }
    }
}

// 帯の分だけ、画素を広げて書く。先に行を横に広げ、上下の 2 行を混ぜる
struct Widen<'a> {
    pixels: &'a [u32],
    own: usize, // pixels の 1 行の画素の数
    size: (usize, usize),
    steps: &'a [Step],
    rows: &'a mut [u32],
    out: &'a mut [u32],
    stride: usize,
    to: (usize, usize),
    top: usize,
}

impl Job for Widen<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Widen { pixels, own, size: (width, height), steps, rows, out, stride, to: (wide, tall), top } = self;
        let line = wide.next_multiple_of(4);
        assert!(wide % 4 == 0 && steps.len() * 4 == line && rows.len() >= line * 2 && pixels.len() >= (height - 1) * own + width);
        let (even, odd) = rows.split_at_mut(line);
        let mut kept = [(usize::MAX, even), (usize::MAX, odd)];
        for (y, out) in out.chunks_mut(stride).enumerate().map(|(i, out)| (top + i, out)).take(tall - top) {
            // 画素の真ん中に当たる、元の行（8 倍）
            let at = (((2 * y + 1) * height * 4 + tall / 2) / tall).saturating_sub(4).min((height - 1) * 8);
            let (row, part) = (at / 8, at % 8);
            for row in [row, row + (part > 0) as usize] {
                let (held, wider) = &mut kept[row % 2];
                if *held != row {
                    *held = row;
                    let from = pixels[row * own..][..width].as_ptr();
                    for (step, to) in steps.iter().zip(wider.as_chunks_mut::<4>().0) {
                        unsafe { L::store_a(to.as_mut_ptr().cast(), L::along(from, step)) };
                    }
                }
            }
            let (above, below) = (&*kept[row % 2].1, &*kept[(row + 1) % 2].1);
            let out = &mut out[..wide];
            match part {
                0 => between::<L, 0>(above, below, out),
                1 => between::<L, 1>(above, below, out),
                2 => between::<L, 2>(above, below, out),
                3 => between::<L, 3>(above, below, out),
                4 => between::<L, 4>(above, below, out),
                5 => between::<L, 5>(above, below, out),
                6 => between::<L, 6>(above, below, out),
                _ => between::<L, 7>(above, below, out),
            }
        }
    }
}

// 2 行を混ぜる。PART は below の割合（8 で全部）
#[inline(always)]
fn between<L: Lanes, const PART: usize>(above: &[u32], below: &[u32], out: &mut [u32]) {
    for ((a, b), out) in above.as_chunks::<4>().0.iter().zip(below.as_chunks::<4>().0).zip(out.as_chunks_mut::<4>().0) {
        unsafe {
            let (a, b) = (L::load_a(a.as_ptr().cast()), L::load_a(b.as_ptr().cast()));
            // 割合の 2 進数の下の桁から順に、a か b との中間を取る。下の桁の 0 は飛ばせる
            let toward = |v: L::V, bit: usize| L::mean8(v, if PART & bit != 0 { b } else { a });
            let v = if PART & 1 != 0 { toward(a, 1) } else { a };
            let v = if PART & 3 != 0 { toward(v, 2) } else { v };
            let v = if PART != 0 { toward(v, 4) } else { v };
            L::store(out.as_mut_ptr().cast(), v);
        }
    }
}

// 粒子の模様。近くに同じ明るさが集まらないように散らした、0〜255 の値。上下左右がつながる
pub fn grains() -> Vec<u8> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simd::Cpu;
    use alloc::vec;

    // どの CPU の命令でも、一様な色はそのまま、横と縦の移り変わりは滑らかに広がる
    #[test]
    fn widening_keeps_flat_colors_and_ramps() {
        let ((width, height), (wide, tall)) = ((12, 9), (16, 12));
        for cpu in Cpu::every() {
            for (kind, color) in [(0, 0x0012_3456u32), (1, 0), (2, 0)] {
                let mut pixels = Aligned::default();
                pixels.resize(width * height);
                for (i, p) in pixels.iter_mut().enumerate() {
                    *p = match kind { 0 => color, 1 => (i % width) as u32 * 0x000A_0A0A, _ => (i / width) as u32 * 0x000A_0A0A };
                }
                let mut rows = Aligned::default();
                rows.resize(wide * 2);
                let mut out = vec![0; wide * tall];
                cpu.run(Widen { pixels: &pixels, own: width, size: (width, height), steps: &Step::new(width, wide), rows: &mut rows, out: &mut out, stride: wide, to: (wide, tall), top: 0 });
                for (i, p) in out.iter().enumerate() {
                    let (x, y) = (i % wide, i / wide);
                    let spot = |at: usize, from: usize, to: usize| ((at as f32 + 0.5) * from as f32 / to as f32 - 0.5).clamp(0.0, from as f32 - 1.0) * 10.0;
                    let want = match kind { 0 => [0x12, 0x34, 0x56], 1 => [spot(x, width, wide); 3].map(|v| v as i32), _ => [spot(y, height, tall); 3].map(|v| v as i32) };
                    for (c, want) in want.into_iter().enumerate() {
                        let got = (p >> (16 - 8 * c) & 255) as i32;
                        assert!((got - want).abs() <= if kind == 0 { 0 } else { 2 }, "{cpu:?} {kind} ({x}, {y}): {got} {want}");
                    }
                }
            }
        }
    }
}
