// 三角形でできた、動く物の形と、その描画
use crate::cast::{Character, COUNT, PAINTED_COUNT, ROSE, SHINE, SKIN, TABLE_COUNT, THIGH};
use crate::light::{MAX, SLOTS, slot, slot_value};
use crate::math::{Camera, Vec3, v3};
use crate::simd::mix;
use crate::render::{DEPTH, DONE, NEAR, Renderer, SKY, Setup, Span, deepen};
use crate::work::{BAND, Workers};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

const MAGIC: u32 = 0x354D_504B; // "KPM5"
const NONE: u32 = u32::MAX; // 模様のない形
const UNIT: f32 = 0.0005; // 位置の 1 は、この長さ（m）

#[derive(Clone, Copy)]
pub struct Corner {
    pub at: Vec3, // 関節から見た位置
    pub normal: Vec3,
    pub stuff: u8, // 材質の番号
    pub shade: f32, // 色に掛ける濃さ（くぼみほど暗い）
    pub uv: [u16; 2], // 模様の上の位置（1/65535）。模様のない形では使わない
}

// 形に貼る模様。色は反射率の立方根（light::encode と同じ尺度）
pub struct Atlas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u16>, // RGB565。メモリを半分にするため
    pub encoded: Vec<u8>, // models.bin に入れる PNG か JPEG
}

impl Atlas {
    pub fn read(encoded: Vec<u8>) -> Option<Atlas> {
        let image = image::decode(&encoded, None).ok()?;
        let (width, height) = (image.width as usize, image.height as usize);
        // 誤差を右と下へ回して（Floyd–Steinberg）、16 ビットにしたときの段差を目立たなくする
        let mut errors = vec![[0i32; 3]; (width + 2) * 2];
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let (this, next) = errors.split_at_mut(width + 2);
            let (this, next) = if y % 2 == 0 { (this, next) } else { (next, this) };
            next.fill([0; 3]);
            for x in 0..width {
                let p = image.pixels[y * width + x];
                let mut out = 0u16;
                for (k, (shift, bits)) in [(16, 5), (8, 6), (0, 5)].into_iter().enumerate() {
                    let want = (((p >> shift) & 255) as i32 * 16 + this[x + 1][k]).clamp(0, 255 * 16);
                    let top = (1 << bits) - 1;
                    let level = (want * top + 255 * 8) / (255 * 16);
                    let error = want - expand(level as u32, bits) as i32 * 16;
                    this[x + 2][k] += error * 7 / 16;
                    next[x][k] += error * 3 / 16;
                    next[x + 1][k] += error * 5 / 16;
                    next[x + 2][k] += error / 16;
                    out = out << bits | level as u16;
                }
                pixels.push(out);
            }
        }
        Some(Atlas { width, height, pixels, encoded })
    }
}

// bits ビットの値を 0〜255 に広げる
fn expand(value: u32, bits: u32) -> u32 {
    value << (8 - bits) | value >> (2 * bits - 8)
}

#[derive(Default)]
pub struct Mesh {
    pub corners: Vec<Corner>,
    pub faces: Vec<[u16; 3]>, // 表から見て、法線が (b - a) × (c - a) の向き
    pub middle: Vec3,         // 形を包む球
    pub reach: f32,
    pub atlas: Option<Arc<Atlas>>, // あれば、材質の色の代わりに模様を塗る
    points: Vec<Point>, // corners を整数にしたもの
}

// 整数にした頂点。位置は 1/65536 m、法線は 1/127
#[derive(Clone, Copy)]
struct Point {
    at: [i32; 3],
    normal: [i8; 3],
    stuff: u8,
    shade: u8,
    uv: [u16; 2], // 1/65536
}

impl Mesh {
    pub fn painted(corners: Vec<Corner>, faces: Vec<[u16; 3]>, atlas: Arc<Atlas>) -> Mesh {
        Mesh { atlas: Some(atlas), ..Mesh::new(corners, faces) }
    }

