// 手に持った物を描く。絵は光の来る向きごとに分けて描いてあり（sprite）、まわりの明るさに合わせて混ぜてから、画面に重ねる
use crate::lanes::{Job, Lanes};
use crate::light::cbrt;
use crate::math::Vec3;
use crate::objects::wide;
use crate::render::Renderer;
use crate::sight::first;
use crate::sprite::{LAYERS, LOBES, OFF, Sprite};
use alloc::vec;
use alloc::vec::Vec;

const PAD: usize = 8; // 絵の左右に足す余白。はみ出して読んでもよいようにする
const TURNS: usize = 4; // 明るさが変わったら、行をこの数の組に分けて、1 枚の画面ごとに 1 組ずつ混ぜ直す

// 手に持った物に当たる光
#[derive(Clone, Copy)]
pub struct Shine {
    pub all: Vec3,            // 全体の明るさと色
    pub lobes: [Vec3; LOBES], // 目から見た向き（sprite::lobes の順）ごとの光の、all に対する割合
    pub lamp: Vec3,           // 物に付いた明かり（銃口の火やランプ）の強さ
}

impl Shine {
    // 向きごとの絵に掛ける数。最後が、物に付いた明かりの分
    pub fn weights(&self) -> [Vec3; LAYERS] {
        let lamp = [(self.lamp.x, self.all.x), (self.lamp.y, self.all.y), (self.lamp.z, self.all.z)].map(|(lamp, all)| lamp / all.max(1e-3));
        core::array::from_fn(|i| if i < LOBES { self.lobes[i] } else { Vec3 { x: lamp[0], y: lamp[1], z: lamp[2] } })
    }
}

// 絵の 1 段。色には透け具合を掛けてある（3 乗根で詰めた色に掛けた割合は、混ぜた後の色にもそのまま掛かる）
struct Level {
    stride: usize, // 1 行の画素の数。左右に PAD ずつの余白を含む
    pixels: Vec<u32>, // 行ごとに、向きごとの絵を並べたもの（0x00RRGGBB。最初の 1 枚だけは、上の 8 ビットに透け具合）
    spans: Vec<(u16, u16)>, // 行ごとの、何か描いてある範囲（余白を含めた番号）
    solid: Vec<(u16, u16)>, // 行ごとの、その中で、少しも透けていない画素が一番長く続く範囲
}

// 混ぜた絵
struct Layer {
    stride: usize,
    pixels: Vec<u32>, // 0xAARRGGBB。上に透明な 1 行、下に 1 行の余分がある
    spans: Vec<(u16, u16)>,
    solid: Vec<(u16, u16)>,
    deep: bool, // 絵の下が、画面の外に続いている
}

impl Layer {
    fn new(pixels: &[u32], width: usize, height: usize) -> Layer {
        let stride = (width + PAD * 2).next_multiple_of(4);
        let mut out = vec![0; stride * (height + 2)];
        for (y, row) in pixels.chunks_exact(width).enumerate() {
            out[(y + 1) * stride + PAD..][..width].copy_from_slice(row);
        }
        let spans = out.chunks_exact(stride).map(span).collect();
        let solid = out.chunks_exact(stride).map(solid).collect();
        Layer { stride, pixels: out, spans, solid, deep: false }
    }
}

fn span(row: &[u32]) -> (u16, u16) {
    let from = row.iter().position(|p| *p != 0).unwrap_or(row.len());
    (from as u16, row.iter().rposition(|p| *p != 0).map_or(from, |last| last + 1) as u16)
}

// 少しも透けていない画素が、一番長く続く範囲
fn solid(row: &[u32]) -> (u16, u16) {
    let (mut best, mut from) = ((0, 0), 0);
    for (x, p) in row.iter().chain(&[0]).enumerate() {
        if p >> 24 != 255 {
            if x - from > best.1 - best.0 {
                best = (from, x);
            }
            from = x + 1;
        }
    }
    (best.0 as u16, best.1 as u16)
}

