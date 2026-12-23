// 面の絵（模様 × 焼いた光 × 凹凸の陰影）を、PAGE 画素四方のページに分けて作る
use crate::baked::{self, CELLS};
use crate::detail::SPAN;
use crate::lanes::{Job, Lanes};
use crate::light::{BASIS, MAX, cbrt};
use crate::math::Vec3;
use crate::scene::{Face, Grain, Scene, Texture};
use crate::simd::Cpu;
use crate::work::{Blank, Shelf};
use alloc::vec;
use alloc::vec::Vec;

pub const DENSITY: f32 = 256.0; // 一番細かい段の、1m あたりの画素数
pub const LEVELS: usize = 8; // 段が 1 つ上がるごとに、半分の細かさになる
pub const PAGE_BITS: u32 = 7;
pub const PAGE: usize = 1 << PAGE_BITS;
const WIDE: usize = PAGE + 8; // 作業用の行の長さ。ページの余分と、高さの差を求めるための余分を含む
pub const GRAIN: usize = 256; // 細かい凹凸の模様の一辺（1m 分）
const NOISE: usize = 1024;

// 一番細かいページの 1 画素に、uv（Face::uv）で張った size の模様が何画素入るか
pub fn fineness(uv: &[f32; 4], size: usize) -> f32 {
    uv[1].abs().max(uv[3].abs()) * size as f32 / DENSITY
}

// 画素は A << 24 | R << 16 | G << 8 | B（色は light::encode した値、A はつやの強さの 3 乗根）。
// 隣のページとつながるよう、まわりに 1 画素ずつ余分に持つ
#[derive(Default)]
pub struct Level {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

// 面の中での、ページの場所
#[derive(Clone, Copy)]
pub struct Place {
    pub level: usize,
    pub column: usize,
    pub row: usize,
    pub width: usize, // 余分を除いた大きさ
    pub height: usize,
}

pub struct Painter {
    small: Vec<Vec<Texture>>,   // 模様ごとの縮小版。0 番が半分の大きさ
    looks: Vec<(usize, f32)>,   // 模様ごとの、relief の番号と、高さの平均
    reliefs: Vec<Relief>,
    noise: Vec<f32>, // 0〜1 の乱数。8 ビットに丸めるときの段差を散らす
    shelf: Shelf<Bench>,
}

// 模様ごとの、それに合う細かい凹凸の番号と、高さの平均。凹凸は、使うものだけを作る
fn looks(scene: &Scene) -> (Vec<(usize, f32)>, Vec<Relief>) {
    let mut reliefs: Vec<Relief> = Vec::new();
    let looks = scene.textures.iter().map(|texture| {
        // 模様の変わり方が激しい向き。木目などは、それと直角に走っている
        let (size, mut sum, mut across, mut down) = (texture.size, 0, 0, 0);
        let high = |x: usize, y: usize| (texture.texels[y % size * size + x % size] >> 24) as i32;
        for y in 0..size {
            for x in 0..size {
                let here = high(x, y);
                sum += here as i64;
                across += (high(x + 1, y) - here).unsigned_abs() as u64;
                down += (high(x, y + 1) - here).unsigned_abs() as u64;
            }
        }
        let grain = (texture.skin.grain, across > down);
        let found = reliefs.iter().position(|relief| relief.grain == grain).unwrap_or_else(|| {
            reliefs.push(Relief::new(grain));
            reliefs.len() - 1
        });
        (found, sum as f32 / (size * size) as f32)
    }).collect();
    (looks, reliefs)
}

// 細かい凹凸の模様
struct Relief {
    grain: (Grain, bool), // 種類と、向きを縦横入れ替えたものか
    steep: f32,           // 高さに掛けると、画素 2 つ分の差が傾きになる割合
    tint: f32,            // 明るさに出る割合
    levels: Vec<Vec<i16>>, // 段ごとの高さ。1 行は、右の端に左の端から WIDE 個を続けたもの
}

impl Painter {
    pub fn new(scene: &Scene) -> Painter {
        let mut painter = Painter { small: scene.textures.iter().map(shrink).collect(), looks: Vec::new(), reliefs: Vec::new(), noise: Vec::with_capacity(NOISE + WIDE), shelf: Shelf::default() };
        let mut seed = 0x9E37_79B1u32;
        for i in 0..NOISE + WIDE {
            let value = if i < NOISE { random(&mut seed) } else { painter.noise[i - NOISE] };
            painter.noise.push(value);
        }
        (painter.looks, painter.reliefs) = looks(scene);
        painter
    }