    pub fn new(corners: Vec<Corner>, faces: Vec<[u16; 3]>) -> Mesh {
        let low = |pick: fn(&Corner) -> f32| corners.iter().map(pick).fold(f32::MAX, f32::min);
        let high = |pick: fn(&Corner) -> f32| corners.iter().map(pick).fold(f32::MIN, f32::max);
        let middle = v3(low(|c| c.at.x) + high(|c| c.at.x), low(|c| c.at.y) + high(|c| c.at.y), low(|c| c.at.z) + high(|c| c.at.z)) * 0.5;
        let reach = corners.iter().map(|c| (c.at - middle).length()).fold(0.0, f32::max);
        let middle = if corners.is_empty() { Vec3::default() } else { middle };
        let points = corners.iter().map(|c| Point {
            at: [c.at.x, c.at.y, c.at.z].map(|v| libm::roundf(v * 65536.0) as i32),
            normal: [c.normal.x, c.normal.y, c.normal.z].map(|v| libm::roundf(v * 127.0) as i8),
            stuff: c.stuff,
            shade: libm::roundf(c.shade * 255.0) as u8,
            uv: c.uv,
        }).collect();
        Mesh { corners, faces, middle, reach, atlas: None, points }
    }
}

// 細かい形から粗い形まで
pub const LEVELS: usize = 4;
pub type Part = [Mesh; LEVELS];

pub struct Models(pub Vec<Part>);

impl Models {
    pub fn read(data: &[u8]) -> Option<Models> {
        let count = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?) as usize;
        match count {
            COUNT | PAINTED_COUNT | TABLE_COUNT => Models::parts(data, count),
            _ => None,
        }
    }

    pub fn thigh(&self, who: Character, level: usize) -> &Mesh {
        self.0.get(who.painted_thigh())
            .map(|part| &part[level])
            .filter(|mesh| !mesh.faces.is_empty())
            .unwrap_or(&self.0[THIGH][level])
    }

    // 部品が count 個の Models（兵士のほかの形にも使う）
    pub fn parts(data: &[u8], count: usize) -> Option<Models> {
        fn bytes<'a>(data: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
            let (head, rest) = data.split_at_checked(len)?;
            *data = rest;
            Some(head)
        }
        let mut data = data;
        let word = |data: &mut &[u8]| Some(u32::from_le_bytes(bytes(data, 4)?.try_into().ok()?) as usize);
        if word(&mut data)? != MAGIC as usize {
            return None;
        }
        if word(&mut data)? != count { return None; }
        let atlases = (0..word(&mut data)?).map(|_| {
            let len = word(&mut data)?;
            // 描くだけなら元の JPEG は要らない（書き出すのは、cast ファイルから作るときだけ）
            Atlas::read(bytes(&mut data, len)?.to_vec()).map(|atlas| Arc::new(Atlas { encoded: Vec::new(), ..atlas }))
        }).collect::<Option<Vec<_>>>()?;
        let mesh = |data: &mut &[u8]| {
            let (corners, faces, atlas) = (word(data)?, word(data)?, word(data)?);
            let corners: Vec<Corner> = bytes(data, corners.checked_mul(16)?)?.chunks_exact(16).map(|c| {
                let place = |i: usize| i16::from_le_bytes([c[i * 2], c[i * 2 + 1]]) as f32 * UNIT;
                let side = |i: usize| c[i + 6] as i8 as f32 / 127.0;
                let uv = |i: usize| u16::from_le_bytes([c[i], c[i + 1]]);
                Corner { at: v3(place(0), place(1), place(2)), normal: v3(side(0), side(1), side(2)), stuff: c[9], shade: c[10] as f32 / 255.0, uv: [uv(12), uv(14)] }
            }).collect();
            if corners.iter().any(|c| c.stuff as usize >= SHINE.len()) { return None; }
            let faces: Vec<[u16; 3]> = bytes(data, faces.checked_mul(6)?)?.chunks_exact(6).map(|f| [0, 2, 4].map(|i| u16::from_le_bytes([f[i], f[i + 1]]))).collect();
            if !faces.iter().flatten().all(|i| (*i as usize) < corners.len()) { return None; }
            match atlas as u32 {
                NONE => Some(Mesh::new(corners, faces)),
                index => Some(Mesh::painted(corners, faces, atlases.get(index as usize)?.clone())),
            }
        };
        let parts = (0..count).map(|_| {
            let mut part = Part::default();
            for level in &mut part {
                *level = mesh(&mut data)?;
            }
            Some(part)
        }).collect::<Option<_>>()?;
        Some(Models(parts))
    }

    pub fn write(&self) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&MAGIC.to_le_bytes());
        data.extend_from_slice(&(self.0.len() as u32).to_le_bytes());
        // 模様は、同じものを 1 回だけ書く
        let mut atlases: Vec<&Arc<Atlas>> = Vec::new();
        for atlas in self.0.iter().flatten().filter_map(|mesh| mesh.atlas.as_ref()) {
            if !atlases.iter().any(|a| Arc::ptr_eq(a, atlas)) {
                atlases.push(atlas);
            }
        }
        data.extend_from_slice(&(atlases.len() as u32).to_le_bytes());
        for atlas in &atlases {
            data.extend_from_slice(&(atlas.encoded.len() as u32).to_le_bytes());
            data.extend_from_slice(&atlas.encoded);
        }
        for mesh in self.0.iter().flatten() {
            let atlas = mesh.atlas.as_ref().map_or(NONE, |atlas| atlases.iter().position(|a| Arc::ptr_eq(a, atlas)).unwrap_or(0) as u32);
            data.extend_from_slice(&(mesh.corners.len() as u32).to_le_bytes());
            data.extend_from_slice(&(mesh.faces.len() as u32).to_le_bytes());
            data.extend_from_slice(&atlas.to_le_bytes());
            for c in &mesh.corners {
                [c.at.x, c.at.y, c.at.z].into_iter().for_each(|v| data.extend_from_slice(&(libm::roundf(v / UNIT) as i16).to_le_bytes()));
                [c.normal.x, c.normal.y, c.normal.z].into_iter().for_each(|v| data.push((v * 127.0) as i8 as u8));
                data.extend_from_slice(&[c.stuff, (c.shade.clamp(0.0, 1.0) * 255.0) as u8, 0]);
                c.uv.into_iter().for_each(|v| data.extend_from_slice(&v.to_le_bytes()));
            }
            mesh.faces.iter().flatten().for_each(|i| data.extend_from_slice(&i.to_le_bytes()));
        }
        data
    }
}

