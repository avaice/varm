// 手書きのミニマップ（crates/tools/minimaps/<マップ>.json）を絵にする
//   minimap <ミニマップ.json> <マップ.json> <焼いたマップ.bin>   絵にして、焼いたマップの末尾に付ける（./dev.sh が呼ぶ）
//   minimap preview <ミニマップ.json> <マップ.json> <出力.png>   絵を PNG に書く
//   minimap draft <マップ.json> <焼いたマップ.bin>              マップの箱から下書きを起こして、標準出力に書く
use canvas::encode_png;
use varm::minimap::{Minimap, View};
use varm::nav::Nav;
use varm::scene::Scene;
use serde_json::{Value, json};

type Rect = [f32; 4]; // x0 z0 x1 z1

const SIZE: f32 = 512.0; // 絵の長い辺の画素数
const FLOOR: u32 = 0xE0A0_A5AC;
const EDGE: u32 = 0xF0E6_E8EC;
const STEP: u32 = 0xE062_676E;
const BOX: u32 = 0xE080_858C;
const SITE: u32 = 0xE8D8_C79C;
const SHADOW: u32 = 0x9934_383E; // ほかの階
const HALO: u32 = 0x8C0C_0E12; // 明るい背景でも形が分かるように、外側に付ける縁

struct Level {
    view: usize,
    floor: Vec<Rect>,
    cut: Vec<Rect>,
    boxes: Vec<Rect>,
}

struct Stair {
    rect: Rect,
    along_z: bool,
    views: Vec<usize>,
}

struct Hand {
    views: Vec<f32>,
    levels: Vec<Level>,
    stairs: Vec<Stair>,
    sites: Vec<(Rect, f32)>, // 四角と床の高さ
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["draft", map, bin] => {
            let scene = Scene::read(&read(bin)?).ok_or(format!("{bin}: 読めません"))?;
            println!("{}", draft(&json(map)?, &scene));
            Ok(())
        }
        ["preview", hand, map, out] => {
            let minimap = paint(&parse(&json(hand)?, &json(map)?)?);
            let gap = 16;
            let (w, h) = (minimap.views.iter().map(|v| v.width + gap).sum::<usize>() + gap, minimap.views[0].height + gap * 2);
            let mut sheet = vec![0xFF10_1216u32; w * h];
            let mut left = gap;
            for view in &minimap.views {
                for (i, p) in view.pixels.iter().enumerate() {
                    let at = &mut sheet[(gap + i / view.width) * w + left + i % view.width];
                    *at = 0xFF00_0000 | varm::simd::mix(*at, *p & 0x00FF_FFFF, (p >> 24) + (p >> 31));
                }
                left += view.width + gap;
            }
            std::fs::write(out, encode_png(w, h, &sheet)).map_err(|e| format!("{out}: {e}"))
        }
        [hand, map, bin] => {
            let minimap = paint(&parse(&json(hand)?, &json(map)?)?);
            let data = read(bin)?;
            let (body, _) = Minimap::split(&data);
            let mut out = body.to_vec();
            out.extend(minimap.write());
            std::fs::write(bin, out).map_err(|e| format!("{bin}: {e}"))
        }
        _ => Err("minimap <ミニマップ.json> <マップ.json> <焼いたマップ.bin>".into()),
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn json(path: &str) -> Result<Value, String> {
    serde_json::from_slice(&read(path)?).map_err(|e| format!("{path}: {e}"))
}

fn rect(v: &Value) -> Option<Rect> {
    let a: Vec<f32> = v.as_array()?.iter().map(|n| n.as_f64().map(|n| n as f32)).collect::<Option<_>>()?;
    (a.len() == 4).then(|| [a[0].min(a[2]), a[1].min(a[3]), a[0].max(a[2]), a[1].max(a[3])])
}

fn rects(v: &Value, at: &str) -> Result<Vec<Rect>, String> {
    let Some(list) = v.as_array() else { return Ok(Vec::new()) };
    list.iter().enumerate().map(|(i, r)| rect(r).ok_or(format!("{at}[{i}]: [x0, z0, x1, z1] で書きます"))).collect()
}

fn parse(hand: &Value, map: &Value) -> Result<Hand, String> {
    let views: Vec<f32> = match hand["views"].as_array() {
        Some(list) => list.iter().map(|v| v.as_f64().map(|v| v as f32).ok_or("views: 数で書きます")).collect::<Result<_, _>>()?,
        None => vec![-1000.0],
    };
    let levels = hand["levels"].as_array().ok_or("levels がありません")?.iter().enumerate().map(|(i, l)| {
        let view = l["view"].as_u64().unwrap_or(0) as usize;
        if view >= views.len() {
            return Err(format!("levels[{i}].view: views は {} 個です", views.len()));
        }
        Ok(Level { view, floor: rects(&l["floor"], &format!("levels[{i}].floor"))?, cut: rects(&l["cut"], &format!("levels[{i}].cut"))?, boxes: rects(&l["boxes"], &format!("levels[{i}].boxes"))? })
    }).collect::<Result<Vec<_>, String>>()?;
    let stairs = hand["stairs"].as_array().map(|list| list.iter().enumerate().map(|(i, s)| {
        let rect = rect(&s["rect"]).ok_or(format!("stairs[{i}].rect: [x0, z0, x1, z1] で書きます"))?;
        let up = s["up"].as_str().ok_or(format!("stairs[{i}].up: \"+x\" \"-x\" \"+z\" \"-z\" のどれか"))?;
        let views = s["views"].as_array().map(|v| v.iter().filter_map(|n| n.as_u64()).map(|n| n as usize).collect()).unwrap_or(vec![0]);
        Ok(Stair { rect, along_z: up.ends_with('z'), views })
    }).collect::<Result<Vec<_>, String>>()).transpose()?.unwrap_or_default();
    let sites = map["sites"].as_array().map(|list| list.iter().map(|s| {
        let f = |v: &Value, i: usize| v[i].as_f64().unwrap_or(0.0) as f32;
        let (a, b) = (&s["min"], &s["max"]);
        ([f(a, 0), f(a, 2), f(b, 0), f(b, 2)], f(a, 1))
    }).collect()).unwrap_or_default();
    Ok(Hand { views, levels, stairs, sites })
}

fn inside(r: &Rect, x: f32, z: f32) -> bool {
    x >= r[0] && x <= r[2] && z >= r[1] && z <= r[3]
}

impl Hand {
    fn walk(&self, view: usize, x: f32, z: f32) -> bool {
        self.levels.iter().filter(|l| l.view == view).any(|l| l.floor.iter().any(|r| inside(r, x, z)) && !l.cut.iter().any(|r| inside(r, x, z)))
            || self.stair(view, x, z).is_some()
    }

