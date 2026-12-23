// タイトルで流すオープニング。Ruins での 60 秒の場面を、曲に合わせてその場で描き、繰り返す
// データは varm-tools の opening が作る: 台本（24 コマ/秒）、足す形、曲
//   台本の 1 コマ: カメラ 7（x y z yaw pitch roll zoom）、時刻、色へ寄せる割合、色 3、爆弾の高さ（-1 以下で出さない）、
//   火花 3（経過、x z）、スコープ、煙の数と煙ごとに 10（x y z 半径 濃さ 経過 色 3 周りの光の割合）、
//   投げ物の数と投げ物ごとに 3（x y z。y が 50 を超えるものは弾で、高さは y - 100）、人物ごとに 18
use crate::body::{Body, Pose};
use crate::cast::{self, Appearance, CAST, FACES};
use crate::effects::Effects;
use crate::game::Art;
use crate::math::{Camera, Vec3, v3};
use crate::model::{Bone, Corner, Glow, LEVELS, Mesh, Models, Part};
use crate::player::Player;
use crate::post::{Grade, Look, Post};
use crate::render::{Draw, Renderer};
use crate::scene::Scene;
use crate::sound::RATE;
use crate::work::Workers;
use alloc::rc::Rc;
use alloc::vec::Vec;

pub const MAGIC: u32 = u32::from_le_bytes(*b"KOP1");
pub const MAP: &str = "ruins";
// 足す形の並び。小銃の代わりに持つスナイパー、続いて CAST の順に、両手を床へ下ろした上半身
pub const SNIPER: usize = 0;
pub const PARTS: usize = 1 + CAST.len();

const FPS: f32 = 24.0;
const HEAD: usize = 17; // 煙の数の位置
const ACTOR: usize = 18;
const PLANTED: f32 = 18.73; // 設置が終わる
const BLAST: f32 = 58.73;
const SPOT: Vec3 = v3(90., 4.827, -33.);
const SCOPED: usize = 7; // スナイパーを持つ人物の番号
// 人物の番号（0〜4 が攻め、5〜9 が守り）ごとの、CAST の見た目。攻めの主役は Shiori、守りの主役は Nana
const LOOKS: [usize; 10] = [3, 1, 2, 0, 4, 2, 1, 0, 3, 4];
pub const LOOK: Look = Look { bloom: 0.125, grain: 0.7, target: 0.172, corner: 0.0 };
const FILLS: usize = 12; // 描き始めに、面の絵が揃うのを待って描く回数の上限

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(head)
    }

    fn word(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?) as usize)
    }
}

pub struct Opening {
    frames: Vec<Vec<f32>>,
    cuts: Vec<bool>, // i 番目のコマと次のコマの間で、場面が切り替わる
    parts: Models,
    pub music: Rc<[i16]>,
}

impl Opening {
    pub fn read(data: &[u8]) -> Option<Opening> {
        let mut data = Cursor(data);
        if data.word()? != MAGIC as usize {
            return None;
        }
        let count = data.word()?;
        let mut frames = Vec::with_capacity(count);
        for _ in 0..count {
            let len = u16::from_le_bytes(data.bytes(2)?.try_into().ok()?) as usize;
            let frame: Vec<f32> = data.bytes(len * 4)?.chunks_exact(4).map(|v| f32::from_le_bytes([v[0], v[1], v[2], v[3]])).collect();
            if frame.len() < HEAD + 2 {
                return None;
            }
            frames.push(frame);
        }
        let len = data.word()?;
        let parts = Models::parts(data.bytes(len)?, PARTS)?;
        let len = data.word()?;
        let music: Vec<i16> = data.bytes(len * 4)?.chunks_exact(2).map(|v| i16::from_le_bytes([v[0], v[1]])).collect();
        if frames.is_empty() {
            return None;
        }
        let cuts = cuts(&frames);
        Some(Opening { frames, cuts, parts, music: music.into() })
    }

