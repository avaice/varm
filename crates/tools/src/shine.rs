// 自分で光る材質（灯りの入った看板、自販機、ネオン、夜の窓）。焼いた光に足しておくので、描くときの手間は増えない
use crate::level::Level;
use crate::trace::{Grid, Tracer};
use varm::baked::CELLS;
use varm::math::{Vec3, v3};

pub const SIDE: usize = 64; // 光る強さを持つ細かさ。模様の一辺の点の数
const ROUGH: usize = 8; // まわりを照らす光は、この細かさにならして持つ
const PIECE: f32 = 1.0; // まわりを照らすときに、光る面を分ける大きさ（m）
const DIM: f32 = 0.002; // これより暗い光は数えない
const ROOM: f32 = 2.0; // 近くの光る面を探す升の一辺（m）

// 光の計算に使う、材質の色
#[derive(Clone, Default)]
pub struct Coat {
    pub mean: Vec3, // 平均の反射率
    pub shine: Option<Shine>,
}

#[derive(Clone)]
pub struct Shine {
    power: Vec<f32>,  // SIDE 四方。白い所の明るさ
    color: Vec<Vec3>, // ROUGH 四方。模様の色も掛けた、出ていく光
}

impl Shine {
    // colors は横と縦が (wide, tall) の模様の反射率。mask は SIDE 四方の、光る所の割合。なければ全部が光る
    pub fn new(light: f32, colors: &[Vec3], (wide, tall): (usize, usize), mask: Option<Vec<f32>>) -> Shine {
        let power = mask.map_or(vec![light; SIDE * SIDE], |mask| mask.into_iter().map(|part| part * light).collect());
        let mut sums = vec![(Vec3::default(), 0.0f32); ROUGH * ROUGH];
        for (i, color) in colors.iter().enumerate() {
            let (x, y) = (i % wide, i / wide);
            let sum = &mut sums[y * ROUGH / tall * ROUGH + x * ROUGH / wide];
            *sum = (sum.0 + *color * power[y * SIDE / tall * SIDE + x * SIDE / wide], sum.1 + 1.0);
        }
        Shine { power, color: sums.into_iter().map(|(sum, count)| sum * (1.0 / count.max(1.0))).collect() }
    }

    // 模様の上の (u, v) を中心にした、幅 (wide, tall) の範囲の強さの平均
    fn power(&self, (u, v): (f32, f32), (wide, tall): (f32, f32)) -> f32 {
        let span = |at: f32, size: f32| {
            let [from, to] = [at - size * 0.5, at + size * 0.5].map(|v| (v * SIDE as f32).floor() as i32);
            from..=to.min(from + SIDE as i32 - 1)
        };
        let (mut sum, mut count) = (0.0, 0.0);
        for y in span(v, tall) {
            for x in span(u, wide) {
                sum += self.power[y.rem_euclid(SIDE as i32) as usize * SIDE + x.rem_euclid(SIDE as i32) as usize];
                count += 1.0;
            }
        }
        sum / count
    }

    // 模様の上の (u, v) のあたりから出ていく光
    fn color(&self, u: f32, v: f32) -> Vec3 {
        let [x, y] = [u, v].map(|at| ((at.rem_euclid(1.0) * ROUGH as f32) as usize).min(ROUGH - 1));
        self.color[y * ROUGH + x]
    }
}

// 光る面を PIECE ほどに分けたものか、飾りの電球の何個か分。まわりの点は、光線が偶然当たるのを待たずに、ここから直接光を集めるので、ざらつかない
struct Piece {
    center: Vec3,
    a: Vec3, // 中心から端まで
    b: Vec3,
    normal: Vec3, // 電球は 0 で、どの向きにも同じだけ光る
    area: f32,
    color: Vec3, // 面から出ていく光。電球なら、1 m 先に届く光
    most: f32, // 正面の、遠くの点での明るさに、距離の 2 乗を掛けたもの
    thick: f32, // 光る所のこれだけ手前までの間に、遮る物があるかを見る
}

// 光が届く所の升ごとに並べた、光る面
pub(crate) struct Pieces {
    list: Vec<Piece>,
    corner: Vec3,
    size: [usize; 3],
    rooms: Vec<Vec<u32>>,
}

