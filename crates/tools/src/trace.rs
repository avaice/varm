// 光を焼く。面の上の点ごとに、太陽・照明・空・照り返しの光を集める
use crate::bvh::{Ray, Tree};
use crate::level::{Level, Part};
use crate::shine::{Coat, Pieces};
use varm::baked::{BLOCK, CELLS, blocks, cells};
use varm::light::{BASIS, SPREAD};
use varm::math::{Vec3, v3};
use varm::scene::{Face, Solid};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const BOUNCES: usize = 5;
const ROUGH: f32 = 0.5; // 照り返しの元になる明るさを求めておく間隔（m）
const ROUGH_RAYS: usize = 96;
const TILE: usize = 32; // 直接の光をまとめて調べる範囲の一辺（点の数）
const STEP: usize = 4; // 照り返しを初めに調べる点の間隔
const OPEN: usize = 48; // 影のない所で、照明 1 つを調べる点の数
// 影のふちを探すために、点ごとに調べる、光の上の場所。四隅まで調べないと、広い光の端だけが見える所を、全部の影と間違える
const PROBES: [(f32, f32); 5] = [(0.01, 0.01), (0.99, 0.99), (0.5, 0.5), (0.99, 0.01), (0.01, 0.99)];
const NEAR: f32 = 0.002;
const LEAFY: f32 = 0.45; // 枝先に覆われた面に、葉の間を抜けて直接届く光の割合
const DIM: f32 = 0.003; // これより暗い照明は数えない
// 進み具合を出すための、焼く時間の割合。直接の光と照り返しが、ここまでに終わる
const SHARP_PART: f32 = 0.28;
const SOFT_PART: f32 = 0.9;

pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random { Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1) }
    pub(crate) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

// 法線から接線の 2 本を作る
fn tangents(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.x.abs() < 0.7 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
    let s = n.cross(a).unit();
    (s, n.cross(s))
}

pub struct Tracer<'a> {
    pub(crate) level: &'a Level,
    pub(crate) coats: Vec<Coat>, // 材質ごとの色
    pub(crate) pieces: Pieces, // 光る材質の面と、飾りの電球
    first: Vec<usize>, // 立体ごとの、最初の面の番号
    tree: Tree,
}

// 線が凸の立体に入る距離と、入る面
fn enter(solid: &Solid, from: Vec3, dir: Vec3, limit: f32) -> Option<(f32, usize)> {
    let (mut enter, mut exit, mut side) = (0.0f32, limit, None);
    for (i, (n, d)) in solid.planes.iter().enumerate() {
        let speed = n.dot(dir);
        let gap = d - n.dot(from);
        if speed.abs() < 1e-9 {
            if gap < 0.0 {
                return None;
            }
        } else if speed < 0.0 {
            if gap / speed > enter {
                (enter, side) = (gap / speed, Some(i));
            }
        } else {
            exit = exit.min(gap / speed);
        }
    }
    side.filter(|_| enter < exit).map(|side| (enter, side))
}

impl<'a> Tracer<'a> {
    pub fn new(level: &'a Level, coats: Vec<Coat>) -> Self {
        let mut first = vec![usize::MAX; level.solids.len()];
        for (i, part) in level.parts.iter().enumerate() {
            first[part.solid] = first[part.solid].min(i);
        }
        Tracer { level, pieces: Pieces::new(level, &coats), coats, first, tree: Tree::new(&level.solids) }
    }

    // 一番近い面までの距離と、その番号
    pub(crate) fn hit(&self, from: Vec3, dir: Vec3) -> Option<(f32, usize)> {
        let mut best = None;
        self.tree.each(&Ray::new(from, dir), 1000.0, |index, limit| {
            let Some((t, side)) = enter(&self.level.solids[index], from, dir, limit) else { return limit };
            best = Some((t, self.first[index] + side));
            t
        });
        best
    }

    // limit より近くにある立体までの距離
    pub(crate) fn gap(&self, from: Vec3, dir: Vec3, limit: f32) -> Option<f32> {
        let mut best = None;
        self.tree.each(&Ray::new(from, dir), limit, |index, limit| {
            enter(&self.level.solids[index], from, dir, limit).map_or(limit, |(t, _)| *best.insert(t))
        });
        best
    }

    // 点 p が立体の中なら、その真上の表面までの高さ
    pub(crate) fn height(&self, p: Vec3) -> Option<f32> {
        let height = std::cell::Cell::new(None);
        self.tree.any(p, |index| {
            let planes = &self.level.solids[index].planes;
            let inside = planes.iter().all(|(n, d)| n.dot(p) < *d);
            if inside {
                height.set(Some(planes.iter().filter(|(n, _)| n.y > 1e-6).fold(f32::MAX, |low, (n, d)| low.min((d - n.dot(p)) / n.y))));
            }
            inside
        });
        height.get()
    }

    pub(crate) fn blocked(&self, from: Vec3, dir: Vec3, limit: f32) -> bool {
        let mut blocked = false;
        self.tree.each(&Ray::new(from, dir), limit, |index, limit| {
            blocked = enter(&self.level.solids[index], from, dir, limit).is_some();
            if blocked { -1.0 } else { limit }
        });
        blocked
    }

