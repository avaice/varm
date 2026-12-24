// 焼いたマップのデータ。bake が書き、ゲームが読む
use crate::air::Air;
use crate::baked::{self, BLOCK, CELLS, SHIFTS, cells, points};
use crate::glow::Glow;
use crate::lanes::{Job, Lanes};
use crate::light::{Sky, cbrt};
use crate::detail::{Detail, SPAN};
use crate::math::{Vec3, v3};
use crate::minimap::Minimap;
use crate::simd::Cpu;
use crate::squash;
use crate::sunlit::Sunlit;
use crate::surface::fineness;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use compression::deflate::Deflate;
use compression::inflate::{Format, Inflate};

const MAGIC: u32 = 0x4253_504B; // "KPSB"

// 材質の表面の様子
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Skin {
    pub grain: Grain,
    pub gloss: f32, // つや。1 なら鏡のように映り込む
}

impl Skin {
    // 表面に映る光の割合（浅い角度で見たときの上限）の 3 乗根。ワックスや水の膜は薄くてもよく映るので、小さい値から立ち上げる
    pub fn mirror(&self) -> f32 {
        libm::cbrtf(1.0 - libm::expf(-6.0 * self.gloss))
    }
}

// 模様の画素より細かい凹凸の種類。近くで見た面がぼやけないよう、絵を作るときに重ねる
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Grain {
    #[default]
    None, // 看板や画面
    Stone, // コンクリートや漆喰
    Metal,
    Wood,
    Cloth,
    Soil, // 土や雪
}

impl Grain {
    pub const ALL: [Grain; 6] = [Grain::None, Grain::Stone, Grain::Metal, Grain::Wood, Grain::Cloth, Grain::Soil];
}

// 横 wide、縦 tall 画素（どちらも 2 の累乗）の、並べてつながる模様。1 画素は 高さ << 24 | R << 16 | G << 8 | B で、
// 色は反射率の 3 乗根（1 が 255）。3 乗根なら、light::encode した光との積が、そのまま面の色になる
pub struct Texture {
    pub wide: usize,
    pub tall: usize,
    pub bump: f32, // 凹凸の強さ
    pub skin: Skin,
    pub tone: Vec3, // 平均の反射率
    pub texels: Vec<u32>,
    pub(crate) detail: Option<Detail>, // texels よりさらに 2 倍細かい段。目の前で見るときに使う
    pub glow: Option<Glow>,            // 自分で光る材質の、光る強さ
}

const THIN: usize = 128; // 横がこれ以上の模様は、一番細かい段を Detail で持つ

impl Texture {
    // 高さは、明るい所を高いとみなして作る。ファイルには色だけを入れる
    pub fn new((wide, tall): (usize, usize), bump: f32, skin: Skin, colors: impl Iterator<Item = [u8; 3]>) -> Texture {
        let texels: Vec<u32> = colors.map(|[r, g, b]| {
            let high = (r as u32 * 77 + g as u32 * 150 + b as u32 * 29) >> 8;
            high << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
        }).collect();
        // 平均は、とびとびに拾った画素で見積もる
        let part = |v: u32| (v & 255) as f32 / 255.0;
        let some = texels.iter().step_by(67).map(|p| [p >> 16, p >> 8, *p].map(part)).map(|[r, g, b]| v3(r * r * r, g * g * g, b * b * b));
        let tone = some.fold(Vec3::default(), |sum, color| sum + color) * (1.0 / texels.len().div_ceil(67).max(1) as f32);
        Texture { wide, tall, bump, skin, tone, texels, detail: None, glow: None }
    }

    pub fn colors(&self) -> impl Iterator<Item = [u8; 3]> + '_ {
        self.texels.iter().map(|texel| [(texel >> 16) as u8, (texel >> 8) as u8, *texel as u8])
    }

    // 縦横を半分に縮めたもの。縦か横が 1 画素なら None
    pub fn half(&self) -> Option<Texture> {
        (self.wide > 1 && self.tall > 1).then(|| Texture {
            wide: self.wide / 2,
            tall: self.tall / 2,
            bump: self.bump * 0.5,
            skin: self.skin,
            tone: self.tone,
            texels: Cpu::detect().run(Half(self)),
            detail: None,
            glow: None,
        })
    }

    // 一番細かい段を、半分の絵との差で持つ形にする
    pub(crate) fn thin(self) -> Texture {
        match self.half() {
            Some(half) if self.wide >= THIN => Texture { detail: Some(Detail::new(&self.texels, &half.texels, self.wide)), ..half },
            _ => self,
        }
    }

    // 一番細かい段まで戻した絵の、横と縦の画素の数と、画素。GPU に送るときに使う
    pub fn finest(&self) -> ((usize, usize), Vec<u32>) {
        match &self.detail {
            Some(detail) => ((self.wide * 2, self.tall * 2), Cpu::detect().run(Whole(self, detail))),
            None => ((self.wide, self.tall), self.texels.clone()),
        }
    }

    // data は JPEG か PNG
    fn read(size: (usize, usize), bump: f32, skin: Skin, data: &[u8]) -> Option<Texture> {
        let image = image::decode(data, None).ok()?;
        if image.pixels.is_empty() || (image.width as usize, image.height as usize) != size {
            return None;
        }
        Some(Texture::new(size, bump, skin, image.pixels.iter().map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])))
    }
}