// 関節の位置と向き。形の x, y, z が right, up, forward になる
#[derive(Clone, Copy)]
pub struct Bone {
    pub at: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    pub mirror: bool, // 左右を逆にする
}

impl Bone {
    pub fn new(at: Vec3, yaw: f32, pitch: f32) -> Bone {
        let Camera { right, up, forward, .. } = Camera::new(at, yaw, pitch);
        Bone { at, right, up, forward, mirror: false }
    }

    pub fn roll(&mut self, angle: f32) {
        let (s, c) = (libm::sinf(angle), libm::cosf(angle));
        (self.up, self.right) = (self.up * c + self.right * s, self.right * c - self.up * s);
    }

    pub fn turn(&self, v: Vec3) -> Vec3 {
        self.right * v.x + self.up * v.y + self.forward * v.z
    }

    pub fn place(&self, v: Vec3) -> Vec3 {
        self.at + self.turn(v)
    }
}

// 当たっている光。上からの柔らかい光と、1 方向からの強い光
#[derive(Clone, Copy)]
pub struct Glow {
    pub soft: Vec3,
    pub hard: Vec3,
    pub dir: Vec3, // 強い光の来る向き
}

// 画面に写した頂点
#[derive(Clone, Copy, Default)]
pub(crate) struct Dot {
    x: i32, // 1/16 画素
    y: i32,
    w: u32,          // 1/z の DEPTH 倍。目の近くか後ろなら 0
    color: [u16; 3], // 1/16 刻み。模様のある形では、光だけ
    uv: [i32; 2],    // 模様の上の位置。1/16 画素
    atlas: u16,      // Batch::atlases の番号 + 1。0 なら模様なし
}

// light::encode とほぼ同じ値を、速く求める
fn root(v: f32) -> f32 {
    let v = v.clamp(1e-6, MAX);
    let near = f32::from_bits(v.to_bits() / 3 + 0x2A51_4067);
    (near * 2.0 + v / (near * near)) * (255.0 / 3.0 / 1.587_401)
}

const FINE: u32 = 16; // 三角形の中で値を足していくときの、小数のビット数
const COLOR: u32 = 12; // 三角形の中で色を足していくときの、小数のビット数
const SIDE: f32 = 65536.0 / 127.0;
const CLOSE: i64 = (NEAR * 65536.0) as i64;

// 中心が v（1/16 画素）以降にある最初の画素
fn first(v: i32, limit: usize) -> usize {
    (((v + 7) >> 4).max(0) as usize).min(limit)
}