    pub(crate) fn inside(&self, p: Vec3) -> bool {
        self.tree.any(p, |index| self.level.solids[index].planes.iter().all(|(n, d)| n.dot(p) < *d))
    }

    // 箱 min〜max の中に、立体に埋まった点があるかもしれないか
    pub(crate) fn crowded(&self, min: Vec3, max: Vec3) -> bool {
        self.tree.touching(min, max, |index| {
            let solid = &self.level.solids[index];
            // どれかの面の外に箱の角が全部あれば、箱の点はどれも中に入らない
            !solid.planes.iter().any(|(n, d)| (0..8).all(|i| n.dot(v3([min.x, max.x][i & 1], [min.y, max.y][i >> 1 & 1], [min.z, max.z][i >> 2])) >= *d))
        })
    }

    // light 番目の光（0 は太陽、あとは照明）の (u, v) の所から点 p に届く方向、強さ、光までの距離。影は見ない
    pub(crate) fn shine(&self, light: usize, p: Vec3, n: Vec3, u: f32, v: f32) -> Option<(Vec3, Vec3, f32)> {
        if light == 0 {
            let (a, b) = tangents(self.level.sun);
            let dir = (self.level.sun + a * ((u - 0.5) * 2.0 * SPREAD) + b * ((v - 0.5) * 2.0 * SPREAD)).unit();
            return (n.dot(dir) > 0.0).then_some((dir, self.level.sunlight, 1000.0));
        }
        let lamp = &self.level.lamps[light - 1];
        let target = lamp.center + lamp.a * (u * 2.0 - 1.0) + lamp.b * (v * 2.0 - 1.0);
        let way = target - p;
        let distance = way.length();
        let dir = way * (1.0 / distance);
        let color = lamp.color * (lamp.spread(-dir) * lamp.area() / (distance * distance).max(0.05) / std::f32::consts::PI * 6.0);
        (color.x.max(color.y).max(color.z) > DIM && n.dot(dir) > 0.0).then_some((dir, color, distance - 0.01))
    }

    // center から radius までの点に届きそうな光の番号。normal は平らな面の向き
    pub(crate) fn lights(&self, center: Vec3, radius: f32, normal: Option<Vec3>) -> Vec<usize> {
        let sun = self.level.sunlight != Vec3::default() && normal.is_none_or(|n| n.dot(self.level.sun) > -SPREAD * 2.0);
        let lamps = self.level.lamps.iter().enumerate().filter(|(_, lamp)| {
            let (way, size) = (lamp.center - center, lamp.a.length() + lamp.b.length());
            let near = (way.length() - radius - size).max(0.0);
            let most = lamp.color.x.max(lamp.color.y).max(lamp.color.z) * lamp.area() / (near * near).max(0.05) / std::f32::consts::PI * 6.0;
            // 照明の前にあるか。筋の細い照明は、筋の近くだけ
            let along = radius + size - way.dot(lamp.aim);
            let aside = (way + lamp.aim * -way.dot(lamp.aim)).length();
            let lit = along > 0.0 && (lamp.beam <= 0.0 || aside < along * lamp.beam.tan() + radius + size);
            most > DIM && lit && normal.is_none_or(|n| n.dot(way) + radius + size > 0.0)
        });
        sun.then_some(0).into_iter().chain(lamps.map(|(i, _)| i + 1)).collect()
    }

    // 点 p に、light 番目の光の (u, v) の所から直接届く光の、方向と強さ
    fn lit(&self, light: usize, p: Vec3, n: Vec3, (u, v): (f32, f32)) -> Option<(Vec3, Vec3)> {
        self.shine(light, p, n, u, v).filter(|(dir, _, far)| !self.blocked(p, *dir, *far)).map(|(dir, color, _)| (dir, color))
    }

    // lights の光のうち、点 p に直接届くもの。out(方向, 強さ)
    fn direct(&self, lights: &[usize], p: Vec3, n: Vec3, rng: &mut Random, mut out: impl FnMut(Vec3, Vec3)) {
        for &light in lights {
            let (a, b) = (rng.next(), rng.next());
            let spot = |i: usize| { let (u, v) = over(i); ((u + a).fract(), (v + b).fract()) };
            let few = PROBES.iter().filter_map(|spot| self.lit(light, p, n, *spot)).count();
            if few == PROBES.len() && light > 0 {
                // 影がなければ、光線を飛ばさずに多く調べて、ざらつきをなくす
                (0..OPEN).filter_map(|i| { let (u, v) = spot(i); self.shine(light, p, n, u, v) }).for_each(|(dir, color, _)| out(dir, color * (1.0 / OPEN as f32)));
            } else if few > 0 {
                let count = 8;
                (0..count).filter_map(|i| self.lit(light, p, n, spot(i))).for_each(|(dir, color)| out(dir, color * (1.0 / count as f32)));
            }
        }
    }