// 絵を置く所と大きさ
#[derive(Clone, Copy)]
struct Place {
    left: f32,
    top: f32,
    scale: f32, // 絵の 1 画素が、画面で何画素になるか
}

impl Place {
    // 絵の行 row（余白を含めた番号）と次の行の間にある画面の行で、少しも透けない画素の範囲。
    // 絵の 4 点を混ぜるので、2 行とも透けていない所の内側だけ
    fn solid(&self, layer: &[(u16, u16)], row: usize, limit: usize) -> (usize, usize) {
        let (a, b) = (layer[row], layer[row + 1]);
        let edge = |at: u16| (at as f32 + 0.5 - PAD as f32) * self.scale + self.left;
        let (from, to) = (first(edge(a.0.max(b.0)) + 0.5, limit), first(edge(a.1.min(b.1)) - self.scale - 0.5, limit));
        (from, to.max(from))
    }

    // 画面の画素の、絵の上の位置（余白を含めた番号、65536 倍）
    #[inline(always)]
    fn spot(pixel: usize, edge: f32, scale: f32, pad: usize) -> i32 {
        (((pixel as f32 + 0.5 - edge) / scale - 0.5 + pad as f32) * 65536.0) as i32
    }

    // 画面の行 y の上の、絵の行。小数は 65536 倍の下の 16 ビット
    #[inline(always)]
    fn row(&self, y: usize, rows: usize) -> i32 {
        Place::spot(y, self.top, self.scale, 1).clamp(0, (rows as i32 - 2) << 16)
    }
}

// 混ぜた絵と、そのときの光。描く側が持っておき、光が変わった所だけ混ぜ直す
pub(crate) struct Mixed {
    key: usize, // どの絵の、どの段か
    used: [[[i32; 3]; LAYERS]; TURNS], // 行の組ごとの、混ぜたときの光
    turn: usize,
    layer: Layer,
}

pub struct Held {
    pub sprite: Sprite,
    levels: Vec<Level>, // 半分ずつ縮めたもの。0 番が元の大きさ
    labels: Vec<Label>, // 段ごとの、レコードのラベルの所
    label: Vec<u32>, // レコードのラベルの模様。角度 256 × 半径 32 の、色に掛ける割合（0x00RRGGBB、256 で 1）
}

// 絵の中の、ラベルの画素。spots は sprite::Disc と同じ
struct Label {
    left: usize,
    top: usize,
    wide: usize,
    spots: Vec<u16>,
}

impl Held {
    pub fn new(mut sprite: Sprite) -> Held {
        let (mut width, mut height) = (sprite.width, sprite.height);
        let mut images: Vec<Vec<u32>> = core::mem::take(&mut sprite.lights).into_iter().enumerate().map(|(k, light)| {
            light.iter().zip(&sprite.cover).map(|(p, cover)| {
                let channel = |shift: u32| ((p >> shift & 255) * *cover as u32 + 127) / 255 << shift;
                (if k == 0 { *cover as u32 } else { 0 }) << 24 | channel(16) | channel(8) | channel(0)
            }).collect()
        }).collect();
        let (mut levels, mut labels) = (Vec::new(), Vec::new());
        let mut disc = sprite.disc.clone();
        loop {
            let stride = (width + PAD * 2).next_multiple_of(4);
            let mut pixels = vec![0; stride * LAYERS * height];
            for (k, image) in images.iter().enumerate() {
                for (y, row) in image.chunks_exact(width).enumerate() {
                    pixels[(y * LAYERS + k) * stride + PAD..][..width].copy_from_slice(row);
                }
            }
            let spans = pixels.chunks_exact(stride * LAYERS).map(|rows| span(&rows[..stride])).collect();
            let solid = pixels.chunks_exact(stride * LAYERS).map(|rows| solid(&rows[..stride])).collect();
            levels.push(Level { stride, pixels, spans, solid });
            if let Some(disc) = &mut disc {
                labels.push(Label { left: disc.left, top: disc.top, wide: disc.width, spots: disc.spots.clone() });
                *disc = disc.half();
            }
            if width.min(height) < 32 {
                break;
            }
            let (wide, tall) = (width / 2, height / 2);
            images.iter_mut().for_each(|image| *image = (0..wide * tall).map(|i| {
                let at = i / wide * 2 * width + i % wide * 2;
                let four = [image[at], image[at + 1], image[at + width], image[at + width + 1]];
                let channel = |shift: u32| (four.iter().map(|p| p >> shift & 255).sum::<u32>() + 2) / 4 << shift;
                channel(24) | channel(16) | channel(8) | channel(0)
            }).collect());
            (width, height) = (wide, tall);
        }
        let label = (0..256 * 32).map(|i| label(i >> 5, i & 31)).collect();
        Held { sprite, levels, labels, label }
    }

