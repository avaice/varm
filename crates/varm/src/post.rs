// 仕上げ。自動露出、フィルムのような明るさの曲線、にじみ、周辺の暗さ、粒子を、描いた画素の上でそのまま掛ける
use crate::air::Deep;
use crate::bleed::{Bleed, Glows};
use crate::lanes::{Aligned, Job, Lanes, Step};
use crate::light::MAX;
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
    deeps: Vec<Deep>,      // 升ごとの奥行き
    glows: Glows,          // にじみと霞で明るくなる分
    across: Aligned,       // 横の 4 画素ごとの、色に掛ける値（16 ビットで 32768 が 1）
    grain: Aligned,        // 粒子の模様。GRAIN 行。端をつなぐため、横に 2 回並べてある
    grained: f32,          // grain を作ったときの強さ
    seed: u32,
    wider: (usize, usize), // steps を作ったときの、元の幅と広げた幅
    steps: Vec<Step>,
    rows: Aligned, // 横にだけ広げた行。BAND ごとに 2 行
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
            deeps: Vec::new(),
            glows: Glows::default(),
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
        let pixels = &renderer.pixels[..];
        workers.each(self.light.chunks_mut(across * 4).zip(self.deeps.chunks_mut(across)).enumerate().collect(), |(row, (cells, deeps))| {
            cpu.run(Shrink { pixels: &pixels[row * CELL * stride..], stride, width, height: (height - row * CELL).min(CELL), cells, deeps });
        });
        let hazy = renderer.mist.settle(&self.deeps, self.size, &mut self.haze, cpu);
        if hazy {
            cpu.run(Veil { light: &mut self.light, haze: &self.haze });
        }
        self.expose(seconds);
        self.prepare(width);
        renderer.flare(&mut self.light, &self.deeps, workers);
        if self.glow || hazy {
            let scale = self.scale();
            let bloom = if self.glow { self.look.bloom / (1.0 - self.look.bloom) } else { 0.0 };
            let haze = hazy.then_some((&renderer.mist, &self.haze[..]));
            let cells = (width as f32 / CELL as f32, height as f32 / CELL as f32);
            cpu.run(Bleed { glows: &mut self.glows, light: &self.light, haze, cells, corner: self.look.corner, bloom, scale });
        } else {
            self.glows.clear();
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
        self.deeps.resize(size.0 * size.1, Deep::default());
        self.glows.resize(size);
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
pub(crate) fn dim(corner: f32, i: usize, count: f32) -> f32 {
    let side = ((i as f32 + 0.5) / count).min(1.0) * 2.0 - 1.0;
    1.0 - corner * 0.5 * side * side * side * side
}

// 升の 1 行分の、明るさの平均と、奥行きを求める
struct Shrink<'a> {
    pixels: &'a [u32],
    stride: usize,
    width: usize,
    height: usize, // この升の行の中にある画素の行の数
    cells: &'a mut [u32],
    deeps: &'a mut [Deep],
}

