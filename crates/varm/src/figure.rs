// 動く物の形（model::Mesh）を塗る。頂点を 4 つずつ画面に写して光を当て、三角形を 4 画素ずつ塗り、最後に輪郭をなめらかにする
use crate::air::code;
use crate::cast::{ACCENT, ROSE, SHINE, SKIN};
use crate::lanes::{Job, Lanes};
use crate::light::{MAX, cbrt};
use crate::math::{Camera, Vec3, v3};
use crate::model::{Atlas, Bone, EDGE, Four, Glow, Mesh, UNIT};
use crate::render::Renderer;
use crate::sight::{DEPTH, NEAR, TILE};
use crate::simd::soon;
use crate::work::{BAND, Workers};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::mem::MaybeUninit;

// 画面に写した頂点
#[derive(Clone, Copy, Default)]
#[repr(C, align(16))]
struct Dot {
    x: i32, // 1/16 画素
    y: i32,
    w: f32, // 1/z の DEPTH 倍。目の近くか後ろなら 0
    piece: u32, // Batch::pieces の番号
    color: [i16; 4], // 青、緑、赤の光（1/128 刻み）と、塗ると Piece::code になる値
    uv: [i16; 4],    // 模様の上の位置（1/16 画素）
}

// 一度に写す形
struct Piece {
    atlas: Option<(Arc<Atlas>, usize)>, // 模様と、正面から見た面に使う段
    line: f32, // 輪郭の線の濃さ
    code: u32, // 画素の上の 8 ビットに入れる、奥行きの番号（air::code）
}

// 塗る三角形。上の行から順に、下の 20 ビットが頂点の番号で、残りのビットは
//   どう塗るか（FLAT、SHRINK）と、掛かる行の数（ROWS から 6 ビット。HUGE を越える大きい物は 0）、横に掛かる 4 画素の組が 2 つか（PAIR）
//   掛かる最初の行
//   掛かる最初の 4 画素の組
//   頂点の中で一番手前の w（ビットのまま）
type Face = [u32; 4];

const HIGH: u32 = 20;
const INDEX: u32 = (1 << HIGH) - 1;
const FLAT: u32 = 1 << 31; // 三角形の全部を、最初の頂点の色で塗る
const SHRINK: u32 = 29; // このビットからの 2 ビットは、模様の段を Piece より何段粗くするか
const ROWS: u32 = HIGH;
const PAIR: u32 = ROWS + 6;
const HUGE: i32 = 12; // これより多い行に掛かる三角形は、隠れているかを先に調べない。たいてい見えていて、調べる分だけ遅くなる
const QUEUE: usize = 32; // 先に調べて、模様を読み始めておく三角形の数
const TALL: usize = BAND * 8; // 三角形を分ける帯の行の数。境目をまたぐ小さな三角形を、2 回塗らないように広くする
const LONGEST: i32 = 1400 * 16; // これより長い三角形は、桁があふれるので塗らない
const LINE: f32 = 0.2; // 輪郭の線を、面の色からどれだけ暗くするか。強いと、元の絵より漫画のように見える
pub const CALM: f32 = 0.975; // 形の色に掛ける割合。背景から白く浮いて見えないように、少し抑える
const STEPS: usize = 512; // 三角形を手前から並べるときの、奥行きの分け方の数。距離が 2 倍になるまでを 128 に分ける

// 塗る前の三角形
#[derive(Default)]
pub(crate) struct Batch {
    dots: Vec<Dot>,
    pieces: Vec<Piece>,
    bands: Vec<Vec<Face>>, // TALL 行ごとの、掛かっている三角形
    lines: Vec<Vec<[u32; 3]>>, // TALL 行ごとの、輪郭になる辺と、その面の残りの頂点
    front: Vec<bool>, // 今の形の面が、表を向いているか
    moved: Vec<[[f32; 4]; 3]>, // 動かした頂点
    spare: Vec<Face>, // 並べ直すときに使う
}

impl Batch {
    // 三角形を、手前から奥へ並べ直す。隠れる画素の模様を読まずに済む
    fn sort(&mut self) {
        let Batch { bands, spare, .. } = self;
        for faces in bands.iter_mut().filter(|faces| faces.len() > 1) {
            let depth = |face: &Face| face[3] >> 16;
            let near = faces.iter().map(depth).max().unwrap_or(0);
            let step = |face: &Face| ((near - depth(face)) as usize).min(STEPS - 1);
            let mut places = [0u32; STEPS];
            faces.iter().for_each(|face| places[step(face)] += 1);
            let mut sum = 0;
            for place in &mut places {
                (*place, sum) = (sum, sum + *place);
            }
            spare.clear();
            spare.resize(faces.len(), [0; 4]);
            for face in faces.iter() {
                let place = &mut places[step(face)];
                spare[*place as usize] = *face;
                *place += 1;
            }
            core::mem::swap(faces, spare);
        }
    }
}

impl Batch {
    // 三角形が使う模様を、先に読み始める
    #[inline(always)]
    fn fetch(&self, face: &Face) {
        let dots = [0, 1, 2].map(|i| &self.dots[(face[i] & INDEX) as usize]);
        let Sheet { texels, wide, shrink, .. } = self.pieces[dots[0].piece as usize].sheet(face[0] >> SHRINK & 3);
        for dot in dots {
            let at = |k: usize| (dot.uv[k] >> shrink >> 4) as isize;
            soon(texels.as_ptr().wrapping_offset(at(1) * wide as isize + at(0)));
        }
    }
}

// 中心が v（1/16 画素）以降にある最初の画素
fn first(v: i32) -> i32 {
    (v + 7) >> 4
}

