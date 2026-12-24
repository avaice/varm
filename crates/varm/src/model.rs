// 三角形でできた、動く物の形。描くのは figure
use crate::cast::{Character, COUNT, PAINTED_COUNT, SHINE, TABLE_COUNT, THIGH};
use crate::closeup::Strips;
use crate::math::{Camera, Vec3, v3};
use crate::simd::Cpu;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

const MAGIC: u32 = 0x374D_504B; // "KPM7"
const NONE: u32 = u32::MAX; // 模様のない形
pub(crate) const UNIT: f32 = 0.0005; // 位置の 1 は、この長さ（m）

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
    pub levels: Vec<Vec<u32>>, // 0xFFRRGGBB。0 番が元の大きさで、縦横を半分ずつ縮めていく。使うときに読む絵（closeup）なら空
    pub encoded: Vec<u8>,      // models.bin に入れる PNG か JPEG
}

pub(crate) const SHRINKS: usize = 3; // 模様を縮めた段の数。元の大きさも数える。これより縮めると、となりに並べた切れ端の色が混ざる
const TILED: usize = 6; // 表情の絵の段の数。どの遠さでも同じ絵を使うので、多く縮める。升目の境目は 32 の倍数で、となりの表情とは混ざらない

impl Atlas {
    pub fn read(encoded: Vec<u8>) -> Option<Atlas> {
        let image = image::decode(&encoded, None).ok()?;
        let (width, height) = (image.width as usize, image.height as usize);
        let mut levels: Vec<Vec<u32>> = vec![image.pixels.iter().map(|p| p | 0xFF00_0000).collect()];
        // 正方形でない絵は、表情を升目に並べた物
        for level in 1..if width == height { SHRINKS } else { TILED } {
            let (from, wide) = (&levels[level - 1], width >> (level - 1));
            let (half, tall) = (width >> level, height >> level);
            let small = (0..half * tall).map(|i| {
                let at = i / half * 2 * wide + i % half * 2;
                let four = [from[at], from[at + 1], from[at + wide], from[at + wide + 1]];
                [24, 16, 8, 0].iter().map(|shift| (four.iter().map(|p| p >> shift & 255).sum::<u32>() + 2) / 4 << shift).sum()
            }).collect();
            levels.push(small);
        }
        crisp(&mut levels, width);
        Some(Atlas { width, height, levels, encoded })
    }

    // 描くための絵。途中から読める JPEG は大きいので、使うときまで読まずに持つ。small なら、それは使わず、ほかの大きい絵も半分の大きさで持つ
    fn lazy(encoded: &[u8], small: bool) -> Option<Atlas> {
        match Strips::new(encoded) {
            Some(Strips { width, height, .. }) => Some(Atlas { width, height, levels: Vec::new(), encoded: if small { Vec::new() } else { encoded.to_vec() } }),
            // 描くだけなら、読んだ後の JPEG は要らない（書き出すのは、cast ファイルから作るときだけ）
            None => Atlas::read(encoded.to_vec()).map(|mut atlas| {
                if small && atlas.width == atlas.height && atlas.width > 256 {
                    atlas.levels.remove(0);
                    (atlas.width, atlas.height) = (atlas.width / 2, atlas.height / 2);
                }
                Atlas { encoded: Vec::new(), ..atlas }
            }),
        }
    }
}

