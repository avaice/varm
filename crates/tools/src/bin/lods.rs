// Blender で作った人物の一番細かい形から、段階ごとの形と模様を作る。cast/detail.py が呼ぶ
//   lods <元の形.kpc> <元データのフォルダ> <出力.kpc> [段階]
// 形を減らし、模様を割り付け直して、元の模様を細かくした物（fine）に、元データの細かさと陰を足して写す。
// 段階（0 が一番細かい）を付けると、見るためにそれだけを作り、どの段階にも同じ物を入れる
#[path = "models/cast.rs"]
mod cast;
#[path = "models/parallel.rs"]
mod parallel;
#[path = "models/scan.rs"]
mod scan;
#[path = "models/simplify.rs"]
mod simplify;
#[path = "models/tree.rs"]
mod tree;
#[path = "models/unwrap.rs"]
mod unwrap;

use parallel::parallel;
use scan::{Paint, Scan, Warp, openness};
use simplify::{Net, Simplifier};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use tree::{Tree, blend};
use unwrap::{Layout, unwrap};
use varm::body::{ANKLE, HIP, KNEE, NECK, WAIST};
use varm::cast::{FACE, FACES, HAIR, HEAD, KNOT, LIGHT_HAIR, PARTS, SHIN, SKIN};
use varm::math::{Vec3, v3};
use varm::model::{Atlas, Corner, HIT, LEVELS, Mesh, Part};

// 段階ごとの、三角形を減らすときに許すずれ（m）と、模様の大きさ
const STEPS: [(f32, usize); LEVELS] = [(0.0012, 1536), (0.0024, 1024), (0.0050, 512), (0.0110, 256)];
const DARK: f32 = 0.5; // 元データの細かい凹凸の陰を、どれだけ付けるか
const SKIN_DARK: f32 = 0.15; // 顔の肌は、細かい陰が汚れに見えるので、ごく薄くする

struct Person {
    parts: Vec<Mesh>, // UPPER から SHOE まで。色を塗った腿があれば、その後
    trees: Vec<Tree>,
    head: (Mesh, Tree), // 表情の面と入れ替えた頭
    painted: Vec<bool>, // head の面のうち、表情の絵を貼る物
    fine: Paint, // 今の形の模様を、細かくした物
    crisp: Vec<Vec<f32>>, // 部位の面ごとの、今の形の模様の細かさが足りている度合い
    needs: Vec<Vec<f32>>, // 部位の面ごとの大事さ。外から見えない面は 0
    hits: Vec<Mesh>, // 弾を当てる形
    tiles: Vec<Tile>,
    scan: Scan,
    warps: Vec<Warp>, // 部位の形を、元データに重ねる動かし方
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
        let (u, v) = (line(0, |c| c.at.x), line(1, |c| c.at.y));
        let low = [(index % 3) as f32 * size[0], (index / 3) as f32 * size[1]];
        Tile { u: (u.0, u.1 + low[0]), v: (v.0, v.1 + low[1]), low, high: [low[0] + size[0], low[1] + size[1]] }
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
    crisp: f32, // 今の形の模様の細かさが、足りている度合い
    skin: bool,
}

// 奥まった所の明るさ。明るい色ほど、まわりに跳ね返った光が入るので、陰はその色を帯びて薄くなる
fn deep(open: f32, color: [f32; 3]) -> [f32; 3] {
    color.map(|v| {
        let paint = (v / 255.0).powi(3).min(0.92);
        0.2 + 0.8 * open / (1.0 - paint * (1.0 - open))
    })
}

// 面ごとの大事さ。どの向きからも、同じ部位のほかの面に隠れる面は 0
fn need(tree: &Tree) -> Vec<f32> {
    const RAYS: usize = 64;
    parallel(tree.count(), |face| {
        const SPOTS: [[f32; 3]; 7] = [[0.34, 0.33, 0.33], [0.9, 0.05, 0.05], [0.05, 0.9, 0.05], [0.05, 0.05, 0.9], [0.48, 0.48, 0.04], [0.04, 0.48, 0.48], [0.48, 0.04, 0.48]];
        let (corners, facing) = (tree.corners(face), tree.facing(face));
        let seen = SPOTS.iter().enumerate().map(|(i, part)| openness(tree, blend(*part, corners), facing, face * SPOTS.len() + i, RAYS, 3.0)).sum::<f32>() / SPOTS.len() as f32;
        if seen == 0.0 { 0.0 } else { 0.35 + 0.65 * (seen / 0.25).min(1.0) }
    })
}