impl Renderer {
    // 長さ size の物が、p の所で何画素になるか。見えない所なら None
    pub fn size_at(&self, camera: &Camera, p: Vec3, size: f32) -> Option<f32> {
        let z = (p - camera.eye).dot(camera.forward);
        let side = libm::fabsf((p - camera.eye).dot(camera.right));
        let reach = self.pitch() * self.width as f32 * 0.5;
        (z > -size && side < z.max(0.0) * reach + size * 1.5).then(|| size / (z.max(NEAR) * self.pitch()))
    }

    // 形に貼る絵が、使えるか。使うときに読む絵なら、読み始める
    pub fn fine(&mut self, mesh: &Mesh) -> bool {
        mesh.atlas.as_ref().is_none_or(|atlas| !atlas.levels.is_empty() || self.closeups.get(atlas).is_some())
    }

    // 形を、塗る物の列に足す。塗るのは meshes
    pub fn mesh(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow) {
        self.bent(camera, mesh, bone, colors, glow, None);
    }

    // shape があれば、頂点を形の座標で動かしてから足す。動かす距離は slack m まで
    pub fn bent(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow, shape: Option<(&dyn Fn(Vec3) -> Vec3, f32)>) {
        let reach = mesh.reach + shape.map_or(0.0, |(_, slack)| slack);
        let scale = 1.0 / self.pitch();
        let (cx, cy) = (self.width as f32 * 0.5, self.height as f32 * 0.5);
        let right = bone.right * if bone.mirror { -1.0 } else { 1.0 };
        // 床に映る側では、左右が逆に写る
        let flip = bone.mirror != camera.flipped();
        // 形の座標から、目から見た座標へ一度に移す
        let seen = |v: Vec3| v3(v.dot(camera.right), v.dot(camera.up), v.dot(camera.forward));
        let (base, axes) = (seen(bone.at - camera.eye), [right, bone.up, bone.forward].map(seen));
        // 形を包む球が画面の外なら、何もしない
        let middle = base + axes[0] * mesh.middle.x + axes[1] * mesh.middle.y + axes[2] * mesh.middle.z;
        let outside = |at: f32, slope: f32| middle.z * slope - libm::fabsf(at) < -reach * libm::sqrtf(1.0 + slope * slope);
        if mesh.faces.is_empty() || middle.z + reach < NEAR || outside(middle.x, cx / scale) || outside(middle.y, cy / scale) {
            return;
        }
        // マップの面に全部隠れている形も、何もしない
        let (center, box_reach) = (bone.at + right * mesh.middle.x + bone.up * mesh.middle.y + bone.forward * mesh.middle.z, v3(reach, reach, reach));
        if self.hidden(camera, center - box_reach, center + box_reach) {
            return;
        }

        // 使うときに読む絵が、まだ読めていなければ描けない。fine で確かめてから呼ぶ
        let atlas = match &mesh.atlas {
            Some(atlas) if atlas.levels.is_empty() => match self.closeups.get(atlas) {
                None => return,
                ready => ready,
            },
            atlas => atlas.clone(),
        };

        let (sight, Batch { dots, pieces, bands, lines, front, moved, .. }) = (&self.sight, &mut self.batch);
        let (piece, start) = (pieces.len() as u32, dots.len());
        if start + mesh.fours.len() * 4 > 1 << HIGH {
            return;
        }
        let size = scale / middle.z.max(NEAR); // 1m が画面で何画素になるか
        // 模様の段は、画面の 1 画素に合う細かさのもの
        let atlas = atlas.map(|atlas| {
            let fine = (1.0 / (size * mesh.texel).max(1e-6)) * core::f32::consts::SQRT_2;
            let level = (fine.max(1.0).to_bits() >> 23) as usize - 127;
            let level = level.min(atlas.levels.len() - 1);
            (atlas, level)
        });
        let wide = atlas.as_ref().map_or((0.0, 0.0), |(atlas, level)| ((atlas.width >> level) as f32, (atlas.height >> level) as f32));
        let painted = atlas.is_some();
        // 遠くの物に線を引くと汚れて見えるので、近いほど濃くする
        let code = code(middle.z.max(0.0));
        pieces.push(Piece { atlas, line: ((size - 60.0) / 240.0).clamp(0.0, 1.0) * LINE, code });
        if let Some((shape, _)) = shape {
            moved.clear();
            moved.extend(mesh.fours.iter().map(|Four { at: [x, y, z], .. }| {
                let four: [Vec3; 4] = core::array::from_fn(|i| shape(v3(x[i] as f32, y[i] as f32, z[i] as f32) * UNIT));
                [four.map(|p| p.x), four.map(|p| p.y), four.map(|p| p.z)]
            }));
        }
        // 向きは、形の座標で計る
        let turn = |v: Vec3| v3(right.dot(v), bone.up.dot(v), bone.forward.dot(v)) * (1.0 / 127.0);
        let mut paints = [[0.0; 4]; 32];
        for (stuff, paint) in paints.iter_mut().enumerate().take(SHINE.len()) {
            // 模様のある形では、色は模様が持つ。人物の色を付ける所だけは、模様に掛ける
            let color = if painted && stuff != ACCENT as usize { v3(1.0, 1.0, 1.0) } else { colors[stuff] };
            *paint = [color.x, color.y, color.z, SHINE[stuff]];
        }
        dots.reserve(mesh.fours.len() * 4);
        self.cpu.run(Throw {
            fours: &mesh.fours,
            moved: shape.map(|_| &moved[..]),
            base,
            axes,
            center: (cx * 16.0, cy * 16.0),
            spread: scale * 16.0,
            // 強い光と目の間の向き。つやは、ここを向いた所に出る
            ways: [v3(0.0, 1.0, 0.0), glow.dir, camera.forward, (glow.dir - camera.forward).unit()].map(turn),
            soft: glow.soft,
            hard: glow.hard,
            paints: &paints,
            wide,
            piece,
            code: code >> 24,
            dots: &mut dots.spare_capacity_mut()[..mesh.fours.len() * 4],
        });
        // Safety: Throw が、渡した所を全部書いた
        unsafe { dots.set_len(start + mesh.fours.len() * 4) };

        let count = self.height.div_ceil(TALL);
        bands.resize_with(count, Vec::new);
        lines.resize_with(count, Vec::new);
        let (width, height) = (self.width as i32, self.height as i32);
        let dots = &dots[start..];
        front.clear();
        for face in &mesh.faces {
            let (a, b, c) = (face[0] as usize, face[1] as usize, face[2] as usize);
            let (b, c) = if flip { (c, b) } else { (b, c) };
            let (p, q, r) = (&dots[a], &dots[b], &dots[c]);
            let (bx, by, cx, cy) = (q.x - p.x, q.y - p.y, r.x - p.x, r.y - p.y);
            let area = bx as i64 * cy as i64 - cx as i64 * by as i64;
            let seen = area > 0 && p.w != 0.0 && q.w != 0.0 && r.w != 0.0;
            front.push(seen);
            if !seen {
                continue;
            }
            // 画素の中心を 1 つも含まない三角形は、塗らない
            let (left, right) = (first(p.x.min(q.x).min(r.x)), first(p.x.max(q.x).max(r.x)));
            let (top, bottom) = (first(p.y.min(q.y).min(r.y)), first(p.y.max(q.y).max(r.y)));
            if left >= right || top >= bottom || right <= 0 || left >= width || bottom <= 0 || top >= height || bx.abs().max(by.abs()).max(cx.abs()).max(cy.abs()) > LONGEST {
                continue;
            }
            let (left, right, top, bottom) = (left.max(0) as usize, right.min(width) as usize, top.max(0) as usize, bottom.min(height) as usize);
            let near = p.w.max(q.w).max(r.w);
            // マップの裏に隠れる三角形は、足さない
            if right - left <= TILE && bottom - top <= TILE && sight.behind((left, right - 1), (top, bottom - 1), near * (1.001 / DEPTH)) {
                continue;
            }
            let [i, j, k] = [a, b, c].map(|i| (start + i) as u32);
            let [i, j, k] = if painted {
                // 斜めから見る面は、画素の間に入る点が多く、そのまま塗るとちらつく。その分だけ粗い段を使う
                let side = |dot: &Dot, k: usize| (dot.uv[k] - p.uv[k]) as i64;
                let texels = (side(q, 0) * side(r, 1) - side(r, 0) * side(q, 1)).abs();
                [i | ((texels > area * 3) as u32 + (texels > area * 12) as u32) << SHRINK, j, k]
            } else {
                // 材質の違う頂点が混ざる三角形は、色を混ぜずに境目をくっきり塗る。頬だけは肌の色へなだらかにぼかす
                let stuff = [a, b, c].map(|i| mesh.fours[i / 4].stuff[i % 4]);
                let mixed = (stuff[0] != stuff[1] || stuff[0] != stuff[2]) && !stuff.iter().all(|&s| s == SKIN || s == ROSE);
                if !mixed { [i, j, k] } else if stuff[1] == stuff[2] { [j | FLAT, k, i] } else { [i | FLAT, j, k] }
            };
            let (group, groups) = (left / 4, (right - 1) / 4 - left / 4);
            let rows = if groups < 2 && bottom - top <= HUGE as usize { (bottom - top) as u32 } else { 0 };
            let face = [i | rows << ROWS | (groups as u32 & 1) << PAIR, j | (top as u32) << HIGH, k | (group as u32) << HIGH, near.to_bits()];
            bands[top / TALL..=(bottom - 1) / TALL].iter_mut().for_each(|band| band.push(face));
        }
        if !self.sharp {
            return;
        }
        // 裏を向いた面との間の辺が、輪郭になる
        for ((face, sides), _) in mesh.faces.iter().zip(&mesh.sides).zip(front.iter()).filter(|(_, front)| **front) {
            for k in 0..3 {
                if sides[k] != EDGE && front[sides[k] as usize] {
                    continue;
                }
                let (a, b) = (face[k] as usize, face[(k + 1) % 3] as usize);
                let (p, q) = (&dots[a], &dots[b]);
                let (from, to) = ((p.y.min(q.y) >> 4) - 2, (p.y.max(q.y) >> 4) + 3);
                if to <= 0 || from >= height || p.x.max(q.x) < -32 || p.x.min(q.x) > width * 16 + 32 {
                    continue;
                }
                // 向こう側に面のない辺は、部品のつなぎ目かもしれないので、線は引かず色だけなじませる
                let (a, b) = if flip { (b, a) } else { (a, b) };
                let line = [(start + a) as u32 | if sides[k] == EDGE { FLAT } else { 0 }, (start + b) as u32, start as u32 + face[(k + 2) % 3] as u32];
                lines[from.max(0) as usize / TALL..=(to.min(height) - 1) as usize / TALL].iter_mut().for_each(|band| band.push(line));
            }
        }
    }

