// Blender で作った人物の一番細かい形から、段階ごとの形と模様を作る。cast/detail.py が呼ぶ
//   lods <元の形.kpc> <元データのフォルダ> <出力.kpc> [段階]
//   lods <元の形.kpc> <元データのフォルダ>   腕の跡を埋めた絵（roll.jpg）だけを、元データのフォルダに書く
// 形を減らし、模様を割り付け直して、元の模様を細かくした物（fine）に、元データの細かさと陰を足して写す。
// 段階（0 が一番細かい）を付けると、見るためにそれだけを作り、どの段階にも同じ物を入れる
#[path = "models/cast.rs"]
mod cast;
#[path = "models/close.rs"]
mod close;
#[path = "models/field.rs"]
mod field;
#[path = "models/mend.rs"]
mod mend;
#[path = "models/parallel.rs"]
mod parallel;
#[path = "models/roll.rs"]
mod roll;
#[path = "models/scan.rs"]
mod scan;
#[path = "models/sheet.rs"]
mod sheet;
#[path = "models/simplify.rs"]
mod simplify;
#[path = "models/tree.rs"]
mod tree;
#[path = "models/unwrap.rs"]
mod unwrap;

use field::Field;
use parallel::parallel;
use roll::{Roll, View};
use scan::{Paint, Scan, Spot, Warp};
use sheet::{Builder, each_near, fill, picture, short, weights};
use simplify::{Net, Simplifier};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use tree::{Tree, blend, openness};
use unwrap::{Layout, Spots, unwrap};
use varm::body::{ANKLE, HIP, KNEE, NECK, WAIST};
use varm::cast::{FACE, FACES, HAIR, HEAD, KNOT, LIGHT_HAIR, LOCKS, PARTS, SHIN, SKIN, SKIRT, UPPER};
use varm::math::{Vec3, v3};
use varm::model::{Atlas, Corner, HIT, LEVELS, Mesh, Part};

// 段階ごとの、三角形を減らすときに許すずれ（m）と、模様の大きさ。一番細かい段階は、毛束の重なりが少しでも動くと隙間が開くので、元の形のまま使う
const STEPS: [(f32, usize); LEVELS] = [(0.0, 1536), (0.0016, 1024), (0.0028, 768), (0.0044, 512), (0.0066, 384), (0.0101, 256), (0.0154, 192), (0.0220, 128)];
const WIDER: f32 = 1.125; // 表情の絵が覆う範囲。元の絵の何倍か（cast/enlarge.py の widen と同じ）
const DARK: f32 = 0.5; // 元データの細かい凹凸の陰を、どれだけ付けるか
const SKIN_DARK: f32 = 0.15; // 顔の肌は、細かい陰が汚れに見えるので、ごく薄くする
const SOFT: f32 = 0.022; // 顎と首の肌の法線を、いつもならす広さ（m）
const FACE_SOFT: f32 = 0.006; // 表情の絵を貼る面では、鼻筋を残すために狭くする
const SLIT: f32 = 0.07; // 縁の長さがこれより短い穴は、どこにあってもふさぐ（m）
const ODD: f32 = 10.0; // 細かくした模様の色が、今の形の模様のすぐ近くにある色から、はみ出してよい量
const STRAND: f32 = 12.0; // 髪に足す元データの細かさの、色の差の限り。形が元データとぴったりは合わないので、奥の肌や影の色を拾うことがある

struct Person {
    parts: Vec<Mesh>, // UPPER から SHOE まで。色を塗った腿があれば、その後
    trees: Vec<Tree>,
    painted: Vec<bool>, // 頭の面のうち、表情の絵を貼る物
    held: Vec<bool>, // 頭の面のうち、近くで見る段階では動かさない物
    under: usize, // 頭の面のうち、これより後ろの番号は、浮かせる前の所に残した面。元の形のまま使う段階でだけ使う
    masks: Vec<(Mesh, Tree)>, // 元の形の、表情ごとの面。頭から少し浮かせてある。閉じたまぶたを平らに見せるなど、法線は表情ごとに違うことがある
    rough: Paint, // 今の形の模様
    fine: Paint, // それを細かくした物
    crisp: Vec<Vec<f32>>, // 部位の面ごとの、今の形の模様の細かさが足りている度合い
    plain: HashMap<usize, [f32; 3]>, // 上半身の面のうち、1 色で塗ってある物の色
    needs: Vec<Vec<f32>>, // 部位の面ごとの大事さ
    hits: Vec<Mesh>, // 弾を当てる形
    tiles: Vec<Tile>,
    chin: Vec<(Vec3, [f32; 3], f32)>, // 顔の前の側の肌の、細かく分けた点ごとの、位置と色と面積
    scan: Scan,
    warps: Vec<Warp>, // 部位の形を、元データに重ねる動かし方
    origins: [Vec3; 7], // 部位の座標の、体の中での原点
    arms: Vec<Vec<bool>>, // 部位の面ごとの、腕かどうか。腕のない部位は空
    roll: Option<Roll>, // 腕の跡を埋めた、胴のまわりの絵
    stains: Stains,
}

// 長い髪に写っている、触れていた服の色の直し方
struct Stains {
    areas: Vec<Vec<[f32; 2]>>, // 直す所（角度と高さ）
    axis: f32,
    usual: [f32; 3], // 普通の髪の色
    field: Field, // まわりの、普通の髪の色
}

impl Stains {
    fn new(hints: Option<&str>, locks: &Mesh, rough: &Paint) -> Stains {
        let (axis, areas) = hints.map_or((0.0, Vec::new()), |hints| roll::areas(hints, "hair"));
        let mut out = Stains { areas, axis, usual: [0.0; 3], field: Field::new(std::iter::empty()) };
        let found: Vec<(Vec3, [f32; 3])> = locks.faces.iter().flat_map(|f| fine(f.map(|i| &locks.corners[i as usize]))).filter(|(at, ..)| out.inside(*at)).map(|(at, _, uv)| (at, rough.sample(uv))).collect();
        if !found.is_empty() {
            out.usual = [0, 1, 2].map(|k| {
                let mut values: Vec<f32> = found.iter().map(|f| f.1[k]).collect();
                values.sort_unstable_by(f32::total_cmp);
                values[values.len() / 2]
            });
            out.field = Field::new(found.iter().copied().filter(|(_, color)| out.off(*color) <= 0.0));
            let count = found.iter().filter(|(_, color)| out.off(*color) > 0.5).count();
            eprintln!("髪の色 {:?}、服の色が写っている所 {:.1} %", out.usual.map(|v| v as i32), count as f32 / found.len() as f32 * 100.0);
        }
        out
    }

    fn inside(&self, p: Vec3) -> bool {
        self.areas.iter().any(|area| close::within(area, KNOT, self.axis)(p))
    }

    // 髪の色から外れている度合い。明るさの違いは、筋や照りなので、大きいときだけ外れているとみなす
    fn off(&self, color: [f32; 3]) -> f32 {
        let usual = self.usual;
        let scale = (0..3).map(|k| color[k] * usual[k]).sum::<f32>() / usual.iter().map(|v| v * v).sum::<f32>().max(1.0);
        let rest = (0..3).map(|k| (color[k] - usual[k] * scale).powi(2)).sum::<f32>().sqrt();
        ((rest - 14.0) / 12.0).max((scale - 1.7) / 0.4).clamp(0.0, 1.0)
    }

    fn clean(&self, p: Vec3, color: [f32; 3]) -> [f32; 3] {
        let off = if self.areas.is_empty() || !self.inside(p) { 0.0 } else { self.off(color) };
        match self.field.at(p) {
            Some(around) if off > 0.0 => [0, 1, 2].map(|k| color[k] + (around[k] - color[k]) * off),
            _ => color,
        }
    }
}

// 表情の模様の割り付け。正面から見た位置から決まる
struct Tile {
    u: (f32, f32), // 位置 x に掛ける数と、足す数
    v: (f32, f32),
    low: [f32; 2],
    high: [f32; 2],
}

impl Tile {
    // rest は、最初の升目を使う表情の面。元の形では、表情ごとに絵の分け方が違うことがあるので、位置の決め方はこれにそろえる
    fn new(rest: &Mesh, index: usize) -> Tile {
        let size = [1.0 / 3.0, 0.5];
        // 端で止めていない頂点から、最小二乗で求める
        let line = |k: usize, at: fn(&Corner) -> f32| {
            let edge = size[k] * 0.02;
            let points: Vec<(f32, f32)> = rest.corners.iter().map(|c| (at(c), c.uv[k] as f32 / 65535.0)).filter(|(_, v)| *v > edge && *v < size[k] - edge).collect();
            let count = points.len() as f32;
            let (mx, mv) = (points.iter().map(|p| p.0).sum::<f32>() / count, points.iter().map(|p| p.1).sum::<f32>() / count);
            let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - mv)).sum::<f32>() / points.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum::<f32>();
            (slope, mv - slope * mx)
        };
        let low = [(index % 3) as f32 * size[0], (index / 3) as f32 * size[1]];
        let wide = |k: usize, line: (f32, f32)| (line.0 / WIDER, (line.1 - size[k] * 0.5) / WIDER + size[k] * 0.5 + low[k]);
        let (u, v) = (wide(0, line(0, |c| c.at.x)), wide(1, line(1, |c| c.at.y)));
        Tile { u, v, low, high: [low[0] + size[0], low[1] + size[1]] }
    }

    fn place(&self, p: Vec3) -> [f32; 2] {
        const EDGE: f32 = 0.0008; // となりの表情の色を拾わない
        let at = [self.u.0 * p.x + self.u.1, self.v.0 * p.y + self.v.1];
        [0, 1].map(|k| at[k].clamp(self.low[k] + EDGE, self.high[k] - EDGE))
    }
}

