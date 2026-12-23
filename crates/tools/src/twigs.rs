// 葉の茂った材質（materials.json の twig）の表面に枝先を散らし、そこに届く光を求める
use crate::map::Twig as Settings;
use crate::trace::{Glow, Random, Tracer, normal, spread_work};
use std::collections::HashMap;
use std::path::Path;
use varm::math::{Vec3, v3};
use varm::scene::Face;
use varm::twigs::{SIDE, Twig, Twigs};

const PLACES: usize = 10; // 直接の光を調べる、枝先の上の場所の数
const SMOOTH: f32 = 0.8;  // これより近い枝先と、届く光をならす（m）

// 生える所
struct Sprout {
    face: usize,
    root: Vec3,
    normal: Vec3,
    way: Vec3,
    wide: f32,
    kind: u8,
    sway: f32,
    ridge: bool, // 立体の角に生えたものか
}

pub fn bake(tracer: &Tracer, glows: &[Glow], samples: usize, folder: &Path) -> Result<Twigs, String> {
    let level = tracer.level;
    // 絵は、名前ごとに 1 度だけ読む
    let (mut names, mut pictures): (Vec<(&str, usize, usize)>, Vec<u32>) = (Vec::new(), Vec::new());
    for twig in (0..level.used.len()).filter_map(|i| level.settings(i)?.twig.as_ref()) {
        if names.iter().all(|(name, ..)| *name != twig.picture) {
            let picture = read(&folder.join(format!("{}.png", twig.picture)))?;
            names.push((&twig.picture, pictures.len() / (SIDE * SIDE), picture.len() / (SIDE * SIDE)));
            pictures.extend(picture);
        }
    }
    if pictures.len() > 255 * SIDE * SIDE {
        return Err("枝先の絵が多すぎます".into());
    }
    let faces: Vec<usize> = (0..level.parts.len()).filter(|i| level.settings(level.parts[*i].face.texture).is_some_and(|m| m.twig.is_some())).collect();
    let sprouts: Vec<Sprout> = spread_work(&faces, |index| {
        let twig = level.settings(level.parts[*index].face.texture).unwrap().twig.as_ref().unwrap();
        let (_, first, count) = names.iter().find(|(name, ..)| *name == twig.picture).unwrap();
        scatter(tracer, *index, twig, (*first, *count))
    }).into_iter().flatten().collect();
    let lights: Vec<(Vec3, f32)> = spread_work(&sprouts, |sprout| light(tracer, glows, sprout, samples));
    // 調べる向きの数が少なくても、1 つだけ明るい枝先ができないように、まわりの枝先とならす
    let mut rooms: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    let room = |sprout: &Sprout| [sprout.root.x, sprout.root.y, sprout.root.z].map(|v| (v / SMOOTH).floor() as i32);
    sprouts.iter().enumerate().for_each(|(i, sprout)| rooms.entry(room(sprout)).or_default().push(i));
    let numbers: Vec<usize> = (0..sprouts.len()).collect();
    let list: Vec<Twig> = spread_work(&numbers, |&i| {
        let (sprout, [x, y, z]) = (&sprouts[i], room(&sprouts[i]));
        let (mut soft, mut all) = (Vec3::default(), 0.0);
        for k in 0..27 {
            for &j in rooms.get(&[x + k % 3 - 1, y + k / 3 % 3 - 1, z + k / 9 - 1]).into_iter().flatten() {
                let (other, near) = (&sprouts[j], 1.0 - (sprouts[j].root - sprout.root).dot(sprouts[j].root - sprout.root) / (SMOOTH * SMOOTH));
                let weight = near.max(0.0) * other.way.unit().dot(sprout.way.unit()).max(0.0);
                (soft, all) = (soft + lights[j].0 * weight, all + weight);
            }
        }
        // となりの枝先の陰になる分だけ、ばらつかせて暗くする
        let shade = 0.72 + 0.28 * Random::new(i as u64 ^ 0x771a_0000_0000).next();
        Twig { root: sprout.root, way: sprout.way, wide: sprout.wide, kind: sprout.kind, sway: sprout.sway, soft: soft * (shade / all), sunny: lights[i].1 * shade }
    });
    // 遠い所や、面を横から見る所では、まとまりの中の前の方だけを描く。面の順に並んだままにせず、輪郭になる角のものを前に置く
    let mut order: Vec<(u32, usize)> = (0..list.len()).map(|i| ((Random::new(i as u64 ^ 0x7716_0000_0000).next() * if sprouts[i].ridge { 5e8 } else { 1e9 }) as u32, i)).collect();
    order.sort_unstable();
    Ok(Twigs::new(order.into_iter().map(|(_, i)| list[i]).collect(), pictures))
}