    // 一番大きい段の、向きごとの絵。GPU に渡す
    #[cfg(feature = "overlay")]
    pub fn layers(&self) -> Vec<Vec<u32>> {
        let (level, wide) = (&self.levels[0], self.sprite.width);
        (0..LAYERS).map(|k| level.pixels.chunks_exact(level.stride * LAYERS).flat_map(|rows| &rows[k * level.stride + PAD..][..wide]).copied().collect()).collect()
    }

    // 回ったラベルの模様を、絵の中のラベルを囲む範囲の、画素ごとの割合にする。ラベルでない所は 0xFFFFFF
    #[cfg(feature = "overlay")]
    pub fn label_pixels(&self, turn: u8, out: &mut Vec<u32>) {
        out.clear();
        out.extend(self.labels.iter().take(1).flat_map(|label| &label.spots).map(|spot| self.pattern(*spot, turn).unwrap_or(0xFF_FFFF)));
    }

    fn pattern(&self, spot: u16, turn: u8) -> Option<u32> {
        (spot != OFF).then(|| self.label[((spot >> 8) as u8).wrapping_add(turn) as usize * 32 + (spot & 255) as usize / 8])
    }
}

// ラベルの模様。回っているのが分かるように、片側に印刷を寄せる
fn label(angle: usize, radius: usize) -> u32 {
    const ORANGE: u32 = 0xFF_6A_1C;
    const CREAM: u32 = 0xFF_F2_D8;
    const INK: u32 = 0x34_2A_24;
    let r = radius as f32 / 31.0;
    let inside = |from: usize, to: usize, near: f32, far: f32| (from..to).contains(&angle) && r > near && r < far;
    if r > 0.93 || inside(8, 72, 0.34, 0.80) {
        CREAM
    } else if inside(104, 150, 0.56, 0.64) || inside(110, 140, 0.70, 0.76) || inside(150, 176, 0.40, 0.48) {
        INK
    } else if inside(196, 222, 0.50, 0.72) {
        0x80_14_0C
    } else {
        ORANGE
    }
}

// 色に割合を掛ける。透け具合はそのまま
fn paint(p: u32, f: u32) -> u32 {
    let channel = |shift: u32| ((p >> shift & 255) * (f >> shift & 255) >> 8) << shift;
    p & 0xFF00_0000 | channel(16) | channel(8) | channel(0)
}

impl Renderer {
    // 手に持った物を置く所と、使う絵の段
    fn place(&self, gun: &Held, shift: (f32, f32), zoom: f32) -> (Place, usize) {
        let tall = self.height as f32;
        let place = |at: f32, shift: f32, size: usize| size as f32 * 0.5 + at * tall * zoom / gun.sprite.unit + shift * tall;
        let (left, top) = (place(gun.sprite.at.0, shift.0, self.width), place(gun.sprite.at.1, shift.1, self.height));
        // 縮めすぎない段を選ぶ
        let (mut scale, mut level) = (tall * zoom / gun.sprite.unit, 0);
        while scale < 0.71 && level + 1 < gun.levels.len() {
            (scale, level) = (scale * 2.0, level + 1);
        }
        (Place { left, top, scale }, level)
    }

