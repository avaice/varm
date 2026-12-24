// 床に映る景色。つやのある床が見えている間、床を鏡とみなした目から見た景色を、縦横を SHRINK 分の 1 にして描き、
// ぼかしてから床に足す。映る割合は、床を浅い角度で見る所ほど大きい
use crate::air::code;
use crate::figure::Batch;
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::cbrt;
use crate::math::{Camera, Vec3, v3};
use crate::render::{Canvas, Paint, Renderer};
use crate::scene::Scene;
use crate::sight::{Border, KEEP, Sight, TILE, stretches};
use crate::work::{BAND, Blank, Shelf, Workers};
use alloc::vec;
use alloc::vec::Vec;

pub const SHRINK: usize = 4;
const LEAST: f32 = 0.10;  // これよりつやの弱い床には、映り込みを足さない
const REACH: usize = 4;   // 床の見えている所から、この画素（縮めた絵の）だけ外まで描く。ぼかすのに使う
pub const BASE: f32 = 0.30;   // 真上から見たときに映る割合。本物の石やタイルは 0.04 くらいだが、それでは見えない
const FADE: f32 = 1.0 / 15.0; // 映す床が替わるときの、1 枚ごとの濃さの変わり方
pub const FAINT: f32 = 1.0 / 64.0; // 床の見えていない所に写ったものを、ぼかすときに混ぜる重み。床の見えている所は 1

pub(crate) struct Mirror {
    // 映る側の画面。描く間だけ、Renderer の同じ名前のものと入れ替える
    pub width: usize,
    pub height: usize,
    pub half: f32,
    pub sharp: bool,
    pub pixels: Canvas,
    pub sight: Sight,
    pub batch: Batch,
    floors: Vec<f32>, // つやのある床の高さ
    which: Vec<u8>,   // 面ごとの、floors の番号 + 1。つやのある床でなければ 0
    gloss: Vec<f32>,  // floors ごとの、今見えている広さ
    now: usize,       // 映している床の番号 + 1。0 ならなし
    power: f32,       // 映り込みの濃さ（0〜1）
    fresh: bool,      // まだ 1 枚も描いていない
    pub ready: bool,  // 今の絵で、映る側を描いたか
    pub late: Vec<bool>, // 画面の行ごとの、映している床が見えるか（Paint）
    seen: Vec<[u16; 2]>, // 縮めた絵の行ごとに、映している床が見えている所の、始まりと終わり
    starts: Vec<u32>,    // 行ごとの、seen の中の始まり
    lines: [Vec<[u16; 2]>; 2], // seen を求める間に使う、画面の 2 行の、床の見える所
    glass: Aligned,   // ぼかした絵。映る割合を掛けてある
    shelf: Shelf<Ring>,
}

// ぼかすときに使い回す行。絵の 5 行分と、縦に足したもの。左右に 1 画素ずつ余分に持つ
struct Ring([[[f32; 4]; WIDE + 2]; 6]);

// Safety: 中身は数だけ
unsafe impl Blank for Ring {}

impl Mirror {
    pub fn new(scene: &Scene) -> Mirror {
        let (mut floors, mut which): (Vec<f32>, Vec<u8>) = (Vec::new(), vec![0; scene.faces.len()]);
        for (face, which) in scene.faces.iter().zip(&mut which) {
            if face.normal.y < 0.999 || scene.textures[face.texture].skin.gloss < LEAST || face.emit != Vec3::default() {
                continue;
            }
            let high = face.distance / face.normal.y;
            let found = floors.iter().position(|floor| (floor - high).abs() < 0.006).unwrap_or_else(|| {
                floors.push(high);
                floors.len() - 1
            });
            *which = (found + 1).min(255) as u8;
        }
        let sight = if floors.is_empty() { Sight::default() } else { Sight::new(scene.faces.len()) };
        Mirror { width: 0, height: 0, half: 0.0, sharp: false, pixels: Canvas::default(), sight, batch: Batch::default(), gloss: vec![0.0; floors.len()], floors, which, now: 0, power: 0.0, fresh: true, ready: false, late: Vec::new(), seen: Vec::new(), starts: Vec::new(), lines: Default::default(), glass: Aligned::default(), shelf: Shelf::default() }
    }