impl Pieces {
    pub fn new(level: &Level, coats: &[Coat]) -> Pieces {
        let list = cut(level, coats);
        let reach = |piece: &Piece| (piece.most / DIM).sqrt() + piece.a.length() + piece.b.length();
        let (min, max) = list.iter().fold((v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9)), |(min, max), piece| {
            let (c, r) = (piece.center, reach(piece));
            (v3(min.x.min(c.x - r), min.y.min(c.y - r), min.z.min(c.z - r)), v3(max.x.max(c.x + r), max.y.max(c.y + r), max.z.max(c.z + r)))
        });
        // 光の届く所は、人のいられる所だけでよい
        let (low, high) = level.areas.iter().fold((v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9)), |(min, max), (a, b)| {
            (v3(min.x.min(a.x), min.y.min(a.y), min.z.min(a.z)), v3(max.x.max(b.x), max.y.max(b.y), max.z.max(b.z)))
        });
        let corner = v3(min.x.max(low.x), min.y.max(low.y), min.z.max(low.z));
        let size = [max.x.min(high.x) - corner.x, max.y.min(high.y) - corner.y, max.z.min(high.z) - corner.z].map(|length| (length / ROOM).ceil().max(0.0) as usize);
        let mut rooms = vec![Vec::new(); size[0] * size[1] * size[2]];
        for (i, piece) in list.iter().enumerate() {
            let (c, r) = (piece.center - corner, reach(piece));
            let range = |at: f32, size: usize| (((at - r) / ROOM).max(0.0) as usize, (((at + r) / ROOM).max(-1.0) + 1.0).min(size as f32) as usize);
            let ((x0, x1), (y0, y1), (z0, z1)) = (range(c.x, size[0]), range(c.y, size[1]), range(c.z, size[2]));
            for z in z0..z1 {
                for y in y0..y1 {
                    for x in x0..x1 {
                        // 升の、一番近い所まで届くか
                        let gap = |at: f32, cell: usize| (cell as f32 * ROOM - at).max(at - (cell + 1) as f32 * ROOM).max(0.0);
                        if v3(gap(c.x, x), gap(c.y, y), gap(c.z, z)).length() <= r {
                            rooms[(z * size[1] + y) * size[0] + x].push(i as u32);
                        }
                    }
                }
            }
        }
        Pieces { list, corner, size, rooms }
    }

    // 点 p に光が届くかもしれないもの
    fn near(&self, p: Vec3) -> impl Iterator<Item = &Piece> {
        let at = (p - self.corner) * (1.0 / ROOM);
        let at = [at.x, at.y, at.z].map(|v| v.floor() as isize as usize); // 負なら、とても大きな数になる
        let inside = at.iter().zip(self.size).all(|(at, size)| *at < size);
        let room: &[u32] = if inside { &self.rooms[(at[2] * self.size[1] + at[1]) * self.size[0] + at[0]] } else { &[] };
        room.iter().map(|i| &self.list[*i as usize])
    }
}

fn cut(level: &Level, coats: &[Coat]) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = level.chains.iter().map(|chain| {
        let most = chain.light.x.max(chain.light.y).max(chain.light.z);
        Piece { center: chain.center, a: chain.half, b: Vec3::default(), normal: Vec3::default(), area: 0.0, color: chain.light, most, thick: chain.thick }
    }).collect();
    for face in level.parts.iter().map(|part| &part.face) {
        let Some(shine) = coats.get(face.texture).and_then(|coat| coat.shine.as_ref()) else { continue };
        let [columns, rows] = [face.width, face.height].map(|length| (length / PIECE).ceil().max(1.0) as usize);
        let (wide, tall) = (face.width / columns as f32, face.height / rows as f32);
        for (x, y) in (0..rows).flat_map(|y| (0..columns).map(move |x| (x as f32 * wide, y as f32 * tall))) {
            const SPOTS: usize = 4;
            let part = |i: usize, size: f32| (i as f32 + 0.5) / SPOTS as f32 * size;
            let sum = (0..SPOTS * SPOTS).fold(Vec3::default(), |sum, i| {
                let (x, y) = (x + part(i % SPOTS, wide), y + part(i / SPOTS, tall));
                sum + shine.color(face.uv[0] + x * face.uv[1], face.uv[2] + y * face.uv[3])
            });
            let (color, area) = (sum * (1.0 / (SPOTS * SPOTS) as f32), wide * tall);
            let most = color.x.max(color.y).max(color.z) * area / std::f32::consts::PI;
            if most > DIM * 0.04 {
                let center = face.origin + face.s * (x + wide * 0.5) + face.t * (y + tall * 0.5);
                pieces.push(Piece { center, a: face.s * (wide * 0.5), b: face.t * (tall * 0.5), normal: face.normal, area, color, most, thick: 0.01 });
            }
        }
    }
    pieces
}