// 面ごとの、模様の細かさが足りている度合い。模様が一方向に押し縮められている面は、絵柄が筋になっていて頼れない
fn crisp(mesh: &Mesh) -> Vec<f32> {
    mesh.faces.iter().map(|f| {
        let [a, b, c] = f.map(|i| &mesh.corners[i as usize]);
        let (side, other) = (b.at - a.at, c.at - a.at);
        let width = side.length().max(1e-9);
        let along = other.dot(side) / width;
        let height = (other - side * (along / width)).length().max(1e-9);
        // 面の上で 1m 動いたときの、絵の上での動き（画素）
        let step = |p: &Corner, k: usize| (p.uv[k] as f32 - a.uv[k] as f32) / 64.0;
        let x = [0, 1].map(|k| step(b, k) / width);
        let y = [0, 1].map(|k| (step(c, k) - x[k] * along) / height);
        let (sum, area) = (x[0] * x[0] + x[1] * x[1] + y[0] * y[0] + y[1] * y[1], x[0] * y[1] - x[1] * y[0]);
        let root = (sum * sum - 4.0 * area * area).max(0.0).sqrt();
        let (most, least) = (((sum + root) / 2.0).sqrt(), ((sum - root).max(0.0) / 2.0).sqrt());
        // 1 色で塗った面は、わざとそうしてある
        if most < 1.0 { 1.0 } else { ((least - 90.0) / 90.0).clamp(0.0, 1.0) }
    }).collect()
}

fn grow(mesh: &Mesh) -> Tree {
    Tree::new(mesh.faces.iter().map(|f| f.map(|i| mesh.corners[i as usize].at)).collect())
}