// 写した 1 点。shade は、細かい凹凸で暗くなる度合い
#[derive(Clone, Copy, Default)]
struct Dab {
    part: usize,
    at: Vec3,
    detail: [f32; 3], // 元データの色
    base: [f32; 3],   // 今の形の模様の色
    shade: [f32; 3],
    sure: f32, // 元データがすぐ近くにあった割合
    fit: f32, // 元データとぴったり重なっている度合い
    crisp: f32, // 今の形の模様の細かさが、足りている度合い
    skin: bool, // 顔の肌
    hair: bool, // 髪と、その飾り
    limb: bool, // 腕
}

// 元データが、その点の模様として使えるほど近くにあるか。触れていた物を取り除いた縁には、その物の色が染みている
fn near(spot: &Spot) -> bool {
    spot.far < 0.004 && spot.rim < 0.5
}

// 奥まった所の明るさ。明るい色ほど、まわりに跳ね返った光が入るので、陰はその色を帯びて薄くなる
fn deep(open: f32, color: [f32; 3]) -> [f32; 3] {
    color.map(|v| {
        let paint = (v / 255.0).powi(3).min(0.92);
        0.2 + 0.8 * open / (1.0 - paint * (1.0 - open))
    })
}

// 面ごとの大事さ。外から見えない面は、ごく粗くする。毛束の間には、画素より細い隙間があるので、消すと背景が透ける
fn need(tree: &Tree) -> Vec<f32> {
    const RAYS: usize = 64;
    parallel(tree.count(), |face| {
        const SPOTS: [[f32; 3]; 7] = [[0.34, 0.33, 0.33], [0.9, 0.05, 0.05], [0.05, 0.9, 0.05], [0.05, 0.05, 0.9], [0.48, 0.48, 0.04], [0.04, 0.48, 0.48], [0.48, 0.04, 0.48]];
        let (corners, facing) = (tree.corners(face), tree.facing(face));
        let seen = SPOTS.iter().enumerate().map(|(i, part)| openness(tree, blend(*part, corners), facing, face * SPOTS.len() + i, RAYS, 3.0)).sum::<f32>() / SPOTS.len() as f32;
        if seen == 0.0 { 0.15 } else { 0.35 + 0.65 * (seen / 0.25).min(1.0) }
    })
}

// 面ごとの、腕かどうか。元データがすぐ近くにない所（触れていた腕を取り除いて、作り足した所など）は、つながっている面のうち一番近い物と同じにする
// body の中は、いつも胴とみなす
fn arms(mesh: &Mesh, tree: &Tree, warp: &Warp, scan: &Scan, body: impl Fn(Vec3) -> bool) -> Vec<bool> {
    const CLOSE: f32 = 0.006;
    let middle = |face: usize| blend([1.0 / 3.0; 3], tree.corners(face));
    let found: Vec<Option<(bool, f32)>> = parallel(tree.count(), |face| scan.arm(warp.place(middle(face)), warp.turn(tree.facing(face))));
    let mut whose = HashMap::new();
    let ids: Vec<usize> = mesh.corners.iter().enumerate().map(|(i, c)| *whose.entry([c.at.x, c.at.y, c.at.z].map(|v| (v * 20000.0).round() as i32)).or_insert(i)).collect();
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); mesh.corners.len()];
    mesh.faces.iter().enumerate().for_each(|(i, f)| f.iter().for_each(|c| around[ids[*c as usize]].push(i)));
    let mut out: Vec<Option<bool>> = vec![None; tree.count()];
    // 近い順に広げる。距離は 0.01 mm 刻み
    let mut queue: BinaryHeap<Reverse<(u32, usize, bool)>> = found.iter().enumerate().filter_map(|(face, found)| {
        let arm = if body(middle(face)) { Some(false) } else { found.filter(|f| f.1 < CLOSE).map(|f| f.0) };
        arm.map(|arm| Reverse((0, face, arm)))
    }).collect();
    while let Some(Reverse((far, face, arm))) = queue.pop() {
        if out[face].is_some() {
            continue;
        }
        out[face] = Some(arm);
        for next in mesh.faces[face].iter().flat_map(|c| &around[ids[*c as usize]]).filter(|next| out[**next].is_none()) {
            queue.push(Reverse((far + ((middle(*next) - middle(face)).length() * 1e5) as u32, *next, arm)));
        }
    }
    out.into_iter().zip(found).map(|(arm, found)| arm.unwrap_or_else(|| found.is_some_and(|f| f.0))).collect()
}

// 面の上で 1m 動いたときの、絵の上での動き（画素）の、一番大きい物と小さい物
fn stretch(mesh: &Mesh, face: usize) -> (f32, f32) {
    let [a, b, c] = mesh.faces[face].map(|i| &mesh.corners[i as usize]);
    let (side, other) = (b.at - a.at, c.at - a.at);
    let width = side.length().max(1e-9);
    let along = other.dot(side) / width;
    let height = (other - side * (along / width)).length().max(1e-9);
    let step = |p: &Corner, k: usize| (p.uv[k] as f32 - a.uv[k] as f32) / 64.0;
    let x = [0, 1].map(|k| step(b, k) / width);
    let y = [0, 1].map(|k| (step(c, k) - x[k] * along) / height);
    let (sum, area) = (x[0] * x[0] + x[1] * x[1] + y[0] * y[0] + y[1] * y[1], x[0] * y[1] - x[1] * y[0]);
    let root = (sum * sum - 4.0 * area * area).max(0.0).sqrt();
    (((sum + root) / 2.0).sqrt(), ((sum - root).max(0.0) / 2.0).sqrt())
}

// 面ごとの、模様の細かさが足りている度合い。模様が一方向に押し縮められている面は、絵柄が筋になっていて頼れない
fn crisp(mesh: &Mesh) -> Vec<f32> {
    (0..mesh.faces.len()).map(|face| {
        let (most, least) = stretch(mesh, face);
        // 1 色で塗った面は、わざとそうしてある
        if most < 1.0 { 1.0 } else { ((least - 90.0) / 90.0).clamp(0.0, 1.0) }
    }).collect()
}

// 上半身のうち、同じ 1 色で広く塗ってある面の色。塗った色は、まわりの布の色と少し違うことがあるので、元データの同じ所の色の、真ん中の値にそろえる
fn plain(mesh: &Mesh, tree: &Tree, rough: &Paint, warp: &Warp, scan: &Scan) -> HashMap<usize, [f32; 3]> {
    const WIDE: f32 = 0.01; // これより狭い面（m²）は、そのままにする
    const CLOSE: f32 = 30.0; // 元データとこれより違う色は、わざと違う色で塗ってある
    #[derive(Default)]
    struct Group {
        faces: Vec<usize>,
        area: f32,
        found: Vec<([f32; 3], f32)>, // 元データの色と、その面積
    }
    let paint = |face: usize| rough.sample(mesh.corners[mesh.faces[face][0] as usize].uv.map(|v| v as f32 / 65535.0));
    let mut groups: HashMap<[i32; 3], Group> = HashMap::new();
    for face in (0..mesh.faces.len()).filter(|face| stretch(mesh, *face).0 < 1.0) {
        let corners = tree.corners(face);
        let area = (corners[1] - corners[0]).cross(corners[2] - corners[0]).length() / 2.0;
        let group = groups.entry(paint(face).map(|v| (v / 4.0).round() as i32)).or_default();
        group.faces.push(face);
        group.area += area;
        group.found.extend([[0.34, 0.33, 0.33], [0.7, 0.15, 0.15], [0.15, 0.7, 0.15], [0.15, 0.15, 0.7]].into_iter().filter_map(|part| {
            let spot = scan.spot(warp.place(blend(part, corners)), warp.turn(tree.facing(face))).filter(near)?;
            Some((spot.color, area / 4.0))
        }));
    }
    groups.into_values().filter(|group| group.area > WIDE).flat_map(|group| {
        let seen: f32 = group.found.iter().map(|f| f.1).sum();
        let old = paint(group.faces[0]);
        let new = [0, 1, 2].map(|k| {
            let mut values: Vec<(f32, f32)> = group.found.iter().map(|(color, area)| (color[k], *area)).collect();
            values.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut left = seen / 2.0;
            values.iter().find(|(_, area)| { left -= area; left <= 0.0 }).map_or(old[k], |v| v.0)
        });
        let fits = seen > WIDE / 2.0 && (0..3).all(|k| (old[k] - new[k]).abs() < CLOSE);
        eprintln!("1 色の面 {} 枚（{:.0} cm²、元データあり {:.0} cm²）: {:?} → {:?}{}", group.faces.len(), group.area * 1e4, seen * 1e4, old.map(|v| v as i32), new.map(|v| v as i32), if fits { "" } else { " 変えない" });
        group.faces.into_iter().filter(|_| fits).map(move |face| (face, new)).collect::<Vec<_>>()
    }).collect()
}

fn grow(mesh: &Mesh) -> Tree {
    Tree::new(mesh.faces.iter().map(|f| f.map(|i| mesh.corners[i as usize].at)).collect())
}