    // 全部の面の明るさを粗く求める。照り返しを 1 回ずつ足していく
    pub fn glow(&self) -> Vec<Glow> {
        let mut glows: Vec<Glow> = self.level.parts.iter().map(|part| {
            let count = |length: f32| ((length / ROUGH).ceil() as usize).clamp(1, 96) + 1;
            let (width, height) = (count(part.face.width), count(part.face.height));
            Glow { width, height, light: vec![Vec3::default(); width * height] }
        }).collect();
        let spots: Vec<(usize, usize)> = glows.iter().enumerate().flat_map(|(i, glow)| (0..glow.light.len()).map(move |at| (i, at))).collect();
        let span = *SPAN.lock().unwrap();
        let part = |from: f32, to: f32| stage(span.0 + (span.1 - span.0) * from, span.0 + (span.1 - span.0) * to);
        part(0.0, 0.1);
        let place = |(index, at): (usize, usize)| {
            let (face, glow) = (&self.level.parts[index].face, &glows[index]);
            let inside = |at: usize, count: usize, length: f32| (at as f32 / (count - 1) as f32 * length).clamp(0.02f32.min(length * 0.3), (length - 0.02).max(length * 0.7));
            face.origin + face.s * inside(at % glow.width, glow.width, face.width) + face.t * inside(at / glow.width, glow.height, face.height) + face.normal * NEAR
        };
        let seed = |(index, at): (usize, usize)| Random::new((index as u64) << 32 ^ at as u64 ^ 0x5A5A_0000_0000);
        let direct = spread_work(&spots, |spot| {
            let (p, n) = (place(*spot), self.level.parts[spot.0].face.normal);
            if self.inside(p) {
                return None;
            }
            let mut sum = Vec3::default();
            self.direct(&self.lights(p, 0.0, Some(n)), p, n, &mut seed(*spot), |dir, color| sum = sum + color * n.dot(dir));
            self.beams(p, Some(n), |dir, color| sum = sum + color * n.dot(dir));
            Some(sum)
        });
        let places: Vec<Option<(Vec3, Vec3)>> = spots.iter().zip(&direct).map(|(spot, light)| light.map(|_| (place(*spot), self.level.parts[spot.0].face.normal))).collect();
        let order: Vec<usize> = (0..spots.len()).collect();
        // 光線は毎回同じなので、当たる所を先に求めておく
        part(0.1, 0.3);
        let hits: Vec<Vec<(f32, u32)>> = spread_work(&order, |i| {
            let Some((p, n)) = places[*i] else { return Vec::new() };
            let mut hits = Vec::with_capacity(ROUGH_RAYS);
            rays(ROUGH_RAYS, &mut seed(spots[*i]), |u, v| hits.push(self.hit(p, cosine(n, u, v)).map_or((0.0, u32::MAX), |(t, index)| (t, index as u32))));
            hits
        });
        for round in 0..BOUNCES {
            part(0.3 + 0.7 * round as f32 / BOUNCES as f32, 0.3 + 0.7 * (round + 1) as f32 / BOUNCES as f32);
            let next = spread_work(&order, |i| {
                let (Some(light), Some((p, n)), false) = (direct[*i], places[*i], round == 0) else { return direct[*i] };
                let mut rng = seed(spots[*i]);
                let mut sum = Vec3::default();
                let mut hits = hits[*i].iter();
                rays(ROUGH_RAYS, &mut rng, |u, v| {
                    let dir = cosine(n, u, v);
                    let &(t, index) = hits.next().unwrap();
                    sum = sum + self.light(&glows, p, dir, (index != u32::MAX).then_some((t, index as usize)));
                });
                Some(light + sum * (1.0 / ROUGH_RAYS as f32))
            });
            let mut next = next.into_iter();
            for glow in &mut glows {
                glow.fill(next.by_ref().take(glow.light.len()).collect());
            }
        }
        glows
    }

    // p から dir の方に見える明るさ
    pub(crate) fn seen(&self, glows: &[Glow], p: Vec3, dir: Vec3) -> Vec3 {
        self.light(glows, p, dir, self.hit(p, dir))
    }

    // p から dir の方の、hit の所の明るさ。光る材質が自分で出す光は、beams が別に集める
    pub(crate) fn light(&self, glows: &[Glow], p: Vec3, dir: Vec3, hit: Option<(f32, usize)>) -> Vec3 {
        let Some((t, index)) = hit else { return self.level.sky.color(dir, v3(0.0, -1.0, 0.0)) };
        let face = &self.level.parts[index].face;
        let at = p + dir * t - face.origin;
        self.coats[face.texture].mean * glows[index].at(at.dot(face.s) / face.width, at.dot(face.t) / face.height)
    }

    // 面の上の点。少し内側に寄せる
    pub(crate) fn place(&self, face: &Face, x: f32, y: f32) -> Vec3 {
        let inside = |at: f32, length: f32| (at / CELLS as f32).clamp(0.01f32.min(length * 0.3), (length - 0.01).max(length * 0.7));
        face.origin + face.s * inside(x, face.width) + face.t * inside(y, face.height) + face.normal * NEAR
    }