    fn stair(&self, view: usize, x: f32, z: f32) -> Option<&Stair> {
        self.stairs.iter().find(|s| s.views.contains(&view) && inside(&s.rect, x, z))
    }

    fn view_of(&self, y: f32) -> usize {
        self.views.iter().rposition(|from| *from <= y + 0.5).unwrap_or(0)
    }

    // 1 点の色（0xAARRGGBB）。line は縁の線の太さ（m）
    fn color(&self, view: usize, x: f32, z: f32, line: f32) -> u32 {
        let around = |d: f32| [(d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d), (d * 0.7, d * 0.7), (-d * 0.7, d * 0.7), (d * 0.7, -d * 0.7), (-d * 0.7, -d * 0.7)];
        if !self.walk(view, x, z) {
            if self.views.len() > 1 && (0..self.views.len()).any(|v| v != view && self.walk(v, x, z)) {
                return SHADOW;
            }
            return if around(line * 2.0).iter().any(|(dx, dz)| self.walk(view, x + dx, z + dz)) { HALO } else { 0 };
        }
        if around(line).iter().take(4).any(|(dx, dz)| !self.walk(view, x + dx, z + dz)) {
            return EDGE;
        }
        if let Some(r) = self.levels.iter().filter(|l| l.view == view).flat_map(|l| &l.boxes).find(|r| inside(r, x, z)) {
            let d = (x - r[0]).min(r[2] - x).min(z - r[1]).min(r[3] - z);
            return if d < line { EDGE } else { BOX };
        }
        if let Some(s) = self.stair(view, x, z) {
            // 横の壁と、段の線
            let side = if s.along_z { (x - s.rect[0]).min(s.rect[2] - x) } else { (z - s.rect[1]).min(s.rect[3] - z) };
            if side < line {
                return EDGE;
            }
            if ((if s.along_z { z } else { x }) * 2.0).rem_euclid(1.0) < 0.14 {
                return STEP;
            }
        }
        if self.sites.iter().any(|(r, y)| inside(r, x, z) && self.view_of(*y) == view) {
            return SITE;
        }
        FLOOR
    }
}

fn paint(hand: &Hand) -> Minimap {
    let all: Vec<Rect> = hand.levels.iter().flat_map(|l| l.floor.iter().copied()).chain(hand.stairs.iter().map(|s| s.rect)).collect();
    let low = (all.iter().map(|r| r[0]).fold(f32::MAX, f32::min), all.iter().map(|r| r[1]).fold(f32::MAX, f32::min));
    let high = (all.iter().map(|r| r[2]).fold(f32::MIN, f32::max), all.iter().map(|r| r[3]).fold(f32::MIN, f32::max));
    let long = (high.0 - low.0).max(high.1 - low.1);
    let line = long / 190.0; // HUD の大きさで 1 画素
    let margin = line * 3.0;
    let scale = SIZE / (long + margin * 2.0);
    let (left, top) = (low.0 - margin, high.1 + margin);
    let (width, height) = (((high.0 - low.0 + margin * 2.0) * scale).ceil() as usize, ((high.1 - low.1 + margin * 2.0) * scale).ceil() as usize);
    const SS: usize = 4; // 1 画素を SS x SS に分けて調べ、縁をなめらかにする
    let views = (0..hand.views.len()).map(|view| {
        let pixels = (0..width * height).map(|i| {
            let (px, py) = (i % width, i / width);
            let (mut sum, mut alpha) = ([0u32; 3], 0u32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = left + (px as f32 + (sx as f32 + 0.5) / SS as f32) / scale;
                    let z = top - (py as f32 + (sy as f32 + 0.5) / SS as f32) / scale;
                    let c = hand.color(view, x, z, line);
                    let a = c >> 24;
                    for (k, part) in sum.iter_mut().enumerate() {
                        *part += (c >> (16 - 8 * k) & 0xFF) * a;
                    }
                    alpha += a;
                }
            }
            if alpha == 0 { 0 } else { (alpha / (SS * SS) as u32) << 24 | sum.iter().fold(0, |c, part| c << 8 | part / alpha) }
        }).collect();
        View { from: hand.views[view], width, height, pixels }
    }).collect();
    Minimap { left, top, scale, views }
}