// 横に並んだ SIDE 四方の絵を、1 枚ずつ続けたものにする。色は light::encode と同じ 3 乗根に、濃さを掛けたもの
fn read(path: &Path) -> Result<Vec<u32>, String> {
    let fail = |e: String| format!("{}: {e}", path.display());
    let data = std::fs::read(path).map_err(|e| fail(e.to_string()))?;
    let image = image::decode(&data, None).map_err(|e| fail(format!("{e:?}")))?;
    let (wide, tall) = (image.width as usize, image.height as usize);
    if tall != SIDE || wide == 0 || wide % SIDE != 0 {
        return Err(fail(format!("{SIDE} 四方の絵を横に並べたものにします（{wide}x{tall}）")));
    }
    Ok((0..wide / SIDE).flat_map(|kind| (0..SIDE * SIDE).map(move |i| i / SIDE * wide + kind * SIDE + i % SIDE)).map(|at| {
        let texel = image.pixels[at];
        let cover = (texel >> 24) as f32 / 255.0;
        [16, 8, 0].into_iter().fold((cover * 255.0 + 0.5) as u32, |sum, shift| {
            let part = ((texel >> shift & 255) as f32 / 255.0).powf(2.2 / 3.0);
            sum << 8 | ((part * cover * 255.0 + 0.5) as u32).min((cover * 255.0 + 0.5) as u32)
        })
    }).collect())
}

fn scatter(tracer: &Tracer, index: usize, twig: &Settings, (first, count): (usize, usize)) -> Vec<Sprout> {
    let part = &tracer.level.parts[index];
    let face = &part.face;
    let mut rng = Random::new(index as u64 ^ 0x7719_0000_0000);
    let corners: Vec<(f32, f32)> = face.points.iter().map(|p| *p - face.origin).map(|p| (p.dot(face.s), p.dot(face.t))).collect();
    let edges = || corners.iter().zip(corners.iter().cycle().skip(1));
    let kinds = (first, count);
    let mut sprouts = ridges(tracer, index, twig, kinds, &mut rng);
    let turn = edges().map(|(a, b)| a.0 * b.1 - a.1 * b.0).sum::<f32>().signum();
    let most = face.width * face.height * twig.many + rng.next();
    let start = (rng.next(), rng.next());
    sprouts.extend((0..most as usize).filter_map(|i| {
        // 面を囲む長方形に、むらなく散らす
        let spread = |start: f32, step: f64| (start as f64 + (i + 1) as f64 * step).fract() as f32;
        let (x, y) = (spread(start.0, 0.754_877_666) * face.width, spread(start.1, 0.569_840_291) * face.height);
        let place = face.origin + face.s * x + face.t * y;
        let apart = edges().any(|(a, b)| ((b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)) * turn < 0.0);
        let sprout = sow(tracer, index, twig, kinds, place, normal(part, place), &mut rng);
        sprout.filter(|_| !apart)
    }));
    sprouts
}

// 立体の角に沿って並べる。角は輪郭になるので、まっすぐな線が見えないように、2 つの面の間の向きへ生やす
fn ridges(tracer: &Tracer, index: usize, twig: &Settings, kinds: (usize, usize), rng: &mut Random) -> Vec<Sprout> {
    let (parts, part) = (&tracer.level.parts, &tracer.level.parts[index]);
    let (mut sprouts, step) = (Vec::new(), 1.0 / twig.many.sqrt());
    if part.round.is_some() || twig.beside > 0.0 {
        return sprouts;
    }
    // 同じ立体の面は、続けて並んでいる。角は、番号の小さい方の面で 1 度だけ扱う
    let beside: Vec<&Face> = parts[index + 1..].iter().take_while(|other| other.solid == part.solid).filter(|other| other.face.texture == part.face.texture).map(|other| &other.face).collect();
    for (i, &a) in part.face.points.iter().enumerate() {
        let b = part.face.points[(i + 1) % part.face.points.len()];
        let has = |face: &Face, p: Vec3| face.points.iter().any(|q| (*q - p).length() < 1e-3);
        let Some(other) = beside.iter().find(|face| has(face, a) && has(face, b)) else { continue };
        if part.face.normal.dot(other.normal) > 0.95 {
            continue;
        }
        let (length, n) = ((b - a).length(), (part.face.normal + other.normal).unit());
        let count = (length / step + rng.next()) as usize;
        let start = rng.next();
        sprouts.extend((0..count).filter_map(|k| {
            let place = a + (b - a) * ((k as f32 + (start + 0.6 * rng.next()).fract()) / count as f32);
            // 角の線の前に絵の真ん中が来るように、少し浮かせて、根元を下げる
            let sprout = sow(tracer, index, twig, kinds, place, n, rng)?;
            Some(Sprout { root: place + n * (twig.long * 0.2) - sprout.way * 0.45, ridge: true, ..sprout })
        }));
    }
    sprouts
}

