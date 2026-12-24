// 動く物の形（model::Mesh）を塗る。頂点を 4 つずつ画面に写して光を当て、三角形を 4 画素ずつ塗り、最後に輪郭をなめらかにする
use crate::air::code;
use crate::cast::{ACCENT, ROSE, SHINE, SKIN};
use crate::flare::Near;
use crate::lanes::{Job, Lanes};
use crate::light::{MAX, cbrt};
use crate::math::{Camera, Vec3, v3};
use crate::model::{Atlas, Bone, EDGE, Four, Glow, Mesh, Moved, Shape, UNIT};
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
    code: u32, // 画素の上の 8 ビットに入れる、奥行きの番号（air::code）
}

// 塗る三角形。上の行から順に、下の 20 ビットが頂点の番号で、残りのビットは
//   どう塗るか（FLAT、SHRINK）と、掛かる行の数（ROWS から 6 ビット。大きい物は 0）、横に掛かる 4 画素の組の数から 1 を引いたもの（GROUPS から 2 ビット）
//   掛かる最初の行
//   掛かる最初の 4 画素の組
//   頂点の中で一番手前の w（ビットのまま）
type Face = [u32; 4];

const HIGH: u32 = 20;
const INDEX: u32 = (1 << HIGH) - 1;
const FLAT: u32 = 1 << 31; // 三角形の全部を、最初の頂点の色で塗る
const SHRINK: u32 = 29; // このビットからの 2 ビットは、模様の段を Piece より何段粗くするか
const ROWS: u32 = HIGH;
const GROUPS: u32 = ROWS + 6;
const LOW: usize = 32; // 行の数がこれ以下で、横が 4 画素の組 4 つまでの三角形は、small で塗る
const QUEUE: usize = 32; // 先に調べて、模様を読み始めておく三角形の数
const TALL: usize = BAND * 8; // 三角形を分ける帯の行の数。境目をまたぐ小さな三角形を、2 回塗らないように広くする
const LONGEST: i32 = 1400 * 16; // これより長い三角形は、桁があふれるので塗らない
pub const CALM: f32 = 0.975; // 形の色に掛ける割合。背景から白く浮いて見えないように、少し抑える
const STEPS: usize = 512; // 三角形を手前から並べるときの、奥行きの分け方の数。距離が 2 倍になるまでを 128 に分ける

// 塗る前の三角形
#[derive(Default)]
pub(crate) struct Batch {
    dots: Vec<Dot>,
    pieces: Vec<Piece>,
    bands: Vec<Vec<Face>>, // TALL 行ごとの、掛かっている三角形
    lines: Vec<Vec<[u32; 3]>>, // TALL 行ごとの、輪郭になる辺と、その面の残りの頂点
    sides: Vec<[u16; 4]>, // TALL 行ごとの、形の掛かる範囲。左、右、上、下
    front: Vec<bool>, // 今の形の面が、表を向いているか
    moved: Vec<Moved>, // 動かした頂点
    spare: Vec<Face>, // 並べ直すときに使う
    waiting: bool, // 輪郭だけ、まだ混ぜていない
    veils: Vec<Veil>,
}

// 人物の後に重ねた、煙や火。左、右、上、下の画素と、奥行きの表と同じ尺度の、一番手前の 1/z
struct Veil([f32; 4], f32);

impl Batch {
    pub fn clear(&mut self) {
        self.dots.clear();
        self.pieces.clear();
        self.bands.iter_mut().for_each(Vec::clear);
        self.lines.iter_mut().for_each(Vec::clear);
        self.sides.clear();
        self.veils.clear();
        self.waiting = false;
    }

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