    // 点での法線と、光を分けて持つ 3 方向
    fn frame(&self, index: usize, p: Vec3) -> (Vec3, [Vec3; 3]) {
        let part = &self.level.parts[index];
        let n = normal(part, p);
        let t = (part.face.t - n * n.dot(part.face.t)).unit();
        let frame = [t.cross(n), t, n];
        (n, BASIS.map(|b| frame[0] * b.x + frame[1] * b.y + frame[2] * b.z))
    }

    // 面の点 (x, y) の場所と、そのまわりに立体に埋まった所があるか。人のいる側から見えない点は None
    fn dot(&self, face: &Face, cover: &Cover, x: usize, y: usize) -> Option<(Vec3, bool)> {
        let p = self.place(face, x as f32, y as f32);
        if !self.level.playable(p) || !cover.near(x, y, 2.0) {
            return None;
        }
        let corners = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(dx, dy)| self.place(face, x as f32 + dx, y as f32 + dy));
        let (min, max) = corners.iter().fold((p, p), |(a, b), c| (v3(a.x.min(c.x), a.y.min(c.y), a.z.min(c.z)), v3(b.x.max(c.x), b.y.max(c.y), b.z.max(c.z))));
        let crowded = self.crowded(min, max);
        (!crowded || !self.inside(p)).then_some((p, crowded))
    }

    // 面ごとの、人のいる側に出ている点が 1 つでもあるか。なければ、その面は捨てる
    pub fn open(&self) -> Vec<bool> {
        spread_work(&(0..self.level.parts.len()).collect::<Vec<_>>(), |index| {
            let face = &self.level.parts[*index].face;
            let cover = Cover::new(face);
            (0..=cells(face.height)).any(|y| (0..=cells(face.width)).any(|x| self.dot(face, &cover, x, y).is_some()))
        })
    }

    // 面 index（点は size の並び）の、(left, top) から TILE 四方の点に直接届く光を、行の順に返す。見えない点は None
    fn sharp(&self, index: usize, size: (usize, usize), (left, top): (usize, usize), samples: usize) -> Vec<Option<Light>> {
        let part = &self.level.parts[index];
        let face = &part.face;
        // 影のふちを見つけるため、まわりの 1 点ずつも調べる
        let (from, to) = ((left.saturating_sub(1), top.saturating_sub(1)), ((left + TILE + 1).min(size.0), (top + TILE + 1).min(size.1)));
        let [a, b] = [from, (to.0 - 1, to.1 - 1)].map(|(x, y)| self.place(face, x as f32, y as f32));
        let lights = self.lights((a + b) * 0.5, (b - a).length() * 0.5 + 0.2, part.round.is_none().then_some(face.normal));
        let list = || (from.1..to.1).flat_map(|y| (from.0..to.0).map(move |x| (x, y)));
        let cover = Cover::new(face);
        // 点の場所と、そのまわりに立体に埋まった所があるか
        let dots: Vec<Option<(Vec3, bool)>> = list().map(|(x, y)| self.dot(face, &cover, x, y)).collect();
        // 点のまわりの、隣の点との間の半分までを、まんべんなく count か所調べるときの、i 番目の場所
        let near = |(x, y): (usize, usize), (p, crowded): (Vec3, bool), i: usize, count: usize| {
            let (dx, dy) = ((i as f32 + 0.5) / count as f32 - 0.5, (i as f32 * 0.618_034 + 0.25).fract() - 0.5);
            let q = self.place(face, x as f32 + dx, y as f32 + dy);
            if crowded && self.inside(q) { p } else { q }
        };
        // 点ごと、光ごとの、届いた光線の数。見えない点は GONE
        const GONE: u8 = u8::MAX;
        let seen: Vec<u8> = list().zip(&dots).flat_map(|(at, dot)| {
            let probe = dot.map(|dot| (self.frame(index, dot.0).0, core::array::from_fn::<_, { PROBES.len() }, _>(|i| near(at, dot, i, PROBES.len()))));
            lights.iter().map(move |light| probe.map_or(GONE, |(n, places)| places.iter().zip(PROBES).filter(|(place, spot)| self.lit(*light, **place, n, *spot).is_some()).count() as u8))
        }).collect();
        let (wide, count) = (to.0 - from.0, (samples * 3 / 4).max(16));
        let leafy = self.level.settings(face.texture).and_then(|own| own.twig.as_ref()).is_some_and(|twig| twig.beside == 0.0);
        let share = if leafy { LEAFY } else { 1.0 };
        list().zip(&dots).enumerate().filter(|(_, ((x, y), _))| (left..left + TILE).contains(x) && (top..top + TILE).contains(y)).map(|(spot, (at, dot))| {
            let dot = (*dot)?;
            let (n, axes) = self.frame(index, dot.0);
            let mut sum = Sum::default();
            for (k, light) in lights.iter().enumerate() {
                let own = seen[spot * lights.len() + k];
                // まわりの点も含めて、全部届くか、全部届かないなら、影のふちではない
                let edge = own as usize % PROBES.len() != 0 || (at.1.max(from.1 + 1) - 1..(at.1 + 2).min(to.1)).any(|y| (at.0.max(from.0 + 1) - 1..(at.0 + 2).min(to.0)).any(|x| {
                    let other = seen[((y - from.1) * wide + x - from.0) * lights.len() + k];
                    other != own && other != GONE
                }));
                if edge {
                    (0..count).filter_map(|i| self.lit(*light, near(at, dot, i, count), n, over(i))).for_each(|(dir, color)| sum.add(n, &axes, dir, color * (share / count as f32)));
                } else if own > 0 {
                    // 影がなければ、光線を飛ばさずに多く調べて、ざらつきをなくす
                    (0..OPEN).filter_map(|i| { let (u, v) = over(i); self.shine(*light, dot.0, n, u, v) }).for_each(|(dir, color, _)| sum.add(n, &axes, dir, color * (share / OPEN as f32)));
                }
            }
            Some(sum.settle())
        }).collect()
    }

    // 点 (x, y) に届く照り返し
    fn soft(&self, glows: &[Glow], index: usize, x: usize, y: usize, count: usize) -> Light {
        let face = &self.level.parts[index].face;
        let p = self.place(face, x as f32, y as f32);
        let (n, axes) = self.frame(index, p);
        let mut sum = Sum::default();
        rays(count, &mut seed(index, x, y), |u, v| {
            let dir = cosine(n, u, v);
            if face.normal.dot(dir) > 0.0 {
                sum.add(n, &axes, dir, self.seen(glows, p, dir) * (1.0 / n.dot(dir).max(0.08) / count as f32));
            }
        });
        self.beams(p, Some(n), |dir, color| sum.add(n, &axes, dir, color));
        sum.settle()
    }

    // 全部の面を焼く。glows は、glow で求めた粗い明るさ。
    // shown は、面ごとの、光のまとまりが見えることがあるか。見えない所は、粗い明るさをそのまま使う。空なら、その面は焼かない
    pub fn bake(&self, glows: &[Glow], samples: usize, shown: &[Vec<bool>]) -> Vec<Option<Grid>> {
        let span = *SPAN.lock().unwrap();
        let part = |from: f32, to: f32| stage(span.0 + (span.1 - span.0) * from, span.0 + (span.1 - span.0) * to);
        part(0.0, SHARP_PART);
        let mut faces: Vec<Work> = self.level.parts.iter().map(|part| Work::new(cells(part.face.width) + 1, cells(part.face.height) + 1)).collect();
        // 直接の光は、細い影を逃さないよう全部の点で調べる
        let tiles: Vec<(usize, usize, usize)> = faces.iter().enumerate().flat_map(|(i, work)| (0..work.height).step_by(TILE).flat_map(move |y| (0..work.width).step_by(TILE).map(move |x| (i, x, y)))).filter(|(i, x, y)| wanted(&self.level.parts[*i].face, &shown[*i], *x, *y)).collect();
        let done = spread_work(&tiles, |&(index, x, y)| self.sharp(index, (faces[index].width, faces[index].height), (x, y), samples));
        for ((index, x, y), lights) in tiles.iter().zip(done) {
            let work = &mut faces[*index];
            let wide = TILE.min(work.width - x);
            lights.chunks(wide).enumerate().for_each(|(row, lights)| work.sharp[(y + row) * work.width + x..][..wide].copy_from_slice(lights));
        }
        // 照り返しは、粗い点から始めて、違いの大きい所だけ間を埋める
        let count = samples * 4;
        let mut spots: Vec<(usize, usize)> = faces.iter().enumerate().flat_map(|(i, work)| work.start().into_iter().map(move |at| (i, at))).collect();
        // 間を埋める回数は前もって分からないので、残りの半分ずつ進める
        let mut from = SHARP_PART;
        loop {
            let to = from + (SOFT_PART - from) * 0.5;
            part(from, to);
            from = to;
            let done = spread_work(&spots, |(index, at)| self.soft(glows, *index, at % faces[*index].width, at / faces[*index].width, count));
            for ((index, at), light) in spots.iter().zip(done) {
                faces[*index].soft[*at] = Some(light);
            }
            if faces.iter().all(|work| work.done()) {
                break;
            }
            let loose = 0.10 + 0.6 / (count as f32).sqrt();
            spots = faces.iter_mut().enumerate().flat_map(|(i, work)| work.refine(loose).into_iter().map(move |at| (i, at))).collect();
        }
        part(SOFT_PART, 1.0);
        let faces: Vec<(usize, Mutex<Option<Work>>)> = faces.into_iter().map(|work| Mutex::new(Some(work))).enumerate().collect();
        spread_work(&faces, |(index, work)| {
            let (work, face, shown) = (work.lock().unwrap().take().unwrap(), &self.level.parts[*index].face, &shown[*index]);
            (!shown.is_empty()).then(|| work.finish(&glows[*index], |x, y| wanted(face, shown, x, y)))
        })
    }
}