// num / area を FINE ビットの小数で。桁があふれそうなら、粗く求める
fn slope(num: i64, area: i64) -> i64 {
    let up = (num.unsigned_abs().leading_zeros() as i32 - 2).clamp(0, FINE as i32) as u32;
    ((num << up) / area) << (FINE - up)
}

impl Renderer {
    // 長さ size の物が、p の所で何画素になるか。見えない所なら None
    pub fn size_at(&self, camera: &Camera, p: Vec3, size: f32) -> Option<f32> {
        let z = (p - camera.eye).dot(camera.forward);
        let side = libm::fabsf((p - camera.eye).dot(camera.right));
        let reach = self.pitch() * self.width as f32 * 0.5;
        (z > -size && side < z.max(0.0) * reach + size * 1.5).then(|| size / (z.max(NEAR) * self.pitch()))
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
        let flip = if bone.mirror { -1.0 } else { 1.0 };
        let right = bone.right * flip;
        // 形の座標から、画面の座標へ一度に移す
        let (base, axes) = (bone.at - camera.eye, [right, bone.up, bone.forward]);
        let base = v3(base.dot(camera.right), base.dot(camera.up), base.dot(camera.forward));
        let [x, y, z] = axes.map(|a| v3(a.dot(camera.right), a.dot(camera.up), a.dot(camera.forward)));
        // 形を包む球が画面の外なら、何もしない
        let middle = base + x * mesh.middle.x + y * mesh.middle.y + z * mesh.middle.z;
        let (wide, tall) = (cx / scale, cy / scale);
        let outside = |at: f32, slope: f32| middle.z * slope - libm::fabsf(at) < -reach * libm::sqrtf(1.0 + slope * slope);
        if middle.z + reach < NEAR || outside(middle.x, wide) || outside(middle.y, tall) {
            return;
        }
        // マップの面に全部隠れている形も、何もしない
        let (center, reach) = (bone.at + right * mesh.middle.x + bone.up * mesh.middle.y + bone.forward * mesh.middle.z, v3(reach, reach, reach));
        if self.hidden(camera, center - reach, center + reach) {
            return;
        }

        // ここからは整数で計算する。位置は 1/65536 m
        let whole = |v: Vec3| [v.x, v.y, v.z].map(|v| (v * 65536.0) as i64);
        let (base, x, y, z) = (whole(base), whole(x), whole(y), whole(z));
        let spread = (scale * 4096.0) as i64;
        let (cx, cy) = ((self.width * 8) as i64, (self.height * 8) as i64);
        let Batch { dots, bands, wanted, roots, atlases } = &mut self.batch;
        // 模様は、この描画で使うものの一覧に入れて、番号で引く
        let (atlas, size) = match &mesh.atlas {
            Some(atlas) => {
                let index = match atlases.iter().position(|a| Arc::ptr_eq(a, atlas)) {
                    Some(index) => index,
                    None => {
                        atlases.push(atlas.clone());
                        atlases.len() - 1
                    }
                };
                (index as u16 + 1, [atlas.width as i64 * 16, atlas.height as i64 * 16])
            }
            None => (0, [0, 0]),
        };
        let start = dots.len();
        dots.extend(mesh.points.iter().zip(&mesh.corners).map(|(c, corner)| {
            let [i, j, k] = match shape {
                Some((shape, _)) => whole(shape(corner.at)),
                None => c.at.map(|v| v as i64),
            };
            let p = [0, 1, 2].map(|n| base[n] + ((x[n] * i + y[n] * j + z[n] * k) >> 16));
            if p[2] < CLOSE {
                return Dot::default();
            }
            let w = (1 << 42) / p[2];
            let spot = |v: i64| (((v * w) >> 26) * spread) >> 24;
            let uv = [0, 1].map(|n| ((c.uv[n] as i64 * size[n]) >> 16) as i32);
            Dot { x: (cx + spot(p[0])) as i32, y: (cy - spot(p[1])) as i32, w: w as u32, color: [0; 3], uv, atlas }
        }));
        wanted.clear();
        wanted.resize(mesh.points.len(), false);
        bands.resize_with(self.height.div_ceil(BAND), Vec::new);
        let (width, height) = ((self.width * 16) as i32, self.height);
        let dots = &mut dots[start..];
        for face in &mesh.faces {
            let (a, b, c) = (face[0] as usize, face[1] as usize, face[2] as usize);
            let (b, c) = if bone.mirror { (c, b) } else { (b, c) };
            let (p, q, r) = (&dots[a], &dots[b], &dots[c]);
            let area = (q.x - p.x) as i64 * (r.y - p.y) as i64 - (r.x - p.x) as i64 * (q.y - p.y) as i64;
            if area < 3 || p.w == 0 || q.w == 0 || r.w == 0 {
                continue;
            }
            // 2 倍で描く帯では最初と最後の標本が画素の中心から 1/4 ずれる。
            let (from, to) = (first(p.y.min(q.y).min(r.y) - 4, height), first(p.y.max(q.y).max(r.y) + 4, height));
            if from < to && p.x.max(q.x).max(r.x) > 0 && p.x.min(q.x).min(r.x) < width {
                (wanted[a], wanted[b], wanted[c]) = (true, true, true);
                // 材質の違う頂点が混ざる三角形は、色を混ぜずに境目をくっきり塗る
                let stuff = [mesh.points[a].stuff, mesh.points[b].stuff, mesh.points[c].stuff];
                // 頬だけは肌の色へなだらかにぼかす。
                let edge = atlas == 0 && (stuff[0] != stuff[1] || stuff[0] != stuff[2]);
                let mixed = ((edge && !stuff.iter().all(|&s| s == SKIN || s == ROSE)) as u32) << 31;
                let face = [(start + a) as u32 | mixed, (start + b) as u32, (start + c) as u32];
                bands[from / BAND..=(to - 1) / BAND].iter_mut().for_each(|band| band.push(face));
            }
        }

        // 塗る三角形の頂点だけ、色を求める。向きは 1/65536、明るさは 1/65536
        if roots.is_empty() {
            *roots = (0..SLOTS).map(|i| (root(slot_value(i)) * 16.0).clamp(0.0, 4095.0) as u16).collect();
        }
        let turn = |v: Vec3| [right.dot(v), bone.up.dot(v), bone.forward.dot(v)].map(|d| (d * SIDE) as i32);
        let (sun, sky, back) = (turn(glow.dir), turn(v3(0.0, 1.0, 0.0)), turn(camera.forward));
        // 強い光と目の間の向き。つやは、ここを向いた所に出る
        let half = turn((glow.dir - camera.forward).unit());
        let (soft, hard) = (whole(glow.soft), whole(glow.hard));
        let mut paints = [([0i64; 3], -1i64); 32];
        for ((dot, c), _) in dots.iter_mut().zip(&mesh.points).zip(wanted.iter()).filter(|(_, wanted)| **wanted) {
            let n = c.normal.map(|v| v as i32);
            let facing = |d: &[i32; 3]| (n[0] * d[0] + n[1] * d[1] + n[2] * d[2]) as i64;
            // ふちは、後ろの光が回り込んで少し明るい
            let rim = 65536 + facing(&back).min(0);
            let above = 36700 + ((28836 * facing(&sky)) >> 16) + ((((rim * rim) >> 16) * 6554) >> 16);
            let lit = facing(&sun).max(0);
            let gloss = facing(&half).max(0);
            let gloss = (gloss * gloss) >> 16;
            let gloss = (gloss * gloss) >> 16;
            let gloss = (gloss * gloss) >> 16;
            let gloss = (gloss * gloss) >> 16;
            let stuff = c.stuff as usize;
            let paint = &mut paints[stuff & 31];
            if paint.1 < 0 {
                // 模様のある形は、光だけを求めて、塗るときに模様を掛ける
                let albedo = if atlas == 0 { colors[stuff] } else { v3(1.0, 1.0, 1.0) };
                *paint = (whole(albedo), (SHINE[stuff] * 65536.0) as i64);
            }
            let (shine, shade) = ((gloss * paint.1) >> 16, c.shade as i64 * 257);
            dot.color = [0, 1, 2].map(|k| {
                let light = (soft[k] * above + hard[k] * lit) >> 16;
                roots[slot((((paint.0[k] * light + hard[k] * shine) >> 8) * shade) >> 16)]
            });
        }
    }