    // 三角形の頂点。1 つ目は色を代表する頂点で、残りは上から順に並べたもの
    #[inline(always)]
    fn corners(&self, face: &Face) -> (&Dot, [&Dot; 3]) {
        let [a, b, c] = [0, 1, 2].map(|i| &self.dots[(face[i] & INDEX) as usize]);
        let whose = a;
        let (a, b) = if b.y < a.y { (b, a) } else { (a, b) };
        let (b, c) = if c.y < b.y { (c, b) } else { (b, c) };
        let (a, b) = if b.y < a.y { (b, a) } else { (a, b) };
        (whose, [a, b, c])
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
    pub fn bent(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow, shape: Option<(&dyn Shape, f32)>) {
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

        let near = Near::new(&self.lamps, bone, center, reach);
        let (sight, Batch { dots, pieces, bands, lines, sides, front, moved, .. }) = (&self.sight, &mut self.batch);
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
        let code = code(middle.z.max(0.0));
        pieces.push(Piece { atlas, code });
        if let Some((shape, _)) = shape {
            moved.clear();
            moved.extend(mesh.fours.iter().map(|four| Moved(four.at.map(|v| v.map(|v| v as f32 * UNIT)))));
            shape.bend(moved, self.cpu);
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
        let [left, right, top, bottom] = self.cpu.run(Throw {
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
            near,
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
        sides.resize(count, [u16::MAX, 0, u16::MAX, 0]);
        // 奥行きを比べる範囲。輪郭を混ぜるときに見る、まわりの画素も入れる
        let within = |v: f32, more: f32, most: usize| (v / 16.0 + more).clamp(0.0, most as f32) as usize;
        let (left, right, top, bottom) = (within(left, -4.0, self.width), within(right, 5.0, self.width), within(top, -4.0, self.height), within(bottom, 5.0, self.height));
        for band in top / TALL..bottom.div_ceil(TALL) {
            let [a, b, c, d] = &mut sides[band];
            (*a, *b) = ((*a).min(left as u16), (*b).max(right as u16));
            (*c, *d) = ((*c).min(top.max(band * TALL) as u16), (*d).max(bottom.min((band + 1) * TALL) as u16));
        }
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
            let size = if groups < 4 && bottom - top <= LOW { (bottom - top) as u32 | (groups as u32) << 6 } else { 0 };
            let face = [i | size << ROWS, j | (top as u32) << HIGH, k | (group as u32) << HIGH, near.to_bits()];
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
                let (a, b) = if flip { (b, a) } else { (a, b) };
                let line = [a, b, face[(k + 2) % 3] as usize].map(|i| (start + i) as u32);
                lines[from.max(0) as usize / TALL..=(to.min(height) - 1) as usize / TALL].iter_mut().for_each(|band| band.push(line));
            }
        }
    }

    // mesh で足した形を塗る。形がなくても、床に映る景色を足すので、1 枚に 1 度呼ぶ
    pub fn meshes(&mut self, camera: &Camera, workers: &impl Workers) {
        if self.mirror.ready {
            self.turn();
            self.fill(workers, false);
            self.turn();
            self.polish(camera, workers);
        }
        self.fill(workers, self.airy);
        self.foliage();
    }

    // 人物の後に、煙や火を重ねたことを覚えておく。near は一番手前の 1/z
    pub(crate) fn veil(&mut self, sides: [f32; 4], near: f32) {
        if self.batch.waiting && self.batch.veils.len() < 32 {
            self.batch.veils.push(Veil(sides, near * DEPTH));
        }
    }

    // 残しておいた輪郭を、まわりになじませる。煙や火を重ねる前に混ぜると、輪郭の画素に、煙の向こうの暗い色が残る
    pub(crate) fn outline(&mut self) {
        if !self.batch.waiting {
            return;
        }
        let (stride, across, width, batch) = (self.stride(), self.sight.across(), self.width, &self.batch);
        let strips = self.pixels.chunks_mut(stride * TALL).zip(self.sight.depth.chunks(across * TALL));
        for (band, (pixels, depth)) in strips.enumerate().take(batch.lines.len()).filter(|(band, _)| !batch.lines[*band].is_empty()) {
            self.cpu.run(Rims { batch, band, width, stride, across, rows: (self.height - band * TALL).min(TALL), pixels, depth });
        }
        self.batch.clear();
    }

    // later なら、輪郭を混ぜるのは outline まで待つ
    fn fill(&mut self, workers: &impl Workers, later: bool) {
        let (stride, width, height, cpu) = (self.stride(), self.width, self.height, self.cpu);
        for (_, [left, right, top, bottom]) in self.batch.bands.iter().zip(&self.batch.sides).filter(|(faces, _)| !faces.is_empty()) {
            self.sight.sound(cpu, (*left as usize, *right as usize), (*top as usize, *bottom as usize));
        }
        self.batch.sort();
        let (batch, across) = (&self.batch, self.sight.across());
        let strips = self.pixels.chunks_mut(stride * TALL).zip(self.sight.depth.chunks_mut(across * TALL)).enumerate().take(batch.bands.len());
        workers.each(strips.filter(|(band, _)| !batch.bands[*band].is_empty()).collect(), |(band, (pixels, depth))| {
            let rows = (height - band * TALL).min(TALL);
            cpu.run(Strip { batch, band, width, stride, across, rows, pixels, depth });
            if !later {
                cpu.run(Rims { batch, band, width, stride, across, rows, pixels, depth });
            }
        });
        if later {
            let Batch { bands, lines, .. } = &mut self.batch;
            for (faces, lines) in bands.iter_mut().zip(lines) {
                if faces.is_empty() {
                    lines.clear(); // 奥行きの表が、まだできていない所
                }
                faces.clear();
            }
            self.batch.waiting = true;
        } else {
            self.batch.clear();
        }
    }
}

// 頂点を画面に写して、光を当てる
struct Throw<'a> {
    fours: &'a [Four],
    moved: Option<&'a [Moved]>, // あれば、Four::at の代わりに使う位置
    base: Vec3,
    axes: [Vec3; 3],
    center: (f32, f32), // 画面の中心（1/16 画素）
    spread: f32,
    ways: [Vec3; 4], // 形の座標での、上、強い光、目の向き、つやの向き。Four::normal の尺度を直す分を掛けたもの
    soft: Vec3,
    hard: Vec3,
    near: Near<'a>, // すぐ近くの明かり。頂点ごとに、距離と向きから計る
    paints: &'a [[f32; 4]; 32], // 材質ごとの反射率（赤、緑、青）と、つやの強さ
    wide: (f32, f32), // 模様の大きさ
    piece: u32,
    code: u32, // 奥行きの番号（0〜255）
    dots: &'a mut [MaybeUninit<Dot>],
}

impl Job for Throw<'_> {
    type Out = [f32; 4]; // 頂点の収まる範囲（1/16 画素）。左、右、上、下
    #[inline(always)]
    fn run<L: Lanes>(self) -> [f32; 4] {
        let Throw { fours, moved, base, axes, center, spread, ways, soft, hard, near, paints, wide, piece, code, dots } = self;
        assert!(dots.len() == fours.len() * 4 && moved.is_none_or(|moved| moved.len() >= fours.len()));
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        let unit = if moved.is_some() { 1.0 } else { UNIT };
        let columns = [|v: &Vec3| v.x, |v: &Vec3| v.y, |v: &Vec3| v.z].map(|pick| axes.each_ref().map(|axis| all(pick(axis) * unit)));
        let base = [base.x, base.y, base.z].map(all);
        let ways = ways.map(|way| [way.x, way.y, way.z].map(all));
        let (soft, hard) = ([soft.z, soft.y, soft.x].map(all), [hard.z, hard.y, hard.x].map(all));
        let most = 255.0 * 128.0 * CALM;
        let piece = L::all32(piece as i32);
        // 模様の 255 に掛けて、ちょうど番号になる値。赤の上の 16 ビットに入れる
        let code = L::all32(((code * 257 / 2) << 16) as i32);
        let half = |v: &[i16; 4]| unsafe {
            let v = L::load8(v.as_ptr().cast());
            L::small(L::sar32::<16>(L::low16(v, v)))
        };
        let dot3 = |a: &[L::V; 3], b: &[L::V; 3]| L::addf(L::addf(L::mulf(a[0], b[0]), L::mulf(a[1], b[1])), L::mulf(a[2], b[2]));
        let out = dots.as_mut_ptr().cast::<u8>();
        let (mut low, mut high) = ([all(f32::MAX); 2], [all(f32::MIN); 2]);
        for (i, four) in fours.iter().enumerate() {
            let at = match moved {
                Some(moved) => moved[i].0.each_ref().map(|v| unsafe { L::load_a(v.as_ptr().cast()) }),
                None => four.at.each_ref().map(half),
            };
            let [x, y, z]: [L::V; 3] = core::array::from_fn(|k| L::addf(base[k], dot3(&at, &columns[k])));
            // 目の近くか後ろの頂点は、画面の真ん中に置いておく。その頂点を持つ面は塗らない
            let w = L::and(L::divf(one, z), L::moref(z, all(NEAR)));
            let put = |v: L::V, center: f32, spread: f32| L::addf(L::mulf(L::mulf(v, w), all(spread)), all(center));
            let at_screen = [put(x, center.0, spread), put(y, center.1, -spread)];
            for k in 0..2 {
                (low[k], high[k]) = (L::minf(low[k], at_screen[k]), L::maxf(high[k], at_screen[k]));
            }
            let [x, y] = at_screen.map(|v| L::whole(v));
            let w = L::mulf(w, all(DEPTH));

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
            let mut lamps = [zero; 3];
            if !near.dark() {
                lamps = near.light::<L>(at.map(|v| L::mulf(v, all(unit))), normal.map(|v| L::mulf(v, all(1.0 / 127.0))));
            }
            let mut k = 0;
            let [blue, green, red] = [blue, green, red].map(|paint| {
                let light = L::addf(L::addf(L::mulf(soft[k], above), L::mulf(hard[k], lit)), lamps[k]);
                let light = L::addf(L::mulf(paint, light), L::mulf(hard[k], gloss));
                k += 1;
                L::whole(L::minf(cbrt::<L>(L::mulf(light, shade), most), all(most)))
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
        let least = |v: L::V| L::getf(v).into_iter().fold(f32::MAX, f32::min);
        let most = |v: L::V| L::getf(v).into_iter().fold(f32::MIN, f32::max);
        [least(low[0]), most(high[0]), least(low[1]), most(high[1])]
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
        let mut wait = Wait::<L::V>::new();
        for faces in batch.bands[band].chunks(QUEUE) {
            // 手前の物に全部隠れる三角形は、塗る準備をせずに捨てる。分かれ道の読み違いを減らすため、いつも列に書いて、見える物だけ数える
            let mut count = 0;
            for face in faces {
                queue[count] = *face;
                let rows = (face[0] >> ROWS & 63) as usize;
                let from = (face[1] >> HIGH) as usize;
                let (from, to) = (from.max(base as usize), (from + rows).min(base as usize + self.rows));
                let near = L::whole(L::allf(f32::from_bits(face[3])));
                let groups = face[0] >> GROUPS & 3;
                let within = [1, 3].map(|k| L::all32(-((groups >= k) as i32)));
                let mut seen = [L::zero(); 2];
                let mut wall = unsafe { line(from - base as usize).1.add((face[2] >> HIGH) as usize * 4).cast::<u8>() };
                for _ in from..to {
                    let test = |k: usize| unsafe { L::more32(near, L::load_a(wall.add(k * 16))) };
                    seen[0] = L::or(seen[0], L::or(test(0), L::and(test(1), within[0])));
                    if groups >= 2 {
                        seen[1] = L::or(seen[1], L::or(test(2), L::and(test(3), within[1])));
                    }
                    wall = unsafe { wall.add(across * 4) };
                }
                count += (rows == 0 || L::signs(L::or(seen[0], seen[1])) != 0) as usize;
            }
            for face in &queue[..count] {
                unsafe {
                    if face[0] >> ROWS & 63 != 0 {
                        small::<L>(batch, face, (base, base + rows as i32), (stride, across), line(0), &mut wait);
                        if wait.count >= WAITING {
                            wait.paint::<L>();
                        }
                    } else {
                        // 待っている物より手前かもしれないので、待っている物を先に塗る
                        wait.paint::<L>();
                        triangle::<L>(batch, face, (base, base + rows as i32), width as i32, line);
                    }
                }
            }
        }
        unsafe { wait.paint::<L>() };
    }
}

// 1 帯の輪郭をなじませる
struct Rims<'a> {
    batch: &'a Batch,
    band: usize,
    width: usize,
    stride: usize,
    across: usize,
    rows: usize,
    pixels: &'a mut [u32],
    depth: &'a [u32],
}

impl Job for Rims<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Rims { batch, band, width, stride, across, rows, pixels, depth } = self;
        assert!(width % 4 == 0 && stride % 4 == 0 && across % 4 == 0 && across >= width + 4 && pixels.len() >= (rows - 1) * stride + width && depth.len() >= rows * across);
        let base = (band * TALL) as i32;
        let (pixels, depth) = (pixels.as_mut_ptr(), depth.as_ptr());
        // 手前の物から足してあるので、逆の順に、奥の物から重ねる
        for some in batch.lines[band].rchunks(4) {
            // 4 本に足りない分は、最後の辺で埋める
            let ends: [&[u32; 3]; 4] = core::array::from_fn(|i| &some[(some.len() - 1).saturating_sub(i)]);
            let bare = unsafe { bare::<L>(batch, ends, (base, rows as i32), width as i32, (depth, across)) };
            for (_, ends) in ends.into_iter().enumerate().take(some.len()).filter(|(i, _)| bare >> i & 1 != 0) {
                unsafe { edge::<L>(batch, ends, (base, base + rows as i32), width as i32, (stride, across), (pixels, depth)) };
            }
        }
    }
}

