// 面の絵（模様 × 焼いた光 × 凹凸の陰影）を、PAGE 画素四方のページに分けて作る
use crate::baked::{self, CELLS, Dot, Kept};
use crate::detail::SPAN;
use crate::lanes::{Aligned, Job, Lanes};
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
const WIDE: usize = PAGE + 12; // 作業用の行の長さ。ページの余分と、高さの差を求めるための余分を含む
const DOTS: usize = PAGE / 2 + 6; // 1 行に使う光の点の数の上限
const LEAD: usize = 3; // 高さと模様の行は、画素 i を i + LEAD 番に置く。画素 1 から 4 つずつ読む所が、16 の倍数の場所になる
pub const GRAIN: usize = 256; // 細かい凹凸の模様の一辺（1m 分）
const NOISE: usize = 512; // ばらつきの行の長さ

// 一番細かいページの 1 画素に、uv（Face::uv）で張った、横と縦が size 画素の模様が、何画素入るか。横と縦の多い方
pub fn fineness(uv: &[f32; 4], size: (usize, usize)) -> f32 {
    texels(uv, size) / DENSITY
}

// uv で張った模様の、1m あたりの画素の数。横と縦の多い方
#[inline(always)]
pub fn texels(uv: &[f32; 4], (wide, tall): (usize, usize)) -> f32 {
    (uv[1].abs() * wide as f32).max(uv[3].abs() * tall as f32)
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
    noise: Aligned, // 8 ビットに丸めるときの段差を散らす乱数（0〜63）。1 画素に 16 ビットずつ、青、緑、赤、0
    shelf: Shelf<Bench>,
}