    // mesh で足した形を塗る
    pub fn meshes(&mut self, workers: &impl Workers) {
        let size = self.width * BAND;
        let (width, rows, setups, batch, sharp) = (self.width, &self.rows, &self.setups, &self.batch, self.sharp);
        let strips = self.pixels.chunks_mut(size).zip(self.owners.chunks_mut(size)).zip(self.depth.chunks_mut(size)).zip(self.deep.chunks_mut(BAND));
        let strips = strips.zip(&batch.bands).enumerate().filter(|(_, (_, faces))| !faces.is_empty());
        workers.each(strips.collect(), |(band, ((((pixels, owners), depth), deep), faces))| {
            let mut strip = Strip { top: band * BAND, width, rows, setups, pixels, owners, depth, deep, atlases: &batch.atlases };
            if sharp && faces.iter().any(|face| batch.dots[face[1] as usize].w > (DEPTH / 3.2) as u32) {
                strip.fine(faces, &batch.dots);
            } else {
                faces.iter().for_each(|face| strip.triangle::<false>(face.map(|i| batch.dots[(i & !MIXED) as usize]), face[0] & MIXED != 0));
            }
        });
        self.batch.dots.clear();
        self.batch.atlases.clear();
        self.batch.bands.iter_mut().for_each(Vec::clear);
    }
}