// 4 画素の組の中で、番号が n 以上の画素と、n より前の画素
static SINCE: Keep5 = Keep5([[!0, !0, !0, !0], [0, !0, !0, !0], [0, 0, !0, !0], [0, 0, 0, !0], [0; 4]]);
static UNTIL: Keep5 = Keep5([[0; 4], [!0, 0, 0, 0], [!0, !0, 0, 0], [!0, !0, !0, 0], [!0, !0, !0, !0]]);

#[repr(align(16))]
struct Keep5([[u32; 4]; 5]);

// 三角形の辺の、行ごとの横の位置（1/65536 画素）と、1 行ごとの進み方。となりの三角形と同じ式で求めるので、隙間も重なりもできない。
// 順に、a から c、a から b（ここまで行 top での位置）、b から c（行 turn での位置）
#[inline(always)]
fn slopes<L: Lanes>([a, b, c]: [&Dot; 3], top: i32, turn: i32) -> (L::V, L::V) {
    let all = L::allf;
    let (bx, by, cx, cy) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
    let slopes = L::divf(L::small(L::set32([cx, bx, cx - bx, 0])), L::maxf(L::small(L::set32([cy, by, cy - by, 1])), all(1.0)));
    let from = L::small(L::set32([top * 16 + 8 - a.y, top * 16 + 8 - a.y, turn * 16 + 8 - b.y, 0]));
    let starts = L::addf(L::small(L::set32([a.x - 8, a.x - 8, b.x - 8, 0])), L::mulf(from, slopes));
    (L::whole(L::mulf(starts, all(4096.0))), L::whole(L::mulf(slopes, all(65536.0))))
}