    // 1 周の秒数
    pub fn length(&self) -> f32 {
        self.frames.len() as f32 / FPS
    }

    // 曲を played 組まで渡し、そのうち latency 秒分がまだ鳴っていないときの、場面の時刻
    pub fn time(&self, played: usize, latency: f32) -> f32 {
        wrap(played as f32 / RATE as f32 - latency, self.length())
    }

    // 時刻 t のコマ。前後のコマを混ぜる。場面の切り替わりでは混ぜない
    fn at(&self, t: f32) -> Vec<f32> {
        let count = self.frames.len();
        let place = wrap(t * FPS, count as f32);
        let i = (place as usize).min(count - 1);
        let k = place - i as f32;
        let (a, b) = (&self.frames[i], &self.frames[(i + 1) % count]);
        if self.cuts[i] || k <= 0.0 {
            return a.clone();
        }
        let mut out = a.clone();
        let mix = |x: f32, y: f32| x + (y - x) * k;
        let turn = |x: f32, y: f32| x + (wrap(y - x + 540.0, 360.0) - 180.0) * k;
        for j in 0..HEAD {
            out[j] = match j {
                3 => turn(a[j], b[j]),
                12 if a[j] <= -1.0 || b[j] <= -1.0 => a[j],
                13..=15 if a[13] <= 0.0 || b[13] <= 0.0 => a[j],
                _ => mix(a[j], b[j]),
            };
        }
        // 煙と投げ物は、数が同じときだけ混ぜる
        let (mut i, mut j) = (HEAD, HEAD);
        for size in [10, 3] {
            let (n, m) = (a[i] as usize, b[j] as usize);
            if n == m {
                for x in 1..=n * size {
                    out[i + x] = mix(a[i + x], b[j + x]);
                }
            }
            i += 1 + n * size;
            j += 1 + m * size;
        }
        let others: Vec<&[f32]> = b[j..].chunks_exact(ACTOR).collect();
        for actor in out[i..].chunks_exact_mut(ACTOR) {
            let Some(next) = others.iter().find(|next| next[0] == actor[0]) else { continue };
            // 場面の間に人物だけ移したときは混ぜない
            let far = (0..3).map(|x| (next[1 + x] - actor[1 + x]) * (next[1 + x] - actor[1 + x])).sum::<f32>();
            if far > 1.0 {
                continue;
            }
            let from: [f32; ACTOR] = core::array::from_fn(|x| actor[x]);
            for x in 1..ACTOR {
                actor[x] = match x {
                    4 => turn(from[x], next[x]),
                    15 => if k < 0.5 { from[x] } else { next[x] },
                    _ => mix(from[x], next[x]),
                };
            }
        }
        out
    }
}

// v を 0 以上 m 未満へ
fn wrap(v: f32, m: f32) -> f32 {
    let r = v % m;
    if r < 0.0 { r + m } else { r }
}

// 場面の切り替わりを、カメラの飛びで見つける。前後のコマの動きより、ずっと大きく動いたところ
fn cuts(frames: &[Vec<f32>]) -> Vec<bool> {
    let count = frames.len();
    let step = |i: usize| {
        let (a, b) = (&frames[i % count], &frames[(i + 1) % count]);
        let moved = libm::sqrtf((0..3).map(|x| (b[x] - a[x]) * (b[x] - a[x])).sum::<f32>());
        let turned = (wrap(b[3] - a[3] + 540.0, 360.0) - 180.0).abs() + (b[4] - a[4]).abs() + (b[5] - a[5]).abs() * 0.5;
        let zoomed = libm::logf(b[6] / a[6].max(0.01)).abs();
        (moved, turned, zoomed)
    };
    let steps: Vec<(f32, f32, f32)> = (0..count).map(step).collect();
    (0..count).map(|i| {
        let (moved, turned, zoomed) = steps[i];
        let (before, after) = (steps[(i + count - 1) % count], steps[(i + 1) % count]);
        let near = |pick: fn(&(f32, f32, f32)) -> f32| pick(&before).max(pick(&after));
        i == count - 1
            || moved > 0.4 && moved > near(|s| s.0) * 4.0
            || turned > 12.0 && turned > near(|s| s.1) * 4.0
            || zoomed > 0.25 && zoomed > near(|s| s.2) * 4.0
    }).collect()
}