// マップの箱から下書きを起こす。回した箱と小さな物は入れない
fn draft(map: &Value, scene: &Scene) -> Value {
    let nav = Nav::new(scene);
    // 床の高さ。BOT の歩く網の目の多い高さを拾う
    let mut counts = std::collections::BTreeMap::new();
    for node in &nav.nodes {
        *counts.entry((node.at.y * 10.0).round() as i32).or_insert(0usize) += 1;
    }
    let mut ys: Vec<f32> = Vec::new();
    for (y, _) in counts.iter().filter(|(_, c)| **c * 50 > nav.nodes.len()) {
        let y = *y as f32 / 10.0;
        if ys.last().is_none_or(|last| y - last > 1.0) {
            ys.push(y);
        }
    }
    let solids: Vec<&Value> = map["solids"].as_array().map(|v| v.iter().collect()).unwrap_or_default();
    let point = |v: &Value| [v[0].as_f64().unwrap_or(0.0) as f32, v[1].as_f64().unwrap_or(0.0) as f32, v[2].as_f64().unwrap_or(0.0) as f32];
    // 回していない箱の、足元の四角と高さの範囲
    let boxes: Vec<(Rect, f32, f32, &str)> = solids.iter().filter_map(|s| {
        let kind = s["type"].as_str()?;
        let turn = s.get("rotate").map(point).unwrap_or([0.0; 3]);
        if turn[0] != 0.0 || turn[2] != 0.0 || turn[1].rem_euclid(90.0) != 0.0 {
            return None;
        }
        let (a, b) = match kind {
            "box" | "ramp" | "stairs" => (point(&s["min"]), point(&s["max"])),
            "cylinder" => {
                let (f, t, r) = (point(&s["from"]), point(&s["to"]), s["radius"].as_f64()? as f32);
                ([f[0].min(t[0]) - r, f[1].min(t[1]), f[2].min(t[2]) - r], [f[0].max(t[0]) + r, f[1].max(t[1]), f[2].max(t[2]) + r])
            }
            _ => return None,
        };
        let mut r = [a[0], a[2], b[0], b[2]];
        if turn[1].rem_euclid(180.0) == 90.0 {
            let (cx, cz, hx, hz) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0, (r[2] - r[0]) / 2.0, (r[3] - r[1]) / 2.0);
            r = [cx - hz, cz - hx, cx + hz, cz + hx];
        }
        Some((r, a[1], b[1], kind))
    }).collect();
    let round = |r: Rect| r.map(|v| (v * 20.0).round() / 20.0);
    let level_of = |y: f32| ys.iter().position(|l| (y - l).abs() < 0.6);
    let mut levels: Vec<(f32, Vec<Rect>, Vec<Rect>, Vec<Rect>)> = Vec::new();
    for &y in &ys {
        // 床: 上の面がこの高さで、BOT が歩く所。歩く所の外は切る
        let floor: Vec<Rect> = boxes.iter().filter(|(_, _, top, kind)| *kind == "box" && (top - y).abs() < 0.35).filter_map(|(r, ..)| {
            let on: Vec<_> = nav.nodes.iter().filter(|n| (n.at.y - y).abs() < 0.5 && inside(r, n.at.x, n.at.z)).collect();
            if on.len() < 16 {
                return None;
            }
            let (x0, z0) = (on.iter().map(|n| n.at.x).fold(f32::MAX, f32::min) - 0.5, on.iter().map(|n| n.at.z).fold(f32::MAX, f32::min) - 0.5);
            let (x1, z1) = (on.iter().map(|n| n.at.x).fold(f32::MIN, f32::max) + 0.5, on.iter().map(|n| n.at.z).fold(f32::MIN, f32::max) + 0.5);
            Some(round([x0.max(r[0]), z0.max(r[1]), x1.min(r[2]), z1.min(r[3])]))
        }).collect();
        // 体の高さをさえぎる、長さ 1.4 m 以上の物。背の低い物（1.7 m まで）は箱、高い物は壁として抜く
        let mut cut = Vec::new();
        let mut low_boxes = Vec::new();
        for (r, low, high, kind) in &boxes {
            if *kind == "stairs" || *kind == "ramp" || *low >= y + 1.5 || *high <= y + 0.6 || (r[2] - r[0]).max(r[3] - r[1]) < 1.4
                || !floor.iter().any(|f| r[0] < f[2] && r[2] > f[0] && r[1] < f[3] && r[3] > f[1]) {
                continue;
            }
            if *high <= y + 1.7 { low_boxes.push(round(*r)) } else { cut.push(round(*r)) }
        }
        levels.push((y, floor, cut, low_boxes));
    }
    // 上下に重なる階は、別の絵にする
    let mut view_of: Vec<usize> = Vec::new();
    let mut views: Vec<f32> = Vec::new();
    for (i, (y, floor, ..)) in levels.iter().enumerate() {
        let area = |a: &Rect, b: &Rect| (a[2].min(b[2]) - a[0].max(b[0])).max(0.0) * (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
        let current = views.len().saturating_sub(1);
        let over: f32 = (0..i).filter(|j| view_of[*j] == current).map(|j| floor.iter().map(|a| levels[j].1.iter().map(|b| area(a, b)).sum::<f32>()).sum::<f32>()).sum();
        if views.is_empty() || over > 10.0 {
            views.push(if views.is_empty() { -1000.0 } else { (y - 2.0).max(levels[i - 1].0 + 1.0) });
        }
        view_of.push(views.len() - 1);
    }
    let stairs: Vec<Value> = solids.iter().filter(|s| matches!(s["type"].as_str(), Some("stairs" | "ramp")) && s.get("rotate").is_none()).filter_map(|s| {
        let (a, b) = (point(&s["min"]), point(&s["max"]));
        let mut touched: Vec<usize> = [a[1], b[1]].iter().filter_map(|y| level_of(*y)).map(|l| view_of[l]).collect();
        touched.dedup();
        (!touched.is_empty() && (b[1] - a[1]) > 0.5).then(|| json!({ "rect": round([a[0], a[2], b[0], b[2]]), "up": s["up"], "views": touched }))
    }).collect();
    json!({
        "views": views,
        "levels": levels.iter().enumerate().map(|(i, (_, floor, cut, boxes))| json!({ "view": view_of[i], "floor": floor, "cut": cut, "boxes": boxes })).collect::<Vec<_>>(),
        "stairs": stairs,
    })
}