    // 画面の大きさに合わせる
    pub fn resize(&mut self, width: usize, height: usize) {
        if !self.floors.is_empty() {
            self.fresh |= self.width == 0;
            (self.width, self.height) = (width.div_ceil(SHRINK * 4) * 4, height.div_ceil(SHRINK));
            self.sight.resize(self.width, self.height);
            self.glass.resize(self.width * self.height);
        }
    }

    // 画面の左上から見た、縮めた絵の左上（画面の画素の数）
    fn offset(&self, width: usize, height: usize) -> (usize, f32) {
        ((self.width * SHRINK - width) / 2, (self.height * SHRINK - height) as f32 * 0.5)
    }

    // 面 face が、映している床か
    #[inline(always)]
    pub fn shows(&self, face: usize) -> bool {
        self.which.get(face).is_some_and(|which| *which as usize == self.now)
    }

    // 床の見えている広さから、映す床を決め、縮めた絵のうち描く所に印を付ける。映す床があれば、その高さ
    pub fn choose(&mut self, sight: &Sight, camera: &Camera) -> Option<f32> {
        if self.floors.is_empty() {
            return None;
        }
        self.pick(sight).filter(|floor| camera.eye.y > floor + 0.05)
    }

    fn pick(&mut self, sight: &Sight) -> Option<f32> {
        self.gloss.fill(0.0);
        let (ox, oy) = self.offset(sight.width, sight.height);
        let across = self.width.div_ceil(TILE);
        self.sight.open.clear();
        self.sight.open.resize(across * self.height.div_ceil(TILE), false);
        self.seen.clear();
        self.starts.clear();
        for row in 0..self.height {
            // 縮めた絵の画素の真ん中をはさむ、画面の 2 行。ちょうど行の真ん中に当たるなら、同じ行
            let at = (row * SHRINK) as f32 + SHRINK as f32 * 0.5 - 0.5 - oy;
            for (line, y) in self.lines.iter_mut().zip([at as usize, (at + 0.5) as usize]) {
                line.clear();
                for (from, to, face) in stretches(&sight.rows[y]) {
                    let which = self.which.get(face).copied().unwrap_or(0) as usize;
                    if which == 0 {
                        continue;
                    }
                    self.gloss[which - 1] += (to - from) as f32 * 0.5;
                    if which == self.now {
                        match line.last_mut() {
                            Some(last) if last[1] as usize == from => last[1] = to as u16,
                            _ => line.push([from as u16, to as u16]),
                        }
                    }
                }
            }
            for [from, to] in self.lines[1].iter().map(|run| run.map(|x| x as usize + ox)) {
                let (left, right) = ((from / SHRINK).saturating_sub(REACH) / TILE, (((to - 1) / SHRINK + REACH) / TILE).min(across - 1));
                for row in row.saturating_sub(REACH) / TILE..=((row + REACH) / TILE).min((self.height - 1) / TILE) {
                    self.sight.open[row * across + left..=row * across + right].fill(true);
                }
            }
            // 真ん中をはさむ 4 画素の全部に床が見える所を、書き留める
            self.starts.push(self.seen.len() as u32);
            let [mut above, mut below] = self.lines.each_ref().map(|line| line.iter().copied().peekable());
            while let (Some(a), Some(b)) = (above.peek(), below.peek()) {
                let (from, to) = (a[0].max(b[0]) as usize + ox, a[1].min(b[1]) as usize + ox);
                let run = [(from + SHRINK / 2) / SHRINK, (to + SHRINK / 2 - 1) / SHRINK].map(|x| x as u16);
                if from < to && run[0] < run[1] {
                    self.seen.push(run);
                }
                if a[1] < b[1] { above.next() } else { below.next() };
            }
        }
        self.starts.push(self.seen.len() as u32);
        // 一番広く見えている床。今の床と同じくらいなら、替えない
        let area = (sight.width * sight.height / SHRINK) as f32;
        let best = (0..self.floors.len()).max_by(|a, b| self.gloss[*a].total_cmp(&self.gloss[*b])).filter(|best| self.gloss[*best] > area * 0.004).map_or(0, |best| best + 1);
        let same = best == self.now || self.now > 0 && best > 0 && self.gloss[self.now - 1] * 1.6 > self.gloss[best - 1];
        if core::mem::take(&mut self.fresh) {
            (self.now, self.power) = (best, 1.0);
            return if best > 0 { self.pick(sight) } else { None };
        }
        if same {
            self.power = (self.power + FADE).min(1.0);
        } else {
            self.power -= FADE;
            if self.power <= 0.0 {
                (self.now, self.power) = (best, 0.0);
                return None;
            }
        }
        (self.now > 0).then(|| self.floors[self.now - 1])
    }
}