struct Whole<'a>(&'a Texture, &'a Detail);

impl Job for Whole<'_> {
    type Out = Vec<u32>;
    #[inline(always)]
    fn run<L: Lanes>(self) -> Vec<u32> {
        let Whole(Texture { wide, tall, texels, .. }, detail) = self;
        let mut out = Vec::with_capacity(texels.len() * 4);
        let mut part = [0u32; SPAN];
        for y in 0..tall * 2 {
            for x in (0..wide * 2).step_by(THIN) {
                detail.row::<L>(texels, (*wide, *tall), y, x, THIN, &mut part);
                out.extend_from_slice(&part[..THIN]);
            }
        }
        out
    }
}

// 上下左右との差を足す割合（32 分の 1 単位）。4 倍の細かさで描いてから縮めた絵と、模様のはっきりした度合いが同じくらいになる
const KEEN: i16 = 3;

// 模様を半分に縮める。色は、明るさに直してから平均する
struct Half<'a>(&'a Texture);

impl Job for Half<'_> {
    type Out = Vec<u32>;
    #[inline(always)]
    fn run<L: Lanes>(self) -> Vec<u32> {
        let Texture { wide, tall, texels, .. } = self.0;
        assert!(texels.len() == wide * tall);
        // 高さ（一番上の 8 ビット）は、そのまま平均する
        let high = L::set32([0, 0, 0, !0]);
        let mut out = Vec::with_capacity(texels.len() / 4);
        for (above, below) in texels.chunks_exact(wide * 2).map(|rows| rows.split_at(*wide)) {
            for (a, b) in above.as_chunks::<2>().0.iter().zip(below.as_chunks::<2>().0) {
                let mut sum = L::zero();
                for texel in [a[0], a[1], b[0], b[1]] {
                    let v = L::low8(L::set32([texel as i32, 0, 0, 0]), L::zero());
                    let v = L::small(L::low16(v, L::zero()));
                    sum = L::addf(sum, L::pick(high, v, L::mulf(L::mulf(v, v), v)));
                }
                let mean = L::mulf(sum, L::allf(0.25));
                let v = L::whole(L::addf(L::pick(high, mean, cbrt::<L>(mean, 1.0)), L::allf(0.5)));
                let v = L::pack32(v, v);
                out.push(L::low32(L::pack16(v, v)));
            }
        }
        // 平均して鈍った分を、上下左右の画素との差を足して戻す
        let (wide, tall) = (wide / 2, tall / 2);
        if wide < 4 {
            return out;
        }
        let (mut crisp, mut line) = (Vec::with_capacity(out.len()), Vec::with_capacity(wide + 2));
        for y in 0..tall {
            let row = |y: usize| &out[(y & (tall - 1)) * wide..][..wide];
            let (above, here, below) = (row(y + tall - 1), row(y), row(y + 1));
            line.clear();
            line.push(here[wide - 1]);
            line.extend_from_slice(here);
            line.push(here[0]);
            for x in (0..wide).step_by(4) {
                let load = |row: &[u32]| unsafe { L::load(row[x..][..4].as_ptr().cast()) };
                let (v, left, right, above, below) = (load(here), load(&line), load(&line[2..]), load(above), load(below));
                let part = |v: L::V, left: L::V, right: L::V, above: L::V, below: L::V| {
                    let around = L::add16(L::add16(left, right), L::add16(above, below));
                    let gap = L::sub16(L::shl16::<2>(v), around);
                    L::add16(v, L::sar16::<5>(L::add16(L::mul16(gap, L::all16(KEEN)), L::all16(16))))
                };
                let (low, up) = (|v: L::V| L::low8(v, L::zero()), |v: L::V| L::up8(v, L::zero()));
                let v = L::pack16(part(low(v), low(left), low(right), low(above), low(below)), part(up(v), up(left), up(right), up(above), up(below)));
                crisp.extend_from_slice(&L::get32(v));
            }
        }
        crisp
    }
}

pub const MAX_FACES: usize = 0x7FF6; // 描画で、面の番号を 15 ビットで持つ。上の 10 個は、空と、描かない所と、煙に使う
pub const MAX_LENGTH: f32 = 200.0; // 面の一辺（m）

#[derive(Clone)]
pub struct Face {
    pub points: Vec<Vec3>,
    pub normal: Vec3,
    pub distance: f32, // normal · 点
    pub origin: Vec3,  // 面の上の座標 (0, 0) の位置
    pub s: Vec3,
    pub t: Vec3,
    pub width: f32, // s 方向の長さ（m）
    pub height: f32,
    pub texture: usize,
    pub uv: [f32; 4], // 模様の位置 = uv[0] + s * uv[1], uv[2] + t * uv[3]（1 で模様 1 枚分）
    pub emit: Vec3,   // 光っている面の色
    pub light: usize, // Scene::blocks の中の始まり
}