    // 次に描くマップで、手に持った物の裏に隠れる所を塗らないようにする。その後で、同じ値で held を呼ぶこと
    pub fn covered(&mut self, gun: &Held, shift: (f32, f32), zoom: f32) {
        let (place, level) = self.place(gun, shift, zoom);
        let solid = framed((0, 0), &gun.levels[level].solid);
        self.sight.shut.clear();
        self.sight.shut.extend((0..self.height).map(|y| {
            let (from, to) = place.solid(&solid, (place.row(y, solid.len()) >> 16) as usize, self.width);
            // 短い範囲は、区間が増える分、かえって遅くなる
            if to - from < 32 { (0, 0) } else { (from as u16, to as u16) }
        }));
    }

    // 手に持った物を描く。shift は画面の高さに対する割合でのずれ、zoom は大きさ。turn は、絵の中のレコードが回った角度（1 周 256）
    pub fn held(&mut self, gun: &Held, shift: (f32, f32), zoom: f32, shine: &Shine, turn: u8) {
        self.outline();
        let (place, level) = self.place(gun, shift, zoom);
        let mixed = self.mixed(&gun.levels[level], shine);
        // 色は 3 乗根で詰めてあるので、掛ける明るさも 3 乗根にする
        let (layer, tint) = (&mixed.layer, [shine.all.x, shine.all.y, shine.all.z].map(|v| (libm::cbrtf(v.clamp(0.0, 3.0)) * 256.0) as u32));
        self.stamp(layer, place, tint);
        if let Some(label) = gun.labels.get(level) {
            // ラベルの画素は、回った分だけずらした模様の色にする
            let Label { left: x, top: y, wide, spots } = label;
            let pixels: Vec<u32> = spots.iter().enumerate().map(|(i, spot)| {
                gun.pattern(*spot, turn).map_or(0, |color| paint(layer.pixels[(y + 1 + i / wide) * layer.stride + PAD + x + i % wide], color))
            }).collect();
            let place = Place { left: place.left + *x as f32 * place.scale, top: place.top + *y as f32 * place.scale, ..place };
            self.stamp(&Layer::new(&pixels, *wide, spots.len() / wide), place, tint);
        }
        // 盤と手のように、2 つを続けて描くことがある
        self.held.insert(0, mixed);
        self.held.truncate(2);
    }

    // 今の光で混ぜた絵。前の物があれば、光が変わった行だけを混ぜ直す
    fn mixed(&mut self, level: &Level, shine: &Shine) -> Mixed {
        let weights = shine.weights().map(|v| [v.x, v.y, v.z].map(|v| (v * Mix::ONE).clamp(0.0, 65535.0) as i32));
        let key = level.pixels.as_ptr() as usize;
        let differ = |used: &[[i32; 3]; LAYERS], from: usize, part: i32| (from..LAYERS).any(|k| (0..3).any(|c| (used[k][c] - weights[k][c]).abs() > 40 + weights[k][c] / part));
        let cpu = self.cpu;
        if let Some(at) = self.held.iter().position(|mixed| mixed.key == key) {
            let mut mixed = self.held.remove(at);
            // 銃口の火は急に点いたり消えたりするので、全部を一度に混ぜ直す
            let sudden = differ(&mixed.used[0], LOBES, 4);
            let turns = if sudden { 0..TURNS } else { mixed.turn..mixed.turn + 1 };
            mixed.turn = (mixed.turn + 1) % TURNS;
            for turn in turns {
                if differ(&mixed.used[turn], 0, 100) {
                    mixed.used[turn] = weights;
                    cpu.run(Mix { level, layer: &mut mixed.layer, weights: &weights, from: turn });
                }
            }
            return mixed;
        }
        let rows = level.spans.len();
        let spans = framed((level.stride as u16, level.stride as u16), &level.spans);
        let mut layer = Layer { stride: level.stride, pixels: vec![0; level.stride * (rows + 2)], spans, solid: framed((0, 0), &level.solid), deep: true };
        (0..TURNS).for_each(|from| cpu.run(Mix { level, layer: &mut layer, weights: &weights, from }));
        Mixed { key, used: [weights; TURNS], turn: 0, layer }
    }