// 表情の絵を貼る面を分けた頭と、面ごとの、その面かどうかと、動かしてはいけないかどうか。元の形では、頭の面を写して 1.5mm ほど浮かせた面に貼っている。
// 2 枚重ねのまま減らすと、下の面が前へ出て、閉じた目の上に開いた目が透けるので、頭の面そのものを浮かせた所へ動かして貼る。
// 動かすと、触れているだけの毛束との間に隙間が開くので、減らさない段階のために、動かす前の面も後ろに足しておく。最後に返すのは、その前までの面の数。
// ends は、まつ毛の端が表情の面の外へ出ている、頭の面の番号
fn swap(head: &Mesh, mask: &Mesh, ends: &[usize]) -> (Mesh, Vec<bool>, Vec<bool>, usize) {
    const DEEP: f32 = 0.008; // 重なっているとみなす、奥行きの差
    let net = Net::new(head, &|_| false, &|_| 1.0);
    let nearest = |c: &Corner| (0..net.places.len()).min_by(|a, b| (net.places[*a] - c.at).length().total_cmp(&(net.places[*b] - c.at).length())).expect("頭がありません") as u32;
    let near = |c: &Corner, twin: u32| (net.places[twin as usize] - c.at).length() < 0.0022;
    let (twins, own): (Vec<u32>, Vec<u32>) = (mask.corners.iter().map(nearest).collect(), head.corners.iter().map(nearest).collect());
    let sorted = |mut points: [u32; 3]| {
        points.sort_unstable();
        points
    };
    let copies: HashSet<[u32; 3]> = mask.faces.iter().map(|f| sorted(f.map(|i| twins[i as usize]))).collect();
    let cover = grow(mask);
    // 前から見て、back だけ後ろから DEEP だけ前までに、表情の面がある点
    let over = |p: Vec3, back: f32| [(0.0, 0.0), (0.0004, 0.0), (-0.0004, 0.0), (0.0, 0.0004), (0.0, -0.0004)].into_iter().any(|(x, y)| cover.blocked(p + v3(x, y, -back), v3(0.0, 0.0, 1.0), back + DEEP));
    // 前から見て、縁から 2mm より内側で、表情の面の後ろに隠れる点
    let under = |p: Vec3| [(0.0, 0.0), (0.002, 0.0), (-0.002, 0.0), (0.0, 0.002), (0.0, -0.002)].into_iter().all(|(x, y)| cover.blocked(p + v3(x, y, 0.0), v3(0.0, 0.0, 1.0), 0.03));
    let share = |f: &[u16; 3], test: &dyn Fn(Vec3) -> bool| {
        let [a, b, c] = f.map(|i| head.corners[i as usize].at);
        let steps = ((b - a).length().max((c - a).length()).max((c - b).length()) / 0.0015).ceil().clamp(6.0, 40.0) as usize;
        let spots: Vec<bool> = (1..steps).flat_map(|i| (1..steps - i).map(move |j| (i as f32 / steps as f32, j as f32 / steps as f32))).map(|(i, j)| test(a + (b - a) * i + (c - a) * j)).collect();
        spots.iter().filter(|hit| **hit).count() as f32 / spots.len() as f32
    };
    // 目の所だけに板を足した物は、板が元の面から大きく離れている。その板は、そのまま残す
    let plate = |f: &[u16; 3]| !f.iter().all(|i| near(&mask.corners[*i as usize], twins[*i as usize]));
    let plates = mask.faces.iter().filter(|f| plate(f)).count() * 5 > mask.faces.len();
    // 面ごとの、(絵を貼るか、動かしてはいけないか)。板に隠れて見えない面は None
    let marks: Vec<Option<(bool, bool)>> = head.faces.iter().enumerate().map(|(i, f)| {
        // 髪は、表情の面のすぐ前にあるだけの物が多いので、後ろに隠れる物だけにする
        let hair = f.iter().filter(|i| [HAIR, LIGHT_HAIR].contains(&head.corners[**i as usize].stuff)).count() > 1;
        if ends.contains(&i) || copies.contains(&sorted(f.map(|i| own[i as usize]))) {
            Some((true, true))
        } else if plates {
            // 板と交わる面が動くと、板の縁との間に段差が見える
            let share = share(f, &under);
            (share < 1.0).then_some((false, share > 0.0))
        } else {
            let share = share(f, &|p| over(p, if hair { 0.0005 } else { DEEP }));
            Some((share > 0.9, share > 0.9))
        }
    }).collect();
    let raised: HashMap<u32, Vec3> = mask.corners.iter().zip(&twins).filter(|(c, twin)| near(c, **twin)).map(|(c, twin)| (*twin, c.at)).collect();
    let mut corners: Vec<Corner> = head.corners.iter().zip(&own).map(|(c, own)| Corner { at: *raised.get(own).unwrap_or(&c.at), ..*c }).collect();
    let moved: Vec<[u16; 3]> = head.faces.iter().zip(&marks).filter(|(f, mark)| mark.is_none() || f.iter().any(|i| raised.contains_key(&own[*i as usize]))).map(|(f, _)| *f).collect();
    let (mut faces, mut marks): (Vec<[u16; 3]>, Vec<(bool, bool)>) = head.faces.iter().zip(marks).filter_map(|(f, mark)| Some((*f, mark?))).unzip();
    if plates {
        let from = corners.len() as u16;
        corners.extend(&mask.corners);
        for face in mask.faces.iter().filter(|f| plate(f)) {
            faces.push(face.map(|i| i + from));
            marks.push((true, true));
        }
    }
    let (count, from) = (faces.len(), corners.len() as u16);
    // 浮かせる前の所に残す面は、少し奥へ引く。まぶたのように重なった所で、表情の面の間から見えないようにする
    corners.extend(head.corners.iter().map(|c| Corner { at: c.at - c.normal * 0.0025, ..*c }));
    faces.extend(moved.iter().map(|face| face.map(|i| i + from)));
    marks.resize(faces.len(), (false, false));
    let (painted, held) = marks.into_iter().unzip();
    (Mesh::new(corners, faces), painted, held, count)
}

// 頭には、首の隙間を隠す栓が付いている。胴の首とほとんど同じ太さなので、頭が少し動くと 2 枚が交互に見えて、縦の縞になる。
// 下へ行くほど細くして、いつも胴の首の中に隠れるようにする
fn slim(head: &mut Mesh) {
    for c in head.corners.iter_mut().filter(|c| c.at.x.hypot(c.at.z) < 0.045 && ![HAIR, LIGHT_HAIR].contains(&c.stuff)) {
        let thin = 1.0 - 0.32 * ((0.022 - c.at.y) / 0.035).clamp(0.0, 1.0);
        c.at = v3(c.at.x * thin, c.at.y, c.at.z * thin);
    }
}

// 三角形を 4mm ほどに分けた、それぞれの真ん中と、面積を掛けた法線と、模様の上の位置
fn fine([a, b, c]: [&Corner; 3]) -> Vec<(Vec3, Vec3, [f32; 2])> {
    let (side, other) = (b.at - a.at, c.at - a.at);
    let count = (side.length().max(other.length()).max((c.at - b.at).length()) / 0.004).ceil().max(1.0) as usize;
    let area = side.cross(other).length() * 0.5 / (count * count) as f32;
    (0..count).flat_map(|i| (0..count - i).flat_map(move |j| [(i, j, 1.0 / 3.0), (i, j, 2.0 / 3.0)])).filter(|(i, j, half)| *half < 0.5 || i + j + 1 < count).map(|(i, j, half)| {
        let (s, t) = ((i as f32 + half) / count as f32, (j as f32 + half) / count as f32);
        let part = [1.0 - s - t, s, t];
        let uv = [0, 1].map(|k| (a.uv[k] as f32 * part[0] + b.uv[k] as f32 * part[1] + c.uv[k] as f32 * part[2]) / 65535.0);
        (blend(part, [a.at, b.at, c.at]), blend(part, [a.normal, b.normal, c.normal]).unit() * area, uv)
    }).collect()
}

// 顔の前の側か。耳や首の後ろを除く
fn front(p: Vec3) -> bool {
    p.x.abs() < 0.07 && p.z > 0.02
}

// ひとつながりの面のかたまりに分ける
fn pieces(mesh: &Mesh) -> Vec<Vec<usize>> {
    let mut whose = HashMap::new();
    let ids: Vec<usize> = mesh.corners.iter().enumerate().map(|(i, c)| *whose.entry([c.at.x, c.at.y, c.at.z].map(|v| (v * 20000.0).round() as i32)).or_insert(i)).collect();
    let mut root: Vec<usize> = (0..ids.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for f in &mesh.faces {
        let [a, b, c] = f.map(|c| find(&mut root, ids[c as usize]));
        root[b] = a;
        let c = find(&mut root, c);
        root[c] = a;
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); ids.len()];
    for (i, f) in mesh.faces.iter().enumerate() {
        out[find(&mut root, ids[f[0] as usize])].push(i);
    }
    out.retain(|faces| !faces.is_empty());
    out
}

fn area(mesh: &Mesh, faces: &[usize]) -> f32 {
    faces.iter().map(|face| {
        let [a, b, c] = mesh.faces[*face].map(|i| mesh.corners[i as usize].at);
        (b - a).cross(c - a).length() / 2.0
    }).sum()
}

// 面を、頂点の場所（0.1 mm 刻み）で表す。部位が違っても、同じ面なら同じ値になる
fn whole(mesh: &Mesh, face: usize, origin: Vec3) -> [[i32; 3]; 3] {
    let mut points = mesh.faces[face].map(|i| grid(mesh.corners[i as usize].at + origin));
    points.sort_unstable();
    points
}