const MIXED: u32 = 1 << 31;

// 塗る前の三角形
#[derive(Default)]
pub(crate) struct Batch {
    dots: Vec<Dot>,
    bands: Vec<Vec<[u32; 3]>>, // BAND 行ごとの、掛かっている三角形
    wanted: Vec<bool>,          // 今の形の頂点ごとの、塗る三角形に使われているか
    roots: Vec<u16>,            // root の表（slot で引く）
    atlases: Vec<Arc<Atlas>>,   // この描画で使う模様
}

// 1 つのコアが受け持つ行
struct Strip<'a> {
    top: usize,
    width: usize,
    rows: &'a [Vec<Span>],
    setups: &'a [Setup],
    pixels: &'a mut [u32],
    owners: &'a mut [u16],
    depth: &'a mut [u32],
    deep: &'a mut [bool],
    atlases: &'a [Arc<Atlas>],
}

impl Atlas {
    // 画素の位置の色（0x00RRGGBB）。外は端の色
    fn texel(&self, u: i32, v: i32) -> u32 {
        let (u, v) = (u.clamp(0, self.width as i32 - 1) as usize, v.clamp(0, self.height as i32 - 1) as usize);
        let p = self.pixels[v * self.width + u] as u32;
        expand(p >> 11, 5) << 16 | expand(p >> 5 & 63, 6) << 8 | expand(p & 31, 5)
    }
}

// 光（0x00RRGGBB）に模様の色を掛ける。どちらも立方根の尺度なので、掛ければ光と反射率の積になる
fn paint(light: u32, texel: u32) -> u32 {
    let k = |shift: u32| (((light >> shift) & 255) * ((texel >> shift) & 255) * 257 + 32768) >> 16;
    k(16) << 16 | k(8) << 8 | k(0)
}

fn tint(color: [u16; 3]) -> u32 {
    (color[0] as u32 >> 4) << 16 | (color[1] as u32 >> 4) << 8 | color[2] as u32 >> 4
}

