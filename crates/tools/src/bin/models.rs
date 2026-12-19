// 兵士と爆弾の形を三角形にして、ゲームが描くデータにする
//   models <出力.bin>
#[path = "models/shape.rs"]
mod shape;
#[path = "models/face.rs"]
mod face;
#[path = "models/outfit.rs"]
mod outfit;

use varm::body::{CELLS, ANKLE, HIP, KNEE, NECK, WAIST};
use varm::cast::*;
use shape::Shape;
use varm::math::{Vec3, v3};
use varm::model::{Atlas, Corner, Mesh, Models, Part};
use std::collections::HashMap;
use std::sync::Arc;

// Blender で作った形（cast/<名前>.kpc、cast/varm_cast.py が書く）。部位と表情を、段階ごとに並べたもの
const CASTS: [(Character, &str); 5] = [
    (Character::Nana, "cast/nana.kpc"),
    (Character::Ruri, "cast/tsumugi.kpc"),
    (Character::Yuki, "cast/hina.kpc"),
    (Character::Shiori, "cast/shiori.kpc"),
    (Character::Mia, "cast/mia.kpc"),
];

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn bytes(&mut self, len: usize) -> Option<&[u8]> {
        let (head, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(head)
    }

    fn word(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?) as usize)
    }

    fn float(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }
}

// 段階ごとに PARTS 個の形。形は部位の関節から見た位置で、x が右、y が上、z が前
fn read_cast(data: &[u8]) -> Option<Vec<Part>> {
    let mut data = Reader(data);
    let count = match data.bytes(4)? {
        b"KPC1" => PARTS,
        b"KPC2" => PARTS + 1, // Additional upper-leg mesh after the six expressions.
        _ => return None,
    };
    let atlases = (0..data.word()?).map(|_| {
        let len = data.word()?;
        Atlas::read(data.bytes(len)?.to_vec()).map(Arc::new)
    }).collect::<Option<Vec<_>>>()?;
    let mut parts: Vec<Part> = (0..count).map(|_| Default::default()).collect();
    for level in 0..varm::model::LEVELS {
        for part in &mut parts {
            let (corners, faces, atlas) = (data.word()?, data.word()?, data.word()?);
            let corners = (0..corners).map(|_| {
                let mut f = [0.0; 8];
                for v in &mut f {
                    *v = data.float()?;
                }
                let tail = data.bytes(4)?;
                let normal = v3(f[3], f[4], f[5]);
                // つぶれた面にしか付かない頂点は、法線がない
                let normal = if normal.length() > 0.5 { normal.unit() } else { v3(0.0, 1.0, 0.0) };
                Some(Corner { at: v3(f[0], f[1], f[2]), normal, uv: [f[6], f[7]].map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16), stuff: tail[0], shade: tail[1] as f32 / 255.0 })
            }).collect::<Option<Vec<_>>>()?;
            let faces = data.bytes(faces * 6)?.chunks_exact(6).map(|f| [0, 2, 4].map(|i| u16::from_le_bytes([f[i], f[i + 1]]))).collect();
            part[level] = match atlases.get(atlas) {
                Some(atlas) => Mesh::painted(corners, faces, atlas.clone()),
                None => Mesh::new(corners, faces),
            };
        }
    }
    data.0.is_empty().then_some(parts)
}


// 座標は x が右、y が上、z が前。足元が 0 で、銃を構えて立っている

fn abs(v: Vec3) -> Vec3 {
    v3(v.x.abs(), v.y.abs(), v.z.abs())
}

fn block(p: Vec3, at: Vec3, half: Vec3, round: f32) -> f32 {
    let q = abs(p - at) - half + v3(round, round, round);
    v3(q.x.max(0.0), q.y.max(0.0), q.z.max(0.0)).length() + q.x.max(q.y).max(q.z).min(0.0) - round
}

fn limb(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let t = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * t).length() - ra - (rb - ra) * t
}