// 頭の面のうち、目と口のまわりを、表情の面と入れ替えた頭と、面ごとの、表情の面かどうか。
// 頭の面が下に残っていると、粗くしたときに前へ出て、閉じた目の上に開いた目が透ける
fn swap(head: &Mesh, face: &Mesh) -> (Mesh, Vec<bool>) {
    // 表情の面は、たいてい頭の面を写して 1.5mm ほど浮かせた物なので、頂点は一番近い頭の頂点と対応する
    let net = Net::new(head, &|_| false, &|_| 1.0);
    let nearest = |c: &Corner| (0..net.places.len()).min_by(|a, b| (net.places[*a] - c.at).length().total_cmp(&(net.places[*b] - c.at).length())).expect("頭がありません") as u32;
    let (twins, own): (Vec<u32>, Vec<u32>) = (face.corners.iter().map(nearest).collect(), head.corners.iter().map(nearest).collect());
    let near = |c: &Corner, twin: u32| (net.places[twin as usize] - c.at).length() < 0.0022;
    let sorted = |mut points: [u32; 3]| {
        points.sort_unstable();
        points
    };
    let copies: HashSet<[u32; 3]> = face.faces.iter().map(|f| sorted(f.map(|i| twins[i as usize]))).collect();
    let points: HashSet<u32> = face.corners.iter().zip(&twins).filter(|(c, twin)| near(c, **twin)).map(|(_, twin)| *twin).collect();
    // 前から見て、表情の面に隠れる点の割合。edge は、縁からこれより内側だけを隠れるとみなす幅
    let cover = grow(face);
    let hidden = |p: Vec3, deep: f32, edge: f32| [(0.0, 0.0), (edge, 0.0), (-edge, 0.0), (0.0, edge), (0.0, -edge)].into_iter().all(|(x, y)| cover.blocked(p + v3(x, y, 0.0), v3(0.0, 0.0, 1.0), deep));
    let share = |f: &[u16; 3], deep: f32, edge: f32| {
        let [a, b, c] = f.map(|i| head.corners[i as usize].at);
        let steps = ((b - a).length().max((c - a).length()).max((c - b).length()) / 0.0015).ceil().clamp(6.0, 40.0) as usize;
        let spots: Vec<bool> = (1..steps).flat_map(|i| (1..steps - i).map(move |j| (i as f32 / steps as f32, j as f32 / steps as f32))).map(|(i, j)| hidden(a + (b - a) * i + (c - a) * j, deep, edge)).collect();
        spots.iter().filter(|hidden| **hidden).count() as f32 / spots.len() as f32
    };
    // 目の所だけに板を足した物は、板が元の面から大きく離れている
    let plates = face.corners.iter().zip(&twins).filter(|(c, twin)| !near(c, **twin)).count() * 5 > face.corners.len();
    let covered = |f: &[u16; 3]| {
        let whose = f.map(|i| own[i as usize]);
        // 四角を 3 角に分ける向きだけが違う所は、頂点が同じで、前から見て重なる
        copies.contains(&sorted(whose)) || whose.iter().all(|p| points.contains(p)) && share(f, 0.004, 0.0) > 0.9 || plates && share(f, 0.03, 0.002) == 1.0
    };
    let kept: Vec<[u16; 3]> = head.faces.iter().filter(|f| !covered(f)).copied().collect();
    // 縁の頂点は、残る面につなぐ
    let left: HashSet<u32> = kept.iter().flatten().map(|i| own[*i as usize]).collect();
    let patch = face.corners.iter().zip(&twins).map(|(c, twin)| if left.contains(twin) && near(c, *twin) { Corner { at: net.places[*twin as usize], ..*c } } else { *c });
    // 板の下へもぐる頂点は、板より前に出ないように、奥へ下げる
    let own = head.corners.iter().map(|c| if plates && hidden(c.at, 0.03, 0.002) { Corner { at: c.at - v3(0.0, 0.0, 0.004), ..*c } } else { *c });
    let from = head.corners.len() as u16;
    let painted = (0..kept.len() + face.faces.len()).map(|i| i >= kept.len()).collect();
    let corners = own.chain(patch).collect();
    let faces = kept.into_iter().chain(face.faces.iter().map(|f| f.map(|i| i + from))).collect();
    (Mesh::new(corners, faces), painted)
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
        let trees: Vec<Tree> = parts.iter().map(grow).collect();
        let (head, painted) = swap(&parts[HEAD], &faces[0]);
        let tree = grow(&head);
        let head = (head, tree);
        let tiles = FACES.iter().map(|face| Tile::new(&faces[0], *face as usize)).collect();
        let mut needs: Vec<Vec<f32>> = (0..parts.len()).map(|i| need(if i == HEAD { &head.1 } else { &trees[i] })).collect();
        // 顔は一番よく見られるので、鼻筋や頬の丸みを残す
        needs[HEAD].iter_mut().zip(&painted).filter(|(_, painted)| **painted).for_each(|(need, _)| *need = need.max(1.0) * 4.0);
        let fine = Paint::read(scan, "fine").expect("fine がありません");
        let crisp = parts.iter().map(crisp).collect();
        let scan = Scan::read(scan);
        let origins = [WAIST, NECK, KNOT, v3(0.0, HIP.y, 0.0), KNEE, ANKLE, HIP];
        // 脚だけは、まっすぐ立てて書かれているので、元データの向きに合わせる
        let warps = parallel(parts.len(), |i| {
            let (bone, before) = scan.align(&parts[i], origins[i], if i < SHIN { 0 } else { 40 });
            let (warp, after) = scan.warp(&parts[i], bone);
            eprintln!("部位 {i}: ずれ {:.2} → {:.2} mm", before * 1000.0, after * 1000.0);
            warp
        });
        Person { parts, trees, head, painted, fine, crisp, tiles, scan, warps, needs, hits }
    }

    // 部位の、減らす前の形
    fn shape(&self, part: usize) -> (&Mesh, &Tree) {
        if part == HEAD { (&self.head.0, &self.head.1) } else { (&self.parts[part], &self.trees[part]) }
    }

    // 部位の形の上の点に、色を写す。facing は面の向き、smooth は描くときの法線
    fn dab(&self, part: usize, points: impl Iterator<Item = Vec3>, middle: Vec3, facing: Vec3, smooth: Vec3) -> Dab {
        let (warp, mesh) = (&self.warps[part], &self.parts[part]);
        let hit = self.trees[part].nearest(middle, facing).expect("面のない部位です");
        let corners = mesh.faces[hit.face].map(|c| &mesh.corners[c as usize]);
        let share = |stuff: u8| (0..3).filter(|i| corners[*i].stuff == stuff).map(|i| hit.part[i]).sum::<f32>();
        let hair = share(HAIR) + share(LIGHT_HAIR) > 0.5;
        let mut out = Dab { part, at: middle, base: self.fine.sample([0, 1].map(|k| (0..3).map(|i| corners[i].uv[k] as f32 / 65535.0 * hit.part[i]).sum())), crisp: self.crisp[part][hit.face], skin: part == HEAD && share(SKIN) > 0.5, ..Dab::default() };
        let (facing_whole, smooth) = (warp.turn(facing), warp.turn(smooth));
        let mut count = 0.0;
        for p in points {
            count += 1.0;
            let Some(spot) = self.scan.spot(warp.place(p), facing_whole).filter(|spot| spot.far < 0.004) else { continue };
            out.sure += 1.0;
            let bump = (sky(spot.normal) / sky(smooth).max(0.2)).clamp(0.70, 1.25);
            let shade = deep(spot.open, spot.color);
            // 髪のつや。頭の丸みに沿った帯になり、房の向きで切れ切れになる
            let gloss = if hair { 1.9 * (-((spot.normal.y - 0.62) / 0.17).powi(2)).exp() * spot.open } else { 0.0 };
            for k in 0..3 {
                out.detail[k] += spot.color[k];
                out.shade[k] += shade[k] * bump * (1.0 + gloss) + gloss * 0.03;
            }
        }
        out.detail = out.detail.map(|v| v / f32::max(out.sure, 1.0));
        out.shade = if out.sure > 0.0 { out.shade.map(|v| v / out.sure) } else { [1.0; 3] };
        out.sure /= f32::max(count, 1.0);
        out
    }

    // ずれが limit くらいの形を作る。返すのは、部位ごとの形と、表情ごとの顔
    fn coarse(&self, limit: f32, size: usize, picture: &Arc<Atlas>) -> (Vec<Mesh>, Vec<Mesh>) {
        let nets: Vec<Net> = parallel(self.parts.len(), |part| {
            // 近くで見る段階では、表情の面を動かさない
            let painted = |face: usize| part == HEAD && self.painted[face];
            let still = if limit < 0.003 { 1000.0 } else { 1.0 };
            let mut s = Simplifier::new(Net::new(self.shape(part).0, &painted, &|face| self.needs[part][face] * if painted(face) { still } else { 1.0 }));
            s.run(limit);
            s.net(limit * 6.0)
        });
        // 頂点の法線と材質は、一番細かい形の、一番近い所のもの。粗い形ほど、まわりの広い範囲の法線をならす。
        // 1 点だけの向きを使うと、たまたまひだの横に当たった頂点から、暗い筋が広がる
        let reach = (limit - STEPS[0].0) * 4.5;
        let (normals, stuffs): (Vec<Vec<Vec3>>, Vec<Vec<u8>>) = parallel(nets.len(), |part| {
            let (net, (mesh, tree)) = (&nets[part], self.shape(part));
            let spots: Vec<(Vec3, Vec3)> = mesh.faces.iter().map(|f| {
                let [a, b, c] = f.map(|i| &mesh.corners[i as usize]);
                ((a.at + b.at + c.at) * (1.0 / 3.0), (a.normal + b.normal + c.normal) * ((b.at - a.at).cross(c.at - a.at).length() / 6.0))
            }).collect();
            let mut sum = vec![Vec3::default(); net.places.len()];
            for (i, face) in net.faces.iter().enumerate() {
                let (normal, area) = net.facing(i);
                face.iter().for_each(|p| sum[*p as usize] = sum[*p as usize] + normal * area);
            }
            sum.iter().zip(&net.places).map(|(sum, at)| {
                let own = sum.unit();
                let hit = tree.nearest(*at, own).expect("面のない部位です");
                let corners = mesh.faces[hit.face].map(|c| &mesh.corners[c as usize]);
                let normal = blend(hit.part, corners.map(|c| c.normal)).unit();
                let normal = spots.iter().filter(|(at_spot, normal)| (*at_spot - *at).length() < reach && normal.dot(own) > 0.0).fold(normal * (reach * reach * 0.3 + 1e-9), |sum, (at_spot, normal)| {
                    let far = (*at_spot - *at).length() / reach;
                    sum + *normal * (1.0 - far * far)
                }).unit();
                let near = (0..3).max_by(|a, b| hit.part[*a].total_cmp(&hit.part[*b])).unwrap();
                (if normal.dot(own) > 0.0 { normal } else { own }, corners[near].stuff)
            }).unzip()
        }).into_iter().unzip();
        let layout = unwrap(&nets, size);
        let atlas = Arc::new(self.bake(&nets, &normals, &layout, size));
        let mut made: Vec<Builder> = nets.iter().map(|_| Builder::default()).collect();
        for chart in &layout.charts {
            let net = &nets[chart.part];
            for face in &chart.faces {
                made[chart.part].add(net.faces[*face as usize], |p| {
                    let at = net.places[p as usize];
                    let uv = chart.place(at, layout.density).map(|v| v / size as f32);
                    Corner { at, normal: normals[chart.part][p as usize], stuff: stuffs[chart.part][p as usize], shade: 1.0, uv: uv.map(short) }
                });
            }
        }
        let faces = self.tiles.iter().map(|tile| {
            let mut face = Builder::default();
            for (points, _) in nets[HEAD].faces.iter().zip(&nets[HEAD].marks).filter(|(_, mark)| **mark) {
                face.add(*points, |p| {
                    let at = nets[HEAD].places[p as usize];
                    Corner { at, normal: normals[HEAD][p as usize], stuff: SKIN, shade: 1.0, uv: tile.place(at).map(short) }
                });
            }
            face.finish(picture)
        }).collect();
        let count = nets.iter().map(|net| net.faces.len()).sum::<usize>();
        eprintln!("ずれ {:.1} mm: 三角形 {count}、切れ端 {}、1m あたり {:.0} 画素", limit * 1000.0, layout.charts.len(), layout.density);
        (made.into_iter().map(|b| b.finish(&atlas)).collect(), faces)
    }

    // 新しい割り付けの画素ごとに、元データの一番近い所の色を写す
    fn bake(&self, nets: &[Net], normals: &[Vec<Vec3>], layout: &Layout, size: usize) -> Atlas {
        // 画素ごとの、三角形の番号と、そこからのはみ出し
        let mut spots = vec![(0u32, 0u32, f32::MAX); size * size];
        for (index, chart) in layout.charts.iter().enumerate() {
            for face in &chart.faces {
                let p = nets[chart.part].corners(*face as usize).map(|p| chart.place(p, layout.density));
                each_near(p, 2.0, size, |i, far| {
                    if far < spots[i].2 {
                        spots[i] = (index as u32, *face, far);
                    }
                });
            }
        }
        let steps = (1400.0 / layout.density).round().clamp(2.0, 5.0) as usize; // 元データの細かさに合わせて、1 画素を何点かに分けて写す
        let dabs: Vec<Option<Dab>> = parallel(size, |y| {
            (0..size).map(|x| {
                let (chart, face, far) = spots[y * size + x];
                if far == f32::MAX {
                    return None;
                }
                let chart = &layout.charts[chart as usize];
                let net = &nets[chart.part];
                let corners = net.corners(face as usize);
                let p = corners.map(|p| chart.place(p, layout.density));
                let at = |s: f32, t: f32| weights([x as f32 + s, y as f32 + t], p);
                let points = (0..steps * steps).map(|k| blend(at(((k % steps) as f32 + 0.5) / steps as f32, ((k / steps) as f32 + 0.5) / steps as f32), corners));
                let middle = at(0.5, 0.5);
                let smooth = blend(middle, net.faces[face as usize].map(|p| normals[chart.part][p as usize])).unit();
                Some(self.dab(chart.part, points, blend(middle, corners), net.facing(face as usize).0, smooth))
            }).collect::<Vec<_>>()
        }).concat();
        picture(&finish(&dabs, size, (layout.density * 0.004).ceil() as usize), size, size)
    }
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
fn finish(dabs: &[Option<Dab>], size: usize, reach: usize) -> Vec<[f32; 3]> {
    let known: Vec<bool> = dabs.iter().map(Option::is_some).collect();
    let sure: Vec<bool> = dabs.iter().map(|dab| dab.is_some_and(|d| d.sure > 0.5)).collect();
    let both: Vec<bool> = dabs.iter().map(|dab| dab.is_some_and(|d| d.sure > 0.5 && d.crisp > 0.5)).collect();
    let pick = |value: fn(&Dab) -> [f32; 3]| dabs.iter().map(|dab| dab.as_ref().map_or([0.0; 3], value)).collect::<Vec<_>>();
    let (detail, base) = (blur(&pick(|d| d.detail), &both, size, reach), blur(&pick(|d| d.base), &both, size, reach));
    let shades = blur(&pick(|d| d.shade), &known, size, 1);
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
    let keep = blur(&keep, &known, size, reach.div_ceil(2));
    let mut colors: Vec<[f32; 3]> = dabs.iter().enumerate().map(|(i, dab)| {
        let Some(dab) = dab else { return [0.0; 3] };
        let part = if sure[i] { 1.0 - keep[i][0] } else { 0.0 };
        // 顔の肌は、今の形の模様が頼れる所では、いつもそれを使う
        let (fine, dark) = if dab.skin { (part * (1.0 - dab.crisp), part * SKIN_DARK) } else { (part, part * DARK) };
        [0, 1, 2].map(|k| {
            let color = (dab.detail[k] + (base[i][k] - detail[i][k]) * dab.crisp) * fine + dab.base[k] * (1.0 - fine);
            color * (1.0 - (1.0 - (shades[i][k] + dab.shade[k]) * 0.5) * dark).cbrt()
        })
    }).collect();
    fill(&mut colors, &mut known.clone(), size);
    colors
}