    fn stamp(&mut self, layer: &Layer, place: Place, tint: [u32; 3]) {
        let Place { left, top, scale } = place;
        let (wide, rows, own) = (layer.stride - PAD * 2, layer.spans.len() - 2, self.stride());
        let bottom = if layer.deep { self.height } else { first(top + rows as f32 * scale + scale, self.height) };
        let (from, to) = (first(left - scale, self.width), first(left + (wide + 1) as f32 * scale, self.width));
        let from_y = first(top - scale, self.height);
        if from < to && from_y < bottom {
            self.cpu.run(Stamp { layer, place, tint, pixels: &mut self.pixels, stride: own, columns: (from, to), rows: (from_y, bottom) });
        }
    }
}

// 絵の上に 1 行、下に 1 行（一番下の行の繰り返し）を足した、行ごとの範囲
fn framed(none: (u16, u16), rows: &[(u16, u16)]) -> Vec<(u16, u16)> {
    [none].iter().chain(rows).chain(rows.last()).copied().collect()
}

// 向きごとの絵を、今の光で混ぜる。from から TURNS 行おき
struct Mix<'a> {
    level: &'a Level,
    layer: &'a mut Layer,
    weights: &'a [[i32; 3]; LAYERS], // 赤、緑、青に掛ける数（ONE で等倍）
    from: usize,
}

impl Mix<'_> {
    const ONE: f32 = 8192.0;
}

impl Job for Mix<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Mix { level, layer, weights, from } = self;
        let (stride, rows) = (level.stride, level.spans.len());
        assert!(layer.stride == stride && stride % 4 == 0 && layer.pixels.len() == stride * (rows + 2) && level.pixels.len() == stride * LAYERS * rows);
        let zero = L::zero();
        let weights = weights.map(|[r, g, b]| L::set32([g << 16 | b, r, g << 16 | b, r]));
        // 明かりが点いていなければ、その分の絵は読まない
        let layers = if self.weights[LOBES] == [0; 3] { LOBES } else { LAYERS };
        // 1 画素分の和は、3 乗した色（65536 で割った物）と光の積。元の色の単位に戻してから 3 乗根を取る
        let back = L::allf(65536.0 * 256.0 / Self::ONE);
        let alpha = L::all32(0xFF00_0000u32 as i32);
        for y in (from..rows).step_by(TURNS) {
            let (a, b) = level.spans[y];
            unsafe {
                let source = level.pixels.as_ptr().add(y * LAYERS * stride);
                let out = layer.pixels.as_mut_ptr().add((y + 1) * stride);
                for x in (a as usize & !3..b as usize).step_by(4) {
                    let (mut low, mut up) = (zero, zero);
                    for (k, weight) in weights.iter().enumerate().take(layers) {
                        let color = L::load(source.add(k * stride + x).cast());
                        let cube = |c: L::V| L::high16(L::high16(L::mul16(c, c), L::shl16::<8>(c)), *weight);
                        low = L::adds16(low, cube(L::low8(color, zero)));
                        up = L::adds16(up, cube(L::up8(color, zero)));
                    }
                    let root = |sum: L::V| L::whole(L::addf(cbrt::<L>(L::mulf(L::small(sum), back), 1.0), L::allf(0.5)));
                    let half = |sum: L::V| L::pack32(root(L::low16(sum, zero)), root(L::up16(sum, zero)));
                    let color = L::pack16(half(low), half(up));
                    let cover = L::and(L::load(source.add(x).cast()), alpha);
                    L::store(out.add(x).cast(), L::or(L::without(color, alpha), cover));
                }
            }
        }
        // 下にはみ出したら、一番下の行を繰り返す
        if (rows - 1) % TURNS == from {
            layer.pixels.copy_within(rows * stride..(rows + 1) * stride, (rows + 1) * stride);
        }
    }
}