type Light = [Vec3; 3];

// (x, y) の点を含む TILE 四方のどこかが、見えるまとまりに入るか
pub(crate) fn wanted(face: &Face, shown: &[bool], x: usize, y: usize) -> bool {
    const { assert!(TILE == BLOCK) };
    if shown.is_empty() {
        return false;
    }
    // まとまりの境目の点は、両側のまとまりが使う
    let (wide, tall) = blocks(face);
    let near = |at: usize, count: usize| [(at / BLOCK).min(count - 1), (at / BLOCK).saturating_sub(1).min(count - 1)];
    near(y, tall).into_iter().any(|y| near(x, wide).into_iter().any(|x| shown[y * wide + x]))
}

fn seed(index: usize, x: usize, y: usize) -> Random {
    Random::new((index as u64) << 32 ^ (y as u64) << 16 ^ x as u64)
}

// 光の上を、何番目までで止めてもまんべんなく選ぶ場所（0〜1）。どの点でも同じ場所を使うと、となりの点との違いがざらつかない
fn over(i: usize) -> (f32, f32) {
    ((0.5 + i as f32 * 0.754_877_7).fract(), (0.5 + i as f32 * 0.569_840_3).fract())
}

// まんべんなく散らばった count 個の (0〜1, 0〜1)。点ごとに全体をずらす
fn rays(count: usize, rng: &mut Random, mut out: impl FnMut(f32, f32)) {
    let (a, b) = (rng.next(), rng.next());
    for i in 0..count {
        let turn = (i as f64 * 0.618_033_988_749_895).fract() as f32;
        out((a + turn).fract(), (i as f32 + b) / count as f32);
    }
}