    // mesh で足した形を塗る。形がなくても、床に映る景色を足すので、1 枚に 1 度呼ぶ
    pub fn meshes(&mut self, camera: &Camera, workers: &impl Workers) {
        if self.mirror.ready {
            self.turn();
            self.fill(workers);
            self.turn();
            self.polish(camera, workers);
        }
        self.fill(workers);
    }

    fn fill(&mut self, workers: &impl Workers) {
        let (stride, width, height, cpu) = (self.stride(), self.width, self.height, self.cpu);
        for (band, _) in self.batch.bands.iter().enumerate().filter(|(_, faces)| !faces.is_empty()) {
            (band * TALL..((band + 1) * TALL).min(height)).for_each(|y| self.sight.sound(cpu, y));
        }
        self.batch.sort();
        let (batch, across) = (&self.batch, self.sight.across());
        let strips = self.pixels.chunks_mut(stride * TALL).zip(self.sight.depth.chunks_mut(across * TALL)).enumerate().take(batch.bands.len());
        workers.each(strips.filter(|(band, _)| !batch.bands[*band].is_empty()).collect(), |(band, (pixels, depth))| {
            let strip = Strip { batch, band, width, stride, across, rows: (height - band * TALL).min(TALL), pixels, depth };
            cpu.run(strip);
        });
        let Batch { dots, pieces, bands, lines, .. } = &mut self.batch;
        dots.clear();
        pieces.clear();
        bands.iter_mut().for_each(Vec::clear);
        lines.iter_mut().for_each(Vec::clear);
    }
}