    pub fn page(&self, scene: &Scene, face: &Face, place: Place, cpu: Cpu) -> Level {
        cpu.run(Weave { painter: self, scene, face, place })
    }
}

// 1 ページを作る
struct Weave<'a> {
    painter: &'a Painter,
    scene: &'a Scene,
    face: &'a Face,
    place: Place,
}

type Wide = [f32; WIDE];

// 作業用の場所。どの値も、書いてから読む
struct Bench {
    base: [Wide; 9],  // 今の行のすぐ上にある光の点の列。3 方向 × RGB
    step: [Wide; 9],  // その次の列との差
    high: [Wide; 3],  // 高さ。3 行分を使い回す
    tint: [[i16; WIDE * 4]; 2], // 模様の色（128 倍）。2 行分
    line: [[i16; WIDE * 4]; 2], // 横にだけ合わせた、模様の行
}

// Safety: 中身は数だけ
unsafe impl Blank for Bench {}

impl Job for Weave<'_> {
    type Out = Level;
    #[inline(always)]
    fn run<L: Lanes>(self) -> Level {
        let Weave { painter, scene, face, place } = self;
        let (width, height) = (place.width + 2, place.height + 2);
        let density = DENSITY / (1u32 << place.level) as f32;
        let all = L::allf;
        let mut bench = painter.shelf.take();
        let Bench { base, step, high, tint, line } = &mut *bench;

        // 光の点の間の画素数。粗い段では、点を間引く
        let ratio = (DENSITY as usize / CELLS >> place.level).max(2);
        let skip = (ratio * CELLS << place.level) / DENSITY as usize;
        let glowing = face.emit != Vec3::default();
        // 画素 i の左（上）にある光の点の番号と、右（下）の点の割合。0 番の点は、ページの始まりの 1 つ手前
        let spot = |i: usize| {
            let at = (i as f32 - 0.5) / ratio as f32 + 1.0;
            (at as usize, at - (at as usize) as f32)
        };
        let count = spot(width - 1).0 + 2;
        // 右の端からはみ出す所も、最後の 2 つの点から求める
        let spots: [(usize, f32); WIDE] = core::array::from_fn(|i| {
            let (at, part) = spot(i);
            (at.min(count - 2), part)
        });
        let mut points = [[0.0f32; 12]; PAGE / 2 + 4];
        assert!(count <= points.len() && width + 6 <= WIDE);
        // 点の列 k を、画素ごとの値にして to に書く。past があれば、それとの差にする
        let mut spread = |k: usize, to: &mut [Wide; 9], past: Option<&[Wide; 9]>| {
            baked::row::<L>(scene, face, place.column * PAGE / ratio * skip, skip, (place.row * PAGE / ratio + k).saturating_sub(1) * skip, &mut points[..count]);
            let points = points.as_ptr().cast::<L::V>();
            for x in (0..width).step_by(4) {
                for way in 0..3 {
                    // spots の番号は count - 2 まで、x + 3 は WIDE 未満
                    let one = |x: usize| unsafe {
                        let (left, part) = *spots.get_unchecked(x);
                        let from = points.add(left * 3 + way).cast::<u8>();
                        let (a, b) = (L::load(from), L::load(from.add(48)));
                        L::addf(a, L::mulf(L::subf(b, a), all(part)))
                    };
                    let (a, b, c, d) = (one(x), one(x + 1), one(x + 2), one(x + 3));
                    let (rg, more, blue, last) = (L::low32s(a, b), L::low32s(c, d), L::up32s(a, b), L::up32s(c, d));
                    for (i, v) in [L::low64(rg, more), L::up64(rg, more), L::low64(blue, last)].into_iter().enumerate() {
                        unsafe {
                            let v = match past {
                                Some(past) => L::subf(v, L::load(past.get_unchecked(way * 3 + i).as_ptr().add(x).cast())),
                                None => v,
                            };
                            L::store(to.get_unchecked_mut(way * 3 + i).as_mut_ptr().add(x).cast(), v);
                        }
                    }
                }
            }
        };
        let read = |row: &Wide, x: usize| unsafe { L::load(row[x..][..4].as_ptr().cast()) };
        let write = |row: &mut Wide, x: usize, v: L::V| unsafe { L::store(row[x..][..4].as_mut_ptr().cast(), v) };
        if !glowing {
            spread(0, base, None);
            spread(1, step, Some(base));
        }
        let mut row = 0;

        // 画素より細かすぎない模様を選ぶ
        let (full, small) = (&scene.textures[face.texture], &painter.small[face.texture]);
        let fine = face.uv[1].abs().max(face.uv[3].abs()) * full.size as f32 / density;
        let fine = fine * core::f32::consts::SQRT_2;
        let depth = (((fine.max(1.0).to_bits() >> 23) - 127) as usize).min(small.len());
        let texture = if depth == 0 { full } else { &small[depth - 1] };
        // 目の前の面なら、さらに 2 倍細かい段
        let detail = full.detail.as_ref().filter(|_| fine < 1.0);
        let (side, bump) = if detail.is_some() { (full.size * 2, full.bump * 2.0) } else { (texture.size, texture.bump) };
        let (size, mask) = (side as f32, side - 1);
        // 画素 i（ページの外の 1 画素が 0）の、模様の上での左（上）の点の番号と、右（下）の点の割合（32768 倍）
        let start = |page: usize| (page * PAGE) as f32 - 1.5;
        let along = |from: f32, scale: f32, page: usize, i: usize| {
            let at = (from + (start(page) + i as f32) / density * scale) * size - 0.5;
            let whole = libm::floorf(at);
            (whole as i32, ((at - whole) * 32767.0) as i16)
        };
        // detail のある段は、使う所だけを 1 行ずつ戻す。その左端（偶数）と画素の数
        let ends = [0, WIDE - 1].map(|i| along(face.uv[0], face.uv[1], place.column, i).0);
        let first = ends[0].min(ends[1]) & !1;
        let reach = (ends[0].max(ends[1]) + 2 - first) as usize;
        assert!(detail.is_none() || reach <= SPAN);
        let columns: [(u16, u16, i16); WIDE] = core::array::from_fn(|i| {
            let (at, part) = along(face.uv[0], face.uv[1], place.column, i);
            match detail {
                Some(_) => ((at - first) as u16, (at + 1 - first) as u16, part),
                None => ((at as usize & mask) as u16, ((at + 1) as usize & mask) as u16, part),
            }
        });
        let mut fresh = [0u32; SPAN];
        let mut held = [i32::MIN; 2]; // line に入っている、模様の行の番号

        // 模様の高さと、細かい凹凸を、傾きの単位にそろえる
        let (which, mean) = painter.looks[face.texture];
        let relief = &painter.reliefs[which];
        let rise = 4.0 * bump.max(0.01) / 255.0 * density / (face.uv[1].abs().max(face.uv[3].abs()) * size).max(1e-3);
        let grain = relief.levels.get(place.level);
        let grain_size = GRAIN >> place.level;
        let (steep, shade) = (relief.steep / (1u32 << place.level) as f32, relief.tint);
        // 使う行の、page の画素 i に当たる所から
        let grain_at = |page: usize, i: usize| (page * PAGE + i + GRAIN - 2) & (grain_size - 1);
        let grain_row = |y: usize| grain.map(|level| &level[grain_at(place.row, y) * (grain_size + WIDE) + grain_at(place.column, 0)..][..WIDE]);
        let grain_read = |row: &[i16], x: usize| unsafe {
            let v = L::load8(row[x..][..4].as_ptr().cast());
            L::small(L::sar32::<16>(L::low16(v, v)))
        };

        // 模様の行 y（ページの外の 1 行が 0）の色と高さを用意する
        let mut prepare = |y: usize, tint: &mut [i16; WIDE * 4], high: &mut Wide| {
            let (at, part) = along(face.uv[2], face.uv[3], place.row, y);
            let mut pick = |want: i32, other: i32, held: &mut [i32; 2]| -> usize {
                if let Some(found) = held.iter().position(|held| *held == want) {
                    return found;
                }
                let slot = (held[0] == other) as usize;
                held[slot] = want;
                let texels = match detail {
                    Some(detail) => {
                        detail.row::<L>(&full.texels, full.size, want as usize & mask, first as usize & mask, reach, &mut fresh);
                        &fresh[..]
                    }
                    None => &texture.texels[(want as usize & mask) * side..][..side],
                };
                for x in (0..width + 2).step_by(4) {
                    let four = &columns[x..][..4];
                    let texel = |i: u16| texels[i as usize] as i32;
                    let a = L::set32([texel(four[0].0), texel(four[1].0), texel(four[2].0), texel(four[3].0)]);
                    let b = L::set32([texel(four[0].1), texel(four[1].1), texel(four[2].1), texel(four[3].1)]);
                    let parts = L::set32([four[0].2 as i32, four[1].2 as i32, four[2].2 as i32, four[3].2 as i32]);
                    let parts = L::or(parts, L::shl32::<16>(parts));
                    let mix = |a: L::V, b: L::V, part: L::V| {
                        let a = L::shl16::<7>(a);
                        L::add16(a, L::mulr16(L::sub16(L::shl16::<7>(b), a), part))
                    };
                    let to = line[slot][x * 4..][..16].as_mut_ptr().cast::<u8>();
                    unsafe {
                        L::store(to, mix(L::low8(a, L::zero()), L::low8(b, L::zero()), L::low32s(parts, parts)));
                        L::store(to.add(16), mix(L::up8(a, L::zero()), L::up8(b, L::zero()), L::up32s(parts, parts)));
                    }
                }
                slot
            };
            let (above, below) = (pick(at, at + 1, &mut held), pick(at + 1, at, &mut held));
            let part = L::all16(part);
            let grain = grain_row(y);
            for x in (0..width + 2).step_by(4) {
                let mut both = |i: usize| unsafe {
                    let (a, b) = (L::load(line[above][x * 4 + i..][..8].as_ptr().cast()), L::load(line[below][x * 4 + i..][..8].as_ptr().cast()));
                    let v = L::add16(a, L::mulr16(L::sub16(b, a), part));
                    L::store(tint[x * 4 + i..][..8].as_mut_ptr().cast(), v);
                    L::shr32::<16>(v)
                };
                // 4 つ目の値が高さ
                let (a, b) = (both(0), both(8));
                let mut v = L::mulf(L::small(L::up32s(L::low32s(a, b), L::up32s(a, b))), all(rise / 128.0));
                if let Some(grain) = grain {
                    v = L::addf(v, L::mulf(grain_read(grain, x), all(steep / 1024.0)));
                }
                write(high, x, v);
            }
        };

        // 色は、光の 3 乗根と反射率の 3 乗根の積
        let bright = 1.0 / (128.0 * libm::cbrtf(MAX));
        let emit = [face.emit.x, face.emit.y, face.emit.z].map(|v| all(libm::cbrtf(v) * bright));
        let ways = [BASIS[0].x, BASIS[1].x, BASIS[1].y, BASIS[0].z].map(all);
        let gloss = if glowing { 0.0 } else { full.skin.mirror() * 255.0 };
        // つやは、模様の低い所（目地や傷）ほど弱い
        let (matte, polish) = (all(gloss * (1.0 - mean / 160.0)), all(gloss / (160.0 * 128.0)));
        let mut seed = (place.level as u32 + 1).wrapping_mul(0x9E37_79B1) ^ (place.column as u32).wrapping_mul(0x85EB_CA6B) ^ (place.row as u32).wrapping_mul(0xC2B2_AE35) ^ (face.light as u32) << 8 | 1;
        let mut pixels: Vec<u32> = Vec::with_capacity(width * height + 4);
        prepare(0, &mut tint[1], &mut high[0]);
        prepare(1, &mut tint[1], &mut high[1]);
        for y in 0..height {
            prepare(y + 2, &mut tint[y % 2], &mut high[(y + 2) % 3]);
            let tint = &tint[(y + 1) % 2];
            let (above, here, below) = (&high[y % 3], &high[(y + 1) % 3], &high[(y + 2) % 3]);
            let grain = grain_row(y + 1);
            let (k, part) = spot(y);
            if k > row && !glowing {
                row = k;
                for (base, step) in base.iter_mut().zip(step.iter()) {
                    (0..width).step_by(4).for_each(|x| write(base, x, L::addf(read(base, x), read(step, x))));
                }
                spread(k + 1, step, Some(base));
            }
            let part = all(part);
            random(&mut seed);
            let noise = &painter.noise[seed as usize >> 8 & (NOISE - 1)..][..WIDE];
            for x in (0..width).step_by(4) {
                // 模様の色を、色ごとに 4 つずつ並べる
                let colors = |i: usize| unsafe { L::load(tint[(x + 1) * 4 + i..][..8].as_ptr().cast()) };
                let (a, b) = (colors(0), colors(8));
                let (a, b) = (L::low16(a, b), L::up16(a, b));
                let (bg, rh) = (L::low16(a, b), L::up16(a, b));
                let zero = L::zero();
                let wide = |v: L::V| L::small(v);
                let (blue, green, red, rise) = (wide(L::low16(bg, zero)), wide(L::up16(bg, zero)), wide(L::low16(rh, zero)), wide(L::up16(rh, zero)));
                let light = if glowing {
                    emit
                } else {
                    let slope = |a: &Wide, i: usize, b: &Wide, k: usize| L::subf(read(a, i), read(b, k));
                    let (s, t) = (slope(here, x, here, x + 2), slope(above, x + 1, below, x + 1));
                    let long = L::addf(L::addf(all(1.0), L::mulf(s, s)), L::mulf(t, t));
                    let mut weight = L::divf(all(1.0), long);
                    if let Some(grain) = grain {
                        weight = L::mulf(weight, L::addf(all(1.0), L::mulf(grain_read(grain, x + 1), all(shade / 1024.0))));
                    }
                    // 3 方向それぞれに向いている割合
                    let (first, other, side) = (L::addf(L::mulf(s, ways[0]), ways[3]), L::addf(L::mulf(s, ways[1]), ways[3]), L::mulf(t, ways[2]));
                    let faces = [first, L::addf(other, side), L::subf(other, side)].map(|v| {
                        let v = L::maxf(v, zero);
                        L::mulf(L::mulf(v, v), weight)
                    });
                    core::array::from_fn(|c| {
                        let lit = |way: usize| {
                            let i = way * 3 + c;
                            L::mulf(L::addf(read(&base[i], x), L::mulf(read(&step[i], x), part)), faces[way])
                        };
                        L::mulf(cbrt::<L>(L::addf(L::addf(lit(0), lit(1)), lit(2))), all(bright))
                    })
                };
                let noise = unsafe { L::load(noise[x..][..4].as_ptr().cast()) };
                let whole = |color: L::V, light: L::V| L::whole(L::addf(L::mulf(color, light), noise));
                let alpha = if gloss > 0.0 { L::whole(L::addf(matte, L::mulf(rise, polish))) } else { zero };
                // 青 4 つ、赤 4 つ、緑 4 つ、つや 4 つから、画素ごとに並べ直す
                let v = L::pack16(L::pack32(whole(blue, light[2]), whole(red, light[0])), L::pack32(whole(green, light[1]), alpha));
                let v = L::low8(v, L::up64(v, v));
                let v = L::low16(v, L::up64(v, v));
                // 右の端からはみ出した分は、次の行が上書きする
                unsafe { L::store(pixels.as_mut_ptr().add(y * width + x).cast(), v) };
            }
        }
        unsafe { pixels.set_len(width * height) };
        painter.shelf.put(bench);
        Level { width, height, pixels }
    }
}