// 三角形の中での、色と模様の位置の変わり方。それぞれ、行 top の画素 side での値と、1 画素右、1 行下への変わり方
struct Tilt<V> {
    color: [V; 3],
    spot: [V; 3],
    look: Look<V>,
}

// 三角形ごとに決まる、塗るときに使う物
#[derive(Clone, Copy)]
struct Look<V> {
    next: V, // 左の画素との、明るさの差（2 画素ずつ）
    two: V,  // 右の 2 画素の明るさとの差
    ramp: V, // 4 画素の、模様の位置の差
    limit: V,
    texels: V,
    above: *const u32, // 模様は、ここからの位置で読む
    below: *const u32,
}

// side と top は、値を求める画素。画面の左端から求めると、細い三角形で桁が足りなくなるので、三角形のすぐ近くにする
#[inline(always)]
fn tilt<L: Lanes>(batch: &Batch, face: &Face, whose: &Dot, [a, b, c]: [&Dot; 3], turned: f32, (side, top): (i32, i32)) -> Tilt<L::V> {
    let all = L::allf;
    let (bx, by, cx, cy) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
    let read = |dot: &Dot| unsafe { L::load_a(dot.color.as_ptr().cast()) };
    let own = read(a);
    let (first, second) = (L::sub16(read(b), own), L::sub16(read(c), own));
    let (first, second, own) = if face[0] & FLAT != 0 { (L::zero(), L::zero(), read(whose)) } else { (first, second, own) };
    let (kx, ky) = (L::all32((-by) << 16 | cy & 0xFFFF), L::all32(bx << 16 | (-cx) & 0xFFFF));
    let lean = |pairs: L::V, scale: f32| {
        let part = |k: L::V| L::mulf(L::small(L::pairs16(pairs, k)), all(turned * scale));
        (part(kx), part(ky))
    };
    let Sheet { texels, wide, tall, shrink } = batch.pieces[a.piece as usize].sheet(face[0] >> SHRINK & 3);
    // 色は 8 ビット、模様の位置は 7 ビットの小数にする
    let fine = 8.0 / (1 << shrink) as f32;
    let ((color_x, color_y), (spot_x, spot_y)) = (lean(L::low16(first, second), 2.0), lean(L::up16(first, second), fine));
    // 模様は、三角形の掛かる所の左上（1 点の余裕を持つ）からの位置で読む
    let corner = |k: usize| (((a.uv[k].min(b.uv[k]).min(c.uv[k]) >> shrink) as i32 - 8) >> 4) - 1;
    let (u, v) = (corner(0).clamp(0, wide - 2), corner(1).clamp(0, tall - 2));
    let above = unsafe { texels.as_ptr().add((v * wide + u) as usize) };
    let (left, down) = (all((side * 16 + 8 - a.x) as f32 / 16.0), all((top * 16 + 8 - a.y) as f32 / 16.0));
    let long = |v: L::V| L::small(L::sar32::<16>(v));
    let begin = |own: L::V, x: L::V, y: L::V| L::addf(L::addf(own, L::mulf(x, left)), L::mulf(y, down));
    let one = L::pack32(narrow::<L>(color_x), narrow::<L>(spot_x));
    let (color, spot) = (L::low64(one, one), L::up32s(one, one));
    Tilt {
        color: [begin(L::addf(L::mulf(long(L::low16(own, own)), all(2.0)), all(128.0 - 32768.0)), color_x, color_y), color_x, color_y],
        spot: [begin(L::subf(L::mulf(long(L::up16(own, own)), all(fine)), L::setf([(u * 128 + 64) as f32, (v * 128 + 64) as f32, 0.0, 0.0])), spot_x, spot_y), spot_x, spot_y],
        look: Look {
            next: L::low64(L::zero(), color),
            two: L::add16(color, color),
            ramp: L::add16(L::low32s(L::zero(), L::low64(spot, spot)), L::low64(L::zero(), L::add16(spot, spot))),
            limit: L::all32((tall - 2 - v) << 16 | (wide - 2 - u)),
            texels: L::all32(wide << 16 | 1),
            above,
            below: unsafe { above.add(wide as usize) },
        },
    }
}

// 下の 16 ビットだけを残す。細い三角形では、外の画素の値があふれるが、中の画素まで進めれば元に戻る
#[inline(always)]
fn narrow<L: Lanes>(v: L::V) -> L::V {
    L::sar32::<16>(L::shl32::<16>(L::whole(v)))
}

// 4 画素の組の、左の 2 画素の明るさと、模様の位置
#[inline(always)]
fn place<L: Lanes>(color: L::V, spot: L::V, look: &Look<L::V>) -> (L::V, L::V) {
    let both = L::pack32(narrow::<L>(color), narrow::<L>(spot));
    let spot = L::up32s(both, both);
    (L::add16(L::xor(L::low64(both, both), L::all16(i16::MIN)), look.next), L::add16(L::low64(spot, spot), look.ramp))
}