fn grid(p: Vec3) -> [i32; 3] {
    [p.x, p.y, p.z].map(|v| (v * 10000.0).round() as i32)
}

// 白っぽい髪の束は、色で服とみなされて、服の部位にも入っている。揺れる髪の横に、動かない同じ束が見えるので、髪の部位にまとめる。
// 背中に沿う広い髪（シオリ）は、髪が揺れたときに背中の地が見えないように残す
fn gather(parts: &mut [Mesh], origins: &[Vec3; 7]) {
    const WIDE: f32 = 0.05; // m²
    let all = |parts: &[Mesh], part: usize| (0..parts[part].faces.len()).map(|face| whole(&parts[part], face, origins[part])).collect::<HashSet<_>>();
    let (mut locks, head) = (all(parts, LOCKS), all(parts, HEAD));
    for part in [UPPER, SKIRT] {
        let hair: Vec<usize> = pieces(&parts[part]).into_iter().filter(|faces| {
            let same = faces.iter().filter(|face| locks.contains(&whole(&parts[part], **face, origins[part]))).count();
            same * 5 >= faces.len() * 3 && area(&parts[part], faces) < WIDE
        }).flatten().collect();
        let mut moved = 0;
        for face in &hair {
            let name = whole(&parts[part], *face, origins[part]);
            if head.contains(&name) || !locks.insert(name) {
                continue;
            }
            let corners = parts[part].faces[*face].map(|i| parts[part].corners[i as usize]);
            let mesh = &mut parts[LOCKS];
            let first = mesh.corners.len() as u16;
            mesh.corners.extend(corners.map(|c| Corner { at: c.at + origins[part] - origins[LOCKS], ..c }));
            mesh.faces.push([first, first + 1, first + 2]);
            moved += 1;
        }
        eprintln!("部位 {part}: 髪の束の面 {}、うち髪の部位になくて移した物 {moved}", hair.len());
        let hair: HashSet<usize> = hair.into_iter().collect();
        let mut i = 0;
        parts[part].faces.retain(|_| { i += 1; !hair.contains(&(i - 1)) });
    }
}

// 上半身と頭は、継ぎ目の面を、どちらも持っている。頭だけ明るく照らすので、首が回って頭の側の面が服の外へ出ると、明るい跡に見える。
// 相手の側にある面は、少し奥へ引っ込めて、隙間をふさぐ役だけにする
fn tuck(parts: &mut [Mesh], origins: &[Vec3; 7]) {
    const CUT: f32 = 1.455; // これより上は頭（cast/varm_cast.py の NECK_CUT）
    let spots = [UPPER, HEAD].map(|part| parts[part].corners.iter().map(|c| grid(c.at + origins[part])).collect::<Vec<_>>());
    let all = [UPPER, HEAD].map(|part| (0..parts[part].faces.len()).map(|face| whole(&parts[part], face, origins[part])).collect::<Vec<_>>());
    let sets = [0, 1].map(|side| all[side].iter().copied().collect::<HashSet<_>>());
    for (side, part) in [UPPER, HEAD].into_iter().enumerate() {
        let mesh = &mut parts[part];
        let (twins, own): (Vec<usize>, Vec<usize>) = (0..mesh.faces.len()).partition(|face| {
            let middle = mesh.faces[*face].iter().map(|i| mesh.corners[*i as usize].at.y).sum::<f32>() / 3.0 + origins[part].y;
            (middle < CUT) == (part == HEAD) && sets[1 - side].contains(&all[side][*face])
        });
        let (twins, own) = (twins.into_iter().map(|face| mesh.faces[face]).collect::<Vec<_>>(), own.into_iter().map(|face| mesh.faces[face]).collect::<Vec<_>>());
        let held: HashSet<[i32; 3]> = own.iter().flatten().map(|i| spots[side][*i as usize]).collect();
        let used: HashSet<usize> = twins.iter().flatten().map(|i| *i as usize).collect();
        let rim: Vec<Vec3> = used.iter().filter(|i| held.contains(&spots[side][**i])).map(|i| mesh.corners[*i].at).collect();
        let mut facing: HashMap<[i32; 3], Vec3> = HashMap::new();
        used.iter().for_each(|i| {
            let sum = facing.entry(spots[side][*i]).or_default();
            *sum = *sum + mesh.corners[*i].normal;
        });
        for i in used.iter().filter(|i| !held.contains(&spots[side][**i])) {
            let at = mesh.corners[*i].at;
            let far = rim.iter().map(|p| (*p - at).length()).fold(0.05, f32::min);
            mesh.corners[*i].at = at - facing[&spots[side][*i]].unit() * (0.002 + far * 0.4).min(0.018);
        }
        eprintln!("部位 {part}: 重なった面 {}、引っ込めた頂点 {}", twins.len(), facing.keys().filter(|key| !held.contains(*key)).count());
    }
}

// 服の部位のうち、ほかのどこからも離れて宙に浮いている、小さなかけらを消す
fn drop_chips(parts: &mut [Mesh], origins: &[Vec3; 7]) {
    const SMALL: f32 = 0.8e-4; // かけらの広さ（m²）
    const APART: f32 = 0.004;
    let corners = |parts: &[Mesh], part: usize, face: usize| parts[part].faces[face].map(|c| parts[part].corners[c as usize].at + origins[part]);
    let small: Vec<(usize, Vec<usize>)> = [UPPER, SKIRT].into_iter().flat_map(|part| pieces(&parts[part]).into_iter().filter(|faces| area(&parts[part], faces) < SMALL).map(|faces| (part, faces)).collect::<Vec<_>>()).collect();
    let mut chips: Vec<HashSet<usize>> = vec![HashSet::new(); parts.len()];
    small.iter().for_each(|(part, faces)| chips[*part].extend(faces));
    let rest = Tree::new((0..SHIN).flat_map(|part| (0..parts[part].faces.len()).filter(|face| !chips[part].contains(face)).map(|face| corners(parts, part, face)).collect::<Vec<_>>()).collect());
    let mut lose: Vec<HashSet<usize>> = vec![HashSet::new(); parts.len()];
    for (part, faces) in small {
        let far = faces.iter().flat_map(|face| {
            let [a, b, c] = corners(parts, part, *face);
            [a, b, c, (a + b + c) * (1.0 / 3.0)]
        }).flat_map(|p| [1.0, -1.0].map(|side| [v3(side, 0.0, 0.0), v3(0.0, side, 0.0), v3(0.0, 0.0, side)].map(|facing| rest.nearest(p, facing).map_or(1.0, |hit| hit.far)))).flatten().fold(f32::MAX, f32::min);
        if far > APART {
            lose[part].extend(faces);
        }
    }
    for (mesh, lose) in parts.iter_mut().zip(lose).filter(|(_, lose)| !lose.is_empty()) {
        eprintln!("浮いているかけらの面を {} 枚消した", lose.len());
        let mut i = 0;
        mesh.faces.retain(|_| { i += 1; !lose.contains(&(i - 1)) });
    }
}

// 顔の前の側の肌の色を集める。髪や口の色は入れない
fn chin(head: &Mesh, painted: &[bool], rough: &Paint, (mask, _): &(Mesh, Tree)) -> Vec<(Vec3, [f32; 3], f32)> {
    let gather = |mesh: &Mesh, paint: &Paint, keep: &dyn Fn(usize) -> bool| -> Vec<(Vec3, [f32; 3], f32)> {
        mesh.faces.iter().enumerate().filter(|(i, _)| keep(*i)).flat_map(|(_, f)| fine(f.map(|i| &mesh.corners[i as usize]))).filter(|(at, ..)| front(*at)).map(|(at, normal, uv)| (at, paint.sample(uv), normal.length())).collect()
    };
    let bare = |f: &[u16; 3]| f.iter().all(|i| head.corners[*i as usize].stuff == SKIN);
    let mut found = gather(head, rough, &|i| !painted[i] && bare(&head.faces[i]));
    found.extend(gather(mask, &Paint::of(mask.atlas.as_ref().expect("表情の絵がありません")), &|_| true));
    let usual = [0, 1, 2].map(|k| {
        let mut values: Vec<f32> = found.iter().map(|spot| spot.1[k]).collect();
        values.sort_unstable_by(f32::total_cmp);
        values[values.len() / 2]
    });
    found.retain(|(_, color, _)| (0..3).all(|k| (color[k] - usual[k]).abs() < 45.0));
    found
}

// 上から来る空の光の、面の向きによる強さ。figure.rs の Throw と同じ式
fn sky(normal: Vec3) -> f32 {
    0.56 + 0.44 * normal.y
}