fn ball(p: Vec3, at: Vec3, size: Vec3) -> f32 {
    let q = p - at;
    let q = v3(q.x / size.x, q.y / size.y, q.z / size.z);
    (q.length() - 1.0) * size.x.min(size.y).min(size.z)
}

// 近い方の距離と材質を残す
struct Near(f32, u8);

impl Near {
    fn add(&mut self, far: f32, stuff: u8) {
        if far < self.0 {
            *self = Near(far, stuff);
        }
    }
}

// 小銃。thick は、粗い形で消えないように太らせる量
fn rifle(p: Vec3, near: &mut Near, thick: f32) {
    let p = p - v3(0.10, 1.475, 0.0);
    near.add(block(p, v3(0.0, 0.0, 0.29), v3(0.023, 0.036, 0.11), 0.008) - thick, GUN);
    near.add(block(p, v3(0.0, 0.012, 0.50), v3(0.024, 0.026, 0.12), 0.008) - thick, TAN);
    near.add(limb(p, v3(0.0, 0.015, 0.60), v3(0.0, 0.015, 0.80), 0.010, 0.010) - thick * 1.4, GUN);
    near.add(limb(p, v3(0.0, 0.015, 0.75), v3(0.0, 0.015, 0.80), 0.016, 0.016) - thick, GUN);
    near.add(block(p, v3(0.0, -0.002, 0.13), v3(0.019, 0.033, 0.07), 0.012) - thick, TAN);
    near.add(block(p, v3(0.0, -0.018, 0.07), v3(0.019, 0.052, 0.045), 0.010) - thick, TAN);
    let bend = (p.y + 0.05).min(0.0);
    let mag = p - v3(0.0, -0.12, 0.345 + bend * bend * 2.5);
    near.add(block(mag, Vec3::default(), v3(0.017, 0.095, 0.034), 0.008) - thick, GUN);
    near.add(limb(p, v3(0.0, -0.04, 0.215), v3(0.0, -0.12, 0.190), 0.018, 0.018) - thick, GUN); // 握り
    near.add(block(p, v3(0.0, 0.043, 0.36), v3(0.019, 0.010, 0.032), 0.008) - thick, GUN); // 照準器
    near.add(block(p, v3(0.0, 0.042, 0.72), v3(0.006, 0.016, 0.006), 0.003) - thick, GUN);
}

// y に沿った円柱
fn disc(p: Vec3, at: Vec3, radius: f32, from: f32, to: f32) -> f32 {
    let side = (p.x - at.x).hypot(p.z - at.z) - radius;
    let end = (p.y - (from + to) * 0.5).abs() - (to - from) * 0.5;
    side.max(0.0).hypot(end.max(0.0)) + side.max(end).min(0.0)
}

// 持ち運べるターンテーブル（gun.rs と同じ大きさ）。胸の前で、天板を上にして両手で持つ。ラベルはキャラの色
fn table(p: Vec3, near: &mut Near, thick: f32) {
    let p = p - v3(0.05, 1.37, 0.33);
    let center = v3(-0.045, 0.0, 0.0);
    near.add(block(p, v3(0.0, -0.026, 0.0), v3(0.180, 0.026, 0.145), 0.008) - thick, GEAR);
    near.add(block(p, v3(0.0, -0.046, 0.0), v3(0.181, 0.008, 0.146), 0.006) - thick, DARK);
    near.add(disc(p, center, 0.136, -0.004, 0.009) - thick, IVORY);
    near.add(disc(p, center, 0.1245, 0.009, 0.012) - thick, GUN);
    near.add(disc(p, center, 0.046, 0.012, 0.014) - thick, ACCENT);
    let pivot = v3(0.132, 0.034, 0.088);
    near.add(disc(p, v3(0.132, 0.0, 0.088), 0.030, -0.002, 0.012) - thick, GUN);
    near.add(limb(p, pivot, v3(0.118, 0.030, -0.020), 0.005, 0.005) - thick, IVORY);
    near.add(limb(p, v3(0.118, 0.030, -0.020), v3(0.070, 0.024, -0.088), 0.005, 0.005) - thick, IVORY);
    near.add(limb(p, pivot, v3(0.140, 0.036, 0.150), 0.012, 0.012) - thick, GUN); // 重り
    near.add(block(p, v3(-0.150, 0.002, -0.118), v3(0.020, 0.004, 0.016), 0.003) - thick, IVORY); // 回す・止める
}