// 4 画素の組のうち、hit の所を塗る
#[inline(always)]
unsafe fn dye<L: Lanes>(pixel: *mut u8, hit: L::V, (low, at): (L::V, L::V), look: &Look<L::V>, order: L::Order, ahead: Option<*const u32>) {
    unsafe {
        let texel = L::four(look.above, look.below, at, look.limit, look.texels, order, ahead);
        let paint = L::pack16(L::high16(L::low8(texel, L::zero()), low), L::high16(L::up8(texel, L::zero()), L::add16(low, look.two)));
        L::store_a(pixel, L::pick(hit, paint, L::load_a(pixel)));
    }
}

const WAITING: usize = 64; // 4 画素の組がこれだけたまったら塗る

// 見えると分かって、塗るのを待っている物。模様がメモリから届くのを、まとめて待つため
struct Wait<V> {
    fours: [MaybeUninit<Patch<V>>; WAITING + LOW * 4],
    looks: [MaybeUninit<Look<V>>; WAITING],
    count: usize, // fours の数
    faces: usize, // looks の数
}

// 4 画素の組
#[derive(Clone, Copy)]
struct Patch<V> {
    hit: V, // 塗る画素
    low: V, // place で求める明るさと、模様の位置
    at: V,
    pixel: *mut u8,
    look: u32,
    place: u32, // 三角形の一番上の行から何行下かの 4 倍に、左から何番目の組かを足したもの
}

impl<V: Copy> Wait<V> {
    #[inline(always)]
    fn new() -> Wait<V> {
        Wait { fours: [const { MaybeUninit::uninit() }; WAITING + LOW * 4], looks: [const { MaybeUninit::uninit() }; WAITING], count: 0, faces: 0 }
    }

    // Safety: count と faces の数だけ、書いてあること
    #[inline(always)]
    unsafe fn paint<L: Lanes<V = V>>(&mut self) {
        let order = L::order();
        for four in &self.fours[..self.count] {
            unsafe {
                let four = four.assume_init_ref();
                dye::<L>(four.pixel, four.hit, (four.low, four.at), self.looks.get_unchecked(four.look as usize).assume_init_ref(), order, None);
            }
        }
        (self.count, self.faces) = (0, 0);
    }
}

// 辺と奥行きの、行ごとの進み方
struct Slide<V> {
    long: [V; 2], // 一番上の頂点から一番下の頂点への辺の、横の位置（1/65536 画素）と、1 行ごとの進み方
    short: [V; 2], // 残りの 2 つの辺の、上の方
    later: [V; 2], // 下の方。行 turn から使う
    near: [V; 3],  // 奥行きと、1 行ごと、4 画素ごとの進み方
}

// 三角形の、行 rows と、左端の画素 left からの N 組の奥行きを比べて書き、見える組を fours に足して、その数を返す。
// 行ごとに端を求めて分かれると、読み違いが多く遅いので、全部の画素を比べる
#[inline(always)]
unsafe fn cover<L: Lanes, const N: usize>(slide: Slide<L::V>, left: i32, rows: i32, turn: i32, (mut wall, across): (*mut u8, usize), fours: *mut Patch<L::V>) -> usize {
    let Slide { long: [mut long, long_step], short: [mut short, mut short_step], later, near: [mut near, near_y, near_four] } = slide;
    let places: [L::V; N] = core::array::from_fn(|k| L::add32(L::all32((left + k as i32 * 4) << 16), L::set32([0, 1 << 16, 2 << 16, 3 << 16])));
    let ahead: [L::V; N] = core::array::from_fn(|k| L::mulf(near_four, L::allf(k as f32)));
    let mut count = 0;
    for row in 0..rows {
        if row == turn {
            [short, short_step] = later;
        }
        for k in 0..N {
            unsafe {
                // 左の辺より右で、右の辺より左の画素
                let inside = L::xor(L::more32(long, places[k]), L::more32(short, places[k]));
                let wall = wall.add(k * 16);
                let (here, old) = (L::whole(L::addf(near, ahead[k])), L::load_a(wall));
                let hit = L::and(inside, L::more32(here, old));
                L::store_a(wall, L::pick(hit, here, old));
                // 分かれ道の読み違いを減らすため、いつも書いて、見える組だけ数える
                let four = fours.add(count);
                (&raw mut (*four).hit).write(hit);
                (&raw mut (*four).place).write(row as u32 * 4 + k as u32);
                count += (L::signs(hit) != 0) as usize;
            }
        }
        (long, short, near) = (L::add32(long, long_step), L::add32(short, short_step), L::addf(near, near_y));
        wall = unsafe { wall.add(across * 4) };
    }
    count
}