impl Person {
    fn read(cast: &Path, scan: &Path) -> Person {
        let data = std::fs::read(cast).unwrap_or_else(|e| panic!("{}: {e}", cast.display()));
        let whole = cast::read(&data).unwrap_or_else(|| panic!("{}: 読めません", cast.display()));
        let (mut parts, hits): (Vec<Mesh>, Vec<Mesh>) = whole.into_iter().map(|mut part| (std::mem::take(&mut part[0]), std::mem::take(&mut part[HIT]))).unzip();
        let thigh = parts.split_off(PARTS);
        let faces = parts.split_off(FACE);
        parts.extend(thigh);
        let ends: Vec<usize> = std::fs::read(scan.join("ends")).expect("ends がありません").chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize).collect();
        let tiles = FACES.iter().map(|face| Tile::new(&faces[0], *face as usize)).collect();
        let masks: Vec<(Mesh, Tree)> = faces.into_iter().map(|face| {
            let tree = grow(&face);
            (face, tree)
        }).collect();
        let rough = Paint::of(parts[0].atlas.as_ref().expect("模様がありません"));
        let fine = Paint::read(scan, "fine").expect("fine がありません");
        let hints = std::fs::read_to_string(scan.join("mend")).ok();
        let scan = Scan::read(scan);
        let origins = [WAIST, NECK, KNOT, v3(0.0, HIP.y, 0.0), KNEE, ANKLE, HIP];
        drop_chips(&mut parts, &origins);
        gather(&mut parts, &origins);
        for part in [UPPER, SKIRT] {
            let areas = |kind: &str| hints.as_ref().map_or((0.0, Vec::new()), |hints| roll::areas(hints, kind));
            let (axis, holes) = areas("close");
            let cuts: usize = hints.as_ref().map_or(Vec::new(), |hints| roll::notches(hints)).iter().map(|(puff, area)| close::patch(&mut parts[part], *puff, close::within(area, origins[part], axis))).sum();
            let holes: usize = holes.iter().map(|area| close::close(&mut parts[part], f32::MAX, close::within(area, origins[part], axis))).sum();
            eprintln!("部位 {part}: ふさいだ切れ込み {cuts}、穴 {holes}、小さな穴 {}", close::close(&mut parts[part], SLIT, |_| true));
        }
        // 脚だけは、まっすぐ立てて書かれているので、元データの向きに合わせる
        let warps = parallel(parts.len(), |i| {
            let (bone, before) = scan.align(&parts[i], origins[i], if i < SHIN { 0 } else { 40 });
            let (warp, after) = scan.warp(&parts[i], bone);
            eprintln!("部位 {i}: ずれ {:.2} → {:.2} mm", before * 1000.0, after * 1000.0);
            warp
        });
        tuck(&mut parts, &origins);
        let (head, painted, held, under) = swap(&parts[HEAD], &masks[0].0, &ends);
        parts[HEAD] = head;
        slim(&mut parts[HEAD]);
        let chin = chin(&parts[HEAD], &painted, &rough, &masks[0]);
        let trees: Vec<Tree> = parts.iter().map(grow).collect();
        let mut needs: Vec<Vec<f32>> = trees.iter().map(need).collect();
        // 顔は一番よく見られるので、鼻筋や頬の丸みを残す
        needs[HEAD].iter_mut().zip(&painted).filter(|(_, painted)| **painted).for_each(|(need, _)| *need = need.max(1.0) * 4.0);
        let crisp = parts.iter().map(crisp).collect();
        let arms: Vec<Vec<bool>> = (0..parts.len()).map(|part| match part {
            UPPER => {
                let (axis, areas) = hints.as_ref().map_or((0.0, Vec::new()), |hints| roll::areas(hints, "body"));
                arms(&parts[part], &trees[part], &warps[part], &scan, |p| areas.iter().any(|area| close::within(area, origins[part], axis)(p)))
            }
            // 手が触れていた所は、元データの一番近い所が手なので、調べると腕になってしまう
            SKIRT => vec![false; trees[part].count()],
            _ => Vec::new(),
        }).collect();
        let stains = Stains::new(hints.as_deref(), &parts[LOCKS], &rough);
        let roll = hints.map(|hints| unroll(&hints, &trees, &arms, &origins, &warps, &scan));
        let plain = plain(&parts[UPPER], &trees[UPPER], &rough, &warps[UPPER], &scan);
        Person { parts, trees, painted, held, under, masks, rough, fine, crisp, plain, tiles, chin, scan, warps, origins, arms, roll, stains, needs, hits }
    }

    // 顎や額の肌に残った、元データの薄い汚れ（小さな灰色の四角など）を、まわりの肌の色にならす。はっきり違う色は残す
    fn clean(&self, at: Vec3, color: [f32; 3]) -> [f32; 3] {
        let (sum, all) = self.chin.iter().fold(([0.0; 3], 1e-9), |(sum, all), (spot, color, area)| {
            let weight = (1.0 - (*spot - at).dot(*spot - at) / (SOFT * SOFT)).max(0.0) * area;
            ([0, 1, 2].map(|k| sum[k] + color[k] * weight), all + weight)
        });
        if all < 1e-5 {
            return color;
        }
        let around = sum.map(|v| v / all);
        let off = (0..3).map(|k| (color[k] - around[k]).abs()).fold(0.0, f32::max);
        [0, 1, 2].map(|k| around[k] + (color[k] - around[k]) * ((off - 35.0) / 20.0).clamp(0.0, 1.0))
    }

    // 部位の形の上の点に、色を写す。facing は面の向き、smooth は描くときの法線、roots は元の形の対応する面
    fn dab(&self, part: usize, points: &[Vec3], middle: Vec3, facing: Vec3, smooth: Vec3, roots: &[u32], limit: f32) -> Dab {
        let (warp, mesh) = (&self.warps[part], &self.parts[part]);
        let hit = |p: Vec3| {
            let hit = self.trees[part].stand_in(roots, p, facing, limit * 2.5, limit * 1.2).expect("元の面がありません");
            (mesh.faces[hit.face].map(|c| &mesh.corners[c as usize]), self.crisp[part][hit.face], hit)
        };
        let base = points.iter().map(|p| {
            let (corners, crisp, hit) = hit(*p);
            if let Some(color) = self.plain.get(&hit.face).filter(|_| part == UPPER) {
                return *color;
            }
            let uv = [0, 1].map(|k| (0..3).map(|i| corners[i].uv[k] as f32 / 65535.0 * hit.part[i]).sum());
            // 模様が押し縮められた所は、細かくした模様だと、画素の間に作られた線が大きく引き伸ばされる
            let (fine, rough, range) = (self.fine.sample(uv), self.rough.sample(uv), self.rough.range(uv));
            // 細かくした模様に、今の形の模様のすぐ近くにない色が出ていたら、使わない
            let color = [0, 1, 2].map(|k| rough[k] + (fine[k].clamp(range[k].0 - ODD, range[k].1 + ODD) - rough[k]) * crisp);
            if part == LOCKS { self.stains.clean(*p, color) } else { color }
        }).fold([0.0; 3], |sum, color| [0, 1, 2].map(|k| sum[k] + color[k] / points.len() as f32));
        let (corners, crisp, hit) = hit(middle);
        let skin = (0..3).filter(|i| corners[*i].stuff == SKIN).map(|i| hit.part[i]).sum::<f32>() > 0.5;
        // 顔と髪の色は、いつも今の形の模様から取る
        let face = part == HEAD || part == LOCKS;
        // 材質は色で決めてあるので、汚れの所だけ布になっていることがある
        let bare = part == HEAD && corners.iter().any(|c| c.stuff == SKIN) && corners.iter().all(|c| ![HAIR, LIGHT_HAIR].contains(&c.stuff)) && front(middle);
        let base = if bare { self.clean(middle, base) } else { base };
        let mut out = Dab { part, at: middle, base, crisp: if face { 1.0 } else { crisp }, skin: part == HEAD && skin, hair: face && !skin, ..Dab::default() };
        let arm = self.arms[part].get(hit.face).copied().unwrap_or(true);
        let (facing_whole, smooth) = (warp.turn(facing), warp.turn(smooth));
        for p in points {
            let Some(spot) = self.scan.spot(warp.place(*p), facing_whole).filter(near) else { continue };
            out.sure += 1.0;
            out.fit += (1.5 - spot.far * 1000.0).clamp(0.0, 1.0);
            let bump = (sky(spot.normal) / sky(smooth).max(0.2)).clamp(0.70, 1.25);
            let shade = deep(spot.open, spot.color);
            for k in 0..3 {
                out.detail[k] += spot.color[k];
                out.shade[k] += if out.hair { (shade[k] * bump).clamp(0.5, 1.1) } else { shade[k] * bump };
            }
        }
        out.detail = out.detail.map(|v| v / f32::max(out.sure, 1.0));
        out.shade = if out.sure > 0.0 { out.shade.map(|v| v / out.sure) } else { [1.0; 3] };
        out.fit /= f32::max(out.sure, 1.0);
        out.sure /= points.len() as f32;
        out.limb = part == UPPER && arm;
        if let Some(roll) = self.roll.as_ref().filter(|_| !arm) {
            // 減らした形は元の表面からずれるので、元の面の上の点で引く
            let shades: Vec<roll::Shade> = points.iter().filter_map(|p| {
                let hit = self.trees[part].stand_in(roots, *p, facing, limit * 2.5, limit * 1.2)?;
                roll.at(blend(hit.part, self.trees[part].corners(hit.face)) + self.origins[part])
            }).collect();
            let all = shades.len().max(1) as f32;
            let color = shades.iter().fold([0.0; 3], |sum, s| [0, 1, 2].map(|k| sum[k] + s.color[k] / all));
            let mean = |value: fn(&roll::Shade) -> f32| shades.iter().map(value).sum::<f32>() / all;
            let (open, share, made) = (mean(|s| s.open), mean(|s| s.part) * shades.len() as f32 / points.len() as f32, mean(|s| s.made));
            let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
            out.detail = mix(out.detail, color, if out.sure > 0.5 { share } else { (share * 4.0).min(1.0) });
            out.shade = mix(out.shade, deep(open, color), share * made);
            out.base = mix(out.base, color, share);
            out.crisp += (1.0 - out.crisp) * share;
            out.sure += (1.0 - out.sure) * share;
        }
        out
    }

    // 元の形のままの頭と髪で、今の形の模様をそのまま写す面の、模様の上の位置（画素）。
    // 押し縮められた模様は、伸ばすと細い筋になって見える。割り付け直すと画素が足りずに消えるので、元データの筋で補えない所は、そのまま使う
    fn copies(&self, part: usize, net: &Net) -> Vec<Option<Spots>> {
        const SAME: f32 = 1e-6;
        let (mesh, warp) = (&self.parts[part], &self.warps[part]);
        parallel(net.faces.len(), |i| {
            let (places, facing) = (net.corners(i), net.facing(i).0);
            if net.marks[i] || part == HEAD && net.roots[i][0] as usize >= self.under {
                return None;
            }
            let stained = || fine(mesh.faces[net.roots[i][0] as usize].map(|c| &mesh.corners[c as usize])).into_iter().any(|(at, _, uv)| self.stains.off(self.rough.sample(uv)) > 0.0 && self.stains.inside(at));
            if part == LOCKS && !self.stains.areas.is_empty() && stained() {
                return None;
            }
            let (face, spots) = net.roots[i].iter().find_map(|face| {
                let corners = mesh.faces[*face as usize].map(|c| &mesh.corners[c as usize]);
                let same = |p: Vec3| corners.iter().find(|c| (c.at - p).length() < SAME).map(|c| [c.uv[0] as f32 / 65536.0 * self.rough.width as f32, c.uv[1] as f32 / 65536.0 * self.rough.height as f32]);
                let [Some(a), Some(b), Some(c)] = places.map(same) else { return None };
                Some((*face as usize, [a, b, c]))
            })?;
            let fit = [[0.34, 0.33, 0.33], [0.8, 0.1, 0.1], [0.1, 0.8, 0.1], [0.1, 0.1, 0.8]].iter().filter_map(|part| {
                let spot = self.scan.spot(warp.place(blend(*part, places)), warp.turn(facing))?;
                Some((1.5 - spot.far * 1000.0).clamp(0.0, 1.0) / 4.0)
            }).sum::<f32>();
            (self.crisp[part][face] < 0.5 && fit < 0.5).then_some(spots)
        })
    }

    // ずれが limit くらいの形を作る。返すのは、部位ごとの形と、表情ごとの顔
    fn coarse(&self, limit: f32, size: usize, picture: &Arc<Atlas>) -> (Vec<Mesh>, Vec<Mesh>) {
        let nets: Vec<Net> = parallel(self.parts.len(), |part| {
            let painted = |face: usize| part == HEAD && self.painted[face];
            let still = |face: usize| part == HEAD && self.held[face] && limit < 0.003;
            let mut net = Net::new(&self.parts[part], &painted, &|face| self.needs[part][face] * if still(face) { 1000.0 } else { 1.0 });
            if part == HEAD && limit > 0.0 {
                net = net.only(&|root| (root as usize) < self.under);
            }
            let mut s = Simplifier::new(net, 1);
            s.run(limit);
            let mut net = s.net(limit * 3.0);
            net.needs.iter_mut().for_each(|need| *need = need.min(1.0)); // 動かさないための重みを、模様の細かさには使わない
            net
        });
        let (normals, stuffs): (Vec<Vec<[Vec3; 3]>>, Vec<Vec<[u8; 3]>>) = parallel(nets.len(), |part| self.dress(part, &nets[part], limit, 0)).into_iter().unzip();
        let copies: Vec<Vec<Option<Spots>>> = nets.iter().enumerate().map(|(part, net)| if limit == 0.0 && [HEAD, LOCKS].contains(&part) { self.copies(part, net) } else { Vec::new() }).collect();
        let layout = unwrap(&nets, &copies, size);
        let atlas = Arc::new(self.bake(&nets, &normals, &layout, size, limit));
        let mut made: Vec<Builder> = nets.iter().map(|_| Builder::default()).collect();
        for chart in &layout.charts {
            let net = &nets[chart.part];
            for (index, face) in chart.faces.iter().enumerate() {
                let (face, spots) = (*face as usize, chart.corners(net, index, layout.density));
                made[chart.part].add(net.faces[face], |k| {
                    let at = net.places[net.faces[face][k] as usize];
                    Corner { at, normal: normals[chart.part][face][k], stuff: stuffs[chart.part][face][k], shade: 1.0, uv: spots[k].map(|v| short(v / size as f32)) }
                });
            }
        }
        let faces = self.tiles.iter().enumerate().map(|(i, tile)| {
            let (net, normals) = (&nets[HEAD], self.dress(HEAD, &nets[HEAD], limit, i).0);
            let mut made = Builder::default();
            for face in (0..net.faces.len()).filter(|face| net.marks[*face]) {
                made.add(net.faces[face], |k| {
                    let at = net.places[net.faces[face][k] as usize];
                    Corner { at, normal: normals[face][k], stuff: SKIN, shade: 1.0, uv: tile.place(at).map(short) }
                });
            }
            made.finish(picture)
        }).collect();
        let count = nets.iter().map(|net| net.faces.len()).sum::<usize>();
        let kept: Vec<usize> = layout.charts.iter().filter(|chart| !chart.own.is_empty()).map(|chart| chart.own.len()).collect();
        eprintln!("ずれ {:.1} mm: 三角形 {count}、切れ端 {}（そのまま写す物 {}、{} 面）、1m あたり {:.0} 画素", limit * 1000.0, layout.charts.len(), kept.len(), kept.iter().sum::<usize>(), layout.density);
        (made.into_iter().map(|b| b.finish(&atlas)).collect(), faces)
    }

    // 面の角ごとの法線と材質。元の形の、一番近い所のものを使う。粗い形ほど、まわりの広い範囲の法線をならす。
    // 1 点だけの向きを使うと、たまたまひだの横に当たった頂点から、暗い筋が広がる。mask は、絵を貼る面の法線に使う表情の番号
    fn dress(&self, part: usize, net: &Net, limit: f32, mask: usize) -> (Vec<[Vec3; 3]>, Vec<[u8; 3]>) {
        let reach = (limit * 4.5).min(0.06);
        const SAME: f32 = 0.6; // 1 つの頂点で、向きの差がこれ（cos）より小さい角は、同じ法線にする
        let (own, mask) = ((&self.parts[part], &self.trees[part]), (&self.masks[mask].0, &self.masks[mask].1));
        let spread = |mesh: &Mesh| -> Vec<(Vec3, Vec3)> {
            let count = if part == HEAD { self.under } else { usize::MAX };
            mesh.faces.iter().take(count).map(|f| {
                let [a, b, c] = f.map(|i| &mesh.corners[i as usize]);
                ((a.at + b.at + c.at) * (1.0 / 3.0), (a.normal + b.normal + c.normal) * ((b.at - a.at).cross(c.at - a.at).length() / 6.0))
            }).collect()
        };
        let spots = spread(own.0);
        // 顔と首の肌は、面の境目が見えないように、いつも少しならす。表情の絵を貼る面は、その表情の法線を使う
        let neck = |p: Vec3| part == HEAD || part == UPPER && p.y + WAIST.y > 1.40 && p.x.hypot(p.z) < 0.055;
        let bare = |f: &[u16; 3]| f.iter().filter(|i| own.0.corners[**i as usize].stuff == SKIN).count() > 1 && f.iter().all(|i| neck(own.0.corners[*i as usize].at));
        let own_skin = own.0.faces.iter().enumerate().filter(|(i, f)| bare(f) && !(part == HEAD && (self.painted[*i] || *i >= self.under))).map(|(_, f)| (own.0, f));
        let place = |(at, normal, _): (Vec3, Vec3, [f32; 2])| (at, normal);
        let mut skin: Vec<(Vec3, Vec3)> = own_skin.flat_map(|(mesh, f)| fine(f.map(|i| &mesh.corners[i as usize]))).map(place).collect();
        let chin = skin.len(); // ここまでが、表情の絵を貼らない肌
        skin.extend(mask.0.faces.iter().filter(|_| part == HEAD).flat_map(|f| fine(f.map(|i| &mask.0.corners[i as usize]))).map(place));
        let (mut normals, stuffs): (Vec<[Vec3; 3]>, Vec<[u8; 3]>) = (0..net.faces.len()).map(|i| {
            let (corners, facing) = (net.corners(i), net.facing(i).0);
            let middle = blend([1.0 / 3.0; 3], corners);
            let found = corners.map(|at| {
                let at = at + (middle - at) * 0.08; // となりの面の向きを拾わない
                let (mesh, hit) = if net.marks[i] { (mask.0, mask.1.nearest(at, facing)) } else { (own.0, own.1.stand_in(&net.roots[i], at, facing, limit * 2.5, limit * 1.2)) };
                let hit = hit.expect("元の面がありません");
                let corners = mesh.faces[hit.face].map(|c| &mesh.corners[c as usize]);
                let normal = blend(hit.part, corners.map(|c| c.normal)).unit();
                let (spots, reach) = if net.marks[i] {
                    // 絵を貼らない肌との境目では、向こうと同じ広さでならす
                    let far = skin[..chin].iter().map(|(spot, _)| (*spot - at).length()).fold(SOFT, f32::min);
                    (&skin, reach.max(SOFT + (FACE_SOFT - SOFT) * (far / SOFT)))
                } else if bare(&mesh.faces[hit.face]) {
                    (&skin, reach.max(SOFT))
                } else {
                    (&spots, reach)
                };
                let normal = spots.iter().filter(|(spot, normal)| (*spot - at).length() < reach && normal.dot(facing) > 0.0).fold(normal * (reach * reach * 0.3 + 1e-9), |sum, (spot, normal)| {
                    let far = (*spot - at).length() / reach;
                    sum + *normal * (1.0 - far * far)
                }).unit();
                let near = (0..3).max_by(|a, b| hit.part[*a].total_cmp(&hit.part[*b])).unwrap();
                // 表情の面には、面の向きと違う法線を、わざと付けた所がある
                (if net.marks[i] || normal.dot(facing) > 0.0 { normal } else { facing }, corners[near].stuff)
            });
            (found.map(|f| f.0), found.map(|f| f.1))
        }).unzip();
        // 頂点のまわりの角を、向きの近い物どうしでまとめる。毛先のように表と裏が 1 点に集まる所は、別の法線になる
        let mut around: Vec<Vec<(usize, usize)>> = vec![Vec::new(); net.places.len()];
        for (i, face) in net.faces.iter().enumerate() {
            face.iter().enumerate().for_each(|(k, p)| around[*p as usize].push((i, k)));
        }
        for corners in around {
            let mut groups: Vec<(Vec3, Vec<(usize, usize)>)> = Vec::new();
            for (i, k) in corners {
                let [a, b, c] = [0, 1, 2].map(|j| net.places[net.faces[i][(k + j) % 3] as usize]);
                let wide = (b - a).unit().dot((c - a).unit()).clamp(-1.0, 1.0).acos().max(0.01);
                let normal = normals[i][k];
                let best = groups.iter_mut().map(|group| (group.0.unit().dot(normal), group)).filter(|(same, _)| *same > SAME).max_by(|a, b| a.0.total_cmp(&b.0));
                match best {
                    Some((_, group)) => {
                        group.0 = group.0 + normal * wide;
                        group.1.push((i, k));
                    }
                    None => groups.push((normal * wide, vec![(i, k)])),
                }
            }
            groups.into_iter().for_each(|(sum, corners)| corners.into_iter().for_each(|(i, k)| normals[i][k] = sum.unit()));
        }
        (normals, stuffs)
    }

    // 新しい割り付けの画素ごとに、元データの一番近い所の色を写す
    fn bake(&self, nets: &[Net], normals: &[Vec<[Vec3; 3]>], layout: &Layout, size: usize, limit: f32) -> Atlas {
        // 画素ごとの、切れ端の番号と、その中の面の順番と、そこからのはみ出し
        let mut spots = vec![(0u32, 0u32, f32::MAX); size * size];
        for (index, chart) in layout.charts.iter().enumerate() {
            for face in 0..chart.faces.len() {
                each_near(chart.corners(&nets[chart.part], face, layout.density), 2.0, size, |i, far| {
                    if far < spots[i].2 {
                        spots[i] = (index as u32, face as u32, far);
                    }
                });
            }
        }
        let steps = (1400.0 / layout.density).round().clamp(2.0, 5.0) as usize; // 元データの細かさに合わせて、1 画素を何点かに分けて写す
        let dabs: Vec<Option<Dab>> = parallel(size, |y| {
            (0..size).map(|x| {
                let (chart, index, far) = spots[y * size + x];
                if far == f32::MAX {
                    return None;
                }
                let chart = &layout.charts[chart as usize];
                let (net, face) = (&nets[chart.part], chart.faces[index as usize]);
                let corners = net.corners(face as usize);
                if !chart.own.is_empty() {
                    let spot = [(x as f32 + 0.5 - chart.at[0] + chart.low[0]) / self.rough.width as f32, (y as f32 + 0.5 - chart.at[1] + chart.low[1]) / self.rough.height as f32];
                    return Some(Dab { part: chart.part, at: corners[0], base: self.rough.sample(spot), shade: [1.0; 3], crisp: 1.0, hair: true, ..Dab::default() });
                }
                let p = chart.corners(net, index as usize, layout.density);
                let at = |s: f32, t: f32| weights([x as f32 + s, y as f32 + t], p);
                let points: Vec<Vec3> = (0..steps * steps).map(|k| blend(at(((k % steps) as f32 + 0.5) / steps as f32, ((k / steps) as f32 + 0.5) / steps as f32), corners)).collect();
                let middle = at(0.5, 0.5);
                let smooth = blend(middle, normals[chart.part][face as usize]).unit();
                Some(self.dab(chart.part, &points, blend(middle, corners), net.facing(face as usize).0, smooth, &net.roots[face as usize], limit))
            }).collect::<Vec<_>>()
        }).concat();
        let charts: Vec<u32> = spots.iter().map(|spot| if spot.2 == f32::MAX { u32::MAX } else { spot.0 }).collect();
        // 押し縮められた模様は、JPEG のむらも引き伸ばして見せるので、きれいに残す
        let quality = if layout.charts.iter().any(|chart| !chart.own.is_empty()) { 97 } else { 92 };
        picture(&finish(&dabs, &charts, size, (layout.density * 0.004).ceil() as usize), size, size, quality)
    }
}