// 爆弾。底の真ん中が原点
fn bomb(p: Vec3) -> Near {
    let mut near = Near(f32::MAX, GEAR);
    near.add(block(p, v3(0.0, 0.075, 0.0), v3(0.175, 0.070, 0.110), 0.016), GUN);
    for x in [-0.115, -0.038, 0.038, 0.115] {
        near.add(limb(p, v3(x, 0.150, -0.085), v3(x, 0.150, 0.030), 0.034, 0.034), TAN);
    }
    for z in [-0.055, 0.005] {
        near.add(block(p, v3(0.0, 0.130, z), v3(0.160, 0.062, 0.010), 0.006), DARK);
    }
    near.add(block(p, v3(-0.02, 0.150, 0.078), v3(0.095, 0.014, 0.030), 0.006), GLASS);
    near.add(ball(p, v3(0.125, 0.158, 0.078), v3(0.020, 0.020, 0.020)), LAMP);
    near.add(limb(p, v3(-0.12, 0.10, 0.10), v3(0.10, 0.17, 0.02), 0.007, 0.007), MARK);
    near
}

// 格子ごとに面の通る点を 1 つ置き、隣どうしをつなぐ
fn mesh(shape: &dyn Fn(Vec3) -> Near, around: &dyn Fn(Vec3) -> f32, (min, max): (Vec3, Vec3), origin: Vec3, size: f32) -> Mesh {
    let count = [(max.x - min.x), (max.y - min.y), (max.z - min.z)].map(|v| (v / size).ceil() as usize + 1);
    let place = |x: usize, y: usize, z: usize| min + v3(x as f32, y as f32, z as f32) * size;
    let index = |x: usize, y: usize, z: usize| (z * count[1] + y) * count[0] + x;
    let mut far = vec![0.0; count[0] * count[1] * count[2]];
    for z in 0..count[2] {
        for y in 0..count[1] {
            for x in 0..count[0] {
                far[index(x, y, z)] = shape(place(x, y, z)).0;
            }
        }
    }
    let slope = |p: Vec3| {
        let d = |axis: Vec3| shape(p + axis * 0.002).0 - shape(p - axis * 0.002).0;
        let v = v3(d(v3(1.0, 0.0, 0.0)), d(v3(0.0, 1.0, 0.0)), d(v3(0.0, 0.0, 1.0)));
        if v.length() < 1e-6 { v3(0.0, 1.0, 0.0) } else { v.unit() }
    };
    let mut mesh = Mesh::default();
    let mut found = HashMap::new();
    for z in 0..count[2] - 1 {
        for y in 0..count[1] - 1 {
            for x in 0..count[0] - 1 {
                let corner = |i: usize| (x + (i & 1), y + (i >> 1 & 1), z + (i >> 2));
                let value = |i: usize| { let (x, y, z) = corner(i); far[index(x, y, z)] };
                let (mut sum, mut hits) = (Vec3::default(), 0.0);
                for i in 0..8 {
                    for bit in [1, 2, 4] {
                        let (a, b) = (value(i), value(i | bit));
                        if i & bit == 0 && (a < 0.0) != (b < 0.0) {
                            let (p, q) = (corner(i), corner(i | bit));
                            let (p, q) = (place(p.0, p.1, p.2), place(q.0, q.1, q.2));
                            sum = sum + p + (q - p) * (a / (a - b));
                            hits += 1.0;
                        }
                    }
                }
                if hits == 0.0 {
                    continue;
                }
                let mut p = sum * (1.0 / hits);
                for _ in 0..2 {
                    p = p - slope(p) * shape(p).0.clamp(-size * 0.4, size * 0.4);
                }
                let normal = slope(p);
                // まわりに物が多いほど暗くする
                let open: f32 = (1..=5).map(|i| {
                    let step = i as f32 * 0.022;
                    (around(p + normal * step) / step).clamp(0.0, 1.0)
                }).sum::<f32>() / 5.0;
                let stuff = shape(p).1;
                found.insert((x, y, z), u16::try_from(mesh.corners.len()).expect("頂点が多すぎます"));
                mesh.corners.push(Corner { at: p - origin, normal, stuff, shade: 0.28 + 0.72 * open, uv: [0; 2] });
            }
        }
    }
    for z in 1..count[2] - 1 {
        for y in 1..count[1] - 1 {
            for x in 1..count[0] - 1 {
                let here = far[index(x, y, z)] < 0.0;
                let sides = [
                    (v3(1.0, 0.0, 0.0), far[index(x + 1, y, z)], [(0, 1, 1), (0, 0, 1), (0, 0, 0), (0, 1, 0)]),
                    (v3(0.0, 1.0, 0.0), far[index(x, y + 1, z)], [(1, 0, 1), (1, 0, 0), (0, 0, 0), (0, 0, 1)]),
                    (v3(0.0, 0.0, 1.0), far[index(x, y, z + 1)], [(1, 1, 0), (0, 1, 0), (0, 0, 0), (1, 0, 0)]),
                ];
                for (axis, other, cells) in sides {
                    if here == (other < 0.0) {
                        continue;
                    }
                    let [a, b, c, d] = cells.map(|(dx, dy, dz)| found[&(x - dx, y - dy, z - dz)]);
                    // 4 点は、どの軸でも同じ向きに回っている
                    let turn = (mesh.corners[c as usize].at - mesh.corners[a as usize].at).cross(mesh.corners[d as usize].at - mesh.corners[b as usize].at);
                    let front = if here { turn.dot(axis) > 0.0 } else { turn.dot(axis) < 0.0 };
                    let quad = if front { [[a, b, c], [a, c, d]] } else { [[a, c, b], [a, d, c]] };
                    mesh.faces.extend(quad);
                }
            }
        }
    }
    mesh
}