// 当たり判定に使う凸の立体。点 p が中にあるのは、全部の面で normal · p < distance のとき
#[derive(Clone)]
pub struct Solid {
    pub planes: Vec<(Vec3, f32)>,
    pub min: Vec3,
    pub max: Vec3,
}

impl Solid {
    // from から dir へ進んで、limit より手前でこの立体に入る所
    fn enter(&self, from: Vec3, dir: Vec3, back: Vec3, limit: f32) -> Option<Hit> {
        // 外側の箱に当たらなければ、調べない
        let (mut near, mut far) = (0.0f32, limit);
        for (from, back, min, max) in [(from.x, back.x, self.min.x, self.max.x), (from.y, back.y, self.min.y, self.max.y), (from.z, back.z, self.min.z, self.max.z)] {
            let (a, b) = ((min - from) * back, (max - from) * back);
            if back.is_infinite() {
                if from < min || from > max {
                    far = -1.0;
                }
            } else {
                (near, far) = (near.max(a.min(b)), far.min(a.max(b)));
            }
        }
        if near > far {
            return None;
        }
        let (mut enter, mut exit, mut normal) = (0.0f32, limit, None);
        for (n, d) in &self.planes {
            let (speed, gap) = (n.dot(dir), d - n.dot(from));
            if speed < -1e-9 {
                if gap / speed > enter {
                    (enter, normal) = (gap / speed, Some(*n));
                }
            } else if speed > 1e-9 {
                exit = exit.min(gap / speed);
            } else if gap < 0.0 {
                exit = -1.0;
            }
        }
        normal.filter(|_| enter < exit).map(|normal| Hit { far: enter, normal })
    }
}

// 立体と面を、上から見た升目に分けたもの。光線の通る升や、点のある升だけを調べるのに使う
#[derive(Default)]
pub struct Index {
    corner: (f32, f32), // 一番小さい x と z
    cell: f32,          // 升の一辺
    wide: usize,
    tall: usize,
    solids: Vec<Vec<u16>>, // 升ごとの番号（小さい順）
    faces: Vec<Vec<u16>>,
}

impl Index {
    pub fn new(solids: &[Solid], faces: &[Face]) -> Index {
        const EDGE: f32 = 0.05; // 升の境目のものは、両方の升に入れる
        let boxes = |points: &[Vec3]| points.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| (b.0.min(p.x), b.1.min(p.z), b.2.max(p.x), b.3.max(p.z)));
        let solid_boxes: Vec<_> = solids.iter().map(|s| boxes(&[s.min, s.max])).collect();
        let face_boxes: Vec<_> = faces.iter().map(|f| boxes(&f.points)).collect();
        let all = solid_boxes.iter().chain(&face_boxes).fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, o| (b.0.min(o.0), b.1.min(o.1), b.2.max(o.2), b.3.max(o.3)));
        if all.0 > all.2 || solids.len() > u16::MAX as usize || faces.len() > u16::MAX as usize {
            return Index::default();
        }
        let corner = (all.0 - EDGE * 2.0, all.1 - EDGE * 2.0);
        let (long, deep) = (all.2 + EDGE * 2.0 - corner.0, all.3 + EDGE * 2.0 - corner.1);
        let cell = (long.max(deep) / 96.0).max(3.0);
        let count = |length: f32| (length / cell) as usize + 1;
        let mut index = Index { corner, cell, wide: count(long), tall: count(deep), solids: Vec::new(), faces: Vec::new() };
        let fill = |boxes: &[(f32, f32, f32, f32)]| {
            let mut lists = alloc::vec![Vec::new(); index.wide * index.tall];
            for (i, b) in boxes.iter().enumerate() {
                let ((left, top), (right, bottom)) = (index.cell(b.0 - EDGE, b.1 - EDGE), index.cell(b.2 + EDGE, b.3 + EDGE));
                for z in top..=bottom {
                    for x in left..=right {
                        lists[z * index.wide + x].push(i as u16);
                    }
                }
            }
            lists
        };
        (index.solids, index.faces) = (fill(&solid_boxes), fill(&face_boxes));
        index
    }

    // (x, z) のある升。外なら、一番近い升
    fn cell(&self, x: f32, z: f32) -> (usize, usize) {
        let at = |v: f32, from: f32, count: usize| (((v - from) / self.cell).max(0.0) as usize).min(count - 1);
        (at(x, self.corner.0, self.wide), at(z, self.corner.1, self.tall))
    }

    // from から dir へ、光線の通る升を手前から順にたどり、中の立体の番号で check を呼ぶ。
    // check は、そこまでに見つかった一番近い当たりまでの距離を返す。その先の升は調べない
    fn walk(&self, from: Vec3, dir: Vec3, limit: f32, any: bool, check: &mut impl FnMut(usize) -> f32) {
        // 升目の外から来る光線は、升目に入る所から始める
        let (mut start, mut end) = (0.0f32, limit);
        for (from, dir, low, high) in [(from.x, dir.x, self.corner.0, self.corner.0 + self.cell * self.wide as f32), (from.z, dir.z, self.corner.1, self.corner.1 + self.cell * self.tall as f32)] {
            if dir.abs() < 1e-12 {
                if from < low || from > high {
                    return;
                }
            } else {
                let (a, b) = ((low - from) / dir, (high - from) / dir);
                (start, end) = (start.max(a.min(b)), end.min(a.max(b)));
            }
        }
        if start > end {
            return;
        }
        let (mut x, mut z) = self.cell(from.x + dir.x * start, from.z + dir.z * start);
        // 次の升の境目までの距離と、升 1 つ分の距離
        let side = |from: f32, dir: f32, corner: f32, at: usize| {
            if dir.abs() < 1e-12 {
                return (f32::MAX, f32::MAX);
            }
            let edge = corner + self.cell * (at + (dir > 0.0) as usize) as f32;
            ((edge - from) / dir, self.cell / dir.abs())
        };
        let ((mut next_x, step_x), (mut next_z, step_z)) = (side(from.x, dir.x, self.corner.0, x), side(from.z, dir.z, self.corner.1, z));
        // 同じ立体を 2 度調べない
        let mut done = [0u64; 64];
        let (mut limit, mut enter) = (limit, start);
        // 境目の計算の誤差の分、少し先の升まで見る
        while enter <= limit + 1e-3 {
            for index in self.solids[z * self.wide + x].iter().map(|index| *index as usize) {
                let (word, bit) = (index / 64 % 64, 1u64 << (index % 64));
                if index < 64 * 64 && done[word] & bit != 0 {
                    continue;
                }
                done[word] |= bit;
                let found = check(index);
                if found < limit {
                    limit = found;
                    if any {
                        return;
                    }
                }
            }
            if next_x < next_z {
                enter = next_x;
                next_x += step_x;
                x = if dir.x > 0.0 { x + 1 } else { x.wrapping_sub(1) };
            } else {
                enter = next_z;
                next_z += step_z;
                z = if dir.z > 0.0 { z + 1 } else { z.wrapping_sub(1) };
            }
            if x >= self.wide || z >= self.tall {
                return;
            }
        }
    }
}