// 0〜1 の乱数
fn random(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as f32 / 16777216.0
}

impl Relief {
    fn new(grain: (Grain, bool)) -> Relief {
        // 傾きの大きさと、明るさに出る割合
        let (slope, tint) = match grain.0 {
            Grain::None => return Relief { grain, steep: 0.0, tint: 0.0, levels: Vec::new() },
            Grain::Stone => (0.16, 0.07),
            Grain::Metal => (0.07, 0.05),
            Grain::Wood => (0.11, 0.09),
            Grain::Cloth => (0.20, 0.10),
            Grain::Soil => (0.26, 0.10),
        };
        let at = |x: usize, y: usize| (y % GRAIN) * GRAIN + x % GRAIN;
        let mut heights = vec![0.0f32; GRAIN * GRAIN];
        // 横 1 / across、縦 1 / down の細かさの、なめらかな乱数を足す。端はつながる
        let mut seed = 0x51ED_270Bu32;
        let mut cloud = |across: usize, down: usize, power: f32| {
            let (columns, rows) = (GRAIN / across, GRAIN / down);
            let dots: Vec<f32> = (0..columns * rows).map(|_| random(&mut seed) * 2.0 - 1.0).collect();
            for y in 0..GRAIN {
                for x in 0..GRAIN {
                    let ease = |v: usize, step: usize| {
                        let t = (v % step) as f32 / step as f32;
                        t * t * (3.0 - 2.0 * t)
                    };
                    let (u, v) = (ease(x, across), ease(y, down));
                    let dot = |i: usize, k: usize| dots[(y / down + k) % rows * columns + (x / across + i) % columns];
                    let (top, bottom) = (dot(0, 0) + (dot(1, 0) - dot(0, 0)) * u, dot(0, 1) + (dot(1, 1) - dot(0, 1)) * u);
                    heights[y * GRAIN + x] += (top + (bottom - top) * v) * power;
                }
            }
        };
        match grain.0 {
            Grain::Stone => [(1, 0.35), (2, 0.5), (4, 0.6), (8, 0.5), (32, 0.6)].into_iter().for_each(|(size, power)| cloud(size, size, power)),
            Grain::Metal => [(1, 1, 0.3), (2, 2, 0.2), (32, 1, 0.45), (1, 16, 0.2), (64, 2, 0.4), (32, 32, 0.4)].into_iter().for_each(|(across, down, power)| cloud(across, down, power)),
            Grain::Wood => [(8, 1, 0.5), (32, 1, 0.6), (64, 2, 0.8), (128, 4, 0.8), (1, 1, 0.12)].into_iter().for_each(|(across, down, power)| cloud(across, down, power)),
            Grain::Cloth => [(1, 1, 0.25), (4, 1, 0.3), (1, 4, 0.3), (16, 16, 0.3)].into_iter().for_each(|(across, down, power)| cloud(across, down, power)),
            _ => [(1, 0.25), (2, 0.5), (4, 0.9), (8, 1.3), (16, 1.5), (64, 1.0)].into_iter().for_each(|(size, power)| cloud(size, size, power)),
        }
        let mut seed = 0x2F6E_2B1Du32;
        match grain.0 {
            // 織り目
            Grain::Cloth => heights.iter_mut().enumerate().for_each(|(i, v)| {
                let (x, y) = (i % GRAIN, i / GRAIN);
                *v += if (x / 2 + y / 2) % 2 == 0 { [0.6, 0.9][x % 2] } else { [0.5, -0.4][y % 2] };
            }),
            // ところどころの、小さなくぼみ
            Grain::Stone | Grain::Soil => for _ in 0..240 {
                let (cx, cy, reach) = ((random(&mut seed) * GRAIN as f32) as usize, (random(&mut seed) * GRAIN as f32) as usize, 1.2 + random(&mut seed) * 2.4);
                for dy in 0..9 {
                    for dx in 0..9 {
                        let far = libm::sqrtf((dx as f32 - 4.0) * (dx as f32 - 4.0) + (dy as f32 - 4.0) * (dy as f32 - 4.0)) / reach;
                        heights[at(cx + dx, cy + dy)] -= (1.0 - far * far).max(0.0) * 1.6;
                    }
                }
            },
            _ => {}
        }
        if grain.1 {
            heights = (0..GRAIN * GRAIN).map(|i| heights[at(i / GRAIN, i % GRAIN)]).collect();
        }
        // 平均 0、散らばり 1 にそろえる
        let count = (GRAIN * GRAIN) as f32;
        let mean = heights.iter().sum::<f32>() / count;
        let spread = libm::sqrtf(heights.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / count).max(1e-6);
        heights.iter_mut().for_each(|v| *v = (*v - mean) / spread);
        let steps: f32 = (0..GRAIN * GRAIN).map(|i| {
            let step = heights[at(i % GRAIN + 2, i / GRAIN)] - heights[i];
            step * step
        }).sum();
        let mut levels = Vec::new();
        let mut size = GRAIN;
        while size >= GRAIN / 4 {
            levels.push((0..size).flat_map(|y| (0..size + WIDE).map(move |x| (x, y))).map(|(x, y)| (heights[y * size + x % size] * 1024.0).clamp(-32767.0, 32767.0) as i16).collect());
            let half = size / 2;
            heights = (0..half * half).map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                (heights[y * size + x] + heights[y * size + x + 1] + heights[(y + 1) * size + x] + heights[(y + 1) * size + x + 1]) * 0.25
            }).collect();
            size = half;
        }
        Relief { grain, steep: slope / libm::sqrtf(steps / count).max(1e-6), tint, levels }
    }
}