fn picture(colors: &[[f32; 3]], width: usize, height: usize) -> Atlas {
    let bytes: Vec<u8> = colors.iter().flat_map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8)).collect();
    let mut encoded = Vec::new();
    jpeg_encoder::Encoder::new(&mut encoded, 92).encode(&bytes, width as u16, height as u16, jpeg_encoder::ColorType::Rgb).expect("JPEG にできません");
    Atlas::read(encoded).expect("書いた模様を読めません")
}

fn short(v: f32) -> u16 {
    (v * 65536.0).round().clamp(0.0, 65535.0) as u16
}

fn side(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

// 平らな三角形の上での重み。外の点は、辺の延長で表す
fn weights(p: [f32; 2], [a, b, c]: [[f32; 2]; 3]) -> [f32; 3] {
    let area = side(a, b, c);
    let area = if area.abs() < 1e-6 { 1e-6 } else { area };
    // 細い三角形では、少し外に出ただけで大きくずれるので、近くに収める
    let part = [side(b, c, p) / area, side(c, a, p) / area, side(a, b, p) / area].map(|v| v.clamp(-0.5, 1.5));
    let sum = part.iter().sum::<f32>();
    part.map(|v| v / sum)
}

// 三角形の中と、外側へ reach までの画素
fn each_near(t: [[f32; 2]; 3], reach: f32, size: usize, mut put: impl FnMut(usize, f32)) {
    let turn = side(t[0], t[1], t[2]).signum();
    let span = |k: usize| {
        let (low, high) = (t[0][k].min(t[1][k]).min(t[2][k]), t[0][k].max(t[1][k]).max(t[2][k]));
        ((low - reach).max(0.0) as usize, ((high + reach).max(0.0) as usize).min(size - 1))
    };
    for y in span(1).0..=span(1).1 {
        for x in span(0).0..=span(0).1 {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let inside = (0..3).all(|k| side(t[k], t[(k + 1) % 3], p) * turn >= 0.0);
            let far = if inside { 0.0 } else {
                (0..3).map(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let (dx, dy, px, py) = (b[0] - a[0], b[1] - a[1], p[0] - a[0], p[1] - a[1]);
                    let s = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
                    (px - dx * s).hypot(py - dy * s)
                }).fold(f32::MAX, f32::min)
            };
            if far < reach {
                put(y * size + x, far);
            }
        }
    }
}