// 高さ floor の床に映った目
fn below(camera: &Camera, floor: f32) -> Camera {
    let flip = |v: Vec3| v3(v.x, -v.y, v.z);
    Camera { eye: v3(camera.eye.x, floor * 2.0 - camera.eye.y, camera.eye.z), right: flip(camera.right), up: flip(camera.up), forward: flip(camera.forward) }
}

// GPU で描くときに、映す床を決める。画面を粗く見て、床の見えている広さを比べる
#[cfg(feature = "overlay")]
pub struct Scout {
    mirror: Mirror,
    sight: Sight,
    shapes: crate::sight::Shapes,
}

#[cfg(feature = "overlay")]
impl Scout {
    const TALL: usize = 192;

    // width × height の画面を粗く見るときの、画素の数
    pub fn size(width: usize, height: usize) -> (usize, usize) {
        ((Scout::TALL * width / height.max(1)).clamp(16, 1024) / 4 * 4, Scout::TALL)
    }

    pub fn new(scene: &Scene) -> Scout {
        Scout { mirror: Mirror::new(scene), sight: Sight::new(scene.faces.len()), shapes: crate::sight::Shapes::new(scene) }
    }

    // 面ごとの、つやのある床の番号。つやのある床でなければ 0
    pub fn floors(&self) -> &[u8] {
        &self.mirror.which
    }

    // 縦の視野の半分の tan が half の画面に、床に映る景色があれば、床に映る側の目と、床の高さと番号、映り込みの濃さ。
    // size は、size が返す画素の数
    pub fn look(&mut self, scene: &Scene, camera: &Camera, half: f32, size: (usize, usize)) -> Option<(Camera, f32, usize, f32)> {
        if (self.sight.width, self.sight.height) != size {
            self.sight.resize(size.0, size.1);
            self.mirror.resize(size.0, size.1);
        }
        self.sight.half = half;
        self.sight.look(scene, &self.shapes, camera, scene.visible(camera.eye));
        let floor = self.mirror.choose(&self.sight, camera)?;
        Some((below(camera, floor), floor, self.mirror.now, self.mirror.power))
    }

    // 粗く見た画面の、となりの画素まで映している床が見える所を 255、ほかを 0 にした絵。映ったものをぼかすときに使う
    pub fn seen(&self) -> Vec<u8> {
        let (width, height) = (self.sight.width, self.sight.height);
        let mut near = vec![0u8; width * height];
        for (y, row) in self.sight.rows[..height].iter().enumerate() {
            for (from, to, _) in stretches(row).filter(|(.., face)| self.mirror.shows(*face)) {
                for y in y.saturating_sub(1)..(y + 2).min(height) {
                    near[y * width..][..width].iter_mut().take(to - (to < width) as usize).skip(from + (from > 0) as usize).for_each(|near| *near += 1);
                }
            }
        }
        for (at, near) in near.iter_mut().enumerate() {
            let y = at / width;
            *near = if *near == 1 + (y > 0) as u8 + (y + 1 < height) as u8 { 255 } else { 0 };
        }
        near
    }
}

impl Renderer {
    // 描く先を、画面と、床に映る側とで入れ替える
    pub fn turn(&mut self) {
        use core::mem::swap;
        let mirror = &mut self.mirror;
        swap(&mut self.width, &mut mirror.width);
        swap(&mut self.height, &mut mirror.height);
        swap(&mut self.half, &mut mirror.half);
        swap(&mut self.sharp, &mut mirror.sharp);
        swap(&mut self.pixels, &mut mirror.pixels);
        swap(&mut self.sight, &mut mirror.sight);
        swap(&mut self.batch, &mut mirror.batch);
    }