pub const ROOM: f32 = 2.0; // 見える面の一覧を持つ、区画の一辺（m）
const NONE: u32 = u32::MAX;

// 目のある区画ごとの、見える面の一覧
#[derive(Default)]
pub struct Vis {
    pub corner: Vec3,      // 一番小さい x, y, z
    pub size: [usize; 3],  // 区画の数
    pub rooms: Vec<u32>,   // 区画ごとの、一覧の番号。人のいられない区画は u32::MAX
    pub bits: Vec<u32>,    // 一覧 1 つは、面 1 つを 1 ビットにした words 個
}

impl Vis {
    // 一覧 1 つの長さ
    pub fn words(faces: usize) -> usize {
        faces.div_ceil(32)
    }

    // p のある区画の番号
    pub fn room(&self, p: Vec3) -> Option<usize> {
        let at = [p.x - self.corner.x, p.y - self.corner.y, p.z - self.corner.z].map(|v| libm::floorf(v / ROOM));
        (0..3).all(|i| at[i] >= 0.0 && (at[i] as usize) < self.size[i]).then(|| (at[2] as usize * self.size[1] + at[1] as usize) * self.size[0] + at[0] as usize)
    }
}

// 始まる場所
pub struct Spawn {
    pub at: Vec3, // 足元
    pub yaw: f32,
}

// 足元が入ると、となりのマップへ移る所。両側のマップは座標が共通で、境目のまわりは同じ形
pub struct Link {
    pub to: String, // マップの名前
    pub min: Vec3,
    pub max: Vec3,
}

impl Link {
    fn holds(&self, p: Vec3) -> bool {
        p.x >= self.min.x && p.y >= self.min.y && p.z >= self.min.z && p.x <= self.max.x && p.y <= self.max.y && p.z <= self.max.z
    }
}

// 弾や視線の当たった所
pub struct Hit {
    pub far: f32,
    pub normal: Vec3,
}

