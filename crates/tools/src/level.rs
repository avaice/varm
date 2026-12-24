// マップの形。面と、当たり判定の立体を作る
use crate::map::{Material, Materials, Side};
use varm::air::Bulb;
use varm::light::Sky;
use varm::math::{Vec3, v3};
use varm::scene::{Face, Link, Solid, Spawn};

// 光っている面に貼る、真っ白な模様の番号
const WHITE: usize = 0;

// 面を焼くときに、点の向きを丸くするための軸（ドラム缶など）
#[derive(Clone, Copy)]
pub struct Round {
    pub center: Vec3,
    pub axis: Vec3,
}

pub struct Part {
    pub face: Face,
    pub round: Option<Round>,
    pub solid: usize,
}

pub struct Level {
    materials: Materials,
    pub used: Vec<String>, // 使っている材質。Face::texture はこの番号
    pub sun: Vec3,
    pub sunlight: Vec3,
    pub sky: Sky,
    pub cloud: f32, // 雲が空を覆う割合
    pub haze: f32,  // 1 m 進む間に、屋外の霞に当たって散る光の割合
    pub dust: f32,  // 屋内の埃の分
    pub snow: f32,  // 降る雪の量。1 で本降り
    pub wear: f32,  // 汚れとむらの強さ。1 で、雨ざらしの古い建物
    pub steam: Vec<Steam>,
    pub attack: Vec<Spawn>,
    pub defend: Vec<Spawn>,
    pub sites: Vec<(Vec3, Vec3)>,
    pub links: Vec<Link>,
    pub areas: Vec<(Vec3, Vec3)>, // 人のいられる範囲。ここに面していない面は捨てる
    pub solids: Vec<Solid>,
    pub loose: usize, // solids の後ろの、この数は、見えるだけの飾り。当たり判定はない
    pub parts: Vec<Part>,
    pub lamps: Vec<Lamp>,
    pub bulbs: Vec<Bulb>,
    pub chains: Vec<Chain>,
}

// 飾りの電球の何個か分が、まわりを照らす光。どの向きにも同じだけ光る
pub struct Chain {
    pub center: Vec3,
    pub half: Vec3, // 中心から、列の端まで
    pub light: Vec3, // 1 m 離れた白い面の明るさ
    pub thick: f32, // これより近い物の影は見ない。電球の付いた線や、電球を囲む星が、光を遮らないようにする
}

// 長方形の照明。中心と、半分の長さの 2 辺
pub struct Lamp {
    pub center: Vec3,
    pub a: Vec3,
    pub b: Vec3,
    pub color: Vec3,
    pub aim: Vec3, // 光る面の向き
    pub beam: f32, // 光の筋の、中心から端までの角度（ラジアン）。0 なら、前の全部を照らす
}

impl Lamp {
    pub fn area(&self) -> f32 {
        self.a.length() * self.b.length() * 4.0
    }

    // 光る面から dir の方へ出る光の割合
    pub fn spread(&self, dir: Vec3) -> f32 {
        let slope = dir.dot(self.aim);
        if self.beam <= 0.0 {
            return slope;
        }
        let (edge, core) = (self.beam.cos(), (self.beam * 0.72).cos());
        let part = ((slope - edge) / (core - edge)).clamp(0.0, 1.0);
        slope * part * part * (3.0 - 2.0 * part)
    }
}

// 霞の濃い所
pub struct Steam {
    pub min: Vec3,
    pub max: Vec3,
    pub haze: f32, // 足す濃さ
    pub puffs: bool, // 湯気が立ちのぼるか。立たない所は、上まで同じ濃さで漂う
}

// 飾りの電球の列。折れ線に沿って、同じ間隔で並べる
pub struct Strand {
    pub along: Vec<Vec3>,
    pub sag: f32,    // 折れ線の点と点の間の、真ん中のたるみ（m）
    pub gap: f32,    // 電球の間隔
    pub radius: f32, // 電球の大きさ
    pub colors: Vec<Vec3>, // 順に使う
    pub power: f32,  // 電球 1 つが、1 m 離れた白い面を照らす明るさ
    pub wink: f32,
    pub wire: Option<(usize, f32)>, // 電球を付ける線の、材質と半径
}