// known の画素だけの、まわり reach 画素の平均
fn blur(colors: &[[f32; 3]], known: &[bool], size: usize, reach: usize) -> Vec<[f32; 3]> {
    let mut now: Vec<[f32; 4]> = colors.iter().zip(known).map(|(c, known)| if *known { [c[0], c[1], c[2], 1.0] } else { [0.0; 4] }).collect();
    for step in [1, size] {
        now = (0..size * size).map(|i| {
            let at = if step == 1 { i % size } else { i / size };
            let (from, to) = (at.saturating_sub(reach), (at + reach).min(size - 1));
            (from..=to).map(|k| now[i - at * step + k * step]).fold([0.0; 4], |s, v| [0, 1, 2, 3].map(|k| s[k] + v[k]))
        }).collect();
    }
    now.into_iter().map(|v| [0, 1, 2].map(|k| v[k] / v[3].max(1e-6))).collect()
}

// 何も写らなかった画素を、まわりの色で埋める
fn fill(colors: &mut [[f32; 3]], known: &mut [bool], size: usize) {
    for _ in 0..12 {
        let mut next = Vec::new();
        for i in (0..size * size).filter(|i| !known[*i]) {
            let (x, y) = (i % size, i / size);
            let (mut sum, mut count) = ([0.0; 3], 0.0);
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx < size && ny < size && known[ny * size + nx] {
                    (0..3).for_each(|k| sum[k] += colors[ny * size + nx][k]);
                    count += 1.0;
                }
            }
            if count > 0.0 {
                next.push((i, sum.map(|v| v / count)));
            }
        }
        for (i, color) in next {
            (colors[i], known[i]) = (color, true);
        }
    }
    let count = known.iter().filter(|k| **k).count().max(1) as f32;
    let mean = [0, 1, 2].map(|k| colors.iter().zip(&*known).filter(|(_, known)| **known).map(|(c, _)| c[k]).sum::<f32>() / count);
    colors.iter_mut().zip(known).filter(|(_, known)| !**known).for_each(|(c, _)| *c = mean);
}