// 爆弾のランプ。設置からだんだん速く点滅し、爆発でつきっぱなし
fn bulb(t: f32) -> f32 {
    let left = BLAST - t;
    if left <= 0.0 {
        1.0
    } else if t >= PLANTED {
        let freq = 0.15 + left * 0.85 / 40.0;
        libm::powf(0.5 + 0.5 * libm::cosf((libm::logf(freq) - libm::logf(0.15)) * 295.68), 5.0).max(if t < PLANTED + 0.33 { 1.0 } else { 0.0 })
    } else {
        0.0
    }
}

// 頂点ごとに混ぜた形。つながりは同じ
fn blend(from: &Mesh, to: &Mesh, k: f32) -> Mesh {
    let corners = (0..from.count()).map(|i| (from.corner(i), to.corner(i))).map(|(a, b)| Corner {
        at: a.at + (b.at - a.at) * k,
        normal: (a.normal + (b.normal - a.normal) * k).unit(),
        stuff: b.stuff,
        shade: a.shade + (b.shade - a.shade) * k,
        uv: b.uv,
    }).collect();
    match &to.atlas {
        Some(atlas) => Mesh::painted(corners, to.faces.clone(), atlas.clone()),
        None => Mesh::new(corners, to.faces.clone()),
    }
}

// 描く道具。タイトルにいる間だけ持つ
pub struct Show {
    renderer: Renderer,
    post: Post,
    fresh: bool,
}

impl Show {
    pub fn new(scene: &Scene, width: usize, height: usize, limit: usize) -> Show {
        let mut post = Post::new();
        post.look = LOOK;
        Show { renderer: Renderer::new(scene, width, height, limit), post, fresh: true }
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        if (width, height) != (self.renderer.width, self.renderer.height) {
            self.renderer.resize(width, height);
            self.fresh = true;
        }
    }

    pub fn quality(&mut self, filter: bool, sharp: bool, glow: bool) {
        (self.renderer.filter, self.renderer.sharp, self.post.glow) = (filter, sharp, glow);
    }