// 縮めた絵の、まわりとの色の差を強める。離れた顔の目は 2〜3 画素しかなく、ただの平均では肌の色に溶けて見えなくなる。服の柄も同じ。
// 元になった 4 画素の色の範囲は越えないので、もともとなかった明るい縁などは出ない
fn crisp(levels: &mut [Vec<u32>], width: usize) {
    const GAIN: i32 = 2;
    // 直す前の、1 つ細かい段
    let mut from = levels[0].clone();
    for (level, picture) in levels.iter_mut().enumerate().skip(1) {
        let (wide, tall) = (width >> level, picture.len() / (width >> level));
        let plain = picture.clone();
        for (i, p) in picture.iter_mut().enumerate() {
            let (x, y) = (i % wide, i / wide);
            let four = [0, 1, wide * 2, wide * 2 + 1].map(|d| from[(y * wide * 2 + x) * 2 + d]);
            let (up, down, left, right) = (y.saturating_sub(1) * wide, (y + 1).min(tall - 1) * wide, x.saturating_sub(1), (x + 1).min(wide - 1));
            let row = y * wide;
            *p = [24, 16, 8, 0].iter().map(|shift| {
                let at = |i: usize| (plain[i] >> shift & 255) as i32;
                let near = (at(up + x) + at(down + x) + at(row + left) + at(row + right)) * 2 + at(up + left) + at(up + right) + at(down + left) + at(down + right) + at(i) * 4;
                let (low, high) = four.iter().map(|p| (p >> shift & 255) as i32).fold((255, 0), |(low, high), v| (low.min(v), high.max(v)));
                ((at(i) + (at(i) * 16 - near) * GAIN / 16).clamp(low, high) as u32) << shift
            }).sum();
        }
        from = plain;
    }
}

#[derive(Default)]
pub struct Mesh {
    pub corners: Vec<Corner>, // 読み込んだ形のうち、描くだけのものでは空。count と corner で読む
    total: usize,             // 作ったときの、頂点の数
    pub faces: Vec<[u16; 3]>, // 表から見て、法線が (b - a) × (c - a) の向き
    pub middle: Vec3,         // 形を包む球
    pub reach: f32,
    pub atlas: Option<Arc<Atlas>>, // あれば、材質の色の代わりに模様を塗る
    pub(crate) texel: f32,         // 模様の 1 画素の大きさ（m）
    pub(crate) fours: Vec<Four>,   // corners を、まとめて計算できるように並べ直したもの
    pub(crate) sides: Vec<[u16; 3]>, // 面の辺 (a, b)、(b, c)、(c, a) の向こう側の面。なければ EDGE
    pub(crate) loose: Vec<(u16, u8)>, // 向こう側の面が、別の面と組になっている辺（面の番号と、何番目の辺か）。3 枚以上の面が集まる所にある
}

pub(crate) const EDGE: u16 = u16::MAX;

// 頂点 4 つ。位置は UNIT、法線は 1/127、模様の位置は 1/65536
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub(crate) struct Four {
    pub at: [[i16; 4]; 3],
    pub normal: [[i16; 4]; 3],
    pub shade: [i16; 4], // 255 で 1
    pub uv: [[u16; 4]; 2],
    pub stuff: [u8; 4],
}

// 頂点 4 つの、動かした後の位置（形の座標、m）
#[derive(Clone, Copy, Default)]
#[repr(C, align(16))]
pub struct Moved(pub [[f32; 4]; 3]);

// 描く前に、形の頂点を動かすもの。1 点を動かす関数は、そのまま使える
pub trait Shape {
    fn bend(&self, points: &mut [Moved], cpu: Cpu);
}

impl<F: Fn(Vec3) -> Vec3> Shape for F {
    fn bend(&self, points: &mut [Moved], _: Cpu) {
        for Moved([x, y, z]) in points {
            for i in 0..4 {
                Vec3 { x: x[i], y: y[i], z: z[i] } = self(v3(x[i], y[i], z[i]));
            }
        }
    }
}

impl Mesh {
    pub fn painted(corners: Vec<Corner>, faces: Vec<[u16; 3]>, atlas: Arc<Atlas>) -> Mesh {
        // 模様の 1 画素の大きさは、面積の比から求める
        let (mut real, mut flat) = (0.0, 1e-9);
        for face in &faces {
            let [a, b, c] = face.map(|i| &corners[i as usize]);
            real += (b.at - a.at).cross(c.at - a.at).length();
            let uv = |p: &Corner, k: usize| (p.uv[k] as f32 - a.uv[k] as f32) / 65536.0 * [atlas.width, atlas.height][k] as f32;
            flat += (uv(b, 0) * uv(c, 1) - uv(c, 0) * uv(b, 1)).abs();
        }
        Mesh { atlas: Some(atlas), texel: libm::sqrtf(real / flat), ..Mesh::new(corners, faces) }
    }