impl Strip<'_> {
    // 近くの人物がある帯だけ縦横 2 倍で塗り、細い髪やまつ毛を 4 点の平均で残す。
    // 背景はすでに塗ってあるので、画面全体を描き直さず帯のぶんのメモリだけ使う。
    fn fine(&mut self, faces: &[[u32; 3]], dots: &[Dot]) {
        let width = self.width * 2;
        let mut pixels = alloc::vec![0; self.pixels.len()*4];
        let mut depth = alloc::vec![0; pixels.len()];

        let mut deep = [true; BAND*2];
        for (i, row) in self.pixels.chunks(self.width).enumerate() {
            let start = i*self.width;
            let z = &mut self.depth[start..start+self.width];
            if !core::mem::replace(&mut self.deep[i],true) {
                deepen(z, &self.rows[self.top+i], self.setups, self.top+i);
            }
            for (x, &pixel) in row.iter().enumerate() {
                let p = i*2*width+x*2;
                for j in [p,p+1,p+width,p+width+1] {
                    pixels[j]=pixel;
                    depth[j]=z[x];
                }
            }
        }
        let rows = self.deep.len()*2;
        let mut strip = Strip { top: self.top*2, width, rows: &[], setups: &[], pixels: &mut pixels,
            owners: &mut [], depth: &mut depth, deep: &mut deep[..rows], atlases: self.atlases };
        for face in faces {
            strip.triangle::<true>(face.map(|i| {
                let dot = dots[(i & !MIXED) as usize];
                Dot { x: dot.x*2, y: dot.y*2, ..dot }
            }),face[0]&MIXED!=0);
        }
        for (i, row) in self.pixels.chunks_mut(self.width).enumerate() {
            for (x, pixel) in row.iter_mut().enumerate() {
                let p = i*2*width+x*2;
                let k = i*self.width+x;
                let z = depth[p].max(depth[p+1]).max(depth[p+width]).max(depth[p+width+1]);
                if z > self.depth[k] {
                    // 奥行きが急に変わる手前側にだけ、半画素の細い輪郭を付ける。
                    let sample = |j: usize| {
                        let d = depth[j];
                        if d <= self.depth[k] { return pixels[j]; }
                        let left = if x>0 { depth[j-1] } else {d};
                        let right = if x+1<self.width { depth[j+1] } else {d};
                        let up = if i>0 {depth[j-width]} else {d};
                        let down = if i+1<rows/2 {depth[j+width]} else {d};
                        if left.min(right).min(up).min(down) < d-(d>>5) {
                            mix(pixels[j],0x24152e,103)
                        } else { pixels[j] }
                    };
                    *pixel = mix(mix(sample(p),sample(p+1),128),mix(sample(p+width),sample(p+width+1),128),128);
                    self.depth[k] = z;
                    self.owners[k] = SKY | DONE;
                }
            }
        }
    }

    fn triangle<const FINE_GRID: bool>(&mut self, [a, b, c]: [Dot; 3], mixed: bool) {
        let (bx, by, cx, cy) = ((b.x - a.x) as i64, (b.y - a.y) as i64, (c.x - a.x) as i64, (c.y - a.y) as i64);
        let area = bx * cy - cx * by;
        // 頂点の値 p, q, r が、右と下へ 1/16 画素進むごとに変わる量
        // 小さな三角形は、割り算を 1 回で済ませる（面積の逆数を掛ける）
        let turned = if area < 1 << 20 { (1i64 << 40) / area } else { 0 };
        let part = |num: i64| if turned != 0 && num.unsigned_abs() < 1 << 22 { (num * turned) >> (40 - FINE) } else { slope(num, area) };
        let lean = |p: i64, q: i64, r: i64| (part((q - p) * cy - (r - p) * by), part((r - p) * bx - (q - p) * cx));
        // 行と画素ごとの計算は 32 ビットで行う（32 ビットの CPU では 64 ビットの計算が重い）。
        // 途中であふれても、足し終えた値が収まれば合う。奥行きは、一番大きい頂点が 2^30 に収まるだけ小数を持つ
        let narrow = |(x, y): (i64, i64), drop: u32| ((x >> drop) as i32, (y >> drop) as i32);
        let bits = (a.w.max(b.w).max(c.w).leading_zeros() as i32 - 2).clamp(0, FINE as i32) as u32;
        let deep = narrow(lean(a.w as i64, b.w as i64, c.w as i64), FINE - bits);
        // 色を混ぜる三角形は色を、混ぜない三角形は b と c の重みを運ぶ
        let kinds: [(i32, (i32, i32)); 3] = if mixed {
            [(0, narrow(lean(0, 1, 0), 0)), (0, narrow(lean(0, 0, 1), 0)), (0, (0, 0))]
        } else {
            [0, 1, 2].map(|k| ((a.color[k] as i32) << COLOR, narrow(lean(a.color[k] as i64, b.color[k] as i64, c.color[k] as i64), FINE - COLOR)))
        };
        let steps = kinds.map(|(_, lean)| lean.0.wrapping_mul(16));
        let dw = deep.0.wrapping_mul(16);
        // 模様のある三角形は、光に模様の色を掛ける
        let atlas = if a.atlas == 0 { None } else { self.atlases.get(a.atlas as usize - 1).map(|atlas| &**atlas) };
        let paints = atlas.map(|_| [0, 1].map(|k| ((a.uv[k] as i32) << COLOR, narrow(lean(a.uv[k] as i64, b.uv[k] as i64, c.uv[k] as i64), FINE - COLOR))));
        let flat = [a, b, c].map(|dot| match atlas {
            Some(atlas) => paint(tint(dot.color), atlas.texel(dot.uv[0] >> 4, dot.uv[1] >> 4)),
            None => tint(dot.color),
        });
        let bottom = self.top + self.deep.len();
        for y in first(a.y.min(b.y).min(c.y), bottom).max(self.top)..first(a.y.max(b.y).max(c.y), bottom) {
            let center = (y * 16 + 8) as i32;
            let (mut left, mut right) = (i32::MAX, i32::MIN);
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if (p.y <= center) != (q.y <= center) {
                    // となりの三角形と同じ答えになるよう、上の端から求める
                    let (p, q) = if p.y < q.y { (p, q) } else { (q, p) };
                    let num = (center - p.y) as i64 * (q.x - p.x) as i64;
                    let x = p.x.wrapping_add(if num as i32 as i64 == num { num as i32 / (q.y - p.y) } else { (num / (q.y - p.y) as i64) as i32 });
                    (left, right) = (left.min(x), right.max(x));
                }
            }
            let (from, to) = (first(left, self.width), first(right, self.width));
            if from >= to {
                continue;
            }
            let row = (y - self.top) * self.width;
            if !FINE_GRID && !core::mem::replace(&mut self.deep[y - self.top], true) {
                deepen(&mut self.depth[row..row + self.width], &self.rows[y], self.setups, y);
            }
            let (px, py) = ((from * 16 + 8) as i32 - a.x, center - a.y);
            let at = |first: i32, lean: (i32, i32)| first.wrapping_add(lean.0.wrapping_mul(px)).wrapping_add(lean.1.wrapping_mul(py));
            let mut w = at((a.w as i32) << bits, deep);
            // 輪郭の画素は、掛かっている分だけ混ぜる。となりの三角形が後から覆えば、それで消える
            for (x, cover, w, color) in [(from.wrapping_sub(1), from as i32 * 16 - left, w.wrapping_sub(dw), flat[0]), (to, right - to as i32 * 16, w.wrapping_add(dw.wrapping_mul((to - from) as i32)), flat[1])] {
                if !FINE_GRID && x < self.width && cover > 0 {
                    let behind = self.depth[row + x] as i32;
                    if w >> bits > behind + (behind >> 5) {
                        self.pixels[row + x] = mix(self.pixels[row + x], color, cover.min(16) as u32 * 16);
                    }
                }
            }
            let mut values = kinds.map(|(first, lean)| at(first, lean));
            let (pixels, depth) = (&mut self.pixels[row + from..row + to], &mut self.depth[row + from..row + to]);
            if let (Some(atlas), Some(paints)) = (atlas, paints) {
                let mut uv = paints.map(|(first, lean)| at(first, lean));
                let uv_steps = paints.map(|(_, lean)| lean.0.wrapping_mul(16));
                for (x, (pixel, depth)) in pixels.iter_mut().zip(depth).enumerate() {
                    if w >> bits > *depth as i32 {
                        let light = values.map(|v| (v >> (COLOR + 4)).clamp(0, 255) as u32);
                        *pixel = paint(light[0] << 16 | light[1] << 8 | light[2], atlas.texel(uv[0] >> (COLOR + 4), uv[1] >> (COLOR + 4)));
                        *depth = (w >> bits) as u32;
                        if !FINE_GRID { self.owners[row + from + x] = SKY | DONE; }
                    }
                    w = w.wrapping_add(dw);
                    values = [0, 1, 2].map(|k| values[k].wrapping_add(steps[k]));
                    uv = [0, 1].map(|k| uv[k].wrapping_add(uv_steps[k]));
                }
                continue;
            }
            for (x, (pixel, depth)) in pixels.iter_mut().zip(depth).enumerate() {
                if w >> bits > *depth as i32 {
                    *pixel = if mixed {
                        // 一番近い頂点の色
                        let (wb, wc) = (values[0], values[1]);
                        if wb + wb + wc > 1 << FINE && wb >= wc { flat[1] } else if wc + wc + wb > 1 << FINE { flat[2] } else { flat[0] }
                    } else {
                        let [r, g, b] = values.map(|v| (v >> (COLOR + 4)).clamp(0, 255) as u32);
                        r << 16 | g << 8 | b
                    };
                    *depth = (w >> bits) as u32;
                    if !FINE_GRID { self.owners[row + from + x] = SKY | DONE; }
                }
                w = w.wrapping_add(dw);
                values = [0, 1, 2].map(|k| values[k].wrapping_add(steps[k]));
            }
        }
    }
}