// 小さい三角形。先に奥行きだけを比べ、見える所を wait に足す
#[inline(always)]
unsafe fn small<L: Lanes>(batch: &Batch, face: &Face, (base, end): (i32, i32), (stride, across): (usize, usize), (pixels, depths): (*mut u32, *mut u32), wait: &mut Wait<L::V>) {
    let (whose, dots) = batch.corners(face);
    let [a, b, c] = dots;
    let from = (face[1] >> HIGH) as i32;
    let (top, bottom) = (from.max(base), (from + (face[0] >> ROWS & 63) as i32).min(end));
    let turn = first(b.y).clamp(top, bottom); // ここから下は、短い辺が替わる
    let left = (face[2] >> HIGH) as i32 * 4;
    let (bx, by, cx, cy) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
    let turned = 16.0 / (bx * cy - cx * by) as f32;

    let (starts, steps) = slopes::<L>(dots, top, turn);
    let each = |v: L::V| {
        let (two, last) = (L::low32s(v, v), L::up32s(v, v));
        [L::low64(two, two), L::up64(two, two), L::low64(last, last)]
    };
    let (starts, steps) = (each(starts), each(steps));
    let all = L::allf;
    let (wb, wc) = (b.w - a.w, c.w - a.w);
    let (near_x, near_y) = ((wb * cy as f32 - wc * by as f32) * turned, (wc * bx as f32 - wb * cx as f32) * turned);
    let own = a.w + near_x * ((left * 16 + 8 - a.x) as f32 / 16.0) + near_y * ((top * 16 + 8 - a.y) as f32 / 16.0);
    let near = L::addf(all(own), L::mulf(all(near_x), L::setf([0.0, 1.0, 2.0, 3.0])));
    let slide = Slide { long: [starts[0], steps[0]], short: [starts[1], steps[1]], later: [starts[2], steps[2]], near: [near, all(near_y), all(near_x * 4.0)] };
    let start = (top - base) as usize;
    unsafe {
        let wall = (depths.add(start * across + left as usize).cast::<u8>(), across);
        let fours = wait.fours.as_mut_ptr().add(wait.count).cast::<Patch<L::V>>();
        let (rows, turn) = (bottom - top, turn - top);
        let count = match face[0] >> GROUPS & 3 {
            0 => cover::<L, 1>(slide, left, rows, turn, wall, fours),
            1 => cover::<L, 2>(slide, left, rows, turn, wall, fours),
            2 => cover::<L, 3>(slide, left, rows, turn, wall, fours),
            _ => cover::<L, 4>(slide, left, rows, turn, wall, fours),
        };
        if count == 0 {
            return;
        }

        let Tilt { color: [color, color_x, color_y], spot: [spot, spot_x, spot_y], look } = tilt::<L>(batch, face, whose, dots, turned, (left, top));
        let pixel = pixels.add(start * stride + left as usize).cast::<u8>();
        for k in 0..count {
            let four = fours.add(k);
            let (row, group) = ((*four).place as usize >> 2, (*four).place as usize & 3);
            let (down, along) = (all(row as f32), all((group * 4) as f32));
            let at = |own: L::V, x: L::V, y: L::V| L::addf(L::addf(own, L::mulf(y, down)), L::mulf(x, along));
            let (low, at) = place::<L>(at(color, color_x, color_y), at(spot, spot_x, spot_y), &look);
            let pixel = pixel.add((row * stride + group * 4) * 4);
            (&raw mut (*four).low).write(low);
            (&raw mut (*four).at).write(at);
            (&raw mut (*four).pixel).write(pixel);
            (&raw mut (*four).look).write(wait.faces as u32);
            // 使う模様を、先に読み始める
            soon(pixel);
            let index = L::get32(L::pairs16(L::min16(L::shr16::<7>(at), look.limit), look.texels));
            index.into_iter().for_each(|i| soon(look.above.wrapping_add(i as usize)));
            soon(look.below.wrapping_add(index[3] as usize));
        }
        wait.looks.get_unchecked_mut(wait.faces).write(look);
        (wait.count, wait.faces) = (wait.count + count, wait.faces + 1);
    }
}