    pub fn new(corners: Vec<Corner>, faces: Vec<[u16; 3]>) -> Mesh {
        let low = |pick: fn(&Corner) -> f32| corners.iter().map(pick).fold(f32::MAX, f32::min);
        let high = |pick: fn(&Corner) -> f32| corners.iter().map(pick).fold(f32::MIN, f32::max);
        let middle = v3(low(|c| c.at.x) + high(|c| c.at.x), low(|c| c.at.y) + high(|c| c.at.y), low(|c| c.at.z) + high(|c| c.at.z)) * 0.5;
        let reach = corners.iter().map(|c| (c.at - middle).length()).fold(0.0, f32::max);
        let middle = if corners.is_empty() { Vec3::default() } else { middle };
        let fours = corners.chunks(4).map(|four| {
            // 足りない分は、最後の頂点を繰り返す
            let four: [&Corner; 4] = core::array::from_fn(|i| &four[i.min(four.len() - 1)]);
            let place = |v: f32| libm::roundf(v / UNIT) as i16;
            let side = |v: f32| libm::roundf(v * 127.0) as i16;
            Four {
                at: [four.map(|c| place(c.at.x)), four.map(|c| place(c.at.y)), four.map(|c| place(c.at.z))],
                normal: [four.map(|c| side(c.normal.x)), four.map(|c| side(c.normal.y)), four.map(|c| side(c.normal.z))],
                shade: four.map(|c| libm::roundf(c.shade * 255.0) as i16),
                uv: [four.map(|c| c.uv[0]), four.map(|c| c.uv[1])],
                stuff: four.map(|c| c.stuff),
            }
        }).collect();
        let (sides, loose) = sides(&corners, &faces);
        Mesh { total: corners.len(), corners, faces, middle, reach, atlas: None, texel: 0.0, fours, sides, loose }
    }
}

impl Mesh {
    // 頂点の数
    pub fn count(&self) -> usize {
        if self.corners.is_empty() { self.total } else { self.corners.len() }
    }

    // i 番目の頂点
    pub fn corner(&self, i: usize) -> Corner {
        if let Some(corner) = self.corners.get(i) {
            return *corner;
        }
        let (four, k) = (&self.fours[i / 4], i % 4);
        let vec = |v: &[[i16; 4]; 3], unit: f32| v3(v[0][k] as f32, v[1][k] as f32, v[2][k] as f32) * unit;
        Corner { at: vec(&four.at, UNIT), normal: vec(&four.normal, 1.0 / 127.0), stuff: four.stuff[k], shade: four.shade[k] as f32 / 255.0, uv: [four.uv[0][k], four.uv[1][k]] }
    }
}