fn build() -> Models {
    let mut models = Models((0..TABLE_COUNT).map(|_| Default::default()).collect());
    let bounds = |a: [f32; 3], b: [f32; 3]| (v3(a[0], a[1], a[2]), v3(b[0], b[1], b[2]));
    for (level, size) in CELLS.into_iter().enumerate() {
        let thick = ((size - 0.018) * 0.45).max(0.0);
        let held = |p| {
            let mut near = Near(f32::MAX, GUN);
            rifle(p, &mut near, thick);
            near
        };
        models.0[BOMB][level] = mesh(&bomb, &|p| bomb(p).0.min(p.y), bounds([-0.24,-0.06,-0.18],[0.24,0.26,0.18]), Vec3::default(), size * 0.7);
        models.0[HELD][level] = mesh(&held, &|p| held(p).0, bounds([-0.42,0.92,-0.36],[0.46,1.72,0.92]), WAIST, size);
        let table = |p| {
            let mut near = Near(f32::MAX, GEAR);
            table(p, &mut near, thick);
            near
        };
        models.0[TABLE][level] = mesh(&table, &|p| table(p).0, bounds([-0.20,1.25,0.16],[0.30,1.47,0.56]), WAIST, size);
        let mut thigh = Shape::new(level);
        thigh.loft(TIGHTS, &[[98.,976.,0.,50.,52.],[98.,905.,0.,91.,94.],[98.,777.,0.,86.,90.],
            [98.,535.,0.,60.,61.],[98.,491.,0.,58.,58.],[98.,450.,0.,40.,39.]]);
        models.0[THIGH][level] = thigh.finish(HIP);
        for who in CAST {
            let parts = &mut models.0[who.start()..][..PARTS];
            let mut build = |part: usize, origin, make: fn(&mut Shape, Character)| {
                let mut shape = Shape::new(level);
                make(&mut shape, who);
                parts[part][level] = shape.finish(origin);
            };
            build(UPPER, WAIST, outfit::upper);
            build(HEAD, NECK, face::head);
            build(LOCKS, KNOT, face::locks);
            build(SKIRT, v3(0., HIP.y, 0.), outfit::skirt);
            build(SHIN, KNEE, outfit::shin);
            build(SHOE, ANKLE, outfit::shoe);
            if level < FACE_LEVELS {
                for expression in FACES {
                    let mut shape = Shape::new(level);
                    face::expression(&mut shape, who, expression);
                    parts[FACE + expression as usize][level] = shape.finish(NECK);
                }
            }
        }
    }
    // Blender で作った形があれば、そのキャラの形を置き換える
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (who, file) in CASTS {
        let path = here.join(file);
        let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut cast = read_cast(&data).unwrap_or_else(|| panic!("{}: 読めません", path.display()));
        if cast.len() > PARTS {
            models.0[who.painted_thigh()] = cast.pop().unwrap();
        }
        for (slot, part) in models.0[who.start()..][..PARTS].iter_mut().zip(cast) {
            *slot = part;
        }
    }
    models
}

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).ok_or("models <出力.bin>")?;
    let models = build();
    for who in CAST {
        let parts = &models.0[who.start()..][..PARTS];
        let counts = std::array::from_fn::<_, 4, _>(|level| {
            let n = |i: usize| parts[i][level].faces.len();
            models.0[HELD][level].faces.len() + n(UPPER) + n(HEAD) + n(LOCKS) + n(SKIRT)
                + 2 * (models.thigh(who, level).faces.len() + n(SHIN) + n(SHOE)) + n(FACE)
        });
        println!("{who:?}: 三角形 {counts:?}");
    }
    let data = models.write();
    std::fs::write(&path, &data).map_err(|e| format!("{path}: {e}"))?;
    println!("{path}: {} KB", data.len() / 1024);
    Ok(())
}