// GPU に渡す、細かい凹凸の模様
#[cfg(feature = "overlay")]
pub struct Skins {
    pub looks: Vec<(usize, f32)>, // 模様ごとの、grains の番号と、高さの平均
    pub grains: Vec<Vec<Vec<[f32; 3]>>>, // 段ごと（GRAIN 四方から、縦横半分ずつ）の点ごとの、横と縦の傾きと、明るさに出る割合。段がなければ平ら
}

#[cfg(feature = "overlay")]
impl Skins {
    pub fn new(scene: &Scene) -> Skins {
        let (looks, reliefs) = looks(scene);
        let grains = reliefs.iter().map(|relief| relief.levels.iter().enumerate().map(|(level, heights)| {
            let (size, unit) = (GRAIN >> level, 1.0 / 1024.0);
            let at = |x: usize, y: usize| heights[y % size * (size + WIDE) + x % size] as f32 * unit;
            // Weave と同じく、画素 2 つ分の差を傾きにする
            let steep = relief.steep / (1u32 << level) as f32;
            (0..size * size).map(|i| {
                let (x, y) = (i % size + size, i / size + size);
                [(at(x - 1, y) - at(x + 1, y)) * steep, (at(x, y - 1) - at(x, y + 1)) * steep, at(x, y) * relief.tint]
            }).collect()
        }).collect()).collect();
        Skins { looks, grains }
    }
}