pub struct Scene {
    pub sun: Vec3, // 太陽の方向
    pub sky: Sky,
    pub attack: Vec<Spawn>, // 1 つ以上ある
    pub defend: Vec<Spawn>,
    pub sites: Vec<(Vec3, Vec3)>, // 爆弾を置ける場所
    pub links: Vec<Link>,
    pub textures: Vec<Texture>,
    pub faces: Vec<Face>,
    pub solids: Vec<Solid>,
    pub blocks: Vec<u32>, // 焼いた光のまとまり。points の中の始まり（点の数）<< 3 | 点の粗さ
    pub points: Vec<u32>, // 1 点は 3 方向で、light::squeeze した色
    pub vis: Vis,
    pub index: Index,
    pub sunlit: Sunlit, // 日の光の当たる面。影を落とすときに使う
    pub minimap: Option<Minimap>, // 手書きのミニマップ。なければ None
    pub dome: Vec<u8>, // 空の絵の JPEG（dome）。なければ空
    pub air: Arc<Air>, // 空気の明るさ
}

struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.data.split_at_checked(len)?;
        self.data = rest;
        Some(head)
    }
    fn u32(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?)) }
    fn f32(&mut self) -> Option<f32> { Some(f32::from_bits(self.u32()?)) }
    fn spawn(&mut self) -> Option<Spawn> { Some(Spawn { at: self.vec()?, yaw: self.f32()? }) }
    fn vec(&mut self) -> Option<Vec3> { Some(v3(self.f32()?, self.f32()?, self.f32()?)) }
    fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.u32()?;
        // 伸ばしながら足すと、余分に確保したまま残る
        let mut list = Vec::with_capacity((count as usize).min(self.data.len() / 4));
        for _ in 0..count {
            list.push(read(self)?);
        }
        Some(list)
    }
}

#[derive(Default)]
struct Writer {
    data: Vec<u8>,
}

impl Writer {
    fn u32(&mut self, v: usize) { self.data.extend_from_slice(&(v as u32).to_le_bytes()) }
    fn f32(&mut self, v: f32) { self.data.extend_from_slice(&v.to_le_bytes()) }
    fn vec(&mut self, v: Vec3) { [v.x, v.y, v.z].into_iter().for_each(|v| self.f32(v)) }
    fn list<T>(&mut self, list: &[T], mut write: impl FnMut(&mut Self, &T)) {
        self.u32(list.len());
        list.iter().for_each(|item| write(self, item));
    }
}

// 元の長さが size の、圧縮したデータ
pub(crate) fn unpack(data: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    out.try_reserve_exact(size).ok()?;
    let (mut inflate, mut over) = (Inflate::new(Format::Zlib), false);
    inflate.feed(data, &mut |chunk| {
        over |= out.len() + chunk.len() > size;
        if !over {
            out.extend_from_slice(chunk);
        }
    }).ok()?;
    inflate.finish().ok()?;
    (!over).then_some(out)
}

