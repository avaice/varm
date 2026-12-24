// 胴のまわりを、筒のように開いた絵。元の立った姿では腕が体に付いていたので、腕を構えると、その跡に模様のない所が残る。
// 開いた絵の上で、まわりの服の模様を使ってそこを埋め、形の上の点から引けるようにする。埋め方は、人物ごとに cast/<名前>.py の MEND で指示する
use super::mend::Sheet;
use super::parallel::parallel;
use std::f32::consts::TAU;
use std::path::Path;
use varm::math::{Vec3, v3};

const FINE: f32 = 1500.0; // 高さ 1m の画素の数
const LOW: f32 = 0.70;
const HIGH: f32 = 1.46;
const THICK: f32 = 0.16; // 軸からこの距離の所で、縦と横の細かさがそろう
const OUTER: f32 = 0.34; // 軸からこの距離までを見る
const RIM: usize = 6; // 元データの縁には、触れていた物の色が染みているので、これだけ広く埋める（画素）
const REACH: usize = 40; // 埋める小片を探す、上下の広さ（画素）
const SPREAD: f32 = 30.0; // 同じ小片ばかり使わないようにする強さ
const RING: (f32, f32) = (45.0, 80.0); // 埋めた所のまわりで、元データの色をそのまま使う幅と、使わなくなる所（画素）。今の形の模様は、広くにじんでいる

// 軸へ向かう線が当たった、一番外の面
#[derive(Clone, Copy)]
pub struct View {
    pub far: f32, // 軸からの距離（m）
    pub color: Option<[f32; 3]>, // 元データの色。近くに元データがなければ None
    pub open: f32, // まわりの空き具合
    pub known: bool, // 元データがすぐ近くにあったか
}

// 開いた絵から引いた 1 点
#[derive(Clone, Copy)]
pub struct Shade {
    pub color: [f32; 3],
    pub open: f32,
    pub part: f32, // この色を使う割合
    pub made: f32, // そのうち、元データになくて作った割合
}

pub struct Roll {
    axis: f32,
    wide: usize,
    tall: usize,
    far: Vec<f32>,
    first: Vec<[f32; 3]>, // 埋める前の色
    colors: Vec<[f32; 3]>,
    open: Vec<f32>,
    part: Vec<f32>,
    made: Vec<bool>,
}

struct Hint {
    kind: String,
    value: f32, // flip は裏返す中心、move はずらす量（画素）
    rise: isize,
    seam: usize, // 写した所とまわりの境目を、埋め直す幅
    area: Vec<bool>,
}