// 頂点を画面に写して、光を当てる
struct Throw<'a> {
    fours: &'a [Four],
    moved: Option<&'a [[[f32; 4]; 3]]>, // あれば、Four::at の代わりに使う位置（m）
    base: Vec3,
    axes: [Vec3; 3],
    center: (f32, f32), // 画面の中心（1/16 画素）
    spread: f32,
    ways: [Vec3; 4], // 形の座標での、上、強い光、目の向き、つやの向き。Four::normal の尺度を直す分を掛けたもの
    soft: Vec3,
    hard: Vec3,
    paints: &'a [[f32; 4]; 32], // 材質ごとの反射率（赤、緑、青）と、つやの強さ
    wide: (f32, f32), // 模様の大きさ
    piece: u32,
    code: u32, // 奥行きの番号（0〜255）
    dots: &'a mut [MaybeUninit<Dot>],
}

impl Job for Throw<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Throw { fours, moved, base, axes, center, spread, ways, soft, hard, paints, wide, piece, code, dots } = self;
        assert!(dots.len() == fours.len() * 4 && moved.is_none_or(|moved| moved.len() >= fours.len()));
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        let unit = if moved.is_some() { 1.0 } else { UNIT };
        let columns = [|v: &Vec3| v.x, |v: &Vec3| v.y, |v: &Vec3| v.z].map(|pick| axes.each_ref().map(|axis| all(pick(axis) * unit)));
        let base = [base.x, base.y, base.z].map(all);
        let ways = ways.map(|way| [way.x, way.y, way.z].map(all));
        let (soft, hard) = ([soft.z, soft.y, soft.x].map(all), [hard.z, hard.y, hard.x].map(all));
        let top = all(255.0 * 128.0 * CALM);
        let piece = L::all32(piece as i32);
        // 模様の 255 に掛けて、ちょうど番号になる値。赤の上の 16 ビットに入れる
        let code = L::all32(((code * 257 / 2) << 16) as i32);
        let half = |v: &[i16; 4]| unsafe {
            let v = L::load8(v.as_ptr().cast());
            L::small(L::sar32::<16>(L::low16(v, v)))
        };
        let dot3 = |a: &[L::V; 3], b: &[L::V; 3]| L::addf(L::addf(L::mulf(a[0], b[0]), L::mulf(a[1], b[1])), L::mulf(a[2], b[2]));
        let out = dots.as_mut_ptr().cast::<u8>();
        for (i, four) in fours.iter().enumerate() {
            let at = match moved {
                Some(moved) => moved[i].each_ref().map(|v| unsafe { L::load(v.as_ptr().cast()) }),
                None => four.at.each_ref().map(half),
            };
            let [x, y, z]: [L::V; 3] = core::array::from_fn(|k| L::addf(base[k], dot3(&at, &columns[k])));
            let w = L::divf(one, z);
            let put = |v: L::V, center: f32, spread: f32| L::whole(L::addf(L::mulf(L::mulf(v, w), all(spread)), all(center)));
            let (x, y) = (put(x, center.0, spread), put(y, center.1, -spread));
            let w = L::and(L::mulf(w, all(DEPTH)), L::moref(z, all(NEAR)));

            let normal = four.normal.each_ref().map(half);
            let [sky, sun, back, shine] = ways.each_ref().map(|way| dot3(&normal, way));
            // ふちは、後ろの光が回り込んで少し明るい
            let rim = L::addf(one, L::minf(back, zero));
            let above = L::addf(L::addf(all(0.56), L::mulf(sky, all(0.44))), L::mulf(L::mulf(rim, rim), all(0.1)));
            let lit = L::maxf(sun, zero);
            let square = |v: L::V| L::mulf(v, v);
            let gloss = square(square(square(square(L::maxf(shine, zero)))));
            // 材質ごとの色。赤、緑、青、つやの順に並べ直す
            let [a, b, c, d] = four.stuff.map(|stuff| unsafe { L::load(paints[stuff as usize & 31].as_ptr().cast()) });
            let (rg, more, ba, last) = (L::low32s(a, b), L::low32s(c, d), L::up32s(a, b), L::up32s(c, d));
            let (red, green, blue, shine) = (L::low64(rg, more), L::up64(rg, more), L::low64(ba, last), L::up64(ba, last));
            let shade = L::mulf(half(&four.shade), all(1.0 / 255.0 / MAX));
            let gloss = L::mulf(gloss, shine);
            let mut k = 0;
            let [blue, green, red] = [blue, green, red].map(|paint| {
                let light = L::addf(L::mulf(soft[k], above), L::mulf(hard[k], lit));
                let light = L::addf(L::mulf(paint, light), L::mulf(hard[k], gloss));
                k += 1;
                L::whole(L::mulf(L::minf(cbrt::<L>(L::mulf(light, shade)), one), top))
            });
            let uv = |v: &[u16; 4], wide: f32| unsafe {
                let v = L::small(L::low16(L::load8(v.as_ptr().cast()), zero));
                // 端の点より内側に収める（Strip が、1 点分の余裕を使う）
                L::whole(L::minf(L::maxf(L::mulf(v, all(wide / 4096.0)), all(24.0)), all((wide * 16.0 - 24.0).max(24.0))))
            };
            let (u, v) = (uv(&four.uv[0], wide.0), uv(&four.uv[1], wide.1));

            let (xy, more, wp, last) = (L::low32s(x, y), L::up32s(x, y), L::low32s(w, piece), L::up32s(w, piece));
            let (bg, red, uv) = (L::or(blue, L::shl32::<16>(green)), L::or(red, code), L::or(u, L::shl32::<16>(v)));
            let (cr, cr_more, uv, uv_more) = (L::low32s(bg, red), L::up32s(bg, red), L::low32s(uv, zero), L::up32s(uv, zero));
            unsafe {
                let out = out.add(i * 4 * size_of::<Dot>());
                for (k, v) in [L::low64(xy, wp), L::low64(cr, uv), L::up64(xy, wp), L::up64(cr, uv), L::low64(more, last), L::low64(cr_more, uv_more), L::up64(more, last), L::up64(cr_more, uv_more)].into_iter().enumerate() {
                    L::store_a(out.add(k * 16), v);
                }
            }
        }
    }
}