// 面ごとに、辺の向こう側の面を探す（Mesh の sides と loose）。模様の継ぎ目で分かれた頂点も、位置が同じなら同じ点とみなす
fn sides(corners: &[Corner], faces: &[[u16; 3]]) -> (Vec<[u16; 3]>, Vec<(u16, u8)>) {
    const NONE: u32 = u32::MAX;
    let hash = |v: u64, bits: u32| (v.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize;
    // 位置ごとの、最初の頂点の番号
    let bits = (corners.len() * 2).next_power_of_two().trailing_zeros().max(4);
    let mut table = vec![NONE; 1 << bits];
    let same: Vec<u32> = corners.iter().enumerate().map(|(i, c)| {
        let key = |v: f32| (libm::roundf(v / UNIT) as i64 & 0xF_FFFF) as u64;
        let own = key(c.at.x) << 40 | key(c.at.y) << 20 | key(c.at.z);
        let mut at = hash(own, bits);
        loop {
            match table[at] {
                NONE => {
                    table[at] = i as u32;
                    return i as u32;
                }
                other if corners[other as usize].at == c.at => return other,
                _ => at = (at + 1) & ((1 << bits) - 1),
            }
        }
    }).collect();
    // 辺 (a, b) を持つ面を、向きが逆の辺 (b, a) から引く
    let bits = (faces.len() * 6).next_power_of_two().trailing_zeros().max(4);
    let mut edges: Vec<(u32, u32, u32)> = vec![(NONE, NONE, NONE); 1 << bits];
    let ends = |face: &[u16; 3], k: usize| (same[face[k] as usize], same[face[(k + 1) % 3] as usize]);
    let start = |(a, b): (u32, u32)| hash((a as u64) << 32 | b as u64, bits);
    let mut loose = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        for k in 0..3 {
            let edge = ends(face, k);
            let (mut at, mut first) = (start(edge), true);
            while edges[at].2 != NONE {
                first &= (edges[at].0, edges[at].1) != edge;
                at = (at + 1) & ((1 << bits) - 1);
            }
            edges[at] = (edge.0, edge.1, i as u32);
            // 組になるのは、それぞれの向きの最初の面どうし
            if !first {
                loose.push((i as u16, k as u8));
            }
        }
    }
    let sides = faces.iter().map(|face| core::array::from_fn(|k| {
        let (a, b) = ends(face, k);
        let mut at = start((b, a));
        loop {
            match edges[at] {
                (.., NONE) => return EDGE,
                (p, q, other) if (p, q) == (b, a) => return other.min(EDGE as u32) as u16,
                _ => at = (at + 1) & ((1 << bits) - 1),
            }
        }
    })).collect();
    (sides, loose)
}

pub const LEVELS: usize = 8; // 描く形の段階の数。細かい形から粗い形まで。最後の段は、床に映る景色だけに使う
pub const HIT: usize = LEVELS; // 弾を当てる形。見た目を変えても、当たり方は変えない
pub const SHAPES: usize = LEVELS + 1;
pub type Part = [Mesh; SHAPES];

pub struct Models(pub Vec<Part>);

impl Models {
    pub fn read(data: &[u8]) -> Option<Models> {
        Models::all(data, false)
    }

    // 使えるメモリが 256MiB しかない機械のために、人物の絵を小さくして持つ
    pub fn small(data: &[u8]) -> Option<Models> {
        Models::all(data, true)
    }

    fn all(data: &[u8], small: bool) -> Option<Models> {
        let count = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?) as usize;
        match count {
            COUNT | PAINTED_COUNT | TABLE_COUNT => Models::sized(data, count, small),
            _ => None,
        }
    }

    // 腿の部品の番号。色を塗った腿がなければ、みんなと同じ物
    pub fn thigh(&self, who: Character) -> usize {
        let own = who.painted_thigh();
        if self.0.get(own).is_some_and(|part| !part[0].faces.is_empty()) { own } else { THIGH }
    }

    // 部品が count 個の Models（兵士のほかの形にも使う）
    pub fn parts(data: &[u8], count: usize) -> Option<Models> {
        Models::sized(data, count, false)
    }

    fn sized(data: &[u8], count: usize, small: bool) -> Option<Models> {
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
            Atlas::lazy(bytes(&mut data, len)?, small).map(Arc::new)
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
            for (level, slot) in part.iter_mut().enumerate() {
                *slot = mesh(&mut data)?;
                // 描くだけの形は、まとめて計算する並び（fours）だけを持つ
                if level != HIT {
                    slot.corners = Vec::new();
                }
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
            data.extend_from_slice(&(mesh.count() as u32).to_le_bytes());
            data.extend_from_slice(&(mesh.faces.len() as u32).to_le_bytes());
            data.extend_from_slice(&atlas.to_le_bytes());
            for c in (0..mesh.count()).map(|i| mesh.corner(i)) {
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
