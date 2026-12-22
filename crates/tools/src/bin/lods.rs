// Blender で作った人物の一番細かい形から、段階ごとの形と模様を作る。cast/detail.py が呼ぶ
//   lods rest <元の形.kpc> <元データのフォルダ>           表情を描き足す前の、正面から見た顔を書く
//   lods build <元の形.kpc> <元データのフォルダ> <出力.kpc>  形を減らし、模様を割り付け直して、元データの色と陰を写す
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
use scan::{Scan, Warp, openness};
use simplify::{Net, Simplifier};
use std::collections::HashMap;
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
const REST: usize = 512; // 表情を描く絵の大きさ
const SMOOTH: f32 = 0.6; // 肌の陰を、どれだけ薄くするか

struct Person {
    parts: Vec<Mesh>, // UPPER から SHOE まで。色を塗った腿があれば、その後
    faces: Vec<Mesh>, // 表情ごとの、目と口のまわりの面
    trees: Vec<Tree>,
    open: Vec<Vec<f32>>, // 頂点ごとの、まわりの空き具合。元データが近くにない所で使う
    under: Vec<bool>, // 頭の面のうち、表情の面の下にある物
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
    fn new(mesh: &Mesh, index: usize) -> Tile {
        let low = [(index % 3) as f32 / 3.0, (index / 3) as f32 / 2.0];
        let high = [low[0] + 1.0 / 3.0, low[1] + 0.5];
        // 端で止めていない頂点から、最小二乗で求める
        let line = |k: usize, at: fn(&Corner) -> f32| {
            let edge = (high[k] - low[k]) * 0.02;
            let points: Vec<(f32, f32)> = mesh.corners.iter().map(|c| (at(c), c.uv[k] as f32 / 65535.0)).filter(|(_, v)| *v > low[k] + edge && *v < high[k] - edge).collect();
            let count = points.len() as f32;
            let (mx, mv) = (points.iter().map(|p| p.0).sum::<f32>() / count, points.iter().map(|p| p.1).sum::<f32>() / count);
            let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - mv)).sum::<f32>() / points.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum::<f32>();
            (slope, mv - slope * mx)
        };
        Tile { u: line(0, |c| c.at.x), v: line(1, |c| c.at.y), low, high }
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
    detail: [f32; 3], // 元データの色
    base: [f32; 3],   // 今の形の模様の色
    shade: [f32; 3],
    sure: f32, // 元データがすぐ近くにあった割合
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
        let trees: Vec<Tree> = parts.iter().map(|mesh| Tree::new(mesh.faces.iter().map(|f| f.map(|i| mesh.corners[i as usize].at)).collect())).collect();
        // 表情の面は、頭の面を写して 1.5mm 浮かせた物なので、近くの頂点どうしが対応する
        let near: Vec<bool> = parts[HEAD].corners.iter().map(|c| faces[0].corners.iter().any(|f| (f.at - c.at).length() < 0.0019)).collect();
        let under = parts[HEAD].faces.iter().map(|face| face.iter().all(|c| near[*c as usize])).collect();
        let tiles = FACES.iter().map(|face| Tile::new(&faces[*face as usize], *face as usize)).collect();
        let needs = trees.iter().map(need).collect();
        let open = parallel(parts.len(), |i| parts[i].corners.iter().enumerate().map(|(k, c)| openness(&trees[i], c.at, c.normal, k, 64, 0.25)).collect());
        let scan = Scan::read(scan);
        let origins = [WAIST, NECK, KNOT, v3(0.0, HIP.y, 0.0), KNEE, ANKLE, HIP];
        // 脚だけは、まっすぐ立てて書かれているので、元データの向きに合わせる
        let warps = parallel(parts.len(), |i| {
            let (bone, before) = scan.align(&parts[i], origins[i], if i < SHIN { 0 } else { 40 });
            let (warp, after) = scan.warp(&parts[i], bone);
            eprintln!("部位 {i}: ずれ {:.2} → {:.2} mm", before * 1000.0, after * 1000.0);
            warp
        });
        Person { parts, faces, trees, open, under, tiles, scan, warps, needs, hits }
    }

    // 部位の形の上の点に、色を写す。facing は面の向き、smooth は描くときの法線
    fn dab(&self, part: usize, points: impl Iterator<Item = Vec3>, middle: Vec3, facing: Vec3, smooth: Vec3) -> Dab {
        let (warp, mesh) = (&self.warps[part], &self.parts[part]);
        let mut out = Dab::default();
        let hit = self.trees[part].nearest(middle, facing).expect("面のない部位です");
        let corners = mesh.faces[hit.face].map(|c| c as usize);
        let uv = [0, 1].map(|k| (0..3).map(|i| mesh.corners[corners[i]].uv[k] as f32 / 65535.0 * hit.part[i]).sum());
        out.base = sample(mesh.atlas.as_ref().expect("模様のない部位です"), uv);
        let share = |stuff: u8| (0..3).filter(|i| mesh.corners[corners[*i]].stuff == stuff).map(|i| hit.part[i]).sum::<f32>();
        let (hair, skin) = (share(HAIR) + share(LIGHT_HAIR) > 0.5, share(SKIN));
        let (facing_whole, smooth) = (warp.turn(facing), warp.turn(smooth));
        let (mut count, mut strand) = (0.0, 0.0);
        for p in points {
            count += 1.0;
            let Some(spot) = self.scan.spot(warp.place(p), facing_whole).filter(|spot| spot.far < 0.004) else { continue };
            out.sure += 1.0;
            strand += spot.strand;
            let bump = (sky(spot.normal) / sky(smooth).max(0.2)).clamp(0.70, 1.25);
            let shade = deep(spot.open, spot.color);
            // 髪のつや。頭の丸みに沿った帯になり、房の向きで切れ切れになる
            let gloss = if hair { 1.9 * (-((spot.normal.y - 0.62) / 0.17).powi(2)).exp() * spot.open } else { 0.0 };
            for k in 0..3 {
                out.detail[k] += spot.color[k];
                out.shade[k] += shade[k] * bump * (1.0 + gloss) + gloss * 0.03;
            }
        }
        if out.sure > 0.0 {
            out.detail = out.detail.map(|v| v / out.sure);
            out.shade = out.shade.map(|v| v / out.sure);
            out.base = self.scan.clean(out.base, strand / out.sure);
        } else {
            out.shade = deep((0..3).map(|i| self.open[part][corners[i]] * hit.part[i]).sum(), out.base);
        }
        // 肌に細かい陰を付けると、汚れて見える
        let keep = 1.0 - SMOOTH * skin * (1.0 - (strand / out.sure.max(1.0)));
        out.shade = out.shade.map(|v| 1.0 - (1.0 - v) * keep);
        out.sure /= f32::max(count, 1.0);
        out
    }

    // ずれが limit くらいの形を作る。返すのは、部位ごとの形と、表情ごとの顔
    fn coarse(&self, limit: f32, size: usize, picture: &Arc<Atlas>) -> (Vec<Mesh>, Vec<Mesh>) {
        let nets: Vec<Net> = parallel(self.parts.len(), |part| {
            let mut s = Simplifier::new(Net::new(&self.parts[part], &|face| part == HEAD && self.under[face], &|face| self.needs[part][face]));
            s.run(limit);
            s.net(limit * 6.0)
        });
        // 頂点の法線と材質は、一番細かい形の、一番近い所のもの
        let (normals, stuffs): (Vec<Vec<Vec3>>, Vec<Vec<u8>>) = parallel(nets.len(), |part| {
            let (net, mesh) = (&nets[part], &self.parts[part]);
            let mut sum = vec![Vec3::default(); net.places.len()];
            for (i, face) in net.faces.iter().enumerate() {
                let (normal, area) = net.facing(i);
                face.iter().for_each(|p| sum[*p as usize] = sum[*p as usize] + normal * area);
            }
            sum.iter().zip(&net.places).map(|(sum, at)| {
                let own = sum.unit();
                let hit = self.trees[part].nearest(*at, own).expect("面のない部位です");
                let corners = mesh.faces[hit.face].map(|c| &mesh.corners[c as usize]);
                let normal = blend(hit.part, corners.map(|c| c.normal)).unit();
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

    // 表情を描き足す前の、正面から見た顔。画素ごとの色、陰の濃さ、前後の位置（m）
    fn rest(&self) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<f32>) {
        let (tile, face) = (&self.tiles[0], &self.faces[0]);
        let mut spots = vec![(0u32, f32::MAX, f32::MIN); REST * REST];
        let flat = |c: &Corner| [(tile.u.0 * c.at.x + tile.u.1 - tile.low[0]) * 3.0, (tile.v.0 * c.at.y + tile.v.1 - tile.low[1]) * 2.0].map(|v| v * REST as f32);
        let corners = |i: usize| face.faces[i].map(|c| &face.corners[c as usize]);
        let middle = |spot: usize| [(spot % REST) as f32 + 0.5, (spot / REST) as f32 + 0.5];
        for i in 0..face.faces.len() {
            each_near(corners(i).map(flat), 3.0, REST, |spot, far| {
                // 重なる所は、手前の面
                let front = blend(weights(middle(spot), corners(i).map(flat)), corners(i).map(|c| c.at)).z;
                let (_, best, before) = spots[spot];
                if far < best || far == best && front > before {
                    spots[spot] = (i as u32, far, front);
                }
            });
        }
        let dabs: Vec<Option<Dab>> = parallel(REST, |y| {
            (0..REST).map(|x| {
                let (i, far, _) = spots[y * REST + x];
                if far == f32::MAX {
                    return None;
                }
                let corners = corners(i as usize);
                let part = weights([x as f32 + 0.5, y as f32 + 0.5], corners.map(flat));
                let normal = blend(part, corners.map(|c| c.normal)).unit();
                let p = blend(part, corners.map(|c| c.at)) - normal * 0.0015;
                let [a, b, c] = corners.map(|c| c.at);
                Some(self.dab(HEAD, [p].into_iter(), p, (b - a).cross(c - a).unit(), normal))
            }).collect::<Vec<_>>()
        }).concat();
        let (mut colors, mut shades): (Vec<[f32; 3]>, Vec<[f32; 3]>) = dabs.iter().map(|dab| dab.map_or(([0.0; 3], [1.0; 3]), |d| (if d.sure > 0.0 { d.detail } else { d.base }, d.shade))).unzip();
        let known: Vec<bool> = dabs.iter().map(Option::is_some).collect();
        fill(&mut colors, &mut known.clone(), REST);
        fill(&mut shades, &mut known.clone(), REST);
        let fronts = spots.iter().map(|(_, far, front)| if *far == f32::MAX { 0.0 } else { *front }).collect();
        (colors, blur(&shades, &vec![true; REST * REST], REST, 5), fronts)
    }
}

// 元データの色が、今の形の色と大きく違う所（手で直した所）は、今の形の色を使う。最後に陰を掛ける
fn finish(dabs: &[Option<Dab>], size: usize, reach: usize) -> Vec<[f32; 3]> {
    let known: Vec<bool> = dabs.iter().map(Option::is_some).collect();
    let sure: Vec<bool> = dabs.iter().map(|dab| dab.is_some_and(|d| d.sure > 0.5)).collect();
    let pick = |value: fn(&Dab) -> [f32; 3]| dabs.iter().map(|dab| dab.as_ref().map_or([0.0; 3], value)).collect::<Vec<_>>();
    let (detail, base) = (blur(&pick(|d| d.detail), &sure, size, reach), blur(&pick(|d| d.base), &sure, size, reach));
    let shades = blur(&pick(|d| d.shade), &known, size, 1);
    let mut colors: Vec<[f32; 3]> = dabs.iter().enumerate().map(|(i, dab)| {
        let Some(dab) = dab else { return [0.0; 3] };
        let off = (0..3).map(|k| (detail[i][k] - base[i][k]).abs()).fold(0.0, f32::max);
        let keep = if sure[i] { ((off - 30.0) / 30.0).clamp(0.0, 1.0) } else { 1.0 };
        [0, 1, 2].map(|k| (dab.detail[k] * (1.0 - keep) + dab.base[k] * keep) * ((shades[i][k] + dab.shade[k]) * 0.5).max(0.02).cbrt())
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

fn sample(atlas: &Atlas, uv: [f32; 2]) -> [f32; 3] {
    let size = [atlas.width, atlas.height];
    let at = [0, 1].map(|k| (uv[k] * size[k] as f32 - 0.5).clamp(0.0, size[k] as f32 - 1.001));
    let (x, y) = (at[0] as usize, at[1] as usize);
    let (s, t) = (at[0] - x as f32, at[1] - y as f32);
    let texel = |x: usize, y: usize, shift: u32| (atlas.levels[0][y * size[0] + x] >> shift & 255) as f32;
    [16, 8, 0].map(|shift| {
        let row = |y: usize| texel(x, y, shift) * (1.0 - s) + texel(x + 1, y, shift) * s;
        row(y) * (1.0 - t) + row(y + 1) * t
    })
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
    let bytes = |values: &mut dyn Iterator<Item = f32>| values.map(|v| v.round().clamp(0.0, 255.0) as u8).collect::<Vec<u8>>();
    match args[1..] {
        ["rest", cast, scan] => {
            let (colors, shades, fronts) = Person::read(Path::new(cast), Path::new(scan)).rest();
            let write = |name: &str, data: &[u8]| std::fs::write(Path::new(scan).join(name), data).unwrap();
            write("rest", &bytes(&mut colors.into_iter().flatten()));
            write("rest.shade", &bytes(&mut shades.into_iter().flatten().map(|v| v * 128.0)));
            write("rest.front", &fronts.into_iter().flat_map(f32::to_le_bytes).collect::<Vec<u8>>());
        }
        ["build", cast, scan, out] => {
            let person = Person::read(Path::new(cast), Path::new(scan));
            let picture = Arc::new(Atlas::read(std::fs::read(Path::new(scan).join("faces.jpg")).expect("faces.jpg がありません")).unwrap());
            let mut parts: Vec<Part> = (0..PARTS + person.parts.len() - FACE).map(|_| Part::default()).collect();
            for (level, (limit, size)) in STEPS.into_iter().enumerate() {
                let (made, faces) = person.coarse(limit, size, &picture);
                for (i, mesh) in made.into_iter().enumerate() {
                    parts[if i < FACE { i } else { PARTS }][level] = mesh;
                }
                for (i, mesh) in faces.into_iter().enumerate() {
                    parts[FACE + i][level] = mesh;
                }
            }
            for (part, mesh) in parts.iter_mut().zip(person.hits) {
                part[HIT] = mesh;
            }
            let data = cast::write(&parts);
            std::fs::write(out, &data).unwrap();
            println!("{out}: {} KB", data.len() / 1024);
        }
        _ => eprintln!("lods rest|build <元の形.kpc> <元データのフォルダ> [出力.kpc]"),
    }
}