// 模様ごとの、それに合う細かい凹凸の番号と、高さの平均。凹凸は、使うものだけを作る
fn looks(scene: &Scene) -> (Vec<(usize, f32)>, Vec<Relief>) {
    let mut reliefs: Vec<Relief> = Vec::new();
    let looks = scene.textures.iter().map(|texture| {
        // 模様の変わり方が激しい向き。木目などは、それと直角に走っている
        let (Texture { wide, tall, .. }, mut sum, mut across, mut down) = (texture, 0, 0, 0);
        let high = |x: usize, y: usize| (texture.texels[y % tall * wide + x % wide] >> 24) as i32;
        for y in 0..*tall {
            for x in 0..*wide {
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
        (found, sum as f32 / (wide * tall) as f32)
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
        let mut painter = Painter { small: scene.textures.iter().map(shrink).collect(), looks: Vec::new(), reliefs: Vec::new(), noise: Aligned::default(), shelf: Shelf::default() };
        let mut seed = 0x9E37_79B1u32;
        painter.noise.resize((NOISE + WIDE) * 2);
        for i in 0..NOISE + WIDE {
            let value = if i < NOISE { (random(&mut seed) * 64.0) as u32 } else { painter.noise[(i - NOISE) * 2 + 1] };
            painter.noise[i * 2..][..2].copy_from_slice(&[value << 16 | value, value]);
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

// 作業用の場所。どの値も、書いてから読む。どの行も 16 の倍数の場所から始め、4 画素ずつ読み書きする。
// Core 2 は、それ以外の場所をまとめて読み書きする命令が何倍も遅い
#[repr(C, align(16))]
struct Bench {
    now: [Wide; 9],   // 今の行の光。3 方向 × RGB
    step: [Wide; 9],  // 1 行ごとの変わり方
    high: [Wide; 4],  // 高さ。4 行分を使い回す
    tint: [[i16; WIDE * 4]; 4], // 模様の色と高さ（128 倍）
    line: [[i16; WIDE * 4]; 2], // 横にだけ合わせた、模様の行
    parts: [i16; WIDE * 4],     // 横に合わせるときの、右の点の割合（32768 倍）。1 画素に 4 つずつ
    dots: [Dot; DOTS],  // 光の点の 1 行
    nears: [Dot; DOTS], // 点のすぐ右の画素の光と、そこから右の点までの、1 画素ごとの変わり方
    rises: [Dot; DOTS],
    kept: Kept,
    waste: [u32; WIDE], // 要らない行の書き先
}

// Safety: 中身は数だけ
unsafe impl Blank for Bench {}

// SIMD の命令は、run の中に全部が展開されて初めて使える。同じ閉包を 2 か所から呼ぶと、コンパイラが別の関数に分けて
// 遅い書き方に戻してしまうので、行ごとの計算は 1 つの繰り返しの中に 1 回ずつ書く
impl Job for Weave<'_> {
    type Out = Level;
    #[inline(always)]
    fn run<L: Lanes>(self) -> Level {
        let Weave { painter, scene, face, place } = self;
        let (width, height) = (place.width + 2, place.height + 2);
        let density = DENSITY / (1u32 << place.level) as f32;
        let (all, zero) = (L::allf, L::zero());
        let mut bench = painter.shelf.take();
        let Bench { now, step, high, tint, line, parts, dots, nears, rises, kept, waste } = &mut *bench;

        // 光の点の間の画素数。粗い段では、点を間引く
        let ratio = (DENSITY as usize / CELLS >> place.level).max(2);
        let skip = (ratio * CELLS << place.level) / DENSITY as usize;
        let glowing = face.emit != Vec3::default();
        // 画素 i の左（上）にある光の点の番号。0 番の点は、ページの始まりの 1 つ手前で、画素 1 + k * ratio が、点 k + 1 のすぐ右
        let spot = |i: usize| (i + ratio - 1) / ratio;
        let count = spot(width - 1) + 2;
        assert!(count + 2 <= DOTS && width + 10 <= WIDE);
        let each = all(1.0 / ratio as f32);
        let mut lamps = 0; // 次に広げる、光の点の列

        // 画素より細かすぎない模様を選ぶ
        let (full, small) = (&scene.textures[face.texture], &painter.small[face.texture]);
        let fine = texels(&face.uv, (full.wide, full.tall)) / density * core::f32::consts::SQRT_2;
        let depth = (((fine.max(1.0).to_bits() >> 23) - 127) as usize).min(small.len());
        let texture = if depth == 0 { full } else { &small[depth - 1] };
        // 目の前の面なら、さらに 2 倍細かい段
        let detail = full.detail.as_ref().filter(|_| fine < 1.0);
        let (wide, tall, bump) = if detail.is_some() { (full.wide * 2, full.tall * 2, full.bump * 2.0) } else { (texture.wide, texture.tall, texture.bump) };
        let mask = wide - 1;
        // 画素 i（ページの余分の 1 画素のさらに外が 0）の、模様の上での左（上）の点の番号と、右（下）の点の割合（32768 倍）
        let along = |from: f32, scale: f32, size: usize, page: usize, i: f32| {
            let at = (from + ((page * PAGE) as f32 - 1.5 + i) / density * scale) * size as f32 - 0.5;
            let whole = libm::floorf(at);
            (whole as i32, ((at - whole) * 32767.0) as i16)
        };
        let column = |i: usize| along(face.uv[0], face.uv[1], wide, place.column, i as f32 - LEAD as f32);
        let across = (width + 2 + LEAD).next_multiple_of(4); // 模様の行の、使う画素の数
        // detail のある段は、使う所だけを 1 行ずつ戻す。その左端（偶数）と画素の数
        let ends = [0, across - 1].map(|i| column(i).0);
        let first = ends[0].min(ends[1]) & !1;
        let reach = (ends[0].max(ends[1]) + 2 - first) as usize;
        assert!(detail.is_none() || reach <= SPAN);
        let mut columns = [0u16; WIDE];
        for (i, (to, parts)) in columns.iter_mut().zip(parts.chunks_exact_mut(4)).enumerate().take(across) {
            let (at, part) = column(i);
            parts.fill(part);
            *to = if detail.is_some() { (at - first) as u16 } else { (at as usize & mask) as u16 };
        }
        // 4 画素ごとに、右の点が模様の反対の端に回る画素があるか
        let turns: [bool; WIDE / 4] = core::array::from_fn(|i| detail.is_none() && columns[i * 4..][..4].iter().any(|at| *at as usize == mask));
        let mut fresh = [0u32; SPAN];
        let mut held = [i32::MIN; 2]; // line に入っている、模様の行の番号

        // 模様の高さと、細かい凹凸を、傾きの単位にそろえる
        let (which, mean) = painter.looks[face.texture];
        let relief = &painter.reliefs[which];
        let rise = 4.0 * bump.max(0.01) / 255.0 * density / texels(&face.uv, (wide, tall)).max(1e-3);
        let grain = relief.levels.get(place.level);
        let grain_size = GRAIN >> place.level;
        let (steep, shade) = (relief.steep / (1u32 << place.level) as f32, relief.tint);
        // 使う行の、page の画素 i に当たる所から
        let grain_at = |page: usize, i: usize| (page * PAGE + i + GRAIN - 2) & (grain_size - 1);
        let grain_row = |y: usize| grain.map(|level| &level[grain_at(place.row, y) * (grain_size + WIDE) + grain_at(place.column, GRAIN - LEAD)..][..WIDE]);

        // 色は、光の 3 乗根と反射率の 3 乗根の積。光の 3 乗根は、MAX を 16384 とした 16 ビットの整数で掛け、答えは 64 倍になる
        let bright = 16384.0 / libm::cbrtf(MAX);
        let emit = [face.emit.x, face.emit.y, face.emit.z].map(|v| L::whole(all(libm::cbrtf(v) * bright)));
        let ways = [BASIS[0].x, BASIS[1].x, BASIS[1].y, BASIS[0].z].map(all);
        // つやは、模様の低い所（目地や傷）ほど弱い
        let gloss = if glowing { 0.0 } else { full.skin.mirror() * 255.0 };
        let polish = L::all32((gloss * 64.0 / 160.0 * 256.0) as i32);
        let matte = L::shl32::<16>(L::set32([0, (gloss * 64.0 * (1.0 - mean / 160.0)) as i32, 0, (gloss * 64.0 * (1.0 - mean / 160.0)) as i32]));
        let mut seed = (place.level as u32 + 1).wrapping_mul(0x9E37_79B1) ^ (place.column as u32).wrapping_mul(0x85EB_CA6B) ^ (place.row as u32).wrapping_mul(0xC2B2_AE35) ^ (face.light as u32) << 8 | 1;
        let mut pixels: Vec<u32> = Vec::with_capacity(width * height + 4);

        // 画素 1 から先は、2 行ずつ組にしても、光の点の間をまたがない。組にならない行では、2 行目を捨てる
        let (mut y, mut ready) = (0, 0);
        while y < height {
            let rows = if y == 0 || y + 1 == height { 1 } else { 2 };
            while ready < y + rows + 2 {
                let y = ready;
                // 模様の行 y の色と高さ。上下の点の行を、横に合わせてから混ぜる
                let (at, part) = along(face.uv[2], face.uv[3], tall, place.row, y as f32);
                let mut slots = [0; 2];
                for (slot, (want, other)) in slots.iter_mut().zip([(at, at + 1), (at + 1, at)]) {
                    if let Some(found) = held.iter().position(|held| *held == want) {
                        *slot = found;
                        continue;
                    }
                    *slot = (held[0] == other) as usize;
                    held[*slot] = want;
                    let texels = match detail {
                        Some(detail) => {
                            detail.row::<L>(&full.texels, (full.wide, full.tall), want as usize & (tall - 1), first as usize & mask, reach, &mut fresh);
                            &fresh[..]
                        }
                        None => &texture.texels[(want as usize & (tall - 1)) * wide..][..wide],
                    };
                    let line = &mut line[*slot];
                    for (half, (to, parts)) in line.chunks_exact_mut(8).zip(parts.chunks_exact(8)).enumerate().take(across / 2) {
                        // 左の点 2 つと、その右の点 2 つ
                        let [a, b] = [columns[half * 2] as usize, columns[half * 2 + 1] as usize];
                        let two = if turns[half / 2] {
                            L::set32([a, b, a + 1 & mask, b + 1 & mask].map(|at| texels[at] as i32))
                        } else {
                            unsafe { L::low32s(L::load8(texels[a..][..2].as_ptr().cast()), L::load8(texels[b..][..2].as_ptr().cast())) }
                        };
                        let (a, b) = (L::shl16::<7>(L::low8(two, zero)), L::shl16::<7>(L::up8(two, zero)));
                        unsafe { L::store_a(to.as_mut_ptr().cast(), L::add16(a, L::mulr16(L::sub16(b, a), L::load_a(parts.as_ptr().cast())))) };
                    }
                }
                let part = L::all16(part);
                let (above, below) = (&line[slots[0]], &line[slots[1]]);
                let bumps = grain_row(y);
                let (colors, highs) = (&mut tint[y % 4], &mut high[y % 4]);
                for x in (0..across).step_by(4) {
                    let pair: [L::V; 2] = core::array::from_fn(|half| unsafe {
                        let i = (x + half * 2) * 4;
                        let (a, b) = (L::load_a(above[i..][..8].as_ptr().cast()), L::load_a(below[i..][..8].as_ptr().cast()));
                        let v = L::add16(a, L::mulr16(L::sub16(b, a), part));
                        L::store_a(colors[i..][..8].as_mut_ptr().cast(), v);
                        L::shr32::<16>(v)
                    });
                    // 4 つ目の値が高さ
                    let mut v = L::mulf(L::small(L::up32s(L::low32s(pair[0], pair[1]), L::up32s(pair[0], pair[1]))), all(rise / 128.0));
                    if let Some(bumps) = bumps {
                        let bump = unsafe { L::load8(bumps[x..][..4].as_ptr().cast()) };
                        v = L::addf(v, L::mulf(L::small(L::sar32::<16>(L::low16(bump, bump))), all(steep / 1024.0)));
                    }
                    unsafe { L::store_a(highs[x..][..4].as_mut_ptr().cast(), v) };
                }
                ready += 1;
            }

            // 光の点の列を画素ごとの値に広げて、行 y の値 now と、1 行ごとに足す量 step を求める
            while lamps <= spot(y) + 1 && !glowing {
                let (left, row) = (place.column * PAGE / ratio * skip, (place.row * PAGE / ratio + lamps).saturating_sub(1) * skip);
                baked::row::<L>(scene, face, left, skip, row, kept, &mut dots[..count]);
                if let Some(glow) = &full.glow {
                    glow.add::<L>(face, left, skip, row, &mut dots[..count]);
                }
                // 前の now は、点の列 lamps - 1 から past 行だけ先の値。新しい now は、そこから ahead 行だけ先の値にする
                let (past, ahead) = match lamps {
                    0 => (0.0, ratio as f32),
                    1 => (0.0, ratio as f32 - 0.5),
                    2 => (1.5, 0.5), // 行 0 の組は、1 行余分に進んでいる
                    _ => (0.5, 0.5),
                };
                let (past, ahead, half) = (all(past), all(ahead), all(0.5));
                let started = L::all32(if lamps > 0 { -1 } else { 0 });
                for way in 0..3 {
                    let load = |dot: &Dot| unsafe { L::load_a(dot.0[way].as_ptr().cast()) };
                    let mut next = zero;
                    let mut left = load(&dots[0]);
                    for i in 0..count - 1 {
                        let right = load(&dots[i + 1]);
                        let rise = L::mulf(L::subf(right, left), each);
                        let short = L::mulf(rise, half);
                        if i == 0 {
                            next = L::subf(right, short);
                        }
                        unsafe {
                            L::store_a(nears[i].0[way].as_mut_ptr().cast(), L::addf(left, short));
                            L::store_a(rises[i].0[way].as_mut_ptr().cast(), rise);
                        }
                        left = right;
                    }
                    let mut rise = zero;
                    for x in (0..width).step_by(4) {
                        // 画素 x は 1 つ前の点の続きで、x + 1 から先が、点 cell のすぐ右から始まる
                        let (a, cell) = (next, 1 + x / ratio);
                        let (b, c, d);
                        if ratio > 2 {
                            if x % ratio == 0 {
                                (b, rise) = (load(&nears[cell]), load(&rises[cell]));
                            } else {
                                b = L::addf(a, rise);
                            }
                            c = L::addf(b, rise);
                            d = L::addf(c, rise);
                            next = L::addf(d, rise);
                        } else {
                            (b, d) = (load(&nears[cell]), load(&nears[cell + 1]));
                            c = L::addf(b, load(&rises[cell]));
                            next = L::addf(d, load(&rises[cell + 1]));
                        }
                        let (rg, more, blue, last) = (L::low32s(a, b), L::low32s(c, d), L::up32s(a, b), L::up32s(c, d));
                        for (i, v) in [L::low64(rg, more), L::up64(rg, more), L::low64(blue, last)].into_iter().enumerate() {
                            unsafe {
                                let now = now[way * 3 + i][x..][..4].as_mut_ptr().cast();
                                let step = step[way * 3 + i][x..][..4].as_mut_ptr().cast();
                                let from = L::and(started, L::subf(L::load_a(now), L::mulf(L::load_a(step), past)));
                                let each = L::mulf(L::subf(v, from), each);
                                L::store_a(step, each);
                                L::store_a(now, L::addf(from, L::mulf(each, ahead)));
                            }
                        }
                    }
                }
                lamps += 1;
            }

            // 2 行の組を塗る。右の端からはみ出した分は、次の組が上書きする
            let second = rows - 1;
            let (tints, highs) = ([&tint[(y + 1) % 4], &tint[(y + 1 + second) % 4]], [&high[y % 4], &high[(y + 1) % 4], &high[(y + 2) % 4], &high[(y + 2 + second) % 4]]);
            let (mut noises, mut bumps) = ([painter.noise.as_ptr(); 2], [grain_row(y + 1).unwrap_or(&[0; WIDE]); 2]);
            for row in 0..2 {
                random(&mut seed);
                noises[row] = painter.noise[(seed as usize >> 8 & (NOISE - 1)) / 4 * 8..][..WIDE * 2].as_ptr();
                bumps[row] = grain_row(y + 1 + row * second).unwrap_or(&[0; WIDE]);
            }
            let to = unsafe { [pixels.as_mut_ptr().add(y * width), if rows == 2 { pixels.as_mut_ptr().add((y + 1) * width) } else { waste.as_mut_ptr() }] };
            let read = |row: &Wide, x: usize| unsafe { L::load_a(row[x..][..4].as_ptr().cast()) };
            let mut start = zero;
            for x in (0..width).step_by(4) {
                let i = x + 1 + LEAD;
                let [red, green, blue] = if glowing {
                    emit.map(|v| [v; 2])
                } else {
                    let middle = [read(highs[1], i), read(highs[2], i)];
                    let mut slopes: [[L::V; 2]; 2] = core::array::from_fn(|row| {
                        let here = highs[1 + row];
                        let s = L::subf(L::slide(read(here, x), middle[row]), L::slip(middle[row], read(here, i + 4)));
                        [s, if row == 0 { L::subf(read(highs[0], i), middle[1]) } else { L::subf(middle[0], read(highs[3], i)) }]
                    });
                    if rows == 1 {
                        slopes[1] = slopes[0];
                    }
                    // 3 方向それぞれに向いている割合
                    let faces: [[L::V; 3]; 2] = core::array::from_fn(|row| {
                        let [s, t] = slopes[row];
                        let bump = unsafe { L::load8(bumps[row][i..][..4].as_ptr().cast()) };
                        let bump = L::addf(all(1.0), L::mulf(L::small(L::sar32::<16>(L::low16(bump, bump))), all(shade / 1024.0)));
                        let weight = L::mulf(bump, L::over(L::addf(L::addf(all(1.0), L::mulf(s, s)), L::mulf(t, t))));
                        let (first, other, side) = (L::addf(L::mulf(s, ways[0]), ways[3]), L::addf(L::mulf(s, ways[1]), ways[3]), L::mulf(t, ways[2]));
                        [first, L::addf(other, side), L::subf(other, side)].map(|v| {
                            let v = L::maxf(v, zero);
                            L::mulf(L::mulf(v, v), weight)
                        })
                    });
                    let sums: [[L::V; 2]; 3] = core::array::from_fn(|c| {
                        let [a, b, c]: [[L::V; 2]; 3] = core::array::from_fn(|way| unsafe {
                            let now = now[way * 3 + c][x..][..4].as_mut_ptr().cast();
                            let step = L::load_a(step[way * 3 + c][x..][..4].as_ptr().cast());
                            let light = L::load_a(now);
                            let next = L::addf(light, step);
                            L::store_a(now, L::addf(next, step));
                            [L::mulf(light, faces[0][way]), L::mulf(next, faces[1][way])]
                        });
                        [L::addf(L::addf(a[0], b[0]), c[0]), L::addf(L::addf(a[1], b[1]), c[1])]
                    });
                    sums.map(|pair| pair.map(|sum| L::whole(cbrt::<L>(sum, bright))))
                };
                for row in 0..2 {
                    // 画素ごとに、青、緑、赤、つやの順に並べて掛ける
                    let (br, gp) = (L::pack32(blue[row], red[row]), L::pack32(green[row], polish));
                    let (bg, rp) = (L::low16(br, gp), L::up16(br, gp));
                    let [a, b] = [(L::low32s(bg, rp), 0), (L::up32s(bg, rp), 8)].map(|(light, half)| unsafe {
                        let color = L::mulr16(light, L::load_a(tints[row][i * 4 + half..][..8].as_ptr().cast()));
                        L::sar16::<6>(L::add16(L::add16(color, L::load_a(noises[row].add(x * 2 + half / 2).cast())), matte))
                    });
                    let color = L::pack16(a, b);
                    if x == 0 {
                        start = color;
                    }
                    unsafe { L::store(to[row].add(x).cast(), color) };
                }
            }
            // 1 行目のはみ出した分は、2 行目の左の端を壊している
            unsafe { L::store(to[1].cast(), start) };
            y += rows;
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
        // 遠くの粗い段まで作っておかないと、凹凸が急に消える境目が見える
        let mut levels = Vec::new();
        let mut size = GRAIN;
        while size >= GRAIN / 16 {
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
