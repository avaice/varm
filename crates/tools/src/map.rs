// マップのファイル（maps/*.json）。書き方は maps/FORMAT.md
use crate::level::{self, Level, Strand};
use varm::light::Sky;
use varm::math::{Vec3, v3};
use varm::scene::{Link, MAX_LENGTH, Skin};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

type Point = [f32; 3];

fn vec([x, y, z]: Point) -> Vec3 {
    v3(x, y, z)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    sun: Option<Sun>,
    sky: SkyColors,
    areas: Vec<Area>,
    spawns: Spawns,
    #[serde(default)]
    sites: Vec<Area>,
    #[serde(default)]
    links: Vec<Area>, // name は、となりのマップの名前
    #[serde(default)]
    steam: Vec<Steam>,
    #[serde(default)]
    strings: Vec<Bulbs>,
    wear: Option<f32>, // 汚れとむらの強さ
    #[serde(default)]
    gloss: BTreeMap<String, f32>, // このマップでだけ、つやを変える材質
    #[serde(default)]
    light: BTreeMap<String, f32>, // このマップでだけ、光る強さを変える材質
    solids: Vec<serde_json::Value>, // 何番目が間違っているかを言えるように、後で 1 つずつ読む
    #[serde(default)]
    decor: Vec<serde_json::Value>, // 見えるだけの飾り。書き方は solids と同じで、当たり判定はない
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sun {
    direction: Point,
    color: Point,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkyColors {
    horizon: Point,
    zenith: Point,
    #[serde(default)]
    glow: Point,
    cloud: Option<f32>, // 雲が空を覆う割合
    haze: Option<f32>,  // 1 m 進む間に、屋外の霞に当たって散る光の割合
    dust: Option<f32>,  // 屋内の埃の分
    #[serde(default)]
    snow: f32, // 降る雪の量。1 で本降り
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Area {
    name: String,
    min: Point,
    max: Point,
}

// 湯気の立つ所
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Steam {
    min: Point,
    max: Point,
    haze: f32, // 1 m 進む間に、湯気に当たって散る光の割合
    #[serde(default = "yes")]
    puffs: bool, // false なら、湯気は立たず、霞だけが漂う
}

fn yes() -> bool {
    true
}

// 飾りの電球の列。折れ線（along）に沿って、同じ間隔で並べる。点が 1 つなら、そこに 1 つだけ置く
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bulbs {
    along: Vec<Point>,
    #[serde(default)]
    sag: f32, // 点と点の間の、真ん中のたるみ（m）
    #[serde(default = "third")]
    gap: f32, // 電球の間隔
    radius: f32,
    colors: Vec<Point>, // 順に使う
    #[serde(default)]
    power: f32, // 電球 1 つが、1 m 離れた白い面を照らす明るさ
    #[serde(default)]
    wink: f32, // またたきの深さ。0 なら点いたまま、1 なら消えるまで暗くなる
    wire: Option<Wire>,
}

// 電球を付ける線
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    material: String,
    radius: f32,
}

fn third() -> f32 {
    0.3
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spawns {
    attack: Vec<Spawn>,
    defend: Vec<Spawn>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spawn {
    at: Point,
    yaw: f32,
}

#[derive(Deserialize)]
pub(crate) enum Side {
    #[serde(rename = "+x")]
    East,
    #[serde(rename = "-x")]
    West,
    #[serde(rename = "+z")]
    North,
    #[serde(rename = "-z")]
    South,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    side: Side,
    material: String,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Shape {
    Box {
        material: String,
        min: Point,
        max: Point,
        #[serde(default)]
        rotate: Point,
        panel: Option<Panel>,
    },
    Ramp { material: String, min: Point, max: Point, up: Side },
    Stairs { material: String, min: Point, max: Point, up: Side, steps: usize },
    Cylinder {
        material: String,
        from: Point,
        to: Point,
        radius: f32,
        #[serde(default = "sixteen")]
        sides: usize,
    },
    Cone {
        material: String,
        from: Point,
        to: Point,
        radius: f32,
        #[serde(default)]
        top: f32, // to の側の半径。0 なら尖る
        #[serde(default = "sixteen")]
        sides: usize,
        #[serde(default)]
        turn: f32, // 軸のまわりに回す角度（度）
    },
    Convex { material: String, points: Vec<Point>, faces: Vec<Vec<usize>> }, // faces は、面ごとの、角の points の番号
    Girder { material: String, from: Point, to: Point, width: f32, height: f32 },
    Lamp { material: String, center: Point, size: [f32; 2], color: Point },
    Spot { material: String, center: Point, aim: Point, radius: f32, depth: f32, beam: f32, color: Point },
}

fn sixteen() -> usize {
    16
}

// textures/materials.json の 1 件。模様は textures/<名前>.jpg か .png
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub size: usize,         // 使うときの、長い方の辺の画素数
    pub meters: Option<f32>, // 模様 1 枚が何 m か。なければ、面 1 つに 1 枚をぴったり貼る
    pub tall: Option<f32>,   // 模様 1 枚の縦が何 m か。なければ、横（meters）と同じ
    pub bump: f32,           // 凹凸の強さ
    pub edge_tile: Option<String>, // 端をなじませる下地。半分の周期で2回繰り返す
    #[serde(default)]
    pub grain: Grain, // 近くで見たときの細かい凹凸の種類
    #[serde(default)]
    pub gloss: f32, // つや（0〜1）。磨いた床や水は、まわりが映り込む
    #[serde(default)]
    pub light: f32, // 自分で光る強さ。模様の白い所の明るさ
    pub picture: Option<String>, // ほかの材質の絵を使うときの、その名前。同じ絵を、光らせたり光らせなかったりできる
    pub twig: Option<Twig>, // 表面に散らす枝先
}

// 表面に散らす、枝先や草。葉が一枚ずつ見える小さな絵で、風で揺れる。当たり判定はない
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Twig {
    pub picture: String, // textures/<名前>.png。128 四方の絵を横に並べたもの
    pub many: f32,       // 1 m² あたりの数
    pub long: f32,       // 根元から先まで（m）
    pub wide: f32,       // 幅（m）
    #[serde(default)]
    pub rise: f32, // 伸びる向き。0 なら面にまっすぐ、正なら上へ、負なら下へ傾く
    #[serde(default = "half")]
    pub stray: f32, // 向きのばらつき
    #[serde(default = "breeze")]
    pub sway: f32, // 先の揺れる幅。長さに対する割合
    #[serde(default)]
    pub beside: f32, // 0 より大きければ、壁や箱がこの距離（m）より近くにある所だけに生やす
}

fn half() -> f32 {
    0.5
}

fn breeze() -> f32 {
    0.08
}

#[derive(Deserialize, Clone, Copy, Default)]
#[serde(rename_all = "lowercase")]
pub enum Grain {
    #[default]
    None,
    Stone,
    Metal,
    Wood,
    Cloth,
    Soil,
}

impl Material {
    pub fn skin(&self) -> Skin {
        use varm::scene::Grain as To;
        let grain = match self.grain {
            Grain::None => To::None,
            Grain::Stone => To::Stone,
            Grain::Metal => To::Metal,
            Grain::Wood => To::Wood,
            Grain::Cloth => To::Cloth,
            Grain::Soil => To::Soil,
        };
        Skin { grain, gloss: self.gloss }
    }
}

pub type Materials = BTreeMap<String, Material>;

pub fn materials(path: &Path) -> Result<Materials, String> {
    let list: Materials = read(path)?;
    for (name, m) in &list {
        if !m.size.is_power_of_two() || m.size > 2048 || m.meters.is_some_and(|v| v <= 0.0) {
            return Err(format!("{}: {name}: size は 2048 までの 2 の累乗、meters は正の数で書きます", path.display()));
        }
        if m.tall.is_some_and(|v| v <= 0.0 || m.meters.is_none() || m.edge_tile.is_some()) {
            return Err(format!("{}: {name}: tall は、meters のある材質に、正の数で書きます。edge_tile とは一緒に使えません", path.display()));
        }
        if m.twig.as_ref().is_some_and(|twig| twig.many <= 0.0 || twig.long <= 0.0 || twig.wide <= 0.0 || !(0.0..=1.0).contains(&twig.sway)) {
            return Err(format!("{}: {name}: twig の many、long、wide は正の数、sway は 0〜1 で書きます", path.display()));
        }
        if let Some(tile) = &m.edge_tile {
            let base = list.get(tile).ok_or_else(|| format!("{name}: 下地 {tile} がありません"))?;
            if m.size > 2 * base.size || base.edge_tile.is_some() || base.meters.is_none()
                || m.meters != base.meters.map(|width| 2.0 * width) {
                return Err(format!("{name}: 下地の2倍の周期と、2倍までのサイズが必要です"));
            }
        }
    }
    Ok(list)
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn ordered(min: Point, max: Point) -> Result<(Vec3, Vec3), String> {
    if (0..3).all(|i| min[i] < max[i]) { Ok((vec(min), vec(max))) } else { Err(format!("min は max より小さくします: {min:?} {max:?}")) }
}

pub fn load(path: &Path, materials: &Materials) -> Result<Level, String> {
    let file: File = read(path)?;
    build(file, materials).map_err(|e| format!("{}: {e}", path.display()))
}

fn build(file: File, materials: &Materials) -> Result<Level, String> {
    let sky = Sky { horizon: vec(file.sky.horizon), zenith: vec(file.sky.zenith), glow: vec(file.sky.glow) };
    let mut materials = materials.clone();
    for (name, gloss) in &file.gloss {
        materials.get_mut(name).ok_or_else(|| format!("gloss: 材質 {name} はありません"))?.gloss = *gloss;
    }
    for (name, light) in &file.light {
        materials.get_mut(name).ok_or_else(|| format!("light: 材質 {name} はありません"))?.light = *light;
    }
    let mut level = Level::new(materials, sky);
    level.cloud = file.sky.cloud.unwrap_or(level.cloud);
    level.haze = file.sky.haze.unwrap_or(level.haze);
    level.dust = file.sky.dust.unwrap_or(level.dust);
    level.snow = file.sky.snow;
    level.wear = file.wear.unwrap_or(level.wear);
    level.steam = file.steam.iter().map(|steam| level::Steam { min: vec(steam.min), max: vec(steam.max), haze: steam.haze, puffs: steam.puffs }).collect();
    if let Some(sun) = file.sun {
        if vec(sun.direction).length() < 1e-3 || sun.direction[1] <= 0.0 {
            return Err("sun.direction は、上（y が正）にある太陽への向きで書きます".into());
        }
        (level.sun, level.sunlight) = (vec(sun.direction).unit(), vec(sun.color));
    }
    for area in &file.areas {
        level.areas.push(ordered(area.min, area.max).map_err(|e| format!("areas の {}: {e}", area.name))?);
    }
    for (list, values) in [("solids", file.solids), ("decor", file.decor)] {
        let before = level.solids.len();
        for (i, value) in values.into_iter().enumerate() {
            let text = value.to_string();
            let shape = serde_json::from_value(value).map_err(|e| e.to_string());
            shape.and_then(|shape| add(&mut level, shape)).map_err(|e| format!("{list}[{i}]: {e}\n  {text}"))?;
        }
        if list == "decor" {
            level.loose += level.solids.len() - before;
        }
    }
    if let Some(part) = level.parts.iter().find(|part| part.face.width.max(part.face.height) > MAX_LENGTH) {
        return Err(format!("solids の中に、{MAX_LENGTH} m を超える面があります: {:?}", part.face.points));
    }
    for (i, bulbs) in file.strings.into_iter().enumerate() {
        string(&mut level, bulbs).map_err(|e| format!("strings[{i}]: {e}"))?;
    }
    for site in &file.sites {
        level.sites.push(ordered(site.min, site.max).map_err(|e| format!("sites の {}: {e}", site.name))?);
    }
    for link in file.links {
        let (min, max) = ordered(link.min, link.max).map_err(|e| format!("links の {}: {e}", link.name))?;
        level.links.push(Link { to: link.name, min, max });
    }
    for (team, spawns) in [("attack", &file.spawns.attack), ("defend", &file.spawns.defend)] {
        for (i, spawn) in spawns.iter().enumerate() {
            let head = vec(spawn.at) + v3(0.0, 1.0, 0.0);
            if !level.playable(head) || level.solids.iter().any(|s| s.planes.iter().all(|(n, d)| n.dot(head) < *d)) {
                return Err(format!("spawns.{team}[{i}] が areas の外か、立体の中にあります"));
            }
        }
    }
    if file.spawns.attack.is_empty() {
        return Err("spawns.attack が 1 つもありません".into());
    }
    let spawns = |list: Vec<Spawn>| list.into_iter().map(|s| varm::scene::Spawn { at: vec(s.at), yaw: s.yaw.to_radians() }).collect();
    (level.attack, level.defend) = (spawns(file.spawns.attack), spawns(file.spawns.defend));
    Ok(level)
}

fn string(level: &mut Level, bulbs: Bulbs) -> Result<(), String> {
    let Bulbs { along, sag, gap, radius, colors, power, wink, wire } = bulbs;
    let bright = colors.iter().all(|color| color.iter().all(|v| *v >= 0.0) && color.iter().any(|v| *v > 0.0));
    if along.is_empty() || colors.is_empty() || !bright || gap < 0.05 || !(0.005..=0.25).contains(&radius) || sag < 0.0 || !(0.0..=1.0).contains(&wink) {
        return Err("along と colors は 1 つ以上、gap は 0.05 以上、radius は 0.005〜0.25、sag は 0 以上、wink は 0〜1 で書きます".into());
    }
    let wire = match wire {
        Some(wire) if wire.radius > 0.0 => Some((level.material(&wire.material)?, wire.radius)),
        Some(_) => return Err("wire の radius は正の数で書きます".into()),
        None => None,
    };
    let [along, colors] = [along, colors].map(|list| list.into_iter().map(vec).collect());
    level.string(&Strand { along, sag, gap, radius, colors, power, wink, wire });
    Ok(())
}

fn add(level: &mut Level, shape: Shape) -> Result<(), String> {
    match shape {
        Shape::Box { material, min, max, rotate, panel } => {
            let (min, max) = ordered(min, max)?;
            let material = level.material(&material)?;
            let panel = match panel {
                Some(p) => Some((p.side, level.material(&p.material)?)),
                None => None,
            };
            level.panel_box(min, max, rotate, material, panel);
        }
        Shape::Ramp { material, min, max, up } => {
            let (min, max) = ordered(min, max)?;
            let material = level.material(&material)?;
            let corner = |x: bool, y: bool, z: bool| v3(if x { max.x } else { min.x }, if y { max.y } else { min.y }, if z { max.z } else { min.z });
            // a = 低い側の 2 点、b = 高い側の 2 点
            let (a, b): ([(bool, bool); 2], [(bool, bool); 2]) = match up {
                Side::East => ([(false, false), (false, true)], [(true, false), (true, true)]),
                Side::West => ([(true, false), (true, true)], [(false, false), (false, true)]),
                Side::North => ([(false, false), (true, false)], [(false, true), (true, true)]),
                Side::South => ([(false, true), (true, true)], [(false, false), (true, false)]),
            };
            let low = |(x, z): (bool, bool)| corner(x, false, z);
            let high = |(x, z): (bool, bool)| corner(x, true, z);
            level.polyhedron(vec![
                vec![low(a[0]), low(a[1]), low(b[1]), low(b[0])],
                vec![low(a[0]), low(a[1]), high(b[1]), high(b[0])],
                vec![low(b[0]), low(b[1]), high(b[1]), high(b[0])],
                vec![low(a[0]), low(b[0]), high(b[0])],
                vec![low(a[1]), low(b[1]), high(b[1])],
            ], material);
        }
        Shape::Stairs { material, min, max, up, steps } => {
            let (min, max) = ordered(min, max)?;
            let material = level.material(&material)?;
            if !(1..=100).contains(&steps) {
                return Err("steps は 1〜100 で書きます".into());
            }
            for i in 0..steps {
                let part = |n: usize| n as f32 / steps as f32;
                let (from, to) = (part(i), part(i + 1));
                let (mut low, mut high) = (min, max);
                high.y = min.y + (max.y - min.y) * to;
                match up {
                    Side::East => (low.x, high.x) = (min.x + (max.x - min.x) * from, min.x + (max.x - min.x) * to),
                    Side::West => (low.x, high.x) = (max.x - (max.x - min.x) * to, max.x - (max.x - min.x) * from),
                    Side::North => (low.z, high.z) = (min.z + (max.z - min.z) * from, min.z + (max.z - min.z) * to),
                    Side::South => (low.z, high.z) = (max.z - (max.z - min.z) * to, max.z - (max.z - min.z) * from),
                }
                level.cuboid(low, high, [0.0; 3], material);
            }
        }
        Shape::Cylinder { material, from, to, radius, sides } => {
            let material = level.material(&material)?;
            if (vec(to) - vec(from)).length() < 1e-3 || radius <= 0.0 || !(3..=64).contains(&sides) {
                return Err("from と to は離し、radius は正の数、sides は 3〜64 で書きます".into());
            }
            level.prism((vec(from) + vec(to)) * 0.5, (vec(to) - vec(from)) * 0.5, radius, sides, material);
        }
        Shape::Cone { material, from, to, radius, top, sides, turn } => {
            let material = level.material(&material)?;
            if !(3..=32).contains(&sides) || radius <= 0.0 || top < 0.0 || (vec(to) - vec(from)).length() < 1e-3 {
                return Err("sides は 3〜32、radius は正の数、top は 0 以上で、from と to は離して書きます".into());
            }
            level.cone(vec(from), vec(to), [radius, top], sides, turn.to_radians(), material);
        }
        Shape::Convex { material, points, faces } => {
            let material = level.material(&material)?;
            let points: Vec<Vec3> = points.into_iter().map(vec).collect();
            if faces.len() < 4 || faces.iter().any(|face| face.len() < 3 || face.iter().any(|i| *i >= points.len())) {
                return Err("faces は 4 面以上で、どの面も points の番号を 3 つ以上並べて書きます".into());
            }
            for face in &faces {
                let [a, b, c] = [0, 1, 2].map(|i| points[face[i]]);
                let normal = (b - a).cross(c - a).unit();
                let far = |p: Vec3| normal.dot(p - a);
                let (low, high) = points.iter().fold((0.0f32, 0.0f32), |(low, high), p| (low.min(far(*p)), high.max(far(*p))));
                if low < -2e-3 && high > 2e-3 || face.iter().any(|i| far(points[*i]).abs() > 2e-3) {
                    return Err(format!("へこんでいるか、角が 1 つの平面に乗っていません: 面 {face:?}"));
                }
            }
            level.polyhedron(faces.iter().map(|face| face.iter().map(|i| points[*i]).collect()).collect(), material);
        }
        Shape::Girder { material, from, to, width, height } => {
            let material = level.material(&material)?;
            if (vec(to) - vec(from)).length() < 1e-3 || width < 0.05 || height < 0.06 {
                return Err("from と to は離し、width は 0.05 以上、height は 0.06 以上で書きます".into());
            }
            level.girder(vec(from), vec(to), width, height, material);
        }
        Shape::Lamp { material, center, size, color } => {
            let material = level.material(&material)?;
            if size[0] <= 0.0 || size[1] <= 0.0 {
                return Err("size は正の数で書きます".into());
            }
            level.lamp(vec(center), v3(size[0] * 0.5, 0.0, size[1] * 0.5), vec(color), material);
        }
        Shape::Spot { material, center, aim, radius, depth, beam, color } => {
            let material = level.material(&material)?;
            if radius <= 0.0 || depth <= 0.0 || !(1.0..=80.0).contains(&beam) || (vec(aim) - vec(center)).length() < 0.1 {
                return Err("radius と depth は正の数、beam は 1〜80（度）、aim は center から離して書きます".into());
            }
            level.spot(vec(center), vec(aim), (radius, depth), beam.to_radians(), vec(color), material);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use varm::body::{Body, Place};
    use varm::cast::{CAST, Character};
    use varm::model::{Bone, Corner, Mesh, Models};
    use varm::sunlit::Caster;
    use varm::player::{Input, Player};
    use crate::pack::{Baked, Packed, pack};
    use crate::shine::{Coat, Shine};
    use crate::trace::{Cover, Grid, Tracer};
    use varm::baked::{CELLS, cells};
    use varm::math::Camera;
    use varm::render::Renderer;
    use varm::scene::{Face, Scene, Texture};
    use varm::work::Alone;

    fn level(solids: &str) -> Result<Level, String> {
        let text = format!(
            r#"{{"sky": {{"horizon": [1, 1, 1], "zenith": [1, 1, 1]}}, "areas": [{{"name": "a", "min": [0, 0, 0], "max": [9, 9, 9]}}],
                "spawns": {{"attack": [{{"at": [1, 0, 1], "yaw": 0}}], "defend": []}}, "solids": [{solids}]}}"#
        );
        let materials = [
            ("wall".to_string(), Material { size: 256, meters: Some(2.0), tall: None, bump: 1.0, edge_tile: None, grain: Grain::None, gloss: 0.0, light: 0.0, picture: None, twig: None }),
            ("panel".to_string(), Material { size: 256, meters: None, tall: None, bump: 0.0, edge_tile: None, grain: Grain::None, gloss: 0.0, light: 0.0, picture: None, twig: None }),
            ("poster".to_string(), Material { size: 1024, meters: Some(8.0), tall: Some(2.0), bump: 0.0, edge_tile: None, grain: Grain::None, gloss: 0.0, light: 0.0, picture: None, twig: None }),
        ].into();
        build(serde_json::from_str(&text).map_err(|e| e.to_string())?, &materials)
    }

    #[test]
    fn box_panel_follows_rotation_without_adding_geometry() {
        for (side, x, z) in [("+x", 0., -1.), ("-x", 0., 1.), ("+z", 1., 0.), ("-z", -1., 0.)] {
            let map = level(&format!(r#"{{"type":"box","material":"wall","min":[3,0,3],"max":[6,2,4],
                "rotate":[0,90,0],"panel":{{"side":"{side}","material":"panel"}}}}"#)).unwrap();
            assert_eq!((map.solids.len(), map.parts.len()), (1, 6));
            let mut panels = 0;
            for p in &map.parts {
                let f = &p.face;
                if map.used[f.texture] == "panel" {
                    panels += 1;
                    assert!((f.normal.x - x).abs() < 0.0001 && (f.normal.z - z).abs() < 0.0001);
                    assert_eq!(f.uv, [0., 1. / f.width, 0., 1. / f.height]);
                } else {
                    assert_eq!(f.uv[1], 0.5);
                }
            }
            assert_eq!(panels, 1);
        }
    }

    // 横長の絵は、横と縦の長さのとおりに貼って、画素の数も横長にする。飾り（decor）には、当たり判定がない
    #[test]
    fn wide_pictures_and_decor() {
        let map = level(r#"{"type": "box", "material": "poster", "min": [0, 0, 0], "max": [9, 3, 1]}],
            "decor": [{"type": "box", "material": "wall", "min": [3, 3, 0], "max": [4, 4, 1]}"#).unwrap();
        assert_eq!((map.solids.len(), map.firm().len()), (2, 1));
        let front = &map.parts.iter().find(|part| part.face.normal.z < -0.9).unwrap().face;
        assert_eq!((front.uv[1], front.uv[3]), (0.125, 0.5));
        assert_eq!(map.shape(front.texture, 1024), (1024, 256));
    }

    #[test]
    fn every_shape_is_convex_and_faces_outward() {
        for up in ["+x", "-x", "+z", "-z"] {
            let level = level(&format!(
                r#"{{"type": "ramp", "material": "wall", "min": [3, 0, 3], "max": [5, 1, 6], "up": "{up}"}},
                   {{"type": "stairs", "material": "wall", "min": [3, 0, 3], "max": [5, 1, 6], "up": "{up}", "steps": 4}},
                   {{"type": "box", "material": "wall", "min": [3, 0, 3], "max": [5, 1, 6], "rotate": [10, 20, 30]}},
                   {{"type": "cylinder", "material": "wall", "from": [3, 1, 3], "to": [5, 2, 6], "radius": 0.3}},
                   {{"type": "cone", "material": "wall", "from": [3, 1, 3], "to": [5, 2, 6], "radius": 0.3, "sides": 5}},
                   {{"type": "cone", "material": "wall", "from": [3, 1, 3], "to": [3, 2, 3], "radius": 0.2, "top": 0.4, "turn": 20}},
                   {{"type": "convex", "material": "wall", "points": [[3, 0, 3], [5, 0, 3], [3, 0, 6], [3, 2, 3]], "faces": [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]]}},
                   {{"type": "spot", "material": "wall", "center": [4, 3, 4], "aim": [5, 0, 5], "radius": 0.1, "depth": 0.3, "beam": 20, "color": [9, 9, 9]}}"#
            )).unwrap();
            assert_eq!(level.solids.len(), 11);
            for part in &level.parts {
                let solid = &level.solids[part.solid];
                assert!(part.face.points.iter().all(|p| solid.planes.iter().all(|(n, d)| n.dot(*p) < d + 1e-3)));
            }
        }
    }

    // 始まる場所（1, 0, 1）から +z へ歩いて、着いた所
    fn walk(solids: &str) -> Vec3 {
        let floor = r#"{"type": "box", "material": "wall", "min": [0, -1, 0], "max": [9, 0, 9]}"#;
        let level = level(&format!("{floor}, {solids}")).unwrap();
        let scene = Scene { sun: level.sun, sky: level.sky, attack: level.attack, defend: vec![], sites: vec![], links: vec![], textures: vec![], faces: vec![], solids: level.solids, blocks: vec![], points: vec![], vis: Default::default(), index: Default::default(), sunlit: Default::default(), minimap: None, dome: vec![], air: Default::default() };
        let mut player = Player::new(scene.attack[0].at, scene.attack[0].yaw);
        for _ in 0..90 {
            player.step(&scene, Input { forward: 1.0, ..Input::default() }, 1.0, 1.0 / 60.0);
        }
        player.at
    }

    #[test]
    fn ramps_and_stairs_can_be_walked_up() {
        let top = r#"{"type": "box", "material": "wall", "min": [0, 0, 5], "max": [3, 1.5, 9]}"#;
        let ramp = walk(&format!(r#"{{"type": "ramp", "material": "wall", "min": [0, 0, 2], "max": [3, 1.5, 5], "up": "+z"}}, {top}"#));
        let stairs = walk(&format!(r#"{{"type": "stairs", "material": "wall", "min": [0, 0, 2], "max": [3, 1.5, 5], "up": "+z", "steps": 8}}, {top}"#));
        for at in [ramp, stairs] {
            assert!(at.z > 5.5 && (at.y - 1.5).abs() < 0.05, "{at:?}");
        }
        let wall = walk(r#"{"type": "box", "material": "wall", "min": [0, 0, 3], "max": [3, 0.5, 9]}"#);
        assert!(wall.z < 2.8 && wall.y < 0.05, "{wall:?}");
    }

    #[test]
    fn shots_hit_the_part_they_point_at() {
        let level = level(r#"{"type": "box", "material": "wall", "min": [0, -1, 0], "max": [9, 0, 9]}"#).unwrap();
        let scene = Scene { sun: level.sun, sky: level.sky, attack: level.attack, defend: vec![], sites: vec![], links: vec![], textures: vec![], faces: vec![], solids: level.solids, blocks: vec![], points: vec![], vis: Default::default(), index: Default::default(), sunlit: Default::default(), minimap: None, dome: vec![], air: Default::default() };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/fps/models.bin");
        let models = Models::read(&std::fs::read(path).expect("./dev.sh で build/fps/models.bin を作る")).unwrap();
        let mut body = Body::new(&scene, &Player::new(v3(4.0, 0.0, 6.0), std::f32::consts::PI));
        let eye = v3(4.0, 1.6, 2.0);
        let hit = |body: &Body, who: Character, x: f32, y: f32| body.trace(eye, (v3(x, y, 6.0) - eye).unit(), &models, who).map(|shot| shot.place);
        for who in CAST {
            assert_eq!(hit(&body, who, 4.0, 1.62), Some(Place::Head), "{who:?}");
            assert_eq!(hit(&body, who, 4.0, 1.25), Some(Place::Chest), "{who:?}");
            assert_eq!(hit(&body, who, 4.13, 0.5), Some(Place::Leg), "{who:?}");
            assert_eq!(hit(&body, who, 4.6, 1.25), None, "{who:?}");
        }
        // スカートの裾は、中に体がないので通り抜ける
        assert_eq!(hit(&body, Character::Shiori, 4.28, 0.65), None);
        body.die(&scene, v3(0.0, 0.0, 1.0));
        assert_eq!(hit(&body, CAST[0], 4.0, 1.25), None);
    }

    // 天井の穴から差す日の筋の中だけ、空気が日なたになる
    #[test]
    fn sunlight_falls_through_a_hole_in_the_roof() {
        let mut level = level(r#"{"type": "box", "material": "wall", "min": [0, -1, 0], "max": [9, 0, 9]}, {"type": "box", "material": "wall", "min": [0, 3, 0], "max": [3, 4, 9]},
            {"type": "box", "material": "wall", "min": [5, 3, 0], "max": [9, 4, 9]}, {"type": "box", "material": "wall", "min": [3, 3, 0], "max": [5, 4, 3]}, {"type": "box", "material": "wall", "min": [3, 3, 5], "max": [5, 4, 9]},
            {"type": "box", "material": "wall", "min": [-1, 0, 0], "max": [0, 3, 9]}, {"type": "box", "material": "wall", "min": [9, 0, 0], "max": [10, 3, 9]},
            {"type": "box", "material": "wall", "min": [0, 0, -1], "max": [9, 3, 0]}, {"type": "box", "material": "wall", "min": [0, 0, 9], "max": [9, 3, 10]}"#).unwrap();
        (level.sun, level.sunlight) = (v3(0.0, 1.0, 0.0), v3(4.0, 4.0, 4.0));
        level.areas = vec![(v3(0.0, 0.0, 0.0), v3(9.0, 3.0, 9.0))];
        let tracer = Tracer::new(&level, vec![Coat { mean: v3(0.5, 0.5, 0.5), shine: None }; 2]);
        let air = crate::air::bake(&tracer, &tracer.glow(), 8);
        let (size, texels) = &air.levels[0];
        let at = |p: Vec3| {
            let [x, y, z] = [p.x - air.corner.x, p.y - air.corner.y, p.z - air.corner.z].map(|v| (v / air.cell).round() as usize);
            texels[(z * size[1] + y) * size[0] + x]
        };
        let sunny = |p: Vec3| at(p) >> 24;
        assert!(sunny(v3(4.0, 1.5, 4.0)) > 100 && sunny(v3(1.5, 1.5, 4.0)) == 0 && sunny(v3(4.0, 1.5, 7.0)) == 0, "{} {}", sunny(v3(4.0, 1.5, 4.0)), sunny(v3(1.5, 1.5, 4.0)));
        assert!(at(v3(1.5, 1.5, 4.0)) & 0xFF > 0); // 日陰にも、照り返しは届く
        assert!(air.levels.len() > 1 && air.levels[1].1.iter().any(|texel| texel >> 24 > 50));
    }

    // 電球の連なりと、光る材質の面は、まわりの床を照らす。電球の付いた線には、当たり判定がない
    #[test]
    fn bulbs_and_glowing_faces_light_the_floor() {
        let floor = r#"{"type": "box", "material": "wall", "min": [0, -1, 0], "max": [9, 0, 9]}"#;
        // 床の上の点 (x, z) に届く光
        let light = |scene: &Scene, x: f32, z: f32| {
            let face = scene.faces.iter().find(|face| face.normal.y > 0.9 && face.width > 8.0).unwrap();
            let at = v3(x, 0.0, z) - face.origin;
            let ways = varm::baked::blend(scene, face, at.dot(face.s) * CELLS as f32, at.dot(face.t) * CELLS as f32);
            [0, 1, 2].map(|c| (ways[0][c] + ways[1][c] + ways[2][c]) / 3.0)
        };
        let bulbs = r#"], "strings": [{"along": [[3, 2, 3], [6, 2, 3]], "gap": 0.5, "sag": 0.4, "radius": 0.02, "colors": [[4, 1, 0]], "power": 0.5, "wire": {"material": "wall", "radius": 0.01}}"#;
        let strung = level(&format!("{floor}{bulbs}")).unwrap();
        assert!((6..=8).contains(&strung.bulbs.len()) && strung.loose > 2 && strung.firm().len() == 1, "{} {}", strung.bulbs.len(), strung.loose);
        assert!(strung.bulbs.iter().all(|bulb| (1.55..2.01).contains(&bulb.at.y)));
        let scene = baked(strung, 0.5, 8);
        let (under, away) = (light(&scene, 4.5, 3.0), light(&scene, 4.5, 8.0));
        assert!(under[0] > away[0] + 0.3 && under[0] - away[0] > (under[1] - away[1]) * 3.0 && (under[2] - away[2]).abs() < 0.1, "{under:?} {away:?}");

        let sign = r#"{"type": "box", "material": "wall", "min": [3, 0, 4], "max": [6, 2, 4.5], "panel": {"side": "+z", "material": "panel"}}"#;
        let white = v3(0.5, 0.5, 0.5);
        let shine = Shine::new(&[white; 64], (8, 8), &varm::glow::Glow::new((8, 8), vec![6.0; 64]));
        let scene = painted(level(&format!("{floor}, {sign}")).unwrap(), vec![Coat { mean: white, shine: None }, Coat { mean: white, shine: None }, Coat { mean: white, shine: Some(shine) }], 8);
        let (front, back) = (light(&scene, 4.5, 5.2), light(&scene, 4.5, 3.3));
        assert!(front[0] > back[0] + 0.3, "{front:?} {back:?}");
    }

    // 三角の面では、面の外の点を見分ける
    #[test]
    fn covers_know_the_shape_of_the_face() {
        let level = level(r#"{"type": "ramp", "material": "wall", "min": [3, 0, 3], "max": [7, 2, 7], "up": "+x"}, {"type": "box", "material": "wall", "min": [0, 0, 0], "max": [1, 1, 1]}"#).unwrap();
        for part in &level.parts {
            let (face, cover) = (&part.face, Cover::new(&part.face));
            let (wide, tall) = (cells(face.width), cells(face.height));
            let inside = (0..=tall).flat_map(|y| (0..=wide).map(move |x| (x, y))).filter(|(x, y)| cover.near(*x, *y, 0.01)).count();
            let share = inside as f32 / ((wide + 1) * (tall + 1)) as f32;
            assert!(if face.points.len() == 3 { (0.45..0.56).contains(&share) } else { share == 1.0 }, "{share}");
            assert!(face.points.iter().all(|p| {
                let p = *p - face.origin;
                cover.near((p.dot(face.s) * CELLS as f32).round() as usize, (p.dot(face.t) * CELLS as f32).round() as usize, 1.0)
            }));
        }
    }

    // 汚れは壁ぎわの床に多く付き、光を消したり、明るくしすぎたりはしない
    #[test]
    fn dirt_gathers_beside_walls() {
        let mut level = level(r#"{"type": "box", "material": "wall", "min": [0, -1, 0], "max": [9, 0, 9]}, {"type": "box", "material": "wall", "min": [6, 0, 0], "max": [9, 3, 9]}"#).unwrap();
        let grids: Vec<Option<Grid>> = level.parts.iter().map(|part| {
            let (width, height) = (cells(part.face.width) + 1, cells(part.face.height) + 1);
            Some(Grid { width, height, light: vec![[v3(1.0, 1.0, 1.0); 3]; width * height] })
        }).collect();
        level.wear = 0.0;
        let shown: Vec<Vec<bool>> = level.parts.iter().map(|part| { let (wide, tall) = varm::baked::blocks(&part.face); vec![true; wide * tall] }).collect();
        assert!(Tracer::new(&level, vec![]).wear(&grids, &shown).iter().all(Option::is_none));
        level.wear = 1.0;
        let (mut beside, mut open) = ((0.0, 0), (0.0, 0));
        for (part, grid) in level.parts.iter().zip(Tracer::new(&level, vec![]).wear(&grids, &shown)) {
            let (face, grid) = (&part.face, grid.unwrap());
            for (i, light) in grid.light.iter().enumerate() {
                let v = light[0];
                assert!([v.x, v.y, v.z].iter().all(|v| (0.1..1.6).contains(v)), "{v:?}");
                let p = face.origin + face.s * ((i % grid.width) as f32 / CELLS as f32) + face.t * ((i / grid.width) as f32 / CELLS as f32);
                if face.normal.y > 0.7 && p.y < 0.1 && p.x < 5.9 {
                    let sum = if p.x > 5.75 { &mut beside } else { &mut open };
                    *sum = (sum.0 + v.x, sum.1 + 1);
                }
            }
        }
        assert!(beside.0 / (beside.1 as f32) < open.0 / open.1 as f32 - 0.1, "{beside:?} {open:?}");
    }

    // メモリが足りずにページを手放しながら描いても、できあがる絵は同じ
    #[test]
    fn little_memory_draws_the_same_picture() {
        let level = level(r#"{"type": "box", "material": "wall", "min": [0, -1, 0], "max": [9, 0, 9]}, {"type": "box", "material": "wall", "min": [2, 0, 3], "max": [5, 1.3, 4.1], "rotate": [0, 30, 0]}"#).unwrap();
        let scene = baked(level, 1.0, 1);
        let mut renderers = [0, 64 << 20].map(|limit| Renderer::new(&scene, 160, 120, limit));
        for i in 0..24 {
            let camera = Camera::new(v3(1.0, 1.6, 1.0), i as f32 * 0.5, -0.4);
            for renderer in &mut renderers {
                renderer.draw(&scene, &camera, &Alone);
                while !renderer.settled() {
                    renderer.draw(&scene, &camera, &Alone);
                }
            }
            assert!(renderers[0].pixels[..] == renderers[1].pixels[..], "{i}");
        }
        assert!(renderers[0].memory() < renderers[1].memory());
    }

    // 動きながら床から目を離し、映り込みが消えたところで止まっても、描き終わりになる
    #[test]
    fn looking_away_from_a_mirror_settles() {
        let far: String = (1..9).map(|i| format!(r#", {{"type": "box", "material": "wall", "min": [{0}, 0.1, 8.3], "max": [{0}.1, 0.2, 8.4]}}"#, i)).collect();
        let near = r#"{"type": "box", "material": "wall", "min": [0, -1, 0], "max": [9, 0, 9]}, {"type": "box", "material": "wall", "min": [2, 0, 1.4], "max": [7, 4, 1.6]}"#;
        let mut scene = baked(level(&(near.to_string() + &far)).unwrap(), 0.5, 1);
        scene.textures.iter_mut().for_each(|texture| texture.skin.gloss = 0.5);
        let mut renderer = Renderer::new(&scene, 160, 120, 64 << 20);
        for turn in 0..6 {
            let mut look = |yaw: f32| {
                renderer.draw(&scene, &Camera::new(v3(4.5, 1.6, 1.0), yaw, 0.0), &Alone);
                renderer.settled()
            };
            (0..20 + turn).for_each(|i| { look(1.6 + i as f32 * 0.01); }); // 床が見える
            (0..20).for_each(|i| { look(i as f32 * 0.001); });             // 目の前の壁だけが見える
            assert!((0..100).any(|_| look(0.0)), "{turn}");
        }
    }

    // 日なたに落ちる影は、同じ形の箱を置いて焼いた影と同じ所に、同じ濃さで落ちる。建物の影の中では、二重に暗くならない
    #[test]
    fn shadows_of_people_match_baked_ones() {
        let (low, high) = ([v3(3.6, 0.0, 4.0), v3(2.0, 0.0, 6.6)], [v3(4.0, 1.7, 4.5), v3(2.3, 0.8, 7.2)]); // 日なたの物と、塀の影の中の物
        let map = |more: &str| {
            let mut level = level(&(r#"{"type": "box", "material": "wall", "min": [0, -1, 0], "max": [9, 0, 9]}, {"type": "box", "material": "wall", "min": [1, 0, 5.5], "max": [1.4, 3, 9]}"#.to_string() + more)).unwrap();
            (level.sun, level.sunlight) = (v3(-0.5, 0.8, -0.2).unit(), v3(6.0, 5.0, 4.0));
            baked(level, 0.5, 24)
        };
        let solid = |i: usize| format!(r#", {{"type": "box", "material": "wall", "min": [{}, 0, {}], "max": [{}, {}, {}]}}"#, low[i].x, low[i].z, high[i].x, high[i].y, high[i].z);
        let (empty, full) = (map(""), map(&solid(0)));
        let (wide, tall) = (640, 480);
        let camera = Camera::new(v3(5.0, 2.6, 0.6), -0.1, -0.5);
        let draw = |scene: &Scene| {
            let mut renderer = Renderer::new(scene, wide, tall, 64 << 20);
            renderer.draw(scene, &camera, &Alone);
            while !renderer.settled() {
                renderer.draw(scene, &camera, &Alone);
            }
            renderer
        };
        let (mut renderer, baked) = (draw(&empty), draw(&full));
        let clear = renderer.pixels.to_vec();
        let shapes = [0, 1].map(|i| cuboid(low[i], high[i]));
        for i in [0, 1] {
            let foot = v3((low[i].x + high[i].x) * 0.5, 0.0, (low[i].z + high[i].z) * 0.5);
            let caster = Caster::new(&empty, &renderer, &camera, foot, low[i], high[i]);
            assert_eq!(caster.is_some(), i == 0, "{i}"); // 日陰に立つ物の影は、調べる前にやめる
            if let Some(mut caster) = caster {
                caster.add(&shapes[i], &Bone::new(Vec3::default(), 0.0, 0.0), None);
                let mut shades = Vec::new();
                caster.cast(&mut shades);
                shades.iter().for_each(|shade| renderer.shade(&camera, shade));
            }
        }
        // 床の点 p から向き dir に、箱 i を広げたり縮めたりしたものがあるか
        let hits = |p: Vec3, dir: Vec3, i: usize, more: f32| {
            let ends = [(p.x, dir.x, low[i].x, high[i].x), (p.y, dir.y, low[i].y, high[i].y), (p.z, dir.z, low[i].z, high[i].z)].map(|(p, d, low, high)| {
                let (a, b) = ((low - more - p) / d, (high + more - p) / d);
                (a.min(b), a.max(b))
            });
            ends.iter().map(|e| e.0).fold(0.0, f32::max) < ends.iter().map(|e| e.1).fold(f32::MAX, f32::min)
        };
        let bright = |pixel: u32| (pixel & 255) + (pixel >> 8 & 255) + (pixel >> 16 & 255);
        let half = varm::render::HALF_WIDTH;
        let (mut dark, mut plain) = (vec![], vec![]);
        for (x, y) in (0..tall).flat_map(|y| (0..wide).map(move |x| (x, y))) {
            let at = |v: usize, count: usize| (v as f32 + 0.5 - count as f32 * 0.5) / (wide as f32 * 0.5) * half;
            let ray = camera.forward + camera.right * at(x, wide) - camera.up * at(y, tall);
            let p = camera.eye + ray * (camera.eye.y / -ray.y);
            // 箱と塀に隠れない、床の見える所だけを比べる
            if ray.y > -0.05 || !(0.1..8.9).contains(&p.x) || !(0.1..8.9).contains(&p.z) || hits(p, camera.eye - p, 0, 0.05) || (0.9..1.5).contains(&p.x) || p.x < 0.9 && p.z > 5.0 {
                continue;
            }
            let i = y * renderer.stride() + x;
            let (before, after, want) = (bright(clear[i]), bright(renderer.pixels[i]), bright(baked.pixels[i]));
            let sun = empty.sun;
            if hits(p + v3(0.0, 0.001, 0.0), sun, 0, -0.06) {
                dark.push((before, after, want));
            } else if !hits(p + v3(0.0, 0.001, 0.0), sun, 0, 0.10) {
                plain.push((before, after, want));
            }
        }
        assert!(dark.len() > 500 && plain.len() > 100_000, "{} {}", dark.len(), plain.len());
        let mean = |list: &[(u32, u32, u32)], pick: fn(&(u32, u32, u32)) -> u32| list.iter().map(pick).sum::<u32>() as f32 / list.len() as f32 / 3.0;
        let (before, after, want) = (mean(&dark, |v| v.0), mean(&dark, |v| v.1), mean(&dark, |v| v.2));
        assert!(after < before * 0.75 && (after - want).abs() < 3.0, "{before} {after} {want}");
        assert!(plain.iter().all(|(before, after, _)| before.abs_diff(*after) <= 6)); // ふちのぼけの分だけは変わる
    }

    // 向かい合う 2 つの角が low と high の箱
    fn cuboid(low: Vec3, high: Vec3) -> Mesh {
        let corners = (0..8).map(|i| {
            let pick = |bit: usize, a: f32, b: f32| if i >> bit & 1 == 0 { a } else { b };
            Corner { at: v3(pick(0, low.x, high.x), pick(1, low.y, high.y), pick(2, low.z, high.z)), normal: v3(0.0, 1.0, 0.0), stuff: 0, shade: 1.0, uv: [0; 2] }
        }).collect();
        let sides: [[u16; 4]; 6] = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        Mesh::new(corners, sides.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect())
    }

    // level を、材質の反射率 white で焼いたもの
    fn baked(level: Level, white: f32, samples: usize) -> Scene {
        painted(level, vec![Coat { mean: v3(white, white, white), shine: None }; 2], samples)
    }

    // 人のいる側に出ている面の、光のまとまりを、全部見えることにする
    fn shown(level: &Level, tracer: &Tracer) -> Vec<Vec<bool>> {
        level.parts.iter().zip(tracer.open()).map(|(part, open)| { let (wide, tall) = varm::baked::blocks(&part.face); vec![true; if open { wide * tall } else { 0 }] }).collect()
    }

    fn painted(level: Level, coats: Vec<Coat>, samples: usize) -> Scene {
        let (grids, air) = {
            let tracer = Tracer::new(&level, coats);
            let glow = tracer.glow();
            let shown = shown(&level, &tracer);
            (tracer.bake(&glow, samples, &shown).into_iter().zip(shown).collect::<Vec<_>>(), crate::air::bake(&tracer, &glow, 1))
        };
        let list: Vec<(&Face, crate::trace::Grid, Vec<bool>)> = level.parts.iter().zip(grids).filter_map(|(part, (grid, shown))| Some((&part.face, grid?, shown))).collect();
        let list: Vec<Baked> = list.iter().map(|(face, light, shown)| Baked { face, light: crate::trace::Grid { width: light.width, height: light.height, light: light.light.clone() }, stained: None, shown }).collect();
        let Packed { firsts, blocks, points, .. } = pack(&list);
        let faces = list.iter().zip(firsts).map(|(baked, light)| Face { light, ..baked.face.clone() }).collect();
        let texture = || Texture::new((4, 4), 1.0, Skin::default(), (0..16u8).map(|i| [i * 15, i * 9, i * 3]));
        let scene = Scene { sun: level.sun, sky: level.sky, attack: level.attack, defend: vec![], sites: vec![], links: vec![], textures: vec![texture(), texture(), texture()], faces, solids: level.solids, blocks, points, vis: Default::default(), index: Default::default(), sunlit: Default::default(), minimap: None, dome: vec![], air: Default::default() };
        Scene::read(&[scene.write(crate::texture::pack), air.tail()].concat()).unwrap()
    }

    #[test]
    fn mistakes_name_the_solid() {
        let error = |solids: &str| level(solids).err().unwrap();
        assert!(error(r#"{"type": "box", "material": "gold", "min": [3, 0, 3], "max": [4, 1, 4]}"#).contains("solids[0]"));
        assert!(error(r#"{"type": "box", "material": "wall", "min": [3, 0, 3], "max": [4, 0, 4]}"#).contains("min"));
        assert!(error(r#"{"type": "box", "material": "wall", "min": [0, 0, 0], "max": [4, 2, 4]}"#).contains("spawns.attack[0]"));
        assert!(error(r#"{"type": "box", "material": "wall", "min": [3, 0, 3], "max": [4, 1, 4], "yaw": 3}"#).contains("yaw"));
    }
}