// 1 つの帯の三角形と輪郭を塗る
struct Strip<'a> {
    batch: &'a Batch,
    band: usize,
    width: usize,
    stride: usize, // pixels の 1 行の画素の数
    across: usize, // depth の 1 行の長さ
    rows: usize,
    pixels: &'a mut [u32],
    depth: &'a mut [u32],
}

static WHITE: [u32; 4] = [!0; 4]; // 模様のない形に使う

// 模様の 1 段
#[derive(Clone, Copy)]
struct Sheet<'a> {
    texels: &'a [u32],
    wide: i32,
    tall: i32,
    shrink: u32, // Piece の段より、何段粗いか
}

impl Piece {
    // 模様の、使う段より shrink 段粗いもの
    #[inline(always)]
    fn sheet(&self, shrink: u32) -> Sheet<'_> {
        match &self.atlas {
            Some((atlas, level)) => {
                let level = (level + shrink as usize).min(atlas.levels.len() - 1);
                Sheet { texels: &atlas.levels[level], wide: (atlas.width >> level) as i32, tall: (atlas.height >> level) as i32, shrink: (level - self.level()) as u32 }
            }
            None => Sheet { texels: &WHITE, wide: 2, tall: 2, shrink: 0 },
        }
    }

    #[inline(always)]
    fn level(&self) -> usize {
        self.atlas.as_ref().map_or(0, |(_, level)| *level)
    }
}

impl Job for Strip<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Strip { batch, band, width, stride, across, rows, pixels, depth } = self;
        assert!(width % 4 == 0 && stride % 4 == 0 && across % 4 == 0 && across >= width + 4 && pixels.len() >= (rows - 1) * stride + width && depth.len() >= rows * across);
        let base = (band * TALL) as i32;
        let (pixels, depth) = (pixels.as_mut_ptr(), depth.as_mut_ptr());
        let line = |y: usize| unsafe { (pixels.add(y * stride), depth.add(y * across)) };
        let mut queue = [[0; 4]; QUEUE];
        for faces in batch.bands[band].chunks(QUEUE) {
            // 手前の物に全部隠れる三角形は、塗る準備をせずに捨てる。分かれ道の読み違いを減らすため、いつも列に書いて、見える物だけ数える
            let mut count = 0;
            for face in faces {
                queue[count] = *face;
                let rows = face[0] >> ROWS & 63;
                if rows == 0 {
                    count += 1;
                    continue;
                }
                let from = (face[1] >> HIGH) as usize;
                let (from, to) = (from.max(base as usize), (from + rows as usize).min(base as usize + self.rows));
                let near = L::whole(L::allf(f32::from_bits(face[3])));
                let both = L::all32(-((face[0] >> PAIR & 1) as i32));
                let mut seen = L::zero();
                let mut wall = unsafe { line(from - base as usize).1.add((face[2] >> HIGH) as usize * 4).cast::<u8>() };
                for _ in from..to {
                    unsafe {
                        seen = L::or(seen, L::or(L::more32(near, L::load_a(wall)), L::and(L::more32(near, L::load_a(wall.add(16))), both)));
                        wall = wall.add(across * 4);
                    }
                }
                count += (L::signs(seen) != 0) as usize;
            }
            // 模様がメモリから届くのを、まとめて待つ
            for face in &queue[..count] {
                batch.fetch(face);
            }
            for face in &queue[..count] {
                unsafe { triangle::<L>(batch, face, (base, base + rows as i32), width as i32, line) };
            }
        }
        // 手前の物から足してあるので、逆の順に、奥の物から重ねる
        for ends in batch.lines[band].iter().rev() {
            unsafe { edge::<L>(batch, ends, (base, base + rows as i32), width as i32, line) };
        }
    }
}