#[test]
fn cast_round_trip() {
    let models = build();
    for mesh in models.0.iter().flatten() {
        for c in &mesh.corners {
            assert!(c.at.length().is_finite() && (c.normal.length()-1.).abs() < 0.001);
        }
    }
    let data = models.write();
    let loaded = Models::read(&data).unwrap();
    assert!(Models::read(&data[..data.len()-1]).is_none());
    assert_eq!(CAST.len(), varm::game::SIZE);
    assert!(loaded.0[Character::Yuki.painted_thigh()].iter().all(|mesh| !mesh.faces.is_empty()));
    for who in [Character::Nana, Character::Ruri, Character::Shiori, Character::Mia] {
        assert!(core::ptr::eq(loaded.thigh(who, 0), &loaded.0[THIGH][0]));
    }
    // Previously built KPM5 model banks still open with their original shared thigh.
    let mut legacy = models;
    legacy.0.truncate(COUNT);
    let legacy = Models::read(&legacy.write()).unwrap();
    assert!(core::ptr::eq(legacy.thigh(Character::Yuki, 0), &legacy.0[THIGH][0]));
    for who in CAST {
        let parts = &loaded.0[who.start()..][..PARTS];
        for (index, part) in parts.iter().enumerate() {
            for (level, mesh) in part.iter().enumerate() {
                assert_eq!(mesh.faces.is_empty(), index >= FACE && level >= FACE_LEVELS, "{who:?} {index} {level}");
            }
        }
        let shapes = |part: usize| parts[part][0].corners.iter().map(|c| (c.at, c.uv));
        for face in FACES {
            for other in FACES {
                if face != other {
                    assert!(!shapes(FACE+face as usize).eq(shapes(FACE+other as usize)), "{who:?} {face:?} {other:?}");
                }
            }
        }
    }
}