// 照明の光る面の、見える色。明るい色はどれも白く飛んでしまうので、色合いを残して明るさだけを抑える
fn tint(color: Vec3) -> Vec3 {
    let most = color.x.max(color.y).max(color.z);
    let shown = |v: f32| (v / most).powf(0.7) * varm::light::MAX;
    if most <= varm::light::MAX { color } else { v3(shown(color.x), shown(color.y), shown(color.z)) }
}

impl Level {
    pub fn new(materials: Materials, sky: Sky) -> Level {
        Level {
            materials,
            used: vec![String::new()],
            sun: v3(0.0, 1.0, 0.0),
            sunlight: Vec3::default(),
            sky,
            cloud: 0.36,
            haze: 0.003,
            dust: 0.006,
            snow: 0.0,
            wear: 0.35,
            steam: vec![],
            attack: Vec::new(),
            defend: Vec::new(),
            sites: Vec::new(),
            links: Vec::new(),
            areas: Vec::new(),
            solids: Vec::new(),
            loose: 0,
            parts: Vec::new(),
            lamps: Vec::new(),
            bulbs: Vec::new(),
            chains: Vec::new(),
        }
    }

    // 当たり判定のある立体
    pub fn firm(&self) -> &[Solid] {
        &self.solids[..self.solids.len() - self.loose]
    }

    pub fn playable(&self, p: Vec3) -> bool {
        self.areas.iter().any(|(min, max)| p.x > min.x && p.y > min.y && p.z > min.z && p.x < max.x && p.y < max.y && p.z < max.z)
    }

    // 材質の番号
    pub fn material(&mut self, name: &str) -> Result<usize, String> {
        if !self.materials.contains_key(name) {
            let names: Vec<_> = self.materials.keys().map(String::as_str).collect();
            return Err(format!("材質 {name} はありません（{}）", names.join("、")));
        }
        Ok(self.used.iter().position(|used| used == name).unwrap_or_else(|| {
            self.used.push(name.into());
            self.used.len() - 1
        }))
    }

    pub fn settings(&self, material: usize) -> Option<&Material> {
        self.materials.get(&self.used[material])
    }

    // 長い方が size 画素の模様の、横と縦の画素の数。横長や縦長の絵と、面に引き伸ばして貼る絵は、細かくなりすぎる方を減らし、
    // 一番広い面の上で、縦横の細かさをそろえる。看板の箱の上と下のように、横を向いた面のついでに貼った面では決めない
    pub fn shape(&self, material: usize, size: usize) -> (usize, usize) {
        let faces = self.parts.iter().map(|part| &part.face).filter(|face| face.texture == material);
        let wide = |face: &Face| face.width * face.height * if face.normal.y.abs() > 0.7 { 0.2 } else { 1.0 };
        let Some(face) = faces.max_by(|a, b| wide(a).total_cmp(&wide(b))) else { return (size, size) };
        let ratio = (face.uv[1].abs() / face.uv[3].abs().max(1e-9)).log2().round() as i32;
        let less = |times: i32| (size >> times.clamp(0, 5)).max(size.min(32));
        (less(ratio), less(-ratio))
    }