// 胴のまわりの絵を、腕を除いた胴とスカートから作る
fn unroll(hints: &str, trees: &[Tree], arms: &[Vec<bool>], origins: &[Vec3; 7], warps: &[Warp], scan: &Scan) -> Roll {
    let outer: Vec<(usize, usize)> = [UPPER, SKIRT].into_iter().flat_map(|part| (0..trees[part].count()).filter(move |face| !arms[part][*face]).map(move |face| (part, face))).collect();
    let body = Tree::new(outer.iter().map(|(part, face)| trees[*part].corners(*face).map(|p| p + origins[*part])).collect());
    Roll::new(hints, |from, dir, limit| {
        let mut far = 0.0;
        // 裏を向いた面は描かれないので、通り抜けて、その奥の面を見る
        for _ in 0..6 {
            far += body.first(from + dir * far, dir, limit - far, false);
            if far >= limit {
                return None;
            }
            let p = from + dir * far;
            let hit = body.nearest(p, dir * -1.0)?;
            let facing = body.facing(hit.face);
            if facing.dot(dir) < 0.0 {
                let part = outer[hit.face].0;
                let spot = scan.spot(warps[part].place(p - origins[part]), warps[part].turn(facing));
                return Some(View { far: limit - far, color: spot.as_ref().map(|s| s.color), open: spot.as_ref().map_or(1.0, |s| s.open), known: spot.is_some_and(|s| near(&s)) });
            }
            far += 0.0003;
        }
        None
    })
}