// 4 画素の組の中で、番号が n 以上の画素と、n より前の画素
static SINCE: Keep5 = Keep5([[!0, !0, !0, !0], [0, !0, !0, !0], [0, 0, !0, !0], [0, 0, 0, !0], [0; 4]]);
static UNTIL: Keep5 = Keep5([[0; 4], [!0, 0, 0, 0], [!0, !0, 0, 0], [!0, !0, !0, 0], [!0, !0, !0, !0]]);

#[repr(align(16))]
struct Keep5([[u32; 4]; 5]);

// 三角形を 1 つ塗る。line は、帯の中の行の、画素と奥行きの始まり
#[inline(always)]
unsafe fn triangle<L: Lanes>(batch: &Batch, face: &Face, (base, end): (i32, i32), width: i32, line: impl Fn(usize) -> (*mut u32, *mut u32)) {
    let flat = face[0] & FLAT != 0;
    let whose = &batch.dots[(face[0] & INDEX) as usize];
    // 上から順に並べる
    let (a, b, c) = (whose, &batch.dots[(face[1] & INDEX) as usize], &batch.dots[(face[2] & INDEX) as usize]);
    let (a, b) = if b.y < a.y { (b, a) } else { (a, b) };
    let (b, c) = if c.y < b.y { (c, b) } else { (b, c) };
    let (a, b) = if b.y < a.y { (b, a) } else { (a, b) };
    let (top, bottom) = (first(a.y).max(base), first(c.y).min(end));
    if top >= bottom {
        return;
    }
    let turn = first(b.y).clamp(top, bottom); // ここから下は、短い辺が替わる
    let (bx, by, cx, cy) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
    let area = bx * cy - cx * by; // b が、a と c を結ぶ辺の右にあれば正

    // 辺の、行ごとの横の位置（1/65536 画素）。となりの三角形と同じ式で求めるので、隙間も重なりもできない。
    // 順に、a から c、a から b、b から c
    let all = L::allf;
    let slopes = L::divf(L::small(L::set32([cx, bx, cx - bx, 0])), L::maxf(L::small(L::set32([cy, by, cy - by, 1])), all(1.0)));
    let from = L::small(L::set32([top * 16 + 8 - a.y, top * 16 + 8 - a.y, turn * 16 + 8 - b.y, 0]));
    let starts = L::addf(L::small(L::set32([a.x - 8, a.x - 8, b.x - 8, 0])), L::mulf(from, slopes));
    let starts = L::get32(L::whole(L::mulf(starts, all(4096.0))));
    let steps = L::get32(L::whole(L::mulf(slopes, all(65536.0))));
    let short = (area > 0) as usize; // 短い辺が右なら 1
    let (mut x, mut step) = ([starts[0] as i32; 2], [steps[0] as i32; 2]);
    (x[short], step[short]) = (starts[1] as i32, steps[1] as i32);

    // 1 画素ごとの、奥行きと色と模様の位置の変わり方
    let turned = 16.0 / area as f32;
    let read = |dot: &Dot| unsafe { L::load_a(dot.color.as_ptr().cast()) };
    let own = read(a);
    let (first, second) = (L::sub16(read(b), own), L::sub16(read(c), own));
    let (first, second, own) = if flat { (L::zero(), L::zero(), read(whose)) } else { (first, second, own) };
    let (kx, ky) = (L::all32((-by) << 16 | cy & 0xFFFF), L::all32(bx << 16 | (-cx) & 0xFFFF));
    let lean = |pairs: L::V, scale: f32| {
        let part = |k: L::V| L::mulf(L::small(L::pairs16(pairs, k)), all(turned * scale));
        (part(kx), part(ky))
    };
    let Sheet { texels: picture, wide: width_u, tall: height_v, shrink } = batch.pieces[a.piece as usize].sheet(face[0] >> SHRINK & 3);
    // 色は 8 ビット、模様の位置は 7 ビットの小数にする
    let fine = 8.0 / (1 << shrink) as f32;
    let ((color_x, color_y), (spot_x, spot_y)) = (lean(L::low16(first, second), 2.0), lean(L::up16(first, second), fine));
    let (wb, wc) = (b.w - a.w, c.w - a.w);
    let (near_x, near_y) = (all((wb * cy as f32 - wc * by as f32) * turned), all((wc * bx as f32 - wb * cx as f32) * turned));
    // 模様は、三角形の掛かる所の左上（1 点の余裕を持つ）からの位置で読む
    let corner = |k: usize| (((a.uv[k].min(b.uv[k]).min(c.uv[k]) >> shrink) as i32 - 8) >> 4) - 1;
    let (u, v) = (corner(0).clamp(0, width_u - 2), corner(1).clamp(0, height_v - 2));
    let above = unsafe { picture.as_ptr().add((v * width_u + u) as usize) };
    let below = unsafe { above.add(width_u as usize) };
    let (limit, texels) = (L::all32((height_v - 2 - v) << 16 | (width_u - 2 - u)), L::all32(width_u << 16 | 1));

    // 一番上の行での、三角形のすぐ近くの画素の値。画面の左端から求めると、細い三角形で桁が足りなくなる
    let side = a.x >> 4 & !3;
    let (left, down) = (all((side * 16 + 8 - a.x) as f32 / 16.0), all((top * 16 + 8 - a.y) as f32 / 16.0));
    let wide = |v: L::V| L::small(L::sar32::<16>(v));
    let begin = |own: L::V, x: L::V, y: L::V| L::addf(L::addf(own, L::mulf(x, left)), L::mulf(y, down));
    let mut color = begin(L::addf(L::mulf(wide(L::low16(own, own)), all(2.0)), all(128.0 - 32768.0)), color_x, color_y);
    let mut spot = begin(L::subf(L::mulf(wide(L::up16(own, own)), all(fine)), L::setf([(u * 128 + 64) as f32, (v * 128 + 64) as f32, 0.0, 0.0])), spot_x, spot_y);
    let mut near = L::addf(begin(all(a.w), near_x, near_y), L::mulf(near_x, L::setf([0.0, 1.0, 2.0, 3.0])));
    // 下の 16 ビットだけを残す。細い三角形では、外の画素の値があふれるが、中の画素まで進めれば元に戻る
    let narrow = |v: L::V| {
        let v = L::sar32::<16>(L::shl32::<16>(L::whole(v)));
        L::pack32(v, v)
    };
    // 4 画素分に広げた、色（2 画素ずつ）と模様の位置の進み方
    let one = narrow(color_x);
    let color_next = L::low64(L::zero(), one);
    let color_two = L::add16(one, one);
    let color_four = L::add16(color_two, color_two);
    let one = narrow(spot_x);
    let one = L::low32s(one, one);
    let two = L::add16(one, one);
    let spot_ramp = L::add16(L::low32s(L::zero(), one), L::low64(L::zero(), two));
    let spot_four = L::add16(L::low64(two, two), L::low64(two, two));
    let (near_four, flip, order) = (L::mulf(near_x, all(4.0)), L::all16(i16::MIN), L::order());

    for y in top..bottom {
        if y == turn {
            (x[short], step[short]) = (starts[2] as i32, steps[2] as i32);
        }
        let (from, to) = (((x[0] + 0xFFFF) >> 16).max(0), ((x[1] + 0xFFFF) >> 16).min(width));
        (x[0], x[1]) = (x[0].wrapping_add(step[0]), x[1].wrapping_add(step[1]));
        if from < to {
            let mut at_x = from & !3;
            let along = all((at_x - side) as f32);
            let mut w = L::addf(near, L::mulf(near_x, along));
            let mut low = L::add16(L::xor(narrow(L::addf(color, L::mulf(color_x, along))), flip), color_next);
            let start = narrow(L::addf(spot, L::mulf(spot_x, along)));
            let start = L::low32s(start, start);
            let mut at = L::add16(L::low64(start, start), spot_ramp);
            let (pixels, depths) = line((y - base) as usize);
            let mut mask = unsafe { L::load_a(SINCE.0[(from & 3) as usize].as_ptr().cast()) };
            loop {
                unsafe {
                    let (pixel, wall) = (pixels.add(at_x as usize).cast::<u8>(), depths.add(at_x as usize).cast::<u8>());
                    let (here, old) = (L::whole(w), L::load_a(wall));
                    let mask = L::and(mask, L::load_a(UNTIL.0[(to - at_x).min(4) as usize].as_ptr().cast()));
                    let hit = L::and(mask, L::more32(here, old));
                    if L::signs(hit) != 0 {
                        let texel = L::four(above, below, at, limit, texels, order, None);
                        let paint = L::pack16(L::high16(L::low8(texel, L::zero()), low), L::high16(L::up8(texel, L::zero()), L::add16(low, color_two)));
                        L::store_a(wall, L::pick(hit, here, old));
                        L::store_a(pixel, L::pick(hit, paint, L::load_a(pixel)));
                    }
                }
                at_x += 4;
                if at_x >= to {
                    break;
                }
                (w, low, at) = (L::addf(w, near_four), L::add16(low, color_four), L::add16(at, spot_four));
                mask = L::all32(!0);
            }
        }
        (near, color, spot) = (L::addf(near, near_y), L::addf(color, color_y), L::addf(spot, spot_y));
    }
}