impl Job for Shrink<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Shrink { pixels, stride, width, height, cells, deeps } = self;
        assert!(cells.len() >= width.div_ceil(CELL) * 4 && deeps.len() == width.div_ceil(CELL) && pixels.len() >= (height - 1) * stride + width && width % 4 == 0 && stride % 4 == 0);
        cells.fill(0);
        let (pixels, cells) = (pixels.as_ptr(), cells.as_mut_ptr());
        // 縦の 4 行を先に平均する。3 乗して明るさに戻し、升の全部を足しても 16 ビットに収まるよう小さくする
        let cube = |v: L::V| L::shr16::<5>(L::high16(L::high16(v, v), v));
        let fours = height.div_ceil(4);
        for four in 0..fours {
            let rows = [0, 1, 2, 3].map(|i| (four * 4 + i).min(height - 1) * stride);
            for (i, deep) in deeps.iter_mut().enumerate() {
                let left = i * CELL;
                let mut sum = L::zero();
                // 左半分と右半分の、画素ごとの一番小さい値と大きい値
                let (mut low, mut high) = ([L::all32(!0); 2], [L::zero(); 2]);
                for k in 0..CELL / 4 {
                    // 升がはみ出す所は、右端の画素を繰り返す
                    let x = (left + k * 4).min(width - 4);
                    let [a, b, c, d] = rows.map(|row| unsafe { L::load_a(pixels.add(row + x).cast()) });
                    let v = L::mean8(L::mean8(a, b), L::mean8(c, d));
                    sum = L::add16(sum, L::add16(cube(L::low8(v, v)), cube(L::up8(v, v))));
                    low[k / 2] = L::min8(low[k / 2], L::min8(L::min8(a, b), L::min8(c, d)));
                    high[k / 2] = L::max8(high[k / 2], L::max8(L::max8(a, b), L::max8(c, d)));
                }
                unsafe {
                    let cell = cells.add(i * 4).cast::<u8>();
                    L::store(cell, L::add16(L::load(cell), sum));
                }
                let fold = |v: [L::V; 2], best: fn(L::V, L::V) -> L::V| {
                    let v = best(L::low32s(v[0], v[1]), L::up32s(v[0], v[1]));
                    let [left, right, ..] = L::get32(best(v, L::up64(v, v)));
                    [(left >> 24) as u8, (right >> 24) as u8]
                };
                let (low, high, half) = (fold(low, L::min8), fold(high, L::max8), four / 2 * 2);
                for k in 0..2 {
                    if four % 2 == 0 {
                        (deep.low[half + k], deep.high[half + k]) = (low[k], high[k]);
                    } else {
                        (deep.low[half + k], deep.high[half + k]) = (deep.low[half + k].min(low[k]), deep.high[half + k].max(high[k]));
                    }
                }
            }
        }
        let code = |x: usize, y: usize| unsafe { *pixels.add(y.min(height - 1) * stride + x.min(width - 1)) >> 24 };
        for (i, deep) in deeps.iter_mut().enumerate() {
            if fours <= 2 {
                ([deep.low[2], deep.low[3]], [deep.high[2], deep.high[3]]) = ([deep.low[0], deep.low[1]], [deep.high[0], deep.high[1]]);
            }
            let (x, y) = (i * CELL + CELL / 2, CELL / 2);
            deep.middle = ((code(x - 1, y - 1) + code(x, y - 1) + code(x - 1, y) + code(x, y) + 2) / 4) as u8;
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
        let Glows { cells, places, .. } = &post.glows;
        assert!(width % 4 == 0 && width <= across * CELL && post.across.len() == width && cells.len() >= across * down * 4 && places.len() == (across + 1) * (down + 1));
        // 曲線の係数を、10 ビットの小数で持つ。最後の 2 は、8 ビットに直すときの四捨五入
        let all = |v: [f32; 3]| {
            let [blue, green, red] = v.map(|v| (v * 1024.0 + if v < 0.0 { -0.5 } else { 0.5 }) as i16 as u16 as i32);
            L::set32([green << 16 | blue, red, green << 16 | blue, red])
        };
        let curve = CURVE.map(|c| all(LIFT.map(|lift| -c * (1.0 - lift))));
        let white = all([1.0 + 2.0 / 1024.0; 3]);
        let film = Film::<L> { curve, white, one: L::all16(32767) };
        // 明るさに掛ける割合と、にじみと霞は、縦にはゆっくりとしか変わらないので、2 行ずつ同じ値で塗る
        for (i, pair) in pixels.chunks_mut(stride * 2).enumerate() {
            let y = top + i * 2;
            if y + 1 < height {
                film.rows::<2>(post, y, height, pair, stride);
            } else if y < height {
                film.rows::<1>(post, y, height, pair, stride);
            }
        }
    }
}

// 明るさの曲線。t から白までの係数
struct Film<L: Lanes> {
    curve: [L::V; 4],
    white: L::V,
    one: L::V,
}

impl<L: Lanes> Film<L> {
    // 4 画素 p に粒子 noise を足して、画面の色に直す。rise と bend は、2 画素ずつの値
    #[inline(always)]
    fn four(&self, p: L::V, noise: L::V, scale: L::V, rise: [L::V; 2], bend: [L::V; 2]) -> L::V {
        // 2 画素ずつの 2 組を、そろえて進める
        let both = |f: &dyn Fn(usize) -> L::V| L::abreast([f(0), f(1)]);
        let v = [L::low8(noise, p), L::up8(noise, p)];
        let t = both(&|k| L::subs16(self.one, L::high16(v[k], scale)));
        let part = both(&|k| L::sub16(rise[k], L::mulr16(bend[k], t[k])));
        let t = both(&|k| L::add16(t[k], L::mulr16(t[k], part[k])));
        let mut sum = [self.curve[3]; 2];
        for c in [self.curve[2], self.curve[1], self.curve[0], self.white] {
            sum = both(&|k| L::add16(L::mulr16(sum[k], t[k]), c));
        }
        L::pack16(L::sar16::<2>(sum[0]), L::sar16::<2>(sum[1]))
    }