    // 床に映る側の目。映る床が見えていなければ None
    pub fn mirror(&self, camera: &Camera) -> Option<Camera> {
        self.mirror.ready.then(|| below(camera, self.mirror.floors[self.mirror.now - 1]))
    }

    // 高さ floor の床に映るマップを描く。draw が、画面のマップを描いた後に呼ぶ
    pub(crate) fn reflect(&mut self, scene: &Scene, camera: &Camera, floor: f32, hurry: bool, workers: &impl Workers) {
        let camera = below(camera, floor);
        self.mirror.half = self.half * (self.mirror.height * SHRINK) as f32 / self.height as f32;
        self.turn();
        (self.sight.half, self.sight.floor, self.sight.hurry) = (self.half, Some(floor), hurry);
        self.sight.look(scene, &self.shapes, &camera, None); // 目から見える面の一覧は使えない。物の裏や陰も映る
        self.pixels.fit(self.width * self.height);
        let (width, cpu) = (self.width, self.cpu);
        let mut pixels = core::mem::take(&mut self.pixels);
        workers.each(pixels.chunks_mut(width * BAND).enumerate().collect(), |(band, pixels)| {
            cpu.run(Paint { sight: &self.sight, store: &self.store, mirror: None, scene, camera: &camera, smooth: true, turned: true, blend: false, top: band * BAND, stride: width, pixels, late: &mut [] });
        });
        self.pixels = pixels;
        self.turn();
        self.mirror.ready = true;
    }

    // 映る側をぼかして、床に足す。床の前に立つ物は、この後に描く
    pub(crate) fn polish(&mut self, camera: &Camera, workers: &impl Workers) {
        if !core::mem::take(&mut self.mirror.ready) {
            return;
        }
        let (width, height, stride, cpu) = (self.width, self.height, self.stride(), self.cpu);
        let mirror = &mut self.mirror;
        let offset = mirror.offset(width, height);
        let pitch = mirror.half * 2.0 / mirror.height as f32;
        let mut glass = core::mem::take(&mut mirror.glass);
        workers.each(glass.chunks_mut(mirror.width * TILE).enumerate().collect(), |(band, to)| {
            cpu.run(Blur { mirror, camera, pitch, top: band * TILE, to });
        });
        mirror.glass = glass;
        let (mirror, sight) = (&self.mirror, &self.sight);
        workers.each(self.pixels.chunks_mut(stride * BAND).enumerate().take(height.div_ceil(BAND)).collect(), |(band, pixels)| {
            cpu.run(Lay { mirror, sight, offset, top: band * BAND, stride, pixels });
        });
        // 帯の境目のふち
        for y in (BAND..height).step_by(BAND).filter(|y| mirror.late[y - 1] || mirror.late[*y]) {
            let (above, below) = self.pixels.split_at_mut(y * stride);
            cpu.run(Border { sight, y, above: &mut above[(y - 1) * stride..], below });
        }
    }
}

// 映る側の絵を、明るさに直してぼかし、映る割合を掛ける
struct Blur<'a> {
    mirror: &'a Mirror,
    camera: &'a Camera,
    pitch: f32,
    top: usize,
    to: &'a mut [u32],
}

const WIDE: usize = 1024; // 縮めた絵の幅の上限