    // 時刻 t の場面を描き、仕上げて out（size の大きさ、1 行 stride 画素）に書く
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, opening: &Opening, scene: &Scene, art: &Art, t: f32, seconds: f32, out: &mut [u32], stride: usize, size: (usize, usize), workers: &impl Workers) {
        let Show { renderer, post, fresh } = self;
        let fresh = core::mem::take(fresh);
        let mut paint = |renderer: &mut Renderer| {
            post.grade = Some(Self::render(renderer, opening, scene, art, t, fresh, workers));
            post.develop(renderer, seconds, workers);
        };
        if size == (renderer.width, renderer.height) && renderer.fits(out, stride) {
            renderer.on(out, stride, paint);
        } else {
            paint(renderer);
            post.enlarge(renderer, out, stride, size, workers);
        }
    }

    pub fn render(r: &mut impl Draw, opening: &Opening, scene: &Scene, art: &Art, t: f32, fresh: bool, workers: &impl Workers) -> Grade {
        let a = opening.at(t);
        let mut c = Camera::new(v3(a[0], a[1], a[2]), a[3].to_radians(), a[4].to_radians());
        let (s, k) = (libm::sinf(a[5].to_radians()), libm::cosf(a[5].to_radians()));
        (c.right, c.up) = (c.right * k + c.up * s, c.up * k - c.right * s);
        r.begin(scene, &c, a[6], workers);
        for _ in 0..if fresh { FILLS } else { 0 } {
            if r.settled() {
                break;
            }
            r.begin(scene, &c, a[6], workers);
        }

        let t = a[7];
        let spot = SPOT + v3(0., a[12], 0.);
        let shown = a[12] > -1.;
        let bulb = if shown { bulb(t) } else { 0. };
        let mut at = HEAD;
        let count = a[at] as usize;
        let smokes: Vec<&[f32]> = a[at + 1..at + 1 + count * 10].chunks_exact(10).collect();
        at += 1 + count * 10;
        let count = a[at] as usize;
        let grenades: Vec<&[f32]> = a[at + 1..at + 1 + count * 3].chunks_exact(3).collect();
        at += 1 + count * 3;

        let models = &art.models;
        let mut lights = Vec::new();
        let mut flashes: f32 = 0.;
        for m in a[at..].chunks_exact(ACTOR) {
            let id = m[0] as usize;
            let place = v3(m[1], m[2], m[3]);
            let player = Player::new(place, m[4].to_radians());
            let mut body = Body::new(scene, &player);
            if m[7] > 0. {
                body.die(scene, -Camera::new(place, m[4].to_radians(), 0.).forward);
            }
            let blue = if place.x > 32. { v3(0.10, 0.15, 0.23) } else { v3(0.21, 0.12, 0.075) };
            let local = scene.light_at(place + v3(0., 1., 0.));
            // 爆弾のランプは顔の色を変えない程度に。撃ったときの光は橙
            let warm = v3(1., 0.36, 0.14) * (bulb * 0.16 / libm::powf(0.4 + (spot - place).length(), 2.0)) + v3(1., 0.42, 0.12) * (m[8] * 0.55);
            let glow = Glow { soft: blue * 0.56 + local * 0.245 + warm, hard: v3(0.225, 0.176, 0.142) + local * 0.245 + warm, dir: v3(-0.42, 0.78, -0.47) };
            body.stage(m[5], m[6].to_radians(), (m[9], m[10]), m[7], glow);
            let pose = Pose { glance: m[11].to_radians(), tilt: m[12].to_radians(), kneel: m[13], twist: m[14].to_radians(), sway: m[16], reach: m[17] };
            let look = LOOKS[id % LOOKS.len()];
            let who = CAST[look];
            let reached = &opening.parts.0[SNIPER + 1 + look];
            let stock = &models.0[who.start() + cast::UPPER];
            // 伸ばしている途中は、伸ばす前と伸ばした形を混ぜる
            // Blender で作ったキャラは、手を伸ばした形がないので、そのままの上半身
            let fits = (0..LEVELS).all(|l| stock[l].count() == reached[l].count());
            let blended: Option<Part> = (fits && pose.reach > 0. && pose.reach < 1.)
                .then(|| core::array::from_fn(|l| blend(&stock[l], &reached[l], pose.reach)));
            let upper = if pose.reach <= 0. || !fits { None } else { Some(blended.as_ref().unwrap_or(reached)) };
            let extra = (id == SCOPED).then_some(&opening.parts.0[SNIPER]);
            let expression = FACES[(m[15] as usize).min(FACES.len() - 1)];
            body.draw_posed(r, &c, models, Appearance { who, side: id / CAST.len(), expression }, Some((pose, upper, extra)));
            if m[8] > 0. {
                lights.push((body.muzzle_posed(pose, extra.is_some()), m[8]));
                flashes = flashes.max(m[8]);
            }
        }
        let b = Bone::new(spot, 0.6, 0.);
        if shown {
            let glow = Glow { soft: v3(0.21, 0.24, 0.33), hard: v3(0.54, 0.4, 0.32), dir: v3(-0.42, 0.78, -0.47) };
            r.mesh(&c, &models.0[cast::BOMB][0], &b, &cast::colors(CAST[0], 0), &glow);
        }
        r.meshes(&c, workers);
        let lamp = b.place(v3(0.125, 0.175, 0.078));
        if bulb > 0. {
            r.disc(&c, lamp, 0.28, v3(5., 0.08, 0.015), bulb * 0.74, true);
            r.disc(&c, lamp, 0.075, v3(6., 1.2, 0.1), bulb, true);
        }
        for g in &grenades {
            if g[1] > 50. {
                // 弾。光る点
                let p = v3(g[0], g[1] - 100., g[2]);
                r.disc(&c, p, 0.016, v3(5., 3.2, 1.2), 0.8, true);
                r.disc(&c, p, 0.006, v3(8., 7., 5.), 1.0, true);
            } else {
                r.disc(&c, v3(g[0], g[1], g[2]), 0.06, v3(0.05, 0.06, 0.05), 1.0, false);
            }
        }
        for (p, l) in &lights {
            r.disc(&c, *p, 0.46, v3(5., 1.7, 0.3), l * 0.78, true);
            r.disc(&c, *p, 0.135, v3(7., 5., 2.), *l, true);
        }
        // 火花と爆発は、毎回始めから同じように動かす
        let mut fx = Effects::new(727);
        if a[13] > 0. {
            for _ in 0..3 {
                fx.burst(v3(a[14], 4.95, a[15]), v3(0., 1., 0.), v3(4., 1.6, 0.2), 20);
            }
            fx.step(a[13]);
            fx.draw(r, &c);
        }
        if t >= BLAST && shown {
            fx.explode(spot + v3(0., 0.34, 0.));
            fx.step(t - BLAST);
            fx.draw(r, &c);
        }
        // 煙は遠い順に重ねる。ランプと撃った光が中から照らす
        let mut order = smokes;
        let far = |m: &[f32]| (v3(m[0], m[1], m[2]) - c.eye).length();
        order.sort_by(|p, q| far(q).total_cmp(&far(p)));
        for m in order {
            let p = v3(m[0], m[1], m[2]);
            let mut color = scene.light_at(p) * m[9] + v3(m[6], m[7], m[8]);
            color = color + v3(1., 0.1, 0.03) * (bulb * 0.9 / libm::powf(0.6 + (lamp - p).length(), 2.0));
            for (q, l) in &lights {
                color = color + v3(1., 0.5, 0.16) * (l * 1.6 / libm::powf(0.8 + (*q - p).length(), 2.0));
            }
            r.smoke(&c, p, m[3], color, m[4], m[5], workers);
        }
        Grade { flash: flashes, mix: a[8], color: [a[9], a[10], a[11]], scope: a[16] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(x: f32, yaw: f32) -> Vec<f32> {
        let mut frame = alloc::vec![0.0; HEAD + 2];
        (frame[0], frame[3], frame[6]) = (x, yaw, 1.0);
        frame
    }

    // 一定の速さで動く間は混ぜ、急に飛んだところは混ぜない
    #[test]
    fn jumps_are_cuts() {
        let mut frames: Vec<Vec<f32>> = (0..20).map(|i| frame(i as f32 * 0.1, 0.0)).collect();
        for (i, f) in frames.iter_mut().enumerate().skip(10) {
            *f = frame(50.0 + i as f32 * 0.1, 0.0);
        }
        let cuts = cuts(&frames);
        assert_eq!(cuts.iter().enumerate().filter(|(_, c)| **c).map(|(i, _)| i).collect::<Vec<_>>(), [9, 19]);
    }

    #[test]
    fn yaw_turns_the_short_way() {
        let opening = Opening { frames: alloc::vec![frame(0.0, 170.0), frame(0.0, -170.0), frame(0.0, -150.0)], cuts: alloc::vec![false, false, true], parts: Models(Vec::new()), music: Rc::from([0i16; 2]) };
        let yaw = opening.at(0.5 / FPS)[3];
        assert!((yaw - 180.0).abs() < 0.01, "{yaw}");
    }
}