// 絵を拡大か縮小して重ねる
struct Stamp<'a> {
    layer: &'a Layer,
    place: Place,
    tint: [u32; 3], // 赤、緑、青に掛ける割合（256 で等倍）
    pixels: &'a mut [u32],
    stride: usize,
    columns: (usize, usize),
    rows: (usize, usize),
}

impl Job for Stamp<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Stamp { layer, place, tint, pixels, stride, columns, rows } = self;
        let Place { left, scale, .. } = place;
        let own = layer.stride;
        assert!(layer.pixels.len() == own * layer.spans.len() && layer.spans.len() >= 2 && scale >= 0.5);
        assert!(columns.1 <= stride && stride % 4 == 0 && pixels.len() >= (rows.1 - 1) * stride + columns.1.next_multiple_of(4));
        let zero = L::zero();
        let order = L::order();
        let step = 65536.0 / scale;
        let ramp = L::set32([0, 1, 2, 3].map(|i| (step * i as f32) as i32 >> 9));
        let step = (step * 4.0) as i32;
        let (limit, across) = (L::all32(511), L::all32((own as i32) << 16 | 1));
        let [red, green, blue] = tint;
        // 一番上の 8 ビットは 0 にする。手に持った物には、霞が掛からない（air::code）
        let tint = L::set32([(green << 16 | blue) as i32, red as i32, (green << 16 | blue) as i32, red as i32]);
        for y in rows.0..rows.1 {
            let v = place.row(y, layer.spans.len());
            let row = (v >> 16) as usize;
            let (a, b) = (layer.spans[row], layer.spans[row + 1]);
            // 何か描いてある範囲に掛かる画素と、その中の、少しも透けない画素
            let edge = |at: u16| (at as f32 - PAD as f32) * scale + left;
            let from = (first(edge(a.0.min(b.0)) - scale, columns.1)).max(columns.0) & !3;
            let to = first(edge(a.1.max(b.1)) + scale, columns.1);
            let (start, stop) = place.solid(&layer.solid, row, columns.1);
            let (start, stop) = (start.next_multiple_of(4), stop & !3);
            let down = L::all32((v >> 9 & 127) << 16);
            let mut u = Place::spot(from, left, scale, PAD);
            unsafe {
                let line = pixels.as_mut_ptr().add(y * stride);
                let texels = layer.pixels.as_ptr().add(row * own);
                // 絵の色
                let mut next = || {
                    let base = (u >> 16).clamp(0, own as i32 - PAD as i32) as usize;
                    let at = L::or(L::add32(L::all32(u >> 9 & 127), ramp), down);
                    u += step;
                    L::four(texels.add(base), texels.add(base + own), at, limit, across, order, None)
                };
                let shine = |color: L::V| L::high16(color, tint);
                for x in (from..to).step_by(4) {
                    let (color, to) = (next(), line.add(x).cast());
                    let (low, up) = (shine(L::low8(zero, color)), shine(L::up8(zero, color)));
                    if x >= start && x < stop {
                        L::store_a(to, L::pack16(low, up));
                        continue;
                    }
                    let (cover, old) = (L::shr32::<24>(color), L::load_a(to));
                    let keep = wide::<L>(L::sub32(L::all32(256), L::add32(cover, L::shr32::<7>(cover))));
                    let blend = |old: L::V, color: L::V, keep: L::V| L::add16(L::shr16::<8>(L::mul16(old, keep)), color);
                    L::store_a(to, L::pack16(blend(L::low8(old, zero), low, keep.0), blend(L::up8(old, zero), up, keep.1)));
                }
            }
        }
    }
}