// 今の形の模様が頼れない所で、元データと色がまるで違う度合い。元データにだけある物（消した鞄の跡など）を、色を塗って直した所にあたる。
// 筋になった模様とも比べられるように、立体の升目ごとに広くならして比べる
fn painted_over(dabs: &[Option<Dab>]) -> Vec<f32> {
    const CELL: f32 = 0.02;
    let key = |dab: &Dab, step: [i32; 3]| {
        let at = [dab.at.x, dab.at.y, dab.at.z];
        (dab.part, [0, 1, 2].map(|k| (at[k] / CELL).floor() as i32 + step[k]))
    };
    let mut cells: HashMap<(usize, [i32; 3]), [f32; 4]> = HashMap::new();
    for dab in dabs.iter().flatten().filter(|dab| dab.sure > 0.5) {
        let cell = cells.entry(key(dab, [0; 3])).or_default();
        (0..3).for_each(|k| cell[k] += dab.detail[k] - dab.base[k]);
        cell[3] += 1.0;
    }
    parallel(dabs.len().div_ceil(4096), |piece| {
        dabs[piece * 4096..((piece + 1) * 4096).min(dabs.len())].iter().map(|dab| {
            let Some(dab) = dab else { return 0.0 };
            // 境目に色が残らないように、となりの升目までに違う所があれば、違うとみなす
            (0..27).filter_map(|i| cells.get(&key(dab, [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1]))).filter(|cell| cell[3] > 4.0).map(|cell| {
                (0..3).map(|k| (cell[k] / cell[3]).abs()).fold(0.0, f32::max)
            }).fold(0.0, f32::max)
        }).collect::<Vec<f32>>()
    }).concat()
}