impl Scene {
    pub fn read(data: &[u8]) -> Option<Scene> {
        let (data, minimap) = Minimap::split(data);
        let (data, dome) = crate::dome::split(data);
        let (data, air) = crate::air::split(data);
        let mut r = Reader { data };
        if r.u32()? != MAGIC {
            return None;
        }
        let sun = r.vec()?;
        let sky = Sky { horizon: r.vec()?, zenith: r.vec()?, glow: r.vec()? };
        let (attack, defend) = (r.list(Reader::spawn)?, r.list(Reader::spawn)?);
        let sites = r.list(|r| Some((r.vec()?, r.vec()?)))?;
        let links = r.list(|r| {
            let len = r.u32()? as usize;
            Some(Link { to: core::str::from_utf8(r.bytes(len)?).ok()?.into(), min: r.vec()?, max: r.vec()? })
        })?;
        let pictures = r.list(|r| {
            let size = r.u32()? as usize;
            let size = (size & 0xFFFF, size >> 16);
            let (bump, gloss) = (r.f32()?, r.f32()?);
            let grain = *Grain::ALL.get(r.u32()? as usize)?;
            let most = r.f32()?;
            let glow = if most > 0.0 && size.0 * size.1 > 0 {
                let size = Glow::size(size);
                Some(Glow::new(size, r.bytes(size.0 * size.1)?.iter().map(|v| (*v as f32 / 255.0) * (*v as f32 / 255.0) * most).collect()))
            } else {
                None
            };
            let len = r.u32()? as usize;
            Some((size, bump, Skin { grain, gloss }, glow, r.bytes(len)?))
        })?;
        let (size, len) = (r.u32()? as usize, r.u32()? as usize);
        let shape = unpack(r.bytes(len)?, size)?;
        let light = r.data;
        let mut r = Reader { data: &shape };
        let mut scene = Scene {
            sun,
            sky,
            attack,
            defend,
            sites,
            links,
            textures: Vec::with_capacity(pictures.len()),
            faces: r.list(|r| {
                Some(Face {
                    points: r.list(Reader::vec)?,
                    normal: r.vec()?,
                    distance: r.f32()?,
                    origin: r.vec()?,
                    s: r.vec()?,
                    t: r.vec()?,
                    width: r.f32()?,
                    height: r.f32()?,
                    texture: r.u32()? as usize,
                    uv: [r.f32()?, r.f32()?, r.f32()?, r.f32()?],
                    emit: r.vec()?,
                    light: r.u32()? as usize,
                })
            })?,
            solids: r.list(|r| Some(Solid { planes: r.list(|r| Some((r.vec()?, r.f32()?)))?, min: r.vec()?, max: r.vec()? }))?,
            blocks: Vec::new(),
            points: Vec::new(),
            vis: Vis {
                corner: r.vec()?,
                size: [r.u32()? as usize, r.u32()? as usize, r.u32()? as usize],
                rooms: r.list(Reader::u32)?,
                bits: r.list(Reader::u32)?,
            },
            index: Index::default(),
            sunlit: Sunlit::default(),
            minimap,
            dome: dome.to_vec(),
            air: Arc::new(air),
        };
        let shifts = r.u32()? as usize;
        let shifts = r.bytes(shifts)?.to_vec();
        drop(shape);
        scene.index = Index::new(&scene.solids, &scene.faces);
        // 面の絵を作るときに、細かすぎて使わない段は持たない
        let mut finest = alloc::vec![f32::MAX; pictures.len()];
        for face in &scene.faces {
            let finest = finest.get_mut(face.texture)?;
            *finest = finest.min(fineness(&face.uv, pictures[face.texture].0));
        }
        for ((size, bump, skin, glow, data), mut fine) in pictures.into_iter().zip(finest) {
            let mut texture = Texture::read(size, bump, skin, data)?;
            // 一番細かいページでも使わない段は捨てる
            while fine >= core::f32::consts::SQRT_2 && let Some(half) = texture.half() {
                (texture, fine) = (half, fine / 2.0);
            }
            scene.textures.push(Texture { glow, ..texture.thin() });
        }
        // 光は大きいので、絵を縮めるための一時的なメモリを返してから読む
        (scene.blocks, scene.points) = squash::read(&scene.faces, &shifts, light)?;
        let vis = &scene.vis;
        let valid = !scene.attack.is_empty()
            && vis.size.iter().try_fold(1usize, |all, size| all.checked_mul(*size)) == Some(vis.rooms.len())
            && vis.rooms.iter().all(|room| *room == NONE || (*room as usize + 1) * Vis::words(scene.faces.len()) <= vis.bits.len())
            && scene.faces.len() <= MAX_FACES
            && scene.textures.iter().all(|t| t.wide.is_power_of_two() && t.tall.is_power_of_two())
            && scene.faces.iter().all(|f| f.texture < scene.textures.len() && f.points.len() >= 3 && scene.lit(f));
        if !valid {
            return None;
        }
        scene.sunlit = Sunlit::new(&scene, scene.air.sunlight());
        Some(scene)
    }

    // dir の向きで最初に当たる立体。dir の長さは 1
    pub fn trace(&self, from: Vec3, dir: Vec3, limit: f32) -> Option<Hit> {
        self.cast(from, dir, limit, false)
    }

    // any なら、最初でなくても、当たる立体が見つかったところで終わる
    pub(crate) fn cast(&self, from: Vec3, dir: Vec3, limit: f32, any: bool) -> Option<Hit> {
        let back = v3(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z);
        // 一番近い立体。同じ距離なら、番号の小さい方
        let mut best: Option<(Hit, usize)> = None;
        let mut check = |index: usize| {
            let (far, first) = best.as_ref().map_or((limit, usize::MAX), |(hit, first)| (hit.far, *first));
            // 番号が小さければ、同じ距離でも当たりにする
            let reach = if index < first && first != usize::MAX { f32::from_bits(far.to_bits() + 1) } else { far };
            if let Some(hit) = self.solids[index].enter(from, dir, back, reach) {
                best = Some((hit, index));
            }
            best.as_ref().map_or(limit, |(hit, _)| hit.far)
        };
        if self.index.solids.is_empty() {
            for index in 0..self.solids.len() {
                if check(index) < limit && any {
                    break;
                }
            }
        } else {
            self.index.walk(from, dir, limit, any, &mut check);
        }
        best.map(|(hit, _)| hit)
    }

    // 箱 low〜high に掛かるかもしれない立体の番号（小さい順）
    pub fn near(&self, low: Vec3, high: Vec3) -> Vec<u16> {
        if self.index.solids.is_empty() {
            return (0..self.solids.len() as u16).collect();
        }
        let mut found = Vec::new();
        let ((left, top), (right, bottom)) = (self.index.cell(low.x, low.z), self.index.cell(high.x, high.z));
        for z in top..=bottom {
            for x in left..=right {
                found.extend_from_slice(&self.index.solids[z * self.index.wide + x]);
            }
        }
        if (left, top) != (right, bottom) {
            found.sort_unstable();
            found.dedup();
        }
        found
    }

