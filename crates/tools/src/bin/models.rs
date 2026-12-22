// 兵士と爆弾の形を三角形にして、ゲームが描くデータにする
//   models <出力.bin>
#[path = "models/carve.rs"]
mod carve;
#[path = "models/cast.rs"]
mod cast;
#[path = "models/parallel.rs"]
mod parallel;
#[path = "models/props.rs"]
mod props;
#[path = "models/shape.rs"]
#[allow(dead_code)] // 残りは opening が使う
mod shape;
#[path = "models/sheet.rs"]
mod sheet;
#[path = "models/simplify.rs"]
#[allow(dead_code)] // 残りは lods が使う
mod simplify;
#[path = "models/tree.rs"]
#[allow(dead_code)]
mod tree;
#[path = "models/unwrap.rs"]
mod unwrap;

use shape::Shape;
use varm::body::{HIP, KNEE};
use varm::cast::*;
use varm::math::v3;
use varm::model::{HIT, LEVELS, Mesh, Models, Part};

// 人物の形（cast/<名前>.kpc、cast/detail.py が書く）。部位と表情を、段階ごとに並べたもの
const CASTS: [(Character, &str); 5] = [
    (Character::Nana, "cast/nana.kpc"),
    (Character::Ruri, "cast/tsumugi.kpc"),
    (Character::Yuki, "cast/hina.kpc"),
    (Character::Shiori, "cast/shiori.kpc"),
    (Character::Mia, "cast/mia.kpc"),
];

const BEND: f32 = 0.28; // 立っているときに膝が曲がる角度の、半分の tan

fn thigh(sides: usize) -> Mesh {
    let mut thigh = Shape::new(0);
    thigh.n = sides;
    thigh.loft(TIGHTS, &[[98.,976.,0.,50.,52.],[98.,905.,0.,91.,94.],[98.,777.,0.,86.,90.],
        [98.,535.,0.,60.,61.],[98.,491.,0.,58.,58.],[98.,450.,0.,40.,39.]]);
    thigh.finish(HIP)
}

// 腿とすねは、丸い端どうしが膝の中で重なる。境目で面の向きが急に変わると、陰の濃さが違って線に見えるので、
// 膝に近い法線ほど、2 つの間の向きへ寄せる。height は膝の高さ、tilt は、立っているときの、間の向きとの傾きの差
fn knee(part: &mut Part, height: f32, tilt: f32) {
    for mesh in &mut part[..LEVELS] {
        let mut corners = std::mem::take(&mut mesh.corners);
        for c in &mut corners {
            let near = ((0.13 - (c.at.y - height).abs()) / 0.09).clamp(0.0, 1.0);
            let flat = v3(c.normal.x, 0.0, c.normal.z);
            let flat = if flat.length() > 0.3 { flat } else { v3(c.at.x, 0.0, c.at.z) };
            if near == 0.0 || flat.length() < 1e-4 {
                continue;
            }
            let flat = flat.unit();
            c.normal = (c.normal * (1.0 - near) + v3(flat.x, flat.z * tilt, flat.z).unit() * near).unit();
        }
        let faces = std::mem::take(&mut mesh.faces);
        *mesh = match mesh.atlas.take() {
            Some(atlas) => Mesh::painted(corners, faces, atlas),
            None => Mesh::new(corners, faces),
        };
    }
}

fn build() -> Models {
    let mut models = Models((0..TABLE_COUNT).map(|_| Part::default()).collect());
    const PROPS: [(usize, fn() -> Part); 3] = [(BOMB, props::bomb), (HELD, props::rifle), (TABLE, props::table)];
    for ((place, _), part) in PROPS.iter().zip(parallel::parallel(PROPS.len(), |i| PROPS[i].1())) {
        models.0[*place] = part;
    }
    for level in 0..LEVELS {
        models.0[THIGH][level] = thigh([20, 14, 9, 6][level]);
    }
    models.0[THIGH][HIT] = thigh(7);
    for (who, file) in CASTS {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut parts = cast::read(&data).unwrap_or_else(|| panic!("{}: 読めません", path.display()));
        if let Some(thigh) = parts.drain(PARTS..).next() {
            models.0[who.painted_thigh()] = thigh;
        }
        for (i, part) in parts.into_iter().enumerate() {
            models.0[who.start() + i] = part;
        }
        knee(&mut models.0[who.start() + SHIN], 0.0, BEND);
        knee(&mut models.0[who.painted_thigh()], KNEE.y - HIP.y, -BEND);
    }
    knee(&mut models.0[THIGH], KNEE.y - HIP.y, -BEND);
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
    for (name, prop) in [("爆弾", BOMB), ("小銃", HELD), ("ターンテーブル", TABLE)] {
        println!("{name}: 三角形 {:?}", std::array::from_fn::<_, LEVELS, _>(|level| models.0[prop][level].faces.len()));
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
    assert!(loaded.0[Character::Yuki.painted_thigh()][..LEVELS].iter().all(|mesh| !mesh.faces.is_empty()));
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
            for (level, mesh) in part[..LEVELS].iter().enumerate() {
                assert!(!mesh.faces.is_empty(), "{who:?} {index} {level}");
            }
            assert_eq!(!part[HIT].faces.is_empty(), [UPPER, HEAD, SHIN, SHOE].contains(&index), "{who:?} {index}");
        }
        let shapes = |part: usize| (0..parts[part][0].count()).map(move |i| parts[part][0].corner(i)).map(|c| (c.at, c.uv));
        for face in FACES {
            for other in FACES {
                if face != other {
                    assert!(!shapes(FACE+face as usize).eq(shapes(FACE+other as usize)), "{who:?} {face:?} {other:?}");
                }
            }
        }
    }
}