// 弾痕。位置と大きさは面の上の m
#[derive(Clone, Copy)]
pub struct Mark {
    pub s: f32,
    pub t: f32,
    pub size: f32,
    pub turn: f32,
}

impl Mark {
    // ページの絵に重ねる
    pub fn stamp(&self, image: &mut Level, place: Place) {
        let density = DENSITY / (1u32 << place.level) as f32;
        let (cx, cy) = (self.s * density - (place.column * PAGE) as f32 + 0.5, self.t * density - (place.row * PAGE) as f32 + 0.5);
        let size = (self.size * density).max(0.35);
        // 1 画素より小さくなる段では、その分薄くする
        let cover = (self.size * density / size).min(1.0);
        let reach = size * 2.2 + 1.0;
        let range = |center: f32, length: usize| libm::ceilf((center - reach).max(0.0)) as usize..((center + reach).max(0.0) as usize + 1).min(length);
        for y in range(cy, image.height) {
            for x in range(cx, image.width) {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let angle = libm::atan2f(dy, dx) + self.turn;
                let edge = 1.0 + libm::sinf(angle * 3.0) * 0.14 + libm::sinf(angle * 7.0 + self.turn * 5.0) * 0.13;
                let far = libm::sqrtf(dx * dx + dy * dy) / (size * edge);
                let soft = 0.5 / size; // 1 画素でぼかす
                let step = |at: f32| ((at - far) / soft + 0.5).clamp(0.0, 1.0);
                let (hole, chip, dirt) = (step(0.48), step(1.0), (1.0 - far / 2.2).clamp(0.0, 1.0));
                // 欠けた所は、光の当たる下側を明るくする
                let rim = 1.08 + dy / (size * edge) * 0.24;
                let shade = 1.0 - dirt * 0.07;
                let shade = shade + (rim - shade) * chip;
                let shade = shade + (0.26 - shade) * hole;
                let k = ((1.0 + (shade - 1.0) * cover) * 256.0) as u32;
                // つやも、欠けた所ほど失う
                let gloss = ((1.0 - dirt * cover) * 256.0) as u32;
                let p = &mut image.pixels[y * image.width + x];
                let channel = |shift: u32, k: u32| ((*p >> shift & 255) * k >> 8).min(255) << shift;
                *p = channel(24, gloss) | channel(16, k) | channel(8, k) | channel(0, k);
            }
        }
    }
}

// 模様を半分ずつ縮めたもの
fn shrink(texture: &Texture) -> Vec<Texture> {
    let mut levels: Vec<Texture> = Vec::new();
    while let Some(next) = levels.last().unwrap_or(texture).half() {
        levels.push(next);
    }
    levels
}