const GAP: f32 = 0.012; // 後ろの物がこれより（m）離れていれば、輪郭とみなす
const INSIDE: f32 = 5.0; // 輪郭の色を取る所の、縁からの距離（画素）

// 輪郭の辺を、まわりになじませる。辺が画素を横切る割合だけ、外側の画素には縁の色を、内側の画素には外の色を混ぜる。
// 三角形は、a から b へ進む向きの右にある
#[inline(always)]
unsafe fn edge<L: Lanes>(batch: &Batch, ends: &[u32; 3], (base, end): (i32, i32), width: i32, line: impl Fn(usize) -> (*mut u32, *mut u32)) {
    let (a, b) = (&batch.dots[(ends[0] & !FLAT) as usize], &batch.dots[ends[1] as usize]);
    let place = |v: i32| v as f32 / 16.0;
    let (ax, ay, dx, dy) = (place(a.x), place(a.y), place(b.x - a.x), place(b.y - a.y));
    let long = libm::sqrtf(dx * dx + dy * dy);
    if long < 0.05 {
        return;
    }
    let (tx, ty) = (dx / long, dy / long);
    // 辺のすぐ外側に、同じくらいか手前の物があれば、輪郭ではない
    let mean = (a.w + b.w) * 0.5;
    let gap = 1.0 / (1.0 + GAP / DEPTH * mean);
    let beyond = |t: f32| {
        let (x, y) = ((ax + dx * t + ty * 1.2) as i32, (ay + dy * t - tx * 1.2) as i32);
        let wall = unsafe { *line((y.clamp(base, end - 1) - base) as usize).1.add(x.clamp(0, width - 1) as usize) };
        (wall as f32) < mean * gap
    };
    if if long < 6.0 { !beyond(0.5) } else { !beyond(0.2) && !beyond(0.8) } {
        return;
    }
    let piece = &batch.pieces[a.piece as usize];
    let dark = if ends[0] & FLAT != 0 { 0.0 } else { piece.line };
    let Sheet { texels: picture, wide, tall, .. } = piece.sheet(0);
    // 両端の色の平均。髪の束の縁には、模様に濃い影が描いてあることが多く、そのまま取ると黒い線になるので、少し面の内側の色を取る
    let c = &batch.dots[ends[2] as usize];
    let tall_face = ((place(c.x) - ax) * ty - (place(c.y) - ay) * tx).abs();
    let inside = (INSIDE / tall_face.max(1.0)).min(0.35);
    let mut color = piece.code;
    for shift in [0, 8, 16] {
        let sum: u32 = [a, b].iter().map(|dot| {
            let at = |k: usize| (dot.uv[k] as f32 + (c.uv[k] as f32 - dot.uv[k] as f32) * inside) as i32 >> 4;
            let (u, v) = (at(0).clamp(0, wide - 1), at(1).clamp(0, tall - 1));
            (picture[(v * wide + u) as usize] >> shift & 255) * dot.color[shift as usize / 8] as u32
        }).sum();
        color |= ((sum as f32 * (1.0 - dark) / (2.0 * 255.0 * 128.0)) as u32).min(255) << shift;
    }
    let all = L::allf;
    let (zero, one, color) = (L::zero(), all(1.0), L::all32(color as i32));
    let reach = 0.5 + dark * 0.5; // 近くの物では、線の分だけ太くする
    // 内側の画素から見て、外の画素がある向き（縦か横の、近い方）
    let (ox, oy) = if ty.abs() > tx.abs() { (if ty > 0.0 { 1 } else { -1 }, 0) } else { (0, if tx > 0.0 { -1 } else { 1 }) };
    let (top, bottom) = (((ay.min(ay + dy) - reach).max(0.0) as i32).max(base), ((ay.max(ay + dy) + reach).max(0.0) as i32 + 1).min(end));
    let (left, right) = (ax.min(ax + dx) - reach, ax.max(ax + dx) + reach);
    // 行ごとの、線に近い所。横に寝た線では、全部を調べる
    let (lean, side) = if ty.abs() > 0.2 { (dx / dy, reach / ty.abs()) } else { (0.0, 1e6) };
    let ramp = L::setf([0.5, 1.5, 2.5, 3.5]);
    let deeper = (b.w - a.w) / long;
    for y in top..bottom {
        let py = y as f32 + 0.5 - ay;
        let middle = ax + py * lean;
        let (left, right) = (left.max(middle - side), right.min(middle + side));
        let (pixels, depths) = line((y - base) as usize);
        // 帯の外の画素は読めないので、代わりに自分自身を見る。外の画素がなければ、下の奥行きの比べで外れて、内側の画素には混ぜない
        let beside = |x: i32, step: i32| {
            let (nx, ny) = (x + ox * step, y + oy * step);
            let inside = nx >= 0 && nx + 4 <= width && (base..end).contains(&ny);
            let (pixels, depths) = if inside { line((ny - base) as usize) } else { (pixels, depths) };
            let at = if inside { nx } else { x } as usize;
            unsafe { (pixels.add(at).cast::<u8>(), depths.add(at).cast::<u8>()) }
        };
        let (left, right) = ((left.max(0.0) as i32) & !3, (right.max(0.0) as i32 + 1).min(width));
        for x in (left..right).step_by(4) {
            let px = L::addf(all(x as f32 - ax), ramp);
            let along = L::addf(L::mulf(px, all(tx)), all(py * ty));
            let far = L::subf(L::mulf(px, all(ty)), all(py * tx));
            let far = L::maxf(far, L::subf(zero, far));
            // 辺のうち、この画素の幅に入る長さ。短い辺が続く所でも、足して 1 を越えない
            let within = L::subf(L::minf(L::addf(along, all(0.5)), all(long)), L::maxf(L::subf(along, all(0.5)), zero));
            let within = L::maxf(within, zero);
            let out = L::mulf(L::subf(all(reach), far), within);
            if L::signs(L::moref(out, zero)) == 0 {
                continue;
            }
            let inner = L::mulf(L::subf(all(0.5), far), within);
            unsafe {
                let (to, wall) = (pixels.add(x as usize).cast::<u8>(), depths.add(x as usize).cast::<u8>());
                let ((outer, outer_wall), (_, inner_wall)) = (beside(x, 1), beside(x, -1));
                let near = L::mulf(L::addf(all(a.w), L::mulf(along, all(deeper))), all(gap));
                let open = |wall: *const u8| L::moref(near, L::small(L::load(wall)));
                // 1 画素の幅しかない細い束は、内側から削ると点線に見えるので、もう 1 つ内側まで物がある所だけ混ぜる
                let edge = L::without(open(outer_wall), open(inner_wall));
                let open = open(wall);
                let part = L::minf(L::maxf(L::pick(open, out, L::and(inner, edge)), zero), one);
                if L::signs(L::moref(part, zero)) == 0 {
                    continue;
                }
                let other = L::pick(open, color, L::load(outer));
                let part = L::whole(L::mulf(part, all(256.0)));
                let part = L::or(part, L::shl32::<16>(part));
                L::store_a(to, L::mix(L::load_a(to), other, L::low32s(part, part), L::up32s(part, part)));
            }
        }
    }
}