impl Tracer<'_> {
    // 光る材質の面から、点 p に届く光。normal は受ける面の向き。out(方向, 受ける面の傾きを掛ける前の強さ)
    pub(crate) fn beams(&self, p: Vec3, normal: Option<Vec3>, mut out: impl FnMut(Vec3, Vec3)) {
        for piece in self.pieces.near(p) {
            let way = piece.center - p;
            let far = way.dot(way) + piece.area / std::f32::consts::PI;
            if piece.area == 0.0 {
                // 電球の列。近ければ、2 か所に分けて集める
                let count = if piece.a.dot(piece.a) * 4.0 > way.dot(way) * 0.1 { 2 } else { 1 };
                for i in 0..if piece.most < DIM * far { 0 } else { count } {
                    let way = way + piece.a * ((i as f32 + 0.5) / count as f32 * 2.0 - 1.0);
                    let distance = way.length();
                    let dir = way * (1.0 / distance);
                    if normal.is_none_or(|n| n.dot(dir) > 0.0) && !self.blocked(p, dir, distance - piece.thick) {
                        out(dir, piece.color * (1.0 / count as f32 / (distance * distance + 0.02)));
                    }
                }
                continue;
            }
            if piece.most < DIM * far || piece.normal.dot(way) > -1e-3 || normal.is_some_and(|n| n.dot(way) + n.dot(piece.a).abs() + n.dot(piece.b).abs() <= 0.0) {
                continue;
            }
            // 近くて大きく見えるほど、多くの点から集める
            let side = match piece.area / way.dot(way) { size if size < 0.04 => 1, size if size < 0.5 => 2, _ => 4 };
            let part = piece.area / (side * side) as f32;
            let spot = |i: usize| (i as f32 + 0.5) / side as f32 * 2.0 - 1.0;
            for i in 0..side * side {
                let way = piece.center + piece.a * spot(i % side) + piece.b * spot(i / side) - p;
                let distance = way.length();
                let dir = way * (1.0 / distance);
                if normal.is_none_or(|n| n.dot(dir) > 0.0) && !self.blocked(p, dir, distance - piece.thick) {
                    out(dir, piece.color * (part * -piece.normal.dot(dir) / (std::f32::consts::PI * distance * distance + part)));
                }
            }
        }
    }

    // grids（level.parts の順）の、光る材質の面に、自分で出す光を足す
    pub fn kindle(&self, grids: &mut [Option<Grid>]) {
        for (part, grid) in self.level.parts.iter().zip(grids) {
            let (face, Some(grid)) = (&part.face, grid) else { continue };
            let Some(shine) = self.coats.get(face.texture).and_then(|coat| coat.shine.as_ref()) else { continue };
            let step = 1.0 / CELLS as f32;
            for (i, light) in grid.light.iter_mut().enumerate() {
                // 面の端の点は、となりの面の模様を読まないように、少し内側で調べる
                let [x, y] = [(i % grid.width, face.width), (i / grid.width, face.height)].map(|(at, length)| {
                    (at as f32 * step).clamp((step * 0.5).min(length * 0.5), (length - step * 0.5).max(length * 0.5))
                });
                let power = shine.power((face.uv[0] + x * face.uv[1], face.uv[2] + y * face.uv[3]), (step * face.uv[1].abs() * 0.98, step * face.uv[3].abs() * 0.98));
                light.iter_mut().for_each(|way| *way = *way + v3(power, power, power));
            }
        }
    }
}