// list の 1 つずつに work をして、同じ順に並べる。手の空いたコアに少しずつ渡す
// 焼く全体のうち、これから進める範囲（0〜1）。決めてあれば、spread_work が進み具合を標準エラーに書く
static SPAN: Mutex<(f32, f32)> = Mutex::new((0.0, 0.0));
static SHOWN: AtomicU32 = AtomicU32::new(u32::MAX);

pub fn stage(from: f32, to: f32) {
    *SPAN.lock().unwrap() = (from, to);
    report(0.0);
}

// 今の範囲を part（0〜1）まで進めた
fn report(part: f32) {
    let (from, to) = *SPAN.lock().unwrap();
    if to <= from {
        return;
    }
    let percent = ((from + (to - from) * part.min(1.0)) * 100.0) as u32;
    if SHOWN.swap(percent, Ordering::Relaxed) != percent {
        eprint!("\rBaking lighting... {percent}%");
    }
}

pub(crate) fn spread_work<T: Sync, R: Send>(list: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    const CHUNK: usize = 16;
    let (next, results) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let done = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            scope.spawn(|| loop {
                let from = next.fetch_add(CHUNK, Ordering::Relaxed);
                if from >= list.len() {
                    break;
                }
                let part: Vec<R> = list[from..(from + CHUNK).min(list.len())].iter().map(&work).collect();
                let count = part.len();
                results.lock().unwrap().push((from, part));
                report((done.fetch_add(count, Ordering::Relaxed) + count) as f32 / list.len() as f32);
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(from, _)| *from);
    results.into_iter().flat_map(|(_, done)| done).collect()
}

// 面 1 つの、粗い明るさ
pub struct Glow {
    width: usize,
    height: usize,
    light: Vec<Vec3>,
}

impl Glow {
    // 立体に埋まった点は、まわりの明るさで埋める
    fn fill(&mut self, light: Vec<Option<Vec3>>) {
        let mut valid: Vec<bool> = light.iter().map(Option::is_some).collect();
        let mut light: Vec<Light> = light.into_iter().map(|v| [v.unwrap_or_default(); 3]).collect();
        if valid.contains(&true) {
            spread(&mut light, &mut valid, self.width, self.height);
        }
        self.light = light.into_iter().map(|v| v[0]).collect();
    }

    fn at(&self, u: f32, v: f32) -> Vec3 {
        let part = |v: f32, count: usize| {
            let v = v.clamp(0.0, 1.0) * (count - 1) as f32;
            let first = (v as usize).min(count - 2);
            (first, v - first as f32)
        };
        let ((x, fx), (y, fy)) = (part(u, self.width), part(v, self.height));
        let row = |y: usize| self.light[y * self.width + x] * (1.0 - fx) + self.light[y * self.width + x + 1] * fx;
        row(y) * (1.0 - fy) + row(y + 1) * fy
    }
}

// 3 方向に分けて足した光
#[derive(Default)]
struct Sum {
    light: Light,
    flat: Vec3,
}

impl Sum {
    fn add(&mut self, n: Vec3, axes: &[Vec3; 3], dir: Vec3, color: Vec3) {
        self.flat = self.flat + color * n.dot(dir).max(0.0);
        for (into, axis) in self.light.iter_mut().zip(axes) {
            *into = *into + color * axis.dot(dir).max(0.0);
        }
    }

    // 凹凸のない面での明るさが正しくなるよう、3 方向の大きさを合わせる
    fn settle(self) -> Light {
        let mean = (self.light[0] + self.light[1] + self.light[2]) * (1.0 / 3.0);
        let ratio = |flat: f32, mean: f32| if mean > 1e-6 { flat / mean } else { 0.0 };
        let scale = v3(ratio(self.flat.x, mean.x), ratio(self.flat.y, mean.y), ratio(self.flat.z, mean.z));
        self.light.map(|l| l * scale)
    }
}

// 焼いている途中の面
struct Work {
    width: usize,
    height: usize,
    sharp: Vec<Option<Light>>, // 直接の光。見えない点は None
    soft: Vec<Option<Light>>,  // 照り返し
    xs: Vec<usize>, // 照り返しを調べた列と行
    ys: Vec<usize>,
}

impl Work {
    fn new(width: usize, height: usize) -> Work {
        let places = |size: usize| (0..size - 1).step_by(STEP).chain([size - 1]).collect();
        Work { width, height, sharp: vec![None; width * height], soft: vec![None; width * height], xs: places(width), ys: places(height) }
    }

    fn start(&self) -> Vec<usize> {
        self.ys.iter().flat_map(|y| self.xs.iter().map(move |x| y * self.width + x)).filter(|at| self.sharp[*at].is_some()).collect()
    }

    fn done(&self) -> bool {
        self.xs.len() == self.width && self.ys.len() == self.height
    }

    // 点の間を半分にする。まわりが似ていればならし、違っていれば、調べる点として返す
    fn refine(&mut self, loose: f32) -> Vec<usize> {
        let sum = |light: Light| light.iter().fold(0.0, |sum, v| sum + v.x + v.y + v.z);
        let mut rough = vec![false; self.width * self.height];
        for ys in self.ys.windows(2) {
            for xs in self.xs.windows(2) {
                let corners = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| self.soft[ys[y] * self.width + xs[x]].map(sum));
                let (low, high) = corners.iter().flatten().fold((f32::MAX, 0.0f32), |(low, high), v| (low.min(*v), high.max(*v)));
                if corners.contains(&None) && high > 0.0 || high > 0.0 && high - low > loose * high.max(0.05) {
                    (ys[0]..=ys[1]).for_each(|y| rough[y * self.width + xs[0]..=y * self.width + xs[1]].fill(true));
                }
            }
        }
        let halve = |old: &[usize]| -> Vec<(usize, usize, usize)> {
            let mut new: Vec<(usize, usize, usize)> = old.windows(2).flat_map(|v| {
                let middle = (v[0] + v[1]) / 2;
                [Some((v[0], v[0], v[0])), (middle != v[0]).then_some((middle, v[0], v[1]))].into_iter().flatten()
            }).collect();
            new.extend(old.last().map(|v| (*v, *v, *v)));
            new
        };
        let (xs, ys) = (halve(&self.xs), halve(&self.ys));
        let (mut wanted, mut smooth) = (Vec::new(), Vec::new());
        for (y, y0, y1) in &ys {
            for (x, x0, x1) in &xs {
                let at = y * self.width + x;
                if self.sharp[at].is_none() || self.soft[at].is_some() {
                    continue;
                }
                let part = |v: usize, a: usize, b: usize| if a == b { 0.0 } else { (v - a) as f32 / (b - a) as f32 };
                let (fx, fy) = (part(*x, *x0, *x1), part(*y, *y0, *y1));
                let corners = [(x0, y0, (1.0 - fx) * (1.0 - fy)), (x1, y0, fx * (1.0 - fy)), (x0, y1, (1.0 - fx) * fy), (x1, y1, fx * fy)];
                let known: Option<Vec<(Light, f32)>> = corners.iter().filter(|(.., weight)| *weight > 0.0).map(|(x, y, weight)| Some((self.soft[*y * self.width + *x]?, *weight))).collect();
                match known.filter(|_| !rough[at]) {
                    Some(known) => smooth.push((at, known.iter().fold(Light::default(), |sum, (light, weight)| std::array::from_fn(|i| sum[i] + light[i] * *weight)))),
                    None => wanted.push(at),
                }
            }
        }
        smooth.into_iter().for_each(|(at, light)| self.soft[at] = Some(light));
        (self.xs, self.ys) = (xs.iter().map(|v| v.0).collect(), ys.iter().map(|v| v.0).collect());
        wanted
    }

    // wanted でない点は焼いていないので、粗い明るさを使う
    fn finish(self, glow: &Glow, wanted: impl Fn(usize, usize) -> bool) -> Grid {
        let Work { width, height, sharp, soft, .. } = self;
        let mut valid: Vec<bool> = sharp.iter().map(Option::is_some).collect();
        let soft = blur(&soft.into_iter().map(Option::unwrap_or_default).collect::<Vec<_>>(), &valid, width, height);
        let mut light: Vec<Light> = soft.iter().zip(&sharp).map(|(a, b)| std::array::from_fn(|i| a[i] + b.unwrap_or_default()[i])).collect();
        for y in (0..height).step_by(TILE) {
            for x in (0..width).step_by(TILE).filter(|x| !wanted(*x, y)) {
                for y in y..(y + TILE).min(height) {
                    for x in x..(x + TILE).min(width) {
                        light[y * width + x] = [glow.at(x as f32 / (width - 1) as f32, y as f32 / (height - 1) as f32); 3];
                        valid[y * width + x] = true;
                    }
                }
            }
        }
        if valid.contains(&true) {
            spread(&mut light, &mut valid, width, height);
        }
        Grid { width, height, light }
    }
}