impl Job for Blur<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Blur { mirror, camera, pitch, top, to } = self;
        let (width, height) = (mirror.width, mirror.height);
        let across = width.div_ceil(TILE);
        assert!(width <= WIDE && width % 4 == 0);
        let open = &mirror.sight.open[top / TILE * across..][..across];
        let Some(first) = open.iter().position(|open| *open) else { return };
        let last = open.iter().rposition(|open| *open).unwrap_or(first);
        let (from, end) = (first * TILE, ((last + 1) * TILE).min(width));
        let all = L::allf;
        let zero = L::zero();
        // 縦に 5 行、横に 3 画素をぼかす。床のざらつきで、映ったものは縦に伸びて見える。床の見えていない所に写ったものは、
        // 壁や物の裏側から見た景色なので、ほとんど混ぜない（混ぜると、壁ぎわの床が光って見える）。4 つめの数は、重みの合計
        let mut bench = mirror.shelf.take();
        let ring = &mut bench.0;
        let mut held = [usize::MAX; 5];
        let step = camera.right.y * pitch;
        for (i, line) in to.chunks_exact_mut(width).enumerate() {
            let y = top + i;
            let rows: [usize; 5] = core::array::from_fn(|k| (y + k).saturating_sub(2).min(height - 1));
            for row in rows {
                if held[row % 5] == row {
                    continue;
                }
                held[row % 5] = row;
                let (source, ring) = (&mirror.pixels[row * width..][..width], &mut ring[row % 5]);
                let seen = &mirror.seen[mirror.starts[row] as usize..mirror.starts[row + 1] as usize];
                let mut x = from;
                for run in seen.iter().chain([&[end as u16; 2]]) {
                    for (to, weight) in [(run[0], FAINT), (run[1], 1.0)] {
                        let to = (to as usize).clamp(x, end);
                        for (pixel, out) in source[x..to].iter().zip(&mut ring[x + 1..]) {
                            let v = L::low8(L::set32([(*pixel & 0xFF_FFFF | 1 << 24) as i32, 0, 0, 0]), zero);
                            let v = L::small(L::low16(v, zero));
                            unsafe { L::store(out.as_mut_ptr().cast(), L::mulf(L::mulf(L::mulf(v, v), v), all(weight))) };
                        }
                        x = to;
                    }
                }
                (ring[from], ring[end + 1]) = (ring[from + 1], ring[end]);
            }
            let (past, sum) = ring.split_at_mut(5);
            let sum = &mut sum[0];
            let read = |k: usize, x: usize| unsafe { L::load(past[rows[k] % 5][x].as_ptr().cast()) };
            for x in from..end + 2 {
                let (outer, inner) = (L::addf(read(0, x), read(4, x)), L::addf(read(1, x), read(3, x)));
                let v = L::addf(L::addf(outer, L::mulf(read(2, x), all(3.0))), L::addf(inner, inner));
                unsafe { L::store(sum[x].as_mut_ptr().cast(), v) };
            }
            // 視線の傾きから、映る割合を求める
            let rise = (height as f32 * 0.5 - y as f32 - 0.5) * pitch;
            let down = camera.forward.y + camera.up.y * rise + step * (0.5 - width as f32 * 0.5);
            let ramp = L::setf([0.0, 1.0, 2.0, 3.0]);
            for x in (from..end).step_by(4) {
                let along = L::addf(all(x as f32), ramp);
                let side = L::mulf(L::addf(along, all(0.5 - width as f32 * 0.5)), all(pitch));
                let long = L::addf(all(1.0 + rise * rise), L::mulf(side, side));
                let sink = L::subf(zero, L::addf(all(down), L::mulf(along, all(step))));
                let steep = L::divf(L::maxf(sink, zero), L::sqrtf(long));
                let f = L::maxf(L::subf(all(1.0), steep), zero);
                let square = L::mulf(f, f);
                let part = L::addf(all(BASE), L::mulf(L::mulf(L::mulf(square, square), f), all(1.0 - BASE)));
                let part = L::getf(L::mulf(part, all(mirror.power)));
                for (k, part) in part.into_iter().enumerate() {
                    let read = |x: usize| unsafe { L::load(sum[x].as_ptr().cast()) };
                    let here = read(x + k + 1);
                    let v = L::addf(L::addf(read(x + k), read(x + k + 2)), L::addf(here, here));
                    let v = L::whole(cbrt::<L>(L::mulf(v, L::mulf(L::over(L::lane::<3>(v)), all(part))), 1.0));
                    let v = L::pack32(v, v);
                    line[x + k] = L::low32(L::pack16(v, v));
                }
            }
        }
        mirror.shelf.put(bench);
    }
}

// ぼかした絵を、床の画素に足し、床の見える行のふちをなめらかにする
struct Lay<'a> {
    mirror: &'a Mirror,
    sight: &'a Sight,
    offset: (usize, f32),
    top: usize,
    stride: usize,
    pixels: &'a mut [u32],
}