// 多角形の中の画素
fn inside(points: &[[f32; 2]], wide: usize, tall: usize) -> Vec<bool> {
    let mut out = vec![false; wide * tall];
    for y in 0..tall {
        let at = y as f32 + 0.5;
        let mut cuts: Vec<f32> = (0..points.len()).filter_map(|i| {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            ((a[1] <= at) != (b[1] <= at)).then(|| a[0] + (at - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
        }).collect();
        cuts.sort_unstable_by(f32::total_cmp);
        for pair in cuts.chunks_exact(2) {
            let (from, to) = ((pair[0] - 0.5).ceil().max(0.0) as usize, ((pair[1] - 0.5).ceil().max(0.0) as usize).min(wide));
            (from..to).for_each(|x| out[y * wide + x] = true);
        }
    }
    out
}

// しるしのある画素から、いちばん近い所までの距離
fn distance(mask: &[bool], wide: usize, tall: usize) -> Vec<f32> {
    // 行ごとの横の距離を先に求めて、縦にはそれとの組み合わせを調べる
    let rows: Vec<f32> = (0..tall).flat_map(|y| {
        let mut row = vec![1e6f32; wide];
        let mut last = 1e6;
        for x in 0..wide {
            last = if mask[y * wide + x] { 0.0 } else { last + 1.0 };
            row[x] = last;
        }
        last = 1e6;
        for x in (0..wide).rev() {
            last = if mask[y * wide + x] { 0.0 } else { last + 1.0 };
            row[x] = row[x].min(last);
        }
        row
    }).collect();
    let reach = RING.1.ceil() as usize + 1;
    parallel(tall, |y| (0..wide).map(|x| {
        (y.saturating_sub(reach)..(y + reach + 1).min(tall)).map(|other| {
            let (dx, dy) = (rows[other * wide + x], other.abs_diff(y) as f32);
            dx * dx + dy * dy
        }).fold(f32::MAX, f32::min).sqrt()
    }).collect::<Vec<_>>()).concat()
}

fn spread(mask: &[bool], reach: usize, wide: usize, tall: usize) -> Vec<bool> {
    distance(mask, wide, tall).into_iter().map(|far| far <= reach as f32).collect()
}

fn shrink(mask: &[bool], reach: usize, wide: usize, tall: usize) -> Vec<bool> {
    let not: Vec<bool> = mask.iter().map(|m| !m).collect();
    distance(&not, wide, tall).into_iter().map(|far| far > reach as f32).collect()
}

// 知っている画素の値を、知らない所へなだらかに広げる。粗い絵を作って、そこから戻す
fn smooth(values: &[f32], known: &[bool], wide: usize, tall: usize) -> Vec<f32> {
    if wide < 4 || tall < 4 {
        let (sum, all) = values.iter().zip(known).filter(|(_, k)| **k).fold((0.0, 0.0f32), |(s, a), (v, _)| (s + v, a + 1.0));
        return vec![if all > 0.0 { sum / all } else { 1.0 }; wide * tall];
    }
    let (w, h) = (wide.div_ceil(2), tall.div_ceil(2));
    let (small, some): (Vec<f32>, Vec<bool>) = (0..w * h).map(|i| {
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| (i % w * 2 + x, i / w * 2 + y));
        let (sum, all) = four.into_iter().filter(|(x, y)| *x < wide && *y < tall && known[y * wide + x]).fold((0.0, 0.0f32), |(s, a), (x, y)| (s + values[y * wide + x], a + 1.0));
        (sum / all.max(1.0), all > 0.0)
    }).unzip();
    let small = smooth(&small, &some, w, h);
    (0..wide * tall).map(|i| if known[i] { values[i] } else {
        let (x, y) = ((i % wide) as f32 * 0.5 - 0.25, (i / wide) as f32 * 0.5 - 0.25);
        let (x, y) = (x.clamp(0.0, w as f32 - 1.0), y.clamp(0.0, h as f32 - 1.0));
        let (a, b) = (x as usize, y as usize);
        let (s, t) = (x - a as f32, y - b as f32);
        let at = |x: usize, y: usize| small[y.min(h - 1) * w + x.min(w - 1)];
        (at(a, b) * (1.0 - s) + at(a + 1, b) * s) * (1.0 - t) + (at(a, b + 1) * (1.0 - s) + at(a + 1, b + 1) * s) * t
    }).collect()
}

// 1 行の指示の、種類と、3 つの数と、多角形の（角度、高さ）の並び
type Line<'a> = (&'a str, [f32; 3], Vec<[f32; 2]>);

// 指示を読む。1 行目が軸の z（m）で、あとは 1 行に 1 つ、種類、値、高さのずれ、境目の幅、多角形の並び
fn lines(hints: &str) -> (f32, Vec<Line<'_>>) {
    let mut lines = hints.lines().filter(|line| !line.trim().is_empty());
    let axis = lines.next().and_then(|line| line.trim().parse().ok()).expect("mend の 1 行目に軸がありません");
    (axis, lines.map(|line| {
        let mut words = line.split_whitespace();
        let kind = words.next().unwrap_or("");
        let numbers: Vec<f32> = words.map(|w| w.parse().unwrap_or_else(|_| panic!("mend の数が読めません: {line}"))).collect();
        (kind, [numbers[0], numbers[1], numbers[2]], numbers[3..].chunks_exact(2).map(|p| [p[0], p[1]]).collect())
    }).collect())
}

// 軸の z と、その種類の指示の多角形
pub fn areas(hints: &str, kind: &str) -> (f32, Vec<Vec<[f32; 2]>>) {
    let (axis, lines) = lines(hints);
    (axis, lines.into_iter().filter(|line| line.0 == kind).map(|line| line.2).collect())
}