// 大まかな色は、今の形の模様に合わせる。元データは、模様の合う所にだけ、細かさと陰として足す。今の形の模様が頼れない所は、元データをそのまま使う
fn finish(dabs: &[Option<Dab>], charts: &[u32], size: usize, reach: usize) -> Vec<[f32; 3]> {
    let known: Vec<bool> = dabs.iter().map(Option::is_some).collect();
    let blur = |colors: &[[f32; 3]], known: &[bool], reach: usize| blur(colors, known, charts, size, reach);
    let sure: Vec<bool> = dabs.iter().map(|dab| dab.is_some_and(|d| d.sure > 0.5)).collect();
    let both: Vec<bool> = dabs.iter().map(|dab| dab.is_some_and(|d| d.sure > 0.5 && d.crisp > 0.5)).collect();
    let pick = |value: fn(&Dab) -> [f32; 3]| dabs.iter().map(|dab| dab.as_ref().map_or([0.0; 3], value)).collect::<Vec<_>>();
    let (detail, base) = (blur(&pick(|d| d.detail), &both, reach), blur(&pick(|d| d.base), &both, reach));
    let shades = blur(&pick(|d| d.shade), &known, 1);
    let over = painted_over(dabs);
    // 広くならした色が違う所は、模様の位置がずれているか、手で直した所
    let keep: Vec<[f32; 3]> = (0..dabs.len()).map(|i| {
        let off = (0..3).map(|k| (detail[i][k] - base[i][k]).abs()).fold(0.0, f32::max);
        [match dabs[i] {
            Some(dab) if sure[i] => {
                // 頭は、髪と肌の境目がずれると目立つので、早めに今の形の模様へ戻す
                let limit = if dab.part == HEAD { 50.0 } else { 80.0 };
                ((off - 8.0) / 16.0).clamp(0.0, 1.0) * dab.crisp + ((over[i] - limit) / 30.0).clamp(0.0, 1.0) * (1.0 - dab.crisp)
            }
            _ => 1.0,
        }; 3]
    }).collect();
    let keep = blur(&keep, &known, reach.div_ceil(2));
    // 髪の筋が、元データと今の形の模様で同じ所にある度合い（近くでの相関）。違う所に元データを使うと、今の筋が消える
    let alike = blur(&(0..dabs.len()).map(|i| {
        let fine = |color: [f32; 3], wide: [f32; 3]| (0..3).map(|k| color[k] - wide[k]).sum::<f32>() / 3.0;
        dabs[i].as_ref().map_or([0.0; 3], |dab| {
            let (new, old) = (fine(dab.detail, detail[i]), fine(dab.base, base[i]));
            [new * old, new * new, old * old]
        })
    }).collect::<Vec<_>>(), &both, reach).into_iter().map(|[both, new, old]| {
        const FLAT: f32 = 4.0; // 今の模様に筋がない所は、元データの筋を足してよい
        (((both + FLAT) / ((new + FLAT) * (old + FLAT)).sqrt() - 0.3) / 0.3).clamp(0.0, 1.0)
    }).collect::<Vec<f32>>();
    // 服の陰は、元データのない所では、まわりの陰を広げて使う。急に明るくなると、継ぎはぎに見える
    let cloth = |dab: &Dab| !dab.skin && !dab.hair;
    let dark = |i: usize, dab: &Dab, dark: f32| [0, 1, 2].map(|k| 1.0 - (1.0 - (shades[i][k] + dab.shade[k]) * 0.5) * dark);
    let parts = dabs.iter().flatten().map(|dab| dab.part + 1).max().unwrap_or(0);
    let fields = parallel(parts, |part| Field::new(dabs.iter().enumerate().filter_map(|(i, dab)| {
        let dab = dab.as_ref().filter(|dab| dab.part == part && sure[i] && cloth(dab))?;
        Some((dab.at, dark(i, dab, (1.0 - keep[i][0]) * DARK)))
    })));
    let mut colors: Vec<[f32; 3]> = dabs.iter().enumerate().map(|(i, dab)| {
        let Some(dab) = dab else { return [0.0; 3] };
        let part = if sure[i] { 1.0 - keep[i][0] } else { 0.0 };
        // 顔の肌は、今の形の模様が頼れる所では、いつもそれを使う
        let (fine, dark) = if dab.skin {
            (part * (1.0 - dab.crisp), dark(i, dab, part * SKIN_DARK))
        } else if dab.hair {
            (part * dab.fit * alike[i], dark(i, dab, part * dab.fit * DARK))
        } else if sure[i] {
            (part, dark(i, dab, part * DARK))
        } else {
            (part, fields[dab.part].at(dab.at).unwrap_or([1.0; 3]))
        };
        [0, 1, 2].map(|k| {
            let limit = if dab.hair { STRAND } else { 255.0 };
            let color = dab.base[k] + (dab.detail[k] + (base[i][k] - detail[i][k]) * dab.crisp - dab.base[k]).clamp(-limit, limit) * fine;
            color * dark[k].cbrt()
        })
    }).collect();
    // 体や手に触れていた腕の裏には、元データの模様がない。今の形の模様で同じ色になっている所の色を、なだらかに広げて塗る。
    // すぐ近くにない色なら、触れていた服や腕章の色がにじんだ物なので、まわりの袖や手の色を広げる
    let limbs: Vec<(usize, &Dab)> = dabs.iter().enumerate().filter_map(|(i, dab)| dab.as_ref().filter(|dab| dab.limb).map(|dab| (i, dab))).collect();
    let (seen, lost): (Vec<_>, Vec<_>) = limbs.into_iter().partition(|(i, _)| sure[*i]);
    if !lost.is_empty() {
        // 腕章のオレンジ色は、腕章のすぐそばにだけ広げる
        let band = |c: [f32; 3]| c[0] - c[2] > 60.0 && c[1] - c[2] < (c[0] - c[2]) * 0.62;
        let cell = |p: Vec3| [p.x, p.y, p.z].map(|v| (v / 0.005).floor() as i32);
        let bands: HashSet<[i32; 3]> = seen.iter().filter(|(i, _)| band(colors[*i])).map(|(_, dab)| cell(dab.at)).collect();
        let (all, sleeve) = (Field::new(seen.iter().map(|(i, dab)| (dab.at, colors[*i]))), Field::new(seen.iter().filter(|(i, _)| !band(colors[*i])).map(|(i, dab)| (dab.at, colors[*i]))));
        const KIND: f32 = 24.0; // 同じ色とみなす幅
        let mut kinds: HashMap<[i32; 3], Vec<(usize, &Dab)>> = HashMap::new();
        lost.into_iter().for_each(|(i, dab)| kinds.entry(dab.base.map(|v| (v / KIND) as i32)).or_default().push((i, dab)));
        let kinds: Vec<([i32; 3], Vec<(usize, &Dab)>)> = kinds.into_iter().collect();
        let filled = parallel(kinds.len(), |k| {
            let (kind, points) = &kinds[k];
            let alike = |c: [f32; 3]| (0..3).all(|k| (c[k] - (kind[k] as f32 + 0.5) * KIND).abs() < KIND * 1.25);
            let same = Field::within(seen.iter().filter(|(i, dab)| alike(dab.base) && !band(dab.base) && !band(colors[*i])).map(|(i, dab)| (dab.at, colors[*i])), 4);
            points.iter().filter_map(|(i, dab)| {
                let color = if bands.contains(&cell(dab.at)) { all.at(dab.at) } else { same.at(dab.at).or_else(|| sleeve.at(dab.at)) };
                Some((*i, color?))
            }).collect::<Vec<_>>()
        });
        filled.into_iter().flatten().for_each(|(i, color)| colors[i] = color);
    }
    fill(&mut colors, &mut known.clone(), size);
    colors
}

// known の画素だけの、まわり reach 画素の平均。となりに並んだ別の切れ端の色は混ぜない
fn blur(colors: &[[f32; 3]], known: &[bool], charts: &[u32], size: usize, reach: usize) -> Vec<[f32; 3]> {
    let mut now: Vec<[f32; 4]> = colors.iter().zip(known).map(|(c, known)| if *known { [c[0], c[1], c[2], 1.0] } else { [0.0; 4] }).collect();
    for step in [1, size] {
        now = parallel(size, |y| (y * size..(y + 1) * size).map(|i| {
            let at = if step == 1 { i % size } else { i / size };
            let (from, to) = (at.saturating_sub(reach), (at + reach).min(size - 1));
            (from..=to).map(|k| i - at * step + k * step).filter(|k| charts[*k] == charts[i]).map(|k| now[k]).fold([0.0; 4], |s, v| [0, 1, 2, 3].map(|k| s[k] + v[k]))
        }).collect::<Vec<_>>()).concat();
    }
    now.into_iter().map(|v| [0, 1, 2].map(|k| v[k] / v[3].max(1e-6))).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (cast, scan, out, only) = match args[1..] {
        [cast, scan] => (cast, Path::new(scan), None, None),
        [cast, scan, out] => (cast, Path::new(scan), Some(out), None),
        [cast, scan, out, level] => (cast, Path::new(scan), Some(out), Some(level.parse::<usize>().expect("段階は 0 から 7 です"))),
        _ => return eprintln!("lods <元の形.kpc> <元データのフォルダ> [出力.kpc] [段階]"),
    };
    let person = Person::read(Path::new(cast), scan);
    if let Some(roll) = &person.roll {
        roll.save(&scan.join("roll.jpg"));
    }
    let Some(out) = out else { return };
    let picture = Arc::new(Atlas::read(std::fs::read(scan.join("faces.jpg")).expect("faces.jpg がありません")).unwrap());
    let mut parts: Vec<Part> = (0..PARTS + person.parts.len() - FACE).map(|_| Part::default()).collect();
    for (level, (limit, size)) in STEPS.into_iter().enumerate().filter(|(level, _)| only.is_none_or(|only| only == *level)) {
        let (made, faces) = person.coarse(limit, size, &picture);
        for (i, mesh) in made.into_iter().enumerate() {
            parts[if i < FACE { i } else { PARTS }][level] = mesh;
        }
        for (i, mesh) in faces.into_iter().enumerate() {
            parts[FACE + i][level] = mesh;
        }
    }
    if let Some(only) = only {
        for part in &mut parts {
            let Mesh { corners, faces, atlas, .. } = std::mem::take(&mut part[only]);
            let atlas = atlas.expect("模様のない部位です");
            part[..LEVELS].iter_mut().for_each(|mesh| *mesh = Mesh::painted(corners.clone(), faces.clone(), atlas.clone()));
        }
    }
    for (part, mesh) in parts.iter_mut().zip(person.hits) {
        part[HIT] = mesh;
    }
    let data = cast::write(&parts);
    std::fs::write(out, &data).unwrap();
    println!("{out}: {} KB", data.len() / 1024);
}