// 大きい三角形を塗る。line は、帯の中の行の、画素と奥行きの始まり
#[inline(always)]
unsafe fn triangle<L: Lanes>(batch: &Batch, face: &Face, (base, end): (i32, i32), width: i32, line: impl Fn(usize) -> (*mut u32, *mut u32)) {
    let (whose, dots) = batch.corners(face);
    let [a, b, c] = dots;
    let (top, bottom) = (first(a.y).max(base), first(c.y).min(end));
    if top >= bottom {
        return;
    }
    let turn = first(b.y).clamp(top, bottom); // ここから下は、短い辺が替わる
    let (bx, by, cx, cy) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
    let area = bx * cy - cx * by; // b が、a と c を結ぶ辺の右にあれば正
    let (starts, steps) = slopes::<L>(dots, top, turn);
    let (starts, steps) = (L::get32(starts), L::get32(steps));
    let short = (area > 0) as usize; // 短い辺が右なら 1
    let (mut x, mut step) = ([starts[0] as i32; 2], [steps[0] as i32; 2]);
    (x[short], step[short]) = (starts[1] as i32, steps[1] as i32);

    let all = L::allf;
    let (turned, side) = (16.0 / area as f32, a.x >> 4 & !3);
    let Tilt { color: [mut color, color_x, color_y], spot: [mut spot, spot_x, spot_y], look } = tilt::<L>(batch, face, whose, dots, turned, (side, top));
    let (color_four, spot_four) = (L::add16(look.two, look.two), {
        let one = narrow::<L>(spot_x);
        let one = L::pack32(one, one);
        let one = L::low32s(one, one);
        L::shl16::<2>(L::low64(one, one))
    });
    let (wb, wc) = (b.w - a.w, c.w - a.w);
    let (near_x, near_y) = ((wb * cy as f32 - wc * by as f32) * turned, (wc * bx as f32 - wb * cx as f32) * turned);
    let own = a.w + near_x * ((side * 16 + 8 - a.x) as f32 / 16.0) + near_y * ((top * 16 + 8 - a.y) as f32 / 16.0);
    let mut near = L::addf(all(own), L::mulf(all(near_x), L::setf([0.0, 1.0, 2.0, 3.0])));
    let (near_x, near_y, near_four, order) = (all(near_x), all(near_y), all(near_x * 4.0), L::order());
    // 2 行下で使う模様の場所
    let [u, v, ..] = L::getf(spot_y).map(|step| libm::roundf(step / 64.0) as isize);
    let ahead = Some(look.above.wrapping_offset(v * unsafe { look.below.offset_from(look.above) } + u));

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
            let (mut low, mut at) = place::<L>(L::addf(color, L::mulf(color_x, along)), L::addf(spot, L::mulf(spot_x, along)), &look);
            let (pixels, depths) = line((y - base) as usize);
            let mut mask = unsafe { L::load_a(SINCE.0[(from & 3) as usize].as_ptr().cast()) };
            loop {
                unsafe {
                    let wall = depths.add(at_x as usize).cast::<u8>();
                    let (here, old) = (L::whole(w), L::load_a(wall));
                    let mask = L::and(mask, L::load_a(UNTIL.0[(to - at_x).min(4) as usize].as_ptr().cast()));
                    let hit = L::and(mask, L::more32(here, old));
                    if L::signs(hit) != 0 {
                        L::store_a(wall, L::pick(hit, here, old));
                        dye::<L>(pixels.add(at_x as usize).cast(), hit, (low, at), &look, order, ahead);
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
const REACH: f32 = 0.5; // 輪郭の辺から、混ぜる画素の中心までの距離の限り（画素）

// 4 本の辺のうち、すぐ外側に、同じくらいか手前の物がない物。輪郭として描くのは、これだけ
#[inline(always)]
unsafe fn bare<L: Lanes>(batch: &Batch, ends: [&[u32; 3]; 4], (base, rows): (i32, i32), width: i32, (depths, across): (*const u32, usize)) -> u32 {
    let all = L::allf;
    // 4 つの頂点の（x, y, w, 番号）を、x と y と w に分ける
    let split = |k: usize| {
        let [a, b, c, d] = ends.map(|ends| unsafe { L::load_a((&raw const batch.dots[ends[k] as usize]).cast()) });
        let (xy, more, w, last) = (L::low32s(a, b), L::low32s(c, d), L::up32s(a, b), L::up32s(c, d));
        (L::small(L::low64(xy, more)), L::small(L::up64(xy, more)), L::low64(w, last))
    };
    let ((ax, ay, aw), (bx, by, bw)) = (split(0), split(1));
    let (dx, dy) = (L::subf(bx, ax), L::subf(by, ay));
    let long = L::sqrtf(L::addf(L::mulf(dx, dx), L::mulf(dy, dy)));
    // 調べるのは、1.2 画素外側
    let out = L::divf(all(1.2 * 16.0), L::maxf(long, all(0.5)));
    let mean = L::mulf(L::addf(aw, bw), all(0.5));
    let limit = L::divf(mean, L::addf(all(1.0), L::mulf(mean, all(GAP / DEPTH))));
    let (most, turn) = (L::pack32(L::all32(width - 1), L::all32(rows - 1)), L::all32((across as i32) << 16 | 1));
    let beyond = |t: L::V| {
        let x = L::addf(L::addf(ax, L::mulf(dx, t)), L::mulf(dy, out));
        let y = L::subf(L::addf(ay, L::mulf(dy, t)), L::mulf(dx, out));
        let [x, y] = [x, y].map(|v| L::whole(L::mulf(v, all(1.0 / 16.0))));
        let xy = L::max16(L::min16(L::pack32(x, L::sub32(y, L::all32(base))), most), L::zero());
        let index = L::get32(L::pairs16(L::low16(xy, L::up64(xy, xy)), turn));
        L::moref(limit, L::small(L::set32(index.map(|i| unsafe { *depths.add(i as usize) as i32 }))))
    };
    // 短い辺は真ん中の 1 か所で、長い辺は両端に近い 2 か所で調べる
    let shift = L::and(L::moref(long, all(5.99 * 16.0)), all(0.3));
    let open = L::or(beyond(L::subf(all(0.5), shift)), beyond(L::addf(all(0.5), shift)));
    L::signs(L::and(open, L::moref(long, all(0.05 * 16.0))))
}

// 輪郭の辺を、まわりになじませる。辺が画素を横切る割合だけ、外側の画素には縁の色を、内側の画素には外の色を混ぜる。
// 三角形は、a から b へ進む向きの右にある
#[inline(always)]
unsafe fn edge<L: Lanes>(batch: &Batch, ends: &[u32; 3], (base, end): (i32, i32), width: i32, (stride, across): (usize, usize), (pixels, depths): (*mut u32, *const u32)) {
    let [a, b, c] = ends.map(|i| &batch.dots[i as usize]);
    let place = |v: i32| v as f32 / 16.0;
    let (ax, ay, dx, dy) = (place(a.x), place(a.y), place(b.x - a.x), place(b.y - a.y));
    let long = libm::sqrtf(dx * dx + dy * dy);
    let (tx, ty) = (dx / long, dy / long);
    let piece = &batch.pieces[a.piece as usize];
    let all = L::allf;

    // 両端の色の平均。髪の束の縁には、模様に濃い影が描いてあることが多く、そのまま取ると黒い線になるので、少し面の内側の色を取る
    let tall_face = ((place(c.x) - ax) * ty - (place(c.y) - ay) * tx).abs();
    let inside = (INSIDE / tall_face.max(1.0)).min(0.35);
    let Sheet { texels, wide, tall, .. } = piece.sheet(0);
    let color = unsafe {
        let (a_uv, b_uv, c_uv) = (L::load8(a.uv.as_ptr().cast()), L::load8(b.uv.as_ptr().cast()), L::load8(c.uv.as_ptr().cast()));
        let uv = L::low32s(a_uv, b_uv);
        let uv = L::add16(uv, L::mulr16(L::sub16(L::low32s(c_uv, c_uv), uv), L::all16((inside * 32768.0) as i16)));
        let spot = L::max16(L::min16(L::sar16::<4>(uv), L::all32((tall - 1) << 16 | (wide - 1))), L::zero());
        let index = L::get32(L::pairs16(spot, L::all32(wide << 16 | 1)));
        let [first, second] = [index[0], index[1]].map(|i| texels[i as usize]);
        let paint = L::low8(L::set32([first as i32, second as i32, 0, 0]), L::zero());
        let (one, two) = (L::load8(a.color.as_ptr().cast()), L::load8(b.color.as_ptr().cast()));
        let sum = L::pairs16(L::low16(paint, L::up64(paint, paint)), L::low16(one, two));
        let mean = L::whole(L::mulf(L::small(sum), all(1.0 / (2.0 * 255.0 * 128.0))));
        let mean = L::pack32(mean, mean);
        L::all32((L::low32(L::pack16(mean, mean)) & 0xFF_FFFF | piece.code) as i32)
    };

    // 煙や火が手前に重なっていれば、縁の色は、重ねた後の内側の画素から取る
    let middle = (ax + dx * 0.5, ay + dy * 0.5, (a.w + b.w) * 0.5);
    let veiled = batch.veils.iter().any(|Veil([left, right, top, bottom], near)| middle.2 < *near && (*left..*right).contains(&middle.0) && (*top..*bottom).contains(&middle.1));

    // 内側の画素から見て、外の画素がある向き（縦か横の、近い方）
    let (ox, oy) = if ty.abs() > tx.abs() { (if ty > 0.0 { 1 } else { -1 }, 0) } else { (0, if tx > 0.0 { -1 } else { 1 }) };
    let (top, bottom) = (((ay.min(ay + dy) - REACH).max(0.0) as i32).max(base), ((ay.max(ay + dy) + REACH).max(0.0) as i32 + 1).min(end));
    let (left, right) = ((ax.min(ax + dx) - REACH).max(0.0) as i32 & !3, ((ax.max(ax + dx) + REACH).max(0.0) as i32 + 4 & !3).min(width));
    if top >= bottom || left >= right {
        return;
    }
    // 1 行で調べる 4 画素の組の数。長い辺では、行ごとに、辺に近い所だけにする
    let whole = (right - left) / 4;
    let (lean, side) = if ty.abs() > 0.2 { (dx / dy, REACH / ty.abs()) } else { (0.0, 1e6) };
    let few = libm::ceilf(side * 0.5).min(1e6) as i32 + 1;
    let groups = whole.min(few);
    // 辺の真ん中から、辺に沿った位置と、辺からの離れ方
    let (half, ramp) = (long * 0.5, L::setf([0.5, 1.5, 2.5, 3.5]));
    let start = |x: f32, y: f32, across: f32, down: f32| L::addf(L::mulf(ramp, all(across)), all((x - ax) * across + (y - ay) * down));
    let first_y = top as f32 + 0.5;
    let mut row_along = L::subf(start(left as f32, first_y, tx, ty), all(half));
    let mut row_far = start(left as f32, first_y, ty, -tx);
    let (along_four, far_four, along_down, far_down) = (all(tx * 4.0), all(ty * 4.0), all(ty), all(-tx));
    let (zero, reach) = (L::zero(), all(REACH));
    let (near_half, bits) = (all(half + 0.5), L::all32(i32::MAX));
    // 辺の奥行き。これより GAP だけ奥にある物は、後ろの物
    let gap = 1.0 / (1.0 + GAP / DEPTH * (a.w + b.w) * 0.5);
    let (near, deeper) = (all((a.w + b.w) * 0.5 * gap), all((b.w - a.w) / long * gap));
    let half = all(half);

    // となりの画素の場所。帯の外の画素は読めないので、代わりに自分自身を見る。外の画素がなければ、下の奥行きの比べで外れて、内側の画素には混ぜない
    let step = [ox as isize + oy as isize * stride as isize, ox as isize + oy as isize * across as isize];
    let inside = top > base && bottom < end && left > 0 && right < width;

    let mut marks = [const { MaybeUninit::<Mark<L::V>>::uninit() }; MARKS];
    let mut y = top;
    while y < bottom {
        // 掛かる組を集める。分かれ道の読み違いを減らすため、いつも書いて、掛かる組だけ数える
        let mut count = 0;
        while y < bottom && count + groups as usize <= MARKS {
            let (mut x, mut along, mut far) = (left, row_along, row_far);
            let row = (y - base) as u32;
            if groups < whole {
                let near = ax + (y as f32 + 0.5 - ay) * lean - side;
                x = (near.max(0.0) as i32 & !3).clamp(left, right - groups * 4);
                let moved = (x - left) as f32;
                (along, far) = (L::addf(along, all(moved * tx)), L::addf(far, all(moved * ty)));
            }
            for k in 0..groups {
                unsafe {
                    let hit = L::and(L::moref(reach, L::and(far, bits)), L::moref(near_half, L::and(along, bits)));
                    marks.get_unchecked_mut(count).write(Mark { along, far, x: (x + k * 4) as u32, row });
                    count += (L::signs(hit) != 0) as usize;
                }
                (along, far) = (L::addf(along, along_four), L::addf(far, far_four));
            }
            (row_along, row_far) = (L::addf(row_along, along_down), L::addf(row_far, far_down));
            y += 1;
        }
        for mark in &marks[..count] {
            unsafe {
                let Mark { along, far, x, row } = mark.assume_init();
                let (to, wall) = (pixels.add(row as usize * stride + x as usize), depths.add(row as usize * across + x as usize));
                let (mut outer, mut inner) = (step, step);
                if !inside {
                    let there = |step: i32| (0..=width - 4).contains(&(x as i32 + ox * step)) && (0..end - base).contains(&(row as i32 + oy * step));
                    (outer, inner) = (outer.map(|step| step * there(1) as isize), inner.map(|step| step * there(-1) as isize));
                }
                let (away, slip) = (L::and(far, bits), L::and(along, bits));
                // 辺のうち、この画素の幅に入る長さ。短い辺が続く所でも、足して 1 を越えない
                let within = L::maxf(L::addf(L::minf(half, L::addf(slip, reach)), L::minf(half, L::subf(reach, slip))), zero);
                let near = L::whole(L::addf(near, L::mulf(along, deeper)));
                let open = |step: isize| L::more32(near, L::load(wall.offset(step).cast()));
                // 1 画素の幅しかない細い束は、内側から削ると点線に見えるので、もう 1 つ内側まで物がある所だけ混ぜる
                let rim = L::without(open(outer[1]), open(-inner[1]));
                let open = L::more32(near, L::load_a(wall.cast()));
                let part = L::mulf(L::subf(reach, away), within);
                let part = L::and(L::maxf(part, zero), L::or(open, rim));
                let color = if veiled { L::load(to.offset(-inner[0]).cast()) } else { color };
                let other = L::pick(open, color, L::load(to.offset(outer[0]).cast()));
                let part = L::whole(L::mulf(part, all(256.0)));
                let part = L::or(part, L::shl32::<16>(part));
                L::store_a(to.cast(), L::mix(L::load_a(to.cast()), other, L::low32s(part, part), L::up32s(part, part)));
            }
        }
    }
}

const MARKS: usize = 512; // 一度に集める数。画面の幅が 2048 画素でも、1 行分が入る

// 輪郭の辺に掛かる、4 画素の組
#[derive(Clone, Copy)]
struct Mark<V> {
    along: V, // 辺の真ん中から、辺に沿った位置（画素）
    far: V,   // 辺からの離れ方
    x: u32,
    row: u32, // 帯の中の行
}