// 切れ込みをふさぐ指示の、ふくらませる量（m）と多角形
pub fn notches(hints: &str) -> Vec<(f32, Vec<[f32; 2]>)> {
    lines(hints).1.into_iter().filter(|line| line.0 == "notch").map(|line| (line.1[0], line.2)).collect()
}

impl Roll {
    // hints は detail.py が書いた指示。see は、点から向きへ進む線が最初に当たる面を調べる
    pub fn new(hints: &str, see: impl Fn(Vec3, Vec3, f32) -> Option<View> + Sync) -> Roll {
        let (axis, lines) = lines(hints);
        let (wide, tall) = ((TAU * THICK * FINE) as usize, ((HIGH - LOW) * FINE) as usize);
        let turn = wide as f32 / 360.0;
        let hints: Vec<Hint> = lines.into_iter().map(|(kind, [value, rise, seam], points)| {
            let points: Vec<[f32; 2]> = points.into_iter().map(|p| [(p[0] + 180.0) * turn, (HIGH - p[1]) * FINE]).collect();
            let value = if kind == "flip" { (value + 180.0) * turn } else { value * turn };
            Hint { kind: kind.to_string(), value, rise: (-rise * FINE).round() as isize, seam: seam as usize, area: inside(&points, wide, tall) }
        }).collect();
        let views: Vec<Option<View>> = parallel(tall, |y| (0..wide).map(|x| {
            let (sin, cos) = (((x as f32 + 0.5) / wide as f32 - 0.5) * TAU).sin_cos();
            let out = v3(sin, 0.0, cos);
            see(v3(0.0, HIGH - (y as f32 + 0.5) / FINE, axis) + out * OUTER, out * -1.0, OUTER)
        }).collect::<Vec<_>>()).concat();
        let area = |kind: &str| -> Vec<bool> {
            let mut out = vec![false; wide * tall];
            hints.iter().filter(|h| h.kind == kind).for_each(|h| out.iter_mut().zip(&h.area).for_each(|(o, a)| *o |= a));
            out
        };
        let count = wide * tall;
        let there: Vec<bool> = views.iter().map(Option::is_some).collect();
        let lost: Vec<bool> = views.iter().map(|v| v.as_ref().is_some_and(|v| !v.known)).collect();
        // 細い筋は、ひだの陰などで、元データとの距離が少し離れただけの所
        let lost = spread(&shrink(&lost, 2, wide, tall), 2, wide, tall);
        let lost: Vec<bool> = lost.into_iter().zip(&views).map(|(lost, v)| lost || v.is_some_and(|v| v.color.is_none())).collect();
        let lost = spread(&lost, RIM, wide, tall);
        let (find, all, show, shun) = (area("find"), area("fill"), area("show"), area("avoid"));
        let mut hole: Vec<bool> = (0..count).map(|i| there[i] && (all[i] || find[i] && lost[i]) && !show[i]).collect();
        let whole = hole.clone();
        let mut avoid: Vec<bool> = (0..count).map(|i| (shun[i] || lost[i]) && !hole[i]).collect();
        let first: Vec<[f32; 3]> = views.iter().map(|v| v.and_then(|v| v.color).unwrap_or([0.0; 3])).collect();
        let mut colors = first.clone();
        for hint in hints.iter().filter(|h| h.kind == "flip" || h.kind == "move") {
            let from = |i: usize| -> Option<usize> {
                let (x, y) = ((i % wide) as f32, (i / wide) as isize + hint.rise);
                let x = (if hint.kind == "flip" { 2.0 * hint.value - x } else { x + hint.value }).round();
                let spot = (y >= 0 && y < tall as isize && x >= 0.0 && x < wide as f32).then(|| y as usize * wide + x as usize)?;
                (there[spot] && !whole[spot] && views[spot].as_ref().is_some_and(|v| v.known)).then_some(spot)
            };
            let made: Vec<Option<usize>> = (0..count).map(|i| if hint.area[i] && hole[i] { from(i) } else { None }).collect();
            made.iter().enumerate().for_each(|(i, spot)| if let Some(spot) = spot { colors[i] = first[*spot] });
            let around: Vec<bool> = (0..count).map(|i| there[i] && made[i].is_none()).collect();
            let near = if hint.seam > 0 { spread(&around, hint.seam, wide, tall) } else { vec![false; count] };
            for i in (0..count).filter(|i| made[*i].is_some() && !near[*i]) {
                hole[i] = false;
                avoid[i] = shun[i];
            }
        }
        let mut sheet = Sheet { wide, tall, colors, inside: there.clone(), hole, avoid };
        sheet.fill(REACH, SPREAD);
        let far = distance(&(0..count).map(|i| whole[i] || show[i]).collect::<Vec<_>>(), wide, tall);
        let part = (0..count).map(|i| {
            let known = whole[i] || show[i] || there[i] && !lost[i];
            if known { ((RING.1 - far[i]) / (RING.1 - RING.0)).clamp(0.0, 1.0) } else { 0.0 }
        }).collect();
        let bright: Vec<bool> = (0..count).map(|i| there[i] && !lost[i] && !whole[i]).collect();
        let open = smooth(&views.iter().map(|v| v.as_ref().map_or(1.0, |v| v.open)).collect::<Vec<_>>(), &bright, wide, tall);
        Roll { axis, wide, tall, far: views.iter().map(|v| v.as_ref().map_or(0.0, |v| v.far)).collect(), first, colors: sheet.colors, open, part, made: whole }
    }