    // y から N 行を塗る
    #[inline(always)]
    fn rows<const N: usize>(&self, post: &Post, y: usize, height: usize, pixels: &mut [u32], stride: usize) {
        let ((across, down), width) = (post.size, post.across.len());
        let Glows { cells, places, quads, .. } = &post.glows;
        assert!(pixels.len() >= (N - 1) * stride + width && stride >= width);
        let lines: [*mut u32; N] = core::array::from_fn(|k| pixels[k * stride..].as_mut_ptr());
        // 粒子の模様は、1 枚ごとに違う所から始める
        let noise: [*const u32; N] = core::array::from_fn(|k| {
            post.grain[((y + k + (post.seed >> 8) as usize) % GRAIN) * GRAIN * 2 + (post.seed >> 20) as usize % (GRAIN / 4) * 4..][..GRAIN].as_ptr()
        });
        let dim = (dim(post.look.corner, y, height as f32) + dim(post.look.corner, y + N - 1, height as f32)) * 0.5;
        let [dim, one] = L::abreast([L::all16((dim * 65535.0) as u16 as i16), self.one]);
        let scales = post.across.as_ptr();
        // 升の真ん中 4 つを角とする四角の行と、その中での位置
        let row = (y + CELL / 2) / CELL;
        let part = L::all16((((y + CELL / 2) % CELL * 2 + N) * 16384 / CELL) as i16);
        let (above, below) = (cells[row.saturating_sub(1) * across * 4..][..across * 4].as_ptr(), cells[row.min(down - 1) * across * 4..][..across * 4].as_ptr());
        unsafe {
            let lerp = |a: *const u8, b: *const u8| {
                let (a, b) = (L::load_a(a), L::load_a(b));
                L::add16(a, L::mulr16(L::sub16(b, a), part))
            };
            // 四角の左端の値と右端の値を、直線でつなぐ。rise と bend それぞれの、2 画素ずつの値と、その進み方
            let ramp = |left: L::V, right: L::V| {
                let step = L::sar16::<4>(L::sub16(right, left));
                let first = L::add16(left, L::sar16::<1>(step));
                let (second, two) = (L::add16(first, step), L::add16(step, step));
                [(L::low64(first, second), L::low64(two, two)), (L::up64(first, second), L::up64(two, two))]
            };
            let cell = |i: usize| lerp(above.add(i * 4).cast(), below.add(i * 4).cast());
            let mut left = cell(0);
            for (i, place) in places[row * (across + 1)..][..across + 1].iter().enumerate() {
                let right = if i < across { cell(i) } else { left };
                let (from, to) = ((i * CELL).saturating_sub(CELL / 2), (i * CELL + CELL / 2).min(width));
                let quad = (*place != 0).then(|| &quads[*place as usize - 1]);
                let side = |corners: &[[i16; 8]; 4], k: usize| lerp(corners[k].as_ptr().cast(), corners[k + 2].as_ptr().cast());
                let (a, b) = quad.map_or((left, right), |quad| (side(&quad.near, 0), side(&quad.near, 1)));
                let [(mut rise, up), (mut bend, by)] = ramp(a, b);
                if let Some(quad) = quad.filter(|quad| quad.far != quad.low) {
                    let [(mut rise_more, up_more), (mut bend_more, by_more)] = ramp(side(&quad.more, 0), side(&quad.more, 1));
                    let (low, wide, curve) = (L::all16(quad.low as i16), L::all16(32767 / (quad.far - quad.low) as i16), L::all16(quad.curve));
                    for x in (from..to).step_by(4) {
                        let scale = L::high16(L::load_a(scales.add(x).cast()), dim);
                        for k in 0..N {
                            let p = L::load_a(lines[k].add(x).cast());
                            // 画素ごとの、一番手前から一番奥までの間での位置
                            let code = L::shr32::<24>(p);
                            let u = L::mul16(L::subs16(L::or(code, L::shl32::<16>(code)), low), wide);
                            let u = L::add16(u, L::mulr16(L::mulr16(u, curve), L::sub16(u, one)));
                            let (first, second) = (L::low32s(u, u), L::up32s(u, u));
                            let toward = |near: L::V, more: L::V, up: L::V, up_more: L::V| {
                                [L::add16(near, L::mulr16(more, first)), L::add16(L::add16(near, up), L::mulr16(L::add16(more, up_more), second))]
                            };
                            let out = self.four(p, L::load_a(noise[k].add(x % GRAIN).cast()), scale, toward(rise, rise_more, up, up_more), toward(bend, bend_more, by, by_more));
                            L::store_a(lines[k].add(x).cast(), out);
                        }
                        (rise, rise_more) = (L::add16(rise, L::add16(up, up)), L::add16(rise_more, L::add16(up_more, up_more)));
                        (bend, bend_more) = (L::add16(bend, L::add16(by, by)), L::add16(bend_more, L::add16(by_more, by_more)));
                    }
                } else {
                    for x in (from..to).step_by(4) {
                        let scale = L::high16(L::load_a(scales.add(x).cast()), dim);
                        let (next, more) = (L::add16(rise, up), L::add16(bend, by));
                        for k in 0..N {
                            let p = L::load_a(lines[k].add(x).cast());
                            L::store_a(lines[k].add(x).cast(), self.four(p, L::load_a(noise[k].add(x % GRAIN).cast()), scale, [rise, next], [bend, more]));
                        }
                        (rise, bend) = (L::add16(next, up), L::add16(more, by));
                    }
                }
                left = right;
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