impl Job for Lay<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Lay { mirror, sight, offset: (ox, oy), top, stride, pixels } = self;
        let (width, zero) = (mirror.width, L::zero());
        assert!(width <= WIDE && sight.width % 4 == 0);
        // 縦だけ合わせた行。左右に 1 組ずつ余分に持つ
        let mut row = [[0u32; 4]; WIDE / 4 + 2];
        let weights = |v: [i32; 4]| {
            let v = L::set32(v.map(|v| v << 16 | v));
            (L::low32s(v, v), L::up32s(v, v))
        };
        // 画面の 4 画素が、縮めた絵の画素の真ん中をまたぐか（ずれが 4 の倍数のとき）、間に収まるか
        let split = ox % SHRINK == 0;
        let (low, high) = if split { weights([96, 32, 32, 96]) } else { weights([32, 96, 160, 224]) };
        for i in 0..BAND.min(sight.height - top) {
            let y = top + i;
            let (past, line) = pixels.split_at_mut(i * stride);
            if !mirror.late[y] {
                if i > 0 && mirror.late[y - 1] {
                    sight.level::<L>(y, &mut past[(i - 1) * stride..], line);
                }
                continue;
            }
            let mut ready = false;
            for (from, to, face) in stretches(&sight.rows[y]) {
                if !mirror.shows(face) {
                    continue;
                }
                if !ready {
                    ready = true;
                    let at = (y as f32 + oy + 0.5) / SHRINK as f32 + 0.5; // 1 行ずらして、負にならないようにする
                    let (above, part) = ((at as usize).saturating_sub(1), ((at - (at as usize) as f32) * 256.0) as i16);
                    let part = L::all16(if at < 1.0 { 0 } else { part });
                    let read = |y: usize| &mirror.glass[y.min(mirror.height - 1) * width..][..width];
                    for ((a, b), to) in read(above).as_chunks::<4>().0.iter().zip(read(above + 1).as_chunks::<4>().0).zip(&mut row[1..]) {
                        unsafe { L::store(to.as_mut_ptr().cast(), L::mix(L::load(a.as_ptr().cast()), L::load(b.as_ptr().cast()), part, part)) };
                    }
                    (row[0], row[width / 4 + 1]) = ([row[1][0]; 4], [row[width / 4][3]; 4]);
                }
                // 水平な床の奥行きは、行の中でほとんど変わらない
                let (at, by) = sight.setups[face].w.row(y);
                let code = L::all32(code(1.0 / (at + by * ((from + to) / 2) as f32)) as i32);
                for x in (from & !3..to).step_by(4) {
                    // 4 画素の組に合う、縮めた絵の画素の番号
                    let near = (x + ox) / SHRINK + 4;
                    unsafe {
                        let four = L::load(row.as_ptr().cast::<u32>().add(near - 1).cast()); // 手前、同じ所、次、その次
                        let (left, right) = (L::low32s(four, four), L::up32s(four, four));
                        let here = L::up64(left, left);
                        let other = if split { L::low64(left, right) } else { L::low64(right, right) };
                        let mirrored = L::mix(here, other, low, high);
                        let at = line.as_mut_ptr().add(x).cast();
                        let own = L::load_a(at);
                        // つやの強さの 3 乗根を掛ける
                        let gloss = L::shr32::<24>(own);
                        let gloss = L::or(gloss, L::shl32::<16>(gloss));
                        let times = |v: L::V, gloss: L::V| L::shr16::<8>(L::mul16(v, gloss));
                        let light = L::pack16(times(L::low8(mirrored, zero), L::low32s(gloss, gloss)), times(L::up8(mirrored, zero), L::up32s(gloss, gloss)));
                        let mut keep = zero;
                        if x < from {
                            keep = L::load_a(KEEP[from - x].0.as_ptr().cast());
                        }
                        if x + 4 > to {
                            keep = L::or(keep, L::xor(L::load_a(KEEP[to - x].0.as_ptr().cast()), L::all32(!0)));
                        }
                        // つやの強さがあった所に、奥行きの番号を入れる
                        let lit = L::or(L::and(L::glow(own, light), L::all32(0xFF_FFFF)), code);
                        L::store_a(at, L::pick(keep, own, lit));
                    }
                }
            }
            sight.upright(y, line);
            if i > 0 {
                sight.level::<L>(y, &mut past[(i - 1) * stride..], line);
            }
        }
    }
}