// 面の上の点 place に、n の向きへ 1 つ生やす。生えない所なら None
fn sow(tracer: &Tracer, index: usize, twig: &Settings, (first, count): (usize, usize), place: Vec3, n: Vec3, rng: &mut Random) -> Option<Sprout> {
    let [a, b, c, long, wide, flip, kind] = std::array::from_fn(|_| rng.next());
    let (out, up) = (place + n * 0.03, v3(0.0, 1.0, 0.0));
    if !tracer.level.playable(out) || tracer.inside(out) {
        return None;
    }
    if twig.beside > 0.0 && (0..8).all(|k| {
        let turn = (k as f32 + a) * std::f32::consts::TAU / 8.0;
        tracer.gap(place + n * 0.1, v3(turn.cos(), 0.0, turn.sin()), twig.beside * (0.4 + 0.6 * b)).is_none()
    }) {
        return None;
    }
    let stray = v3(a - 0.5, b - 0.5, c - 0.5) * (2.0 * twig.stray);
    let way = (n + up * twig.rise + stray).unit() * (twig.long * (0.75 + 0.5 * long));
    // 先が、ほかの立体に埋まるものは生やさない
    if tracer.inside(place + way * 0.8) {
        return None;
    }
    let wide = twig.wide * (0.8 + 0.4 * wide) * if flip < 0.5 { -1.0 } else { 1.0 };
    Some(Sprout { face: index, root: place - way * 0.12, normal: n, way, wide, kind: (first + (kind * count as f32) as usize % count) as u8, sway: twig.sway, ridge: false })
}

// 枝先に届く、日の光のほかの光と、日の当たる割合
fn light(tracer: &Tracer, glows: &[Glow], sprout: &Sprout, samples: usize) -> (Vec3, f32) {
    let seed = (sprout.root.x * 1e3) as i64 as u64 ^ ((sprout.root.y * 1e3) as i64 as u64) << 20 ^ ((sprout.root.z * 1e3) as i64 as u64) << 40 ^ sprout.face as u64;
    let mut rng = Random::new(seed);
    let up = v3(0.0, 1.0, 0.0);
    let center = sprout.root + sprout.way * 0.62;
    let n = (sprout.normal + sprout.way.unit() + up * 0.4).unit();
    let reach = sprout.way.length() * 0.35;
    let places: Vec<Vec3> = (0..PLACES).map(|_| {
        let p = center + v3(rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5) * (reach * 2.0);
        if tracer.inside(p) { center } else { p }
    }).collect();
    let (mut soft, mut sunny) = (Vec3::default(), 0.0);
    let part = 1.0 / PLACES as f32;
    for light in tracer.lights(center, reach, None) {
        for p in &places {
            let toward = if light == 0 { tracer.level.sun } else { (tracer.level.lamps[light - 1].center - *p).unit() };
            let Some((dir, color, far)) = tracer.shine(light, *p, toward, rng.next(), rng.next()) else { continue };
            if tracer.blocked(*p, dir, far) {
                continue;
            }
            match light {
                0 => sunny += part,
                // 葉はいろいろな向きに付いていて、裏にも光が抜ける
                _ => soft = soft + color * (part * (0.35 + 0.35 * n.dot(dir).max(0.0))),
            }
        }
    }
    // まわりの光。正面ほど多く、裏からも少し届く
    let count = samples * 4;
    let (turn, rise) = (rng.next(), rng.next());
    let (mut around, mut all) = (Vec3::default(), 0.0);
    for k in 0..count {
        let y = 1.0 - (k as f32 + rise) * 2.0 / count as f32;
        let angle = (k as f32 * 0.618_034 + turn).fract() * std::f32::consts::TAU;
        let side = (1.0 - y * y).max(0.0).sqrt();
        let dir = v3(angle.cos() * side, y, angle.sin() * side);
        let weight = 0.3 + 0.7 * n.dot(dir).max(0.0);
        around = around + tracer.seen(glows, center, dir) * weight;
        all += weight;
    }
    tracer.beams(center, None, |dir, color| soft = soft + color * (0.35 + 0.35 * n.dot(dir).max(0.0)));
    (soft + around * (1.0 / all), sunny)
}