// 面の形。光の点は、面を囲む長方形に並ぶので、斜めの面や三角の面では、面の外の点を見分ける
pub(crate) struct Cover(Vec<(f32, f32, f32)>); // 辺ごとの、内側への向き（横と縦）と、辺の位置。長さは点の間隔を 1 とする。長方形の面なら空

impl Cover {
    pub fn new(face: &Face) -> Cover {
        let points: Vec<(f32, f32)> = face.points.iter().map(|p| *p - face.origin).map(|p| (p.dot(face.s) * CELLS as f32, p.dot(face.t) * CELLS as f32)).collect();
        let edges = || points.iter().zip(points.iter().cycle().skip(1));
        let area = edges().map(|(a, b)| a.0 * b.1 - a.1 * b.0).sum::<f32>() * 0.5;
        if area.abs() > face.width * face.height * (CELLS * CELLS) as f32 * 0.99 {
            return Cover(Vec::new());
        }
        Cover(edges().filter_map(|(a, b)| {
            let (x, y) = (b.0 - a.0, b.1 - a.1);
            let long = x.hypot(y) * area.signum();
            (long.abs() > 1e-4).then(|| (-y / long, x / long, (x * a.1 - y * a.0) / long))
        }).collect())
    }

    // 点 (x, y) が、面の中か、面から margin 以内にあるか
    pub fn near(&self, x: usize, y: usize, margin: f32) -> bool {
        self.0.iter().all(|(across, down, at)| across * x as f32 + down * y as f32 - at > -margin)
    }
}