    // 体の座標の点の色。開いた絵に写っている一番外の面でなければ None。
    // 埋めた所では、少し奥のひだや重なりの面も、元データの模様が頼れないので、同じ色にする
    pub fn at(&self, p: Vec3) -> Option<Shade> {
        const NEAR: f32 = 0.004;
        const DEEP: f32 = 0.06;
        let (x, y) = ((p.x.atan2(p.z - self.axis) / TAU + 0.5) * self.wide as f32 - 0.5, (HIGH - p.y) * FINE - 0.5);
        if y < 1.0 || y >= self.tall as f32 - 2.0 || x < 1.0 || x >= self.wide as f32 - 2.0 {
            return None;
        }
        let (a, b, far) = (x as usize, y as usize, p.x.hypot(p.z - self.axis));
        let (s, t) = (x - a as f32, y - b as f32);
        let mut out = Shade { color: [0.0; 3], open: 0.0, part: 0.0, made: 0.0 };
        let mut sum = 0.0;
        for (i, w) in [(0, (1.0 - s) * (1.0 - t)), (1, s * (1.0 - t)), (self.wide, (1.0 - s) * t), (self.wide + 1, s * t)] {
            let i = b * self.wide + a + i;
            if (self.far[i] - far).abs() < (if self.made[i] { DEEP } else { NEAR }) && self.part[i] > 0.0 {
                (0..3).for_each(|k| out.color[k] += self.colors[i][k] * w);
                out.open += self.open[i] * w;
                out.part += self.part[i] * w;
                out.made += self.made[i] as u8 as f32 * w;
                sum += w;
            }
        }
        (sum > 0.01).then(|| Shade { color: out.color.map(|v| v / sum), open: out.open / sum, part: out.part, made: out.made / sum })
    }

    // 埋める前（埋める所は緑）と後の絵。指示を直すときに見るために書く。後の絵は、使わない所を暗くする
    pub fn save(&self, path: &Path) {
        let before = self.first.iter().zip(&self.made).map(|(c, made)| if *made { [0.0, 255.0, 0.0] } else { *c });
        let after = self.colors.iter().zip(&self.part).map(|(c, part)| c.map(|v| v * (0.35 + 0.65 * part)));
        let bytes: Vec<u8> = before.chain(after).flat_map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8)).collect();
        jpeg_encoder::Encoder::new_file(path, 92).and_then(|encoder| encoder.encode(&bytes, self.wide as u16, (self.tall * 2) as u16, jpeg_encoder::ColorType::Rgb)).expect("絵を書けません");
    }
}