    // 点 p から横に reach の中にある、p とだいたい同じ高さの床
    pub fn floors(&self, p: Vec3, reach: f32) -> Vec<u16> {
        const STAIR: f32 = 0.30; // 階段の 1 段より少し大きい高さの違い
        let fits = |i: &u16| {
            let face = &self.faces[*i as usize];
            // 傾いた床は、p の真下での高さで比べる
            face.normal.y > 0.5 && ((face.distance - face.normal.dot(p)) / face.normal.y).abs() < STAIR && [|p: &Vec3| p.x, |p: &Vec3| p.z].iter().all(|axis| {
                let (low, high) = face.points.iter().map(axis).fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v), high.max(v)));
                axis(&p) + reach > low && axis(&p) - reach < high
            })
        };
        if self.index.faces.is_empty() {
            return (0..self.faces.len() as u16).filter(fits).collect();
        }
        let ((left, top), (right, bottom)) = (self.index.cell(p.x - reach, p.z - reach), self.index.cell(p.x + reach, p.z + reach));
        let mut found: Vec<u16> = (top..=bottom).flat_map(|z| (left..=right).map(move |x| z * self.index.wide + x)).flat_map(|cell| self.index.faces[cell].iter().copied()).filter(fits).collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    // eye から見えることのある面の一覧（面 1 つが 1 ビット）。分からない場所なら None
    pub fn visible(&self, eye: Vec3) -> Option<&[u32]> {
        let room = *self.vis.rooms.get(self.vis.room(eye)?)?;
        let words = Vis::words(self.faces.len());
        (room != NONE).then(|| &self.vis.bits[room as usize * words..][..words])
    }

    // 点 p を含み、normal を向いた面と、その上での位置
    pub fn face_at(&self, p: Vec3, normal: Vec3) -> Option<(usize, f32, f32)> {
        // 升目があれば、p のある升に掛かる面だけ調べる
        let all;
        let near: &[u16] = if self.index.faces.is_empty() {
            all = (0..self.faces.len() as u16).collect::<Vec<u16>>();
            &all
        } else {
            let (x, z) = self.index.cell(p.x, p.z);
            &self.index.faces[z * self.index.wide + x]
        };
        near.iter().map(|i| (*i as usize, &self.faces[*i as usize])).find_map(|(i, face)| {
            if face.normal.dot(normal) < 0.999 || (face.normal.dot(p) - face.distance).abs() > 0.004 {
                return None;
            }
            let inside = face.points.iter().zip(face.points.iter().cycle().skip(1)).all(|(a, b)| (*b - *a).cross(p - *a).dot(face.normal) > -1e-4);
            let offset = p - face.origin;
            inside.then(|| (i, offset.dot(face.s), offset.dot(face.t)))
        })
    }

    // p から dir の向きに見える面の番号と、そこに当たっている光と、そこまでの距離
    fn lit_at(&self, p: Vec3, dir: Vec3) -> Option<(usize, Vec3, f32)> {
        let hit = self.trace(p, dir, 100.0)?;
        let (face, s, t) = self.face_at(p + dir * hit.far, hit.normal)?;
        let cell = |v: f32| (v.max(0.0) * CELLS as f32 + 0.5) as usize;
        let light = baked::light(self, &self.faces[face], cell(s), cell(t));
        let [r, g, b] = core::array::from_fn(|c| (light[c] + light[c + 3] + light[c + 6]) as f32 / (3.0 * 65536.0));
        Some((face, v3(r, g, b), hit.far))
    }

    // p のあたりの明るさ。真下の床に当たっている光から見積もる
    pub fn light_at(&self, p: Vec3) -> Vec3 {
        // 直射日光の当たる床は明るすぎるので、上を抑える
        self.lit_at(p, v3(0.0, -1.0, 0.0)).map_or(v3(0.5, 0.5, 0.5), |(_, light, _)| {
            let top = light.x.max(light.y).max(light.z);
            light * if top > 1.0 { (1.0 + libm::logf(top) * 0.35) / top } else { 1.0 }
        })
    }

    // p の真下の床に、上から当たっている光。日の光は除く
    pub fn light_above(&self, p: Vec3) -> Vec3 {
        let down = v3(0.0, -1.0, 0.0);
        self.lit_at(p, down).map_or(v3(0.5, 0.5, 0.5), |(_, light, far)| {
            if self.cast(p + down * (far - 0.02), self.sun, 300.0, true).is_some() {
                return light;
            }
            let rest = light - self.air.sunlight() * self.sun.y;
            v3(rest.x.max(light.x * 0.15), rest.y.max(light.y * 0.15), rest.z.max(light.z * 0.15))
        })
    }

    // 空中の p に届く、まわりからの光の平均と、日の光
    pub fn open_light(&self, p: Vec3) -> (Vec3, Vec3) {
        let ways = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
        let soft = ways.into_iter().flat_map(|way| [way, way * -1.0]).fold(Vec3::default(), |sum, way| {
            // 小さな明かりにたまたま当たっても、明るくなりすぎないようにする
            let light = self.glance(p, way);
            sum + v3(light.x.min(2.0), light.y.min(2.0), light.z.min(2.0)) * (1.0 / 6.0)
        });
        (soft, if self.cast(p, self.sun, 300.0, true).is_some() { Vec3::default() } else { self.air.sunlight() })
    }

    // p の真下の床の、平均の色
    pub fn tone_under(&self, p: Vec3) -> Vec3 {
        self.lit_at(p, v3(0.0, -1.0, 0.0)).map_or(v3(0.4, 0.4, 0.4), |(face, ..)| self.textures[self.faces[face].texture].tone)
    }

    // p から dir の向きに見える、だいたいの色。模様は平均の色とみなす
    pub fn glance(&self, p: Vec3, dir: Vec3) -> Vec3 {
        match self.lit_at(p, dir) {
            Some((face, light, _)) => self.textures[self.faces[face].texture].tone * light + self.faces[face].emit,
            None => self.sky.color(dir, self.sun),
        }
    }

    // 面の光が、最後まで揃っているか
    fn lit(&self, face: &Face) -> bool {
        if !(0.0..=MAX_LENGTH).contains(&face.width) || !(0.0..=MAX_LENGTH).contains(&face.height) {
            return false;
        }
        let (wide, tall) = (cells(face.width), cells(face.height));
        let columns = wide.div_ceil(BLOCK);
        (0..tall.div_ceil(BLOCK) * columns).all(|i| {
            let Some(block) = self.blocks.get(face.light + i) else { return false };
            let shift = block & 7;
            let count = points(wide, i % columns, shift) * points(tall, i / columns, shift);
            shift <= SHIFTS && ((block >> 3) as usize + count) * 3 <= self.points.len()
        })
    }

    // 足元が at のときに移る、となりのマップの名前
    pub fn next(&self, at: Vec3) -> Option<&str> {
        self.links.iter().find(|link| link.holds(at)).map(|link| link.to.as_str())
    }

    // pack は、模様の色を JPEG か PNG にする
    pub fn write(&self, pack: impl Fn(&Texture) -> Vec<u8>) -> Vec<u8> {
        let mut w = Writer::default();
        w.u32(MAGIC as usize);
        w.vec(self.sun);
        [self.sky.horizon, self.sky.zenith, self.sky.glow].into_iter().for_each(|v| w.vec(v));
        for spawns in [&self.attack, &self.defend] {
            w.list(spawns, |w, s| {
                w.vec(s.at);
                w.f32(s.yaw);
            });
        }
        w.list(&self.sites, |w, (min, max)| {
            w.vec(*min);
            w.vec(*max);
        });
        w.list(&self.links, |w, link| {
            w.u32(link.to.len());
            w.data.extend_from_slice(link.to.as_bytes());
            w.vec(link.min);
            w.vec(link.max);
        });
        w.list(&self.textures, |w, t| {
            w.u32(t.tall << 16 | t.wide);
            w.f32(t.bump);
            w.f32(t.skin.gloss);
            w.u32(t.skin.grain as usize);
            // 光る強さは、一番強い所を 1 とした割合の平方根を 8 ビットにする
            let glow = t.glow.as_ref().map(|glow| &glow.levels[0]);
            let most = glow.map_or(0.0, |(_, _, power)| power.iter().fold(0.0f32, |most, v| most.max(*v)));
            w.f32(most);
            if let Some((_, _, power)) = glow.filter(|_| most > 0.0) {
                w.data.extend(power.iter().map(|v| (libm::sqrtf(v / most) * 255.0 + 0.5) as u8));
            }
            let data = pack(t);
            w.u32(data.len());
            w.data.extend_from_slice(&data);
        });
        // 面の形から光の粗さまでは、まとめて圧縮する。模様と光は、もう縮まない
        let mut file = core::mem::take(&mut w);
        w.list(&self.faces, |w, f| {
            w.list(&f.points, |w, p| w.vec(*p));
            w.vec(f.normal);
            w.f32(f.distance);
            w.vec(f.origin);
            w.vec(f.s);
            w.vec(f.t);
            w.f32(f.width);
            w.f32(f.height);
            w.u32(f.texture);
            f.uv.iter().for_each(|v| w.f32(*v));
            w.vec(f.emit);
            w.u32(f.light);
        });
        w.list(&self.solids, |w, s| {
            w.list(&s.planes, |w, (n, d)| {
                w.vec(*n);
                w.f32(*d);
            });
            w.vec(s.min);
            w.vec(s.max);
        });
        w.vec(self.vis.corner);
        self.vis.size.iter().for_each(|size| w.u32(*size));
        w.list(&self.vis.rooms, |w, v| w.u32(*v as usize));
        w.list(&self.vis.bits, |w, v| w.u32(*v as usize));
        w.list(&self.blocks, |w, v| w.data.push(*v as u8 & 7));
        let mut deflate = Deflate::new(Format::Zlib);
        deflate.feed(&w.data);
        let shape = deflate.finish();
        file.u32(w.data.len());
        file.u32(shape.len());
        file.data.extend(shape);
        file.data.extend(squash::write(&self.faces, &self.blocks, &self.points));
        file.data
    }
}