// 面 1 つの光。点は baked::CELLS の間隔で並ぶ
pub struct Grid {
    pub width: usize,
    pub height: usize,
    pub light: Vec<[Vec3; 3]>,
}

// 丸い柱は、面ではなく軸からの向きを使う
pub(crate) fn normal(part: &Part, p: Vec3) -> Vec3 {
    part.round.map_or(part.face.normal, |round| {
        let out = p - round.center;
        (out - round.axis * round.axis.dot(out)).unit()
    })
}

// u, v（0〜1）から、面の正面ほど多い向きを作る
fn cosine(n: Vec3, u: f32, v: f32) -> Vec3 {
    let (a, b) = tangents(n);
    let (angle, side) = (u * std::f32::consts::TAU, v.sqrt());
    a * (angle.cos() * side) + b * (angle.sin() * side) + n * (1.0 - v).max(0.0).sqrt()
}

// 照り返しのざらつきを、隣の点となじませて消す
fn blur(light: &[[Vec3; 3]], valid: &[bool], w: usize, h: usize) -> Vec<[Vec3; 3]> {
    let pass = |light: &[[Vec3; 3]], stride: usize, position: &dyn Fn(usize) -> usize, length: usize| -> Vec<[Vec3; 3]> {
        (0..light.len()).map(|i| {
            if !valid[i] {
                return light[i];
            }
            let (mut sum, mut total) = (light[i], 1.0);
            for sign in [-1isize, 1] {
                for step in 1..=3usize {
                    let at = position(i) as isize + sign * step as isize;
                    if at < 0 || at >= length as isize {
                        break;
                    }
                    let j = (i as isize + sign * (step * stride) as isize) as usize;
                    if !valid[j] {
                        break;
                    }
                    let weight = [0.0, 0.8, 0.45, 0.18][step];
                    (0..3).for_each(|k| sum[k] = sum[k] + light[j][k] * weight);
                    total += weight;
                }
            }
            sum.map(|v| v * (1.0 / total))
        }).collect()
    };
    let light = pass(light, 1, &|i| i % w, w);
    pass(&light, w, &|i| i / w, h)
}

// ほかの立体に埋まった点は、見える点の明るさで埋める。薄い壁の両側で明るさが違えば、暗い方にする（明るい方が混ざると、
// 暗い側の床の、壁との境目が光って見える）
fn spread(light: &mut [[Vec3; 3]], valid: &mut [bool], w: usize, h: usize) {
    while valid.iter().any(|v| !v) {
        let before = valid.to_vec();
        for i in (0..w * h).filter(|i| !before[*i]) {
            let (x, y) = (i % w, i / w);
            let near: Vec<usize> = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)]
                .into_iter().flatten().filter(|j| before[*j]).collect();
            if near.is_empty() {
                continue;
            }
            let bright = |j: usize| light[j].iter().fold(0.0, |sum, v| sum + v.x + v.y + v.z);
            let limit = near.iter().map(|j| bright(*j)).fold(f32::MAX, f32::min) * 1.5 + 1e-4;
            let near: Vec<usize> = near.into_iter().filter(|j| bright(*j) <= limit).collect();
            let mut sum = [Vec3::default(); 3];
            near.iter().for_each(|j| (0..3).for_each(|k| sum[k] = sum[k] + light[*j][k]));
            light[i] = sum.map(|v| v * (1.0 / near.len() as f32));
            valid[i] = true;
        }
    }
}
