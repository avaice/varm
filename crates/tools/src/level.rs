// マップの形。面と、当たり判定の立体を作る
use crate::map::{Material, Materials, Side};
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
    pub steam: Vec<(Vec3, Vec3, f32)>, // 湯気の立つ箱と、そこに足す霞の濃さ
    pub attack: Vec<Spawn>,
    pub defend: Vec<Spawn>,
    pub sites: Vec<(Vec3, Vec3)>,
    pub links: Vec<Link>,
    pub areas: Vec<(Vec3, Vec3)>, // 人のいられる範囲。ここに面していない面は捨てる
    pub solids: Vec<Solid>,
    pub parts: Vec<Part>,
    pub lamps: Vec<Lamp>,
}

// 下を向いた長方形の照明。中心と、半分の長さの 2 辺
pub struct Lamp {
    pub center: Vec3,
    pub a: Vec3,
    pub b: Vec3,
    pub color: Vec3,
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
            parts: Vec::new(),
            lamps: Vec::new(),
        }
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

    // 長い方が size 画素の模様の、横と縦の画素の数。横長や縦長の面に引き伸ばして貼る絵は、細かくなりすぎる方を減らし、
    // 一番広い面の上で、縦横の細かさをそろえる
    pub fn shape(&self, material: usize, size: usize) -> (usize, usize) {
        let faces = self.parts.iter().map(|part| &part.face).filter(|face| face.texture == material);
        let Some(face) = faces.max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height))) else { return (size, size) };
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
            let meters = self.settings(material).map_or(Some(1.0), |m| m.meters);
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
                Some(m) => [s0 / m, 1.0 / m, t0 / m, 1.0 / m],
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
        self.solid(rings, material, None);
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
        self.parts[first..].iter_mut().for_each(|part| part.face.emit = color);
        self.cuboid(center + v3(-half.x - 0.04, 0.021, -half.z - 0.04), center + v3(half.x + 0.04, 0.09, half.z + 0.04), [0.0; 3], material);
        self.lamps.push(Lamp { center: center - v3(0.0, 0.021, 0.0), a: v3(half.x, 0.0, 0.0), b: v3(0.0, 0.0, half.z), color });
    }
}