// 頂点をまとめながら、三角形を足していく
#[derive(Default)]
struct Builder {
    found: HashMap<(u32, [u16; 2]), u16>,
    corners: Vec<Corner>,
    faces: Vec<[u16; 3]>,
}

impl Builder {
    fn add(&mut self, points: [u32; 3], corner: impl Fn(u32) -> Corner) {
        let face = points.map(|p| {
            let corner = corner(p);
            *self.found.entry((p, corner.uv)).or_insert_with(|| {
                self.corners.push(corner);
                u16::try_from(self.corners.len() - 1).expect("頂点が多すぎます")
            })
        });
        self.faces.push(face);
    }

    // 模様の近い面が続くように並べる（描くときに、同じ所を続けて読める）
    fn finish(self, atlas: &Arc<Atlas>) -> Mesh {
        let Builder { corners, mut faces, .. } = self;
        let spread = |v: u32| (0..16).fold(0u32, |sum, i| sum | (v >> i & 1) << (i * 2));
        faces.sort_by_cached_key(|face| {
            let middle = |k: usize| face.iter().map(|i| corners[*i as usize].uv[k] as u32).sum::<u32>() / 3 >> 10;
            spread(middle(0)) << 1 | spread(middle(1))
        });
        let mut place = HashMap::new();
        let mut sorted = Vec::new();
        let faces = faces.into_iter().map(|face| face.map(|i| *place.entry(i).or_insert_with(|| {
            sorted.push(corners[i as usize]);
            sorted.len() as u16 - 1
        }))).collect();
        Mesh::painted(sorted, faces, atlas.clone())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (cast, scan, out, only) = match args[1..] {
        [cast, scan, out] => (cast, Path::new(scan), out, None),
        [cast, scan, out, level] => (cast, Path::new(scan), out, Some(level.parse::<usize>().expect("段階は 0 から 3 です"))),
        _ => return eprintln!("lods <元の形.kpc> <元データのフォルダ> <出力.kpc> [段階]"),
    };
    let person = Person::read(Path::new(cast), scan);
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