    fn solid(&mut self, rings: Vec<(Vec<Vec3>, Option<Round>)>, material: usize, panel: Option<(usize, usize)>) {
        let solid = self.solids.len();
        let sides = rings.len() - 2; // 丸い柱の、横の面の数
        let mut planes = Vec::new();
        let (mut min, mut max) = (v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9));
        for (index, (points, round)) in rings.into_iter().enumerate() {
            let material = panel.filter(|&(i, _)| index == i).map_or(material, |(_, id)| id);
            // 模様 1 枚の、横と縦の長さ
            let meters = self.settings(material).map_or(Some((1.0, 1.0)), |m| m.meters.map(|wide| (wide, m.tall.unwrap_or(wide))));
            let normal = (points[1] - points[0]).cross(points[2] - points[0]).unit();
            for p in &points {
                min = v3(min.x.min(p.x), min.y.min(p.y), min.z.min(p.z));
                max = v3(max.x.max(p.x), max.y.max(p.y), max.z.max(p.z));
            }
            let distance = normal.dot(points[0]);
            planes.push((normal, distance));
            // 模様の縦を、できるだけ上下にそろえる。1 面に 1 枚貼る四角い面（看板など）は、傾いていれば模様も傾ける
            let t = if normal.y.abs() > 0.9 {
                (points[1] - points[0]).unit()
            } else if meters.is_none() && round.is_none() && points.len() == 4 {
                let down = v3(0.0, -1.0, 0.0);
                let edges = [points[1] - points[0], points[2] - points[1]].map(|e| e.unit());
                let e = if edges[0].dot(down).abs() >= edges[1].dot(down).abs() { edges[0] } else { edges[1] };
                if e.dot(down) >= 0.0 { e } else { e * -1.0 }
            } else {
                (v3(0.0, -1.0, 0.0) + normal * normal.y).unit()
            };
            let s = t.cross(normal);
            let range = |axis: Vec3| points.iter().map(|p| axis.dot(*p)).fold((1e9f32, -1e9f32), |(a, b), v| (a.min(v), b.max(v)));
            let ((s0, s1), (t0, t1)) = (range(s), range(t));
            let (width, height) = (s1 - s0, t1 - t0);
            let uv = match meters {
                // 同じ模様が隣で続くよう、世界の座標から決める
                Some((wide, tall)) => [s0 / wide, 1.0 / wide, t0 / tall, 1.0 / tall],
                // 丸い柱の横には、1 枚を 1 周巻く
                None if round.is_some() => {
                    // s の向きが面の並ぶ順と逆なら、後ろから数えて隣とつなぐ
                    let along = s.dot(points[1] - points[0]) > 0.0;
                    let count = sides as f32;
                    [if along { index as f32 } else { -(index as f32) - 1.0 } / count, 1.0 / count / width, 0.0, 1.0 / height]
                }
                // ふたには、模様の一部を使う
                None if points.len() > 4 => [0.1, 0.8 / width, 0.4, 0.15 / height],
                None => [0.0, 1.0 / width, 0.0, 1.0 / height],
            };
            let origin = normal * distance + s * s0 + t * t0;
            let face = Face { points, normal, distance, origin, s, t, width, height, texture: material, uv, emit: Vec3::default(), light: 0 };
            self.parts.push(Part { face, round, solid });
        }
        self.solids.push(Solid { planes, min, max });
    }

    // 凸の立体。面の点の回る向きは、外を向くようにそろえる
    pub fn polyhedron(&mut self, rings: Vec<Vec<Vec3>>, material: usize) {
        self.faces(rings, material, None);
    }

    fn faces(&mut self, rings: Vec<Vec<Vec3>>, material: usize, panel: Option<(usize, usize)>) {
        let points: Vec<Vec3> = rings.iter().flatten().copied().collect();
        let center = points.iter().fold(Vec3::default(), |sum, p| sum + *p) * (1.0 / points.len() as f32);
        let rings = rings.into_iter().map(|mut ring| {
            if (ring[1] - ring[0]).cross(ring[2] - ring[0]).dot(ring[0] - center) < 0.0 {
                ring.reverse();
            }
            (ring, None)
        }).collect();
        self.solid(rings, material, panel);
    }

    // 中心 c と、3 方向の半分の長さ
    fn oriented(&mut self, c: Vec3, x: Vec3, y: Vec3, z: Vec3, material: usize, panel: Option<(Side, usize)>) {
        let quad = |n: Vec3, a: Vec3, b: Vec3| vec![c + n - a - b, c + n + a - b, c + n + a + b, c + n - a + b];
        // 面の順は箱のローカル座標。回転後もパネルは指定した面と一緒に回る。
        let panel = panel.map(|(side, id)| {
            let index = match side { Side::East => 0, Side::West => 1, Side::North => 4, Side::South => 5 };
            (index, id)
        });
        self.faces(vec![quad(x, y, z), quad(-x, y, z), quad(y, z, x), quad(-y, z, x), quad(z, x, y), quad(-z, x, y)], material, panel);
    }

    // rotate は中心のまわりの角度（度）。z、x、y の軸の順に回す
    pub fn cuboid(&mut self, min: Vec3, max: Vec3, rotate: [f32; 3], material: usize) {
        self.panel_box(min, max, rotate, material, None);
    }

    pub(crate) fn panel_box(&mut self, min: Vec3, max: Vec3, rotate: [f32; 3], material: usize, panel: Option<(Side, usize)>) {
        let [(sx, cx), (sy, cy), (sz, cz)] = rotate.map(|v| v.to_radians().sin_cos());
        let turn = |v: Vec3| {
            let v = v3(v.x * cz - v.y * sz, v.x * sz + v.y * cz, v.z);
            let v = v3(v.x, v.y * cx - v.z * sx, v.y * sx + v.z * cx);
            v3(v.x * cy + v.z * sy, v.y, v.z * cy - v.x * sy)
        };
        let half = (max - min) * 0.5;
        self.oriented((min + max) * 0.5, turn(v3(half.x, 0.0, 0.0)), turn(v3(0.0, half.y, 0.0)), turn(v3(0.0, 0.0, half.z)), material, panel);
    }

    // 丸い柱。axis は中心から端まで
    pub fn prism(&mut self, center: Vec3, axis: Vec3, radius: f32, sides: usize, material: usize) {
        self.drum(center, axis, radius, sides, material, None);
    }

    // cap は、axis の側のふたにだけ使う材質
    fn drum(&mut self, center: Vec3, axis: Vec3, radius: f32, sides: usize, material: usize, cap: Option<usize>) {
        let up = axis.unit();
        let a = if up.y.abs() > 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
        let a = (a - up * up.dot(a)).unit();
        let b = up.cross(a);
        let rim = |i: usize| {
            let (sin, cos) = (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            (a * cos + b * sin) * radius
        };
        let round = Some(Round { center, axis: up });
        let mut rings: Vec<_> = (0..sides).map(|i| (vec![center - axis + rim(i), center - axis + rim(i + 1), center + axis + rim(i + 1), center + axis + rim(i)], round)).collect();
        rings.push(((0..sides).map(|i| center + axis + rim(i)).collect(), None));
        rings.push(((0..sides).rev().map(|i| center - axis + rim(i)).collect(), None));
        self.solid(rings, material, cap.map(|id| (sides, id)));
    }

    // 角の立った円錐（木の枝の段、屋根、傘など）。radii は from と to の側の半径
    pub fn cone(&mut self, from: Vec3, to: Vec3, radii: [f32; 2], sides: usize, turn: f32, material: usize) {
        let up = (to - from).unit();
        let a = if up.y.abs() > 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
        let a = (a - up * up.dot(a)).unit();
        let b = up.cross(a);
        let ring = |center: Vec3, radius: f32| -> Vec<Vec3> {
            (0..sides).map(|i| {
                let (sin, cos) = (turn + i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
                center + (a * cos + b * sin) * radius
            }).collect()
        };
        let (low, high) = (ring(from, radii[0]), ring(to, radii[1]));
        let pointed = radii[1] < 0.01;
        let mut rings: Vec<Vec<Vec3>> = (0..sides).map(|i| {
            let j = (i + 1) % sides;
            if pointed { vec![low[i], low[j], to] } else { vec![low[i], low[j], high[j], high[i]] }
        }).collect();
        rings.push(low);
        if !pointed {
            rings.push(high);
        }
        self.polyhedron(rings, material);
    }

    // H 形の鉄骨
    pub fn girder(&mut self, from: Vec3, to: Vec3, wide: f32, tall: f32, material: usize) {
        let along = (to - from) * 0.5;
        let center = (from + to) * 0.5;
        let dir = along.unit();
        let up = if dir.y.abs() > 0.9 { v3(0.0, 0.0, 1.0) } else { v3(0.0, 1.0, 0.0) };
        let up = (up - dir * dir.dot(up)).unit();
        let side = dir.cross(up);
        let thick = 0.012;
        self.oriented(center, along, up * (tall * 0.5 - thick * 2.0), side * thick, material, None);
        for sign in [-1.0, 1.0] {
            self.oriented(center + up * (sign * (tall * 0.5 - thick)), along, up * thick, side * (wide * 0.5), material, None);
        }
    }

    // 下を照らす照明。center は光る面の中心、material は上の枠
    pub fn lamp(&mut self, center: Vec3, half: Vec3, color: Vec3, material: usize) {
        let first = self.parts.len();
        self.cuboid(center - v3(half.x, 0.02, half.z), center + v3(half.x, 0.02, half.z), [0.0; 3], WHITE);
        self.parts[first..].iter_mut().for_each(|part| part.face.emit = tint(color));
        self.cuboid(center + v3(-half.x - 0.04, 0.021, -half.z - 0.04), center + v3(half.x + 0.04, 0.09, half.z + 0.04), [0.0; 3], material);
        self.lamps.push(Lamp { center: center - v3(0.0, 0.021, 0.0), a: v3(half.x, 0.0, 0.0), b: v3(0.0, 0.0, half.z), color, aim: v3(0.0, -1.0, 0.0), beam: 0.0 });
    }

    // 1 点をねらう丸い照明（舞台の灯り、天井に埋めた灯り）。center は光る面の中心、material は後ろの筒
    pub fn spot(&mut self, center: Vec3, target: Vec3, (radius, depth): (f32, f32), beam: f32, color: Vec3, material: usize) {
        let aim = (target - center).unit();
        let (first, sides) = (self.parts.len(), if radius < 0.1 { 8 } else { 12 });
        self.drum(center - aim * (depth * 0.5), aim * (depth * 0.5), radius, sides, material, Some(WHITE));
        self.parts[first + sides].face.emit = tint(color);
        let side = if aim.y.abs() > 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
        let a = side.cross(aim).unit();
        let half = radius * (std::f32::consts::PI * 0.25).sqrt(); // 円と同じ広さの正方形
        self.lamps.push(Lamp { center: center + aim * 0.001, a: a * half, b: aim.cross(a) * half, color, aim, beam });
    }

    // 飾りの電球を並べる。線には当たり判定がないので、ほかの立体を全部置いた後に呼ぶ
    pub fn string(&mut self, strand: &Strand) {
        const LINK: f32 = 1.2; // たるんだ線を、この長さのまっすぐな線でつなぐ（m）
        const GROUP: f32 = 1.5; // まわりを照らす光は、この長さの分をまとめる
        let mut spots = Vec::new();
        for ends in strand.along.windows(2) {
            let (from, way) = (ends[0], ends[1] - ends[0]);
            let hang = |t: f32| from + way * t - v3(0.0, strand.sag * 4.0 * t * (1.0 - t), 0.0);
            let count = (way.length() / strand.gap).round().max(1.0) as usize;
            // 太い線では、電球を下と横に散らす。枝先の付く線では、葉に埋もれないように外へ出す
            let leafy = |material: usize| self.settings(material).and_then(|m| m.twig.as_ref()).map_or(0.0, |twig| twig.long * 0.35);
            let out = strand.wire.map_or(0.0, |(material, thick)| thick + strand.radius + leafy(material));
            let side = v3(way.z, 0.0, -way.x).unit() * out;
            spots.extend((0..count).map(|i| {
                let (sin, cos) = (i as f32 * 2.4).sin_cos();
                hang((i as f32 + 0.5) / count as f32) + side * cos - v3(0.0, out * (0.3 + 0.7 * sin.abs()), 0.0)
            }));
            let Some((material, thick)) = strand.wire else { continue };
            let links = if strand.sag > 0.0 { ((way.length() / LINK).ceil() as usize).max(2) } else { 1 };
            for i in 0..links {
                let [a, b] = [i, i + 1].map(|i| hang(i as f32 / links as f32));
                self.prism((a + b) * 0.5, (b - a) * 0.5, thick, 4, material);
                self.loose += 1;
            }
        }
        if let [only] = strand.along[..] {
            spots.push(only);
        }
        let color = |i: usize| strand.colors[i % strand.colors.len()];
        self.bulbs.extend(spots.iter().enumerate().map(|(i, at)| Bulb { at: *at, radius: strand.radius, color: color(i), wink: strand.wink }));
        if strand.power <= 0.0 {
            return;
        }
        let group = ((GROUP / strand.gap) as usize).max(1);
        for (k, near) in spots.chunks(group).enumerate() {
            let center = near.iter().fold(Vec3::default(), |sum, at| sum + *at) * (1.0 / near.len() as f32);
            let light = (0..near.len()).fold(Vec3::default(), |sum, i| {
                let color = color(k * group + i);
                sum + color * (strand.power / color.x.max(color.y).max(color.z))
            });
            let thick = strand.radius * 4.0 + strand.wire.map_or(0.02, |(_, thick)| thick);
            self.chains.push(Chain { center, half: (near[near.len() - 1] - near[0]) * 0.5, light, thick });
        }
    }
}
