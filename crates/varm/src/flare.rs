// 撃った瞬間の火や爆発で、まわりが明るくなる。マップの面を塗った後、人物や煙を描く前に、画素の色を
// （焼いた光 + 明かりの光）÷ 焼いた光 の倍にする。面の色と、焦げ跡や凹凸はそのまま残る。
// 倍率は、CELL 画素四方の升の四隅で面ごとに求めて、間をなめらかにつなぐ
use crate::baked::{CELLS, cells, mean};
use crate::lanes::{Job, Lanes, Plain};
use crate::light::cbrt;
use crate::math::{Camera, Vec3, small, v3};
use crate::model::Bone;
use crate::post::CELL;
use crate::render::Renderer;
use crate::scene::Scene;
use crate::sight::{FOG, Linear, Sight};
use crate::work::Workers;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

pub const LAMPS: usize = 16; // 1 枚の絵で点く明かりの上限
pub const REST: f32 = 0.18; // まわりで跳ね返って、面の向きや陰に関わらず届く分
pub const WRAP: f32 = 0.35; // 同じ物の、人物での値。肌や布は、光を散らして裏へも通す
pub const FAINT: f32 = 0.03; // 離れるほど弱まって、本当ならこの強さになる所で、ちょうど 0 にする
pub const DIM: f32 = 0.004; // 焼いた光がこれより弱い所は、画素の色から面の色を求められない
const ONE: f32 = 4096.0; // 倍率 1。色は 3 乗根で表しているので、倍率も 3 乗根にする
const MOST: f32 = 500.0; // 倍率の上限。16 ビットに収める
const WAYS: usize = 4; // 1 つの升の中で、倍率を覚えておく面の数

// 絵の 1 枚の間だけ点く明かり
#[derive(Clone)]
pub struct Lamp {
    pub at: Vec3,
    pub power: Vec3, // 1 m 離れた所での光の強さ
    pub size: f32,   // 光る物の半径の見当（m）。すぐそばの面が、明るくなりすぎないようにする
    pub dark: Option<Arc<Dark>>, // あれば、物の裏には届かない
}

impl Lamp {
    // 光が届く距離の 2 乗
    pub fn limit(&self) -> f32 {
        self.power.x.max(self.power.y).max(self.power.z) * (1.0 / FAINT)
    }

    // at に届く光。向きは考えない
    fn arriving(&self, at: Vec3) -> Vec3 {
        let gap = self.at - at;
        let far = gap.dot(gap);
        let fade = (1.0 - far / self.limit().max(1e-6)).max(0.0);
        if fade == 0.0 {
            return Vec3::default();
        }
        let open = self.dark.as_ref().map_or(1.0, |dark| WRAP + (1.0 - WRAP) * dark.seen(at, gap.unit()));
        self.power * (fade * fade * open / (far + self.size * self.size))
    }

    // 光の届く所が映る、升の範囲（左、右、上、下）。half は視野の半分の tan、count は升の数（端数も）
    fn cells(&self, camera: &Camera, half: (f32, f32), count: (f32, f32)) -> Option<[usize; 4]> {
        let gap = self.at - camera.eye;
        let (limit, z) = (self.limit(), gap.dot(camera.forward));
        if z < 0.0 && z * z > limit {
            return None;
        }
        let range = |a: f32, half: f32, count: f32| {
            // 球に触れる線の傾き。球が目の横まで来ていれば、全体
            let open = z * z - limit;
            let (low, high) = if z > 0.0 && open > 1e-3 {
                let wide = libm::sqrtf(limit * (a * a + open).max(0.0));
                ((a * z - wide) / open, (a * z + wide) / open)
            } else {
                (-half, half)
            };
            let place = |v: f32| ((v / half).clamp(-1.0, 1.0) + 1.0) * 0.5 * count;
            (place(low) as usize, libm::ceilf(place(high)) as usize)
        };
        let ((left, right), (top, bottom)) = (range(gap.dot(camera.right), half.0, count.0), range(-gap.dot(camera.up), half.1, count.1));
        (left < right && top < bottom).then_some([left, right, top, bottom])
    }
}

// 1 点から見た、まわりの物までの距離。全部の向きを、正方形の絵に開いて並べる
pub struct Dark {
    at: Vec3,
    far: Vec<f32>,
    done: usize, // 調べ終えた数
}

pub const ROUND: usize = 48; // その絵の一辺
pub const BEYOND: f32 = 60.0; // これより遠くは調べない（m）

impl Dark {
    pub fn new(at: Vec3) -> Dark {
        Dark { at, far: vec![BEYOND; ROUND * ROUND], done: 0 }
    }

    pub fn at(&self) -> Vec3 {
        self.at
    }

    pub fn far(&self) -> &[f32] {
        &self.far
    }

    // まだ調べていない向きを、count 個まで調べる
    pub fn look(&mut self, scene: &Scene, count: usize) {
        let end = self.done.saturating_add(count).min(ROUND * ROUND);
        for i in self.done..end {
            let part = |i: usize| (i as f32 + 0.5) * 2.0 / ROUND as f32 - 1.0;
            let (x, z) = (part(i % ROUND), part(i / ROUND));
            // 八面体を、上の頂点を真ん中にして開いた形。四隅が真下
            let y = 1.0 - libm::fabsf(x) - libm::fabsf(z);
            let fold = |v: f32, other: f32| if y < 0.0 { libm::copysignf(1.0 - libm::fabsf(other), v) } else { v };
            let way = v3(fold(x, z), y, fold(z, x)).unit();
            self.far[i] = scene.trace(self.at, way, BEYOND).map_or(BEYOND, |hit| hit.far);
        }
        self.done = end;
    }

    // 向きが normal の面の上の点 p に、光が届く割合
    pub fn seen(&self, p: Vec3, normal: Vec3) -> f32 {
        let all = |v: Vec3| [v.x, v.y, v.z].map(<Plain as Lanes>::allf);
        Plain::getf(self.open::<Plain>(all(p), all(normal)))[0]
    }

    // 4 つの点をまとめて調べる
    #[inline(always)]
    fn open<L: Lanes>(&self, p: [L::V; 3], normal: [L::V; 3]) -> L::V {
        let far = &self.far[..ROUND * ROUND];
        let all = L::allf;
        let (zero, one, sign) = (L::zero(), all(1.0), L::all32(i32::MIN));
        let dot = |v: [L::V; 3]| L::addf(L::addf(L::mulf(v[0], v[0]), L::mulf(v[1], v[1])), L::mulf(v[2], v[2]));
        let gap = [L::subf(p[0], all(self.at.x)), L::subf(p[1], all(self.at.y)), L::subf(p[2], all(self.at.z))];
        // 絵の 1 点は 5 度ほどもあるので、面から離れた所を調べないと、床が自分の陰に入ってしまう
        let lift = L::addf(all(0.04), L::mulf(L::sqrtf(dot(gap)), all(0.08)));
        let gap = [L::addf(gap[0], L::mulf(lift, normal[0])), L::addf(gap[1], L::mulf(lift, normal[1])), L::addf(gap[2], L::mulf(lift, normal[2]))];
        let own = L::sqrtf(dot(gap));
        let size = |v: L::V| L::without(v, sign);
        let flat = L::over(L::maxf(L::addf(L::addf(size(gap[0]), size(gap[1])), size(gap[2])), all(1e-6)));
        let (x, z, under) = (L::mulf(gap[0], flat), L::mulf(gap[2], flat), L::moref(zero, gap[1]));
        let fold = |v: L::V, other: L::V| L::pick(under, L::or(L::subf(one, size(other)), L::and(v, sign)), v);
        let place = |v: L::V| {
            let v = L::subf(L::mulf(L::addf(v, one), all(ROUND as f32 * 0.5)), all(0.5));
            let v = L::minf(L::maxf(v, zero), all(ROUND as f32 - 1.01));
            let whole = L::whole(v);
            (L::get32(whole), L::subf(v, L::small(whole)))
        };
        let ((xs, u), (ys, v)) = (place(fold(x, z)), place(fold(z, x)));
        let scale = L::over(L::addf(all(0.1), L::mulf(own, all(0.03))));
        let near = |dx: usize, dy: usize| {
            let far = L::setf([0, 1, 2, 3].map(|i| far[(ys[i] as usize + dy).min(ROUND - 1) * ROUND + (xs[i] as usize + dx).min(ROUND - 1)]));
            L::minf(L::maxf(L::addf(L::mulf(L::subf(far, own), scale), one), zero), one)
        };
        let blend = |a: L::V, b: L::V, part: L::V| L::addf(a, L::mulf(L::subf(b, a), part));
        blend(blend(near(0, 0), near(1, 0), u), blend(near(0, 1), near(1, 1), u), v)
    }
}

// 動く物の形 1 つに届く明かり
pub(crate) struct Near<'a> {
    bone: &'a Bone,
    lamps: Vec<(Vec3, &'a Lamp)>, // 形の座標での場所
}

impl<'a> Near<'a> {
    // center から reach m までの形に、光の届く物を選ぶ
    pub fn new(lamps: &'a [Lamp], bone: &'a Bone, center: Vec3, reach: f32) -> Near<'a> {
        let near = |lamp: &&Lamp| (lamp.at - center).length() < libm::sqrtf(lamp.limit()) + reach;
        let place = |lamp: &'a Lamp| {
            let gap = lamp.at - bone.at;
            let across = gap.dot(bone.right);
            (v3(if bone.mirror { -across } else { across }, gap.dot(bone.up), gap.dot(bone.forward)), lamp)
        };
        Near { bone, lamps: lamps.iter().filter(near).map(place).collect() }
    }

    pub fn dark(&self) -> bool {
        self.lamps.is_empty()
    }

    // 形の座標の点 p に、向き normal で当たる光。青、緑、赤の順
    #[inline(always)]
    pub fn light<L: Lanes>(&self, p: [L::V; 3], normal: [L::V; 3]) -> [L::V; 3] {
        let all = L::allf;
        let (zero, one) = (L::zero(), all(1.0));
        let dot = |a: [L::V; 3], b: [L::V; 3]| L::addf(L::addf(L::mulf(a[0], b[0]), L::mulf(a[1], b[1])), L::mulf(a[2], b[2]));
        let mut sum = [zero; 3];
        for (at, lamp) in &self.lamps {
            let gap = [L::subf(all(at.x), p[0]), L::subf(all(at.y), p[1]), L::subf(all(at.z), p[2])];
            let far = dot(gap, gap);
            let fade = L::maxf(L::subf(one, L::mulf(far, all(1.0 / lamp.limit()))), zero);
            let flat = L::over(L::sqrtf(L::maxf(far, all(1e-4))));
            let mut direct = L::mulf(L::mulf(L::maxf(dot(gap, normal), zero), flat), all(1.0 - WRAP));
            if let Some(dark) = &lamp.dark {
                // 絵に収めた距離は、マップの座標で調べる
                let Bone { at, right, up, forward, mirror } = self.bone;
                let right = if *mirror { -*right } else { *right };
                let pick = |v: [L::V; 3], pick: fn(&Vec3) -> f32| dot(v, [all(pick(&right)), all(pick(up)), all(pick(forward))]);
                let turn = |v: [L::V; 3]| [pick(v, |a| a.x), pick(v, |a| a.y), pick(v, |a| a.z)];
                let [x, y, z] = turn(p);
                let place = [L::addf(x, all(at.x)), L::addf(y, all(at.y)), L::addf(z, all(at.z))];
                direct = L::mulf(direct, dark.open::<L>(place, turn(gap.map(|v| L::mulf(v, flat)))));
            }
            let share = L::mulf(L::mulf(L::addf(all(WRAP), direct), L::mulf(fade, fade)), L::over(L::addf(far, all(lamp.size * lamp.size))));
            sum = [L::addf(sum[0], L::mulf(share, all(lamp.power.z))), L::addf(sum[1], L::mulf(share, all(lamp.power.y))), L::addf(sum[2], L::mulf(share, all(lamp.power.x)))];
        }
        sum
    }
}

// at に届く、明かりの光の和
pub fn arriving(lamps: &[Lamp], at: Vec3) -> Vec3 {
    lamps.iter().fold(Vec3::default(), |sum, lamp| sum + lamp.arriving(at))
}

// 今の絵の中での、明かり 1 つ
struct Bulb<'a> {
    lamp: &'a Lamp,
    cells: [usize; 4], // 光の届く升の範囲（左、右、上、下）
}

impl Renderer {
    // begin のすぐ後に呼ぶ。人物には、mesh と bent で当てる
    pub fn lamps(&mut self, scene: &Scene, camera: &Camera, mut lamps: Vec<Lamp>, workers: &impl Workers) {
        lamps.truncate(LAMPS);
        self.lamps = lamps;
        let (width, height, stride, cpu) = (self.width, self.height, self.stride(), self.cpu);
        let half = (self.half * width as f32 / height as f32, self.half);
        let count = (width as f32 / CELL as f32, height as f32 / CELL as f32);
        let bulbs: Vec<Bulb> = self.lamps.iter().filter_map(|lamp| Some(Bulb { lamp, cells: lamp.cells(camera, half, count)? })).collect();
        let (Some(top), Some(bottom)) = (bulbs.iter().map(|bulb| bulb.cells[2]).min(), bulbs.iter().map(|bulb| bulb.cells[3]).max()) else { return };
        let (sight, bulbs) = (&self.sight, &bulbs[..]);
        workers.each(self.pixels.chunks_mut(stride * CELL).enumerate().take(bottom).skip(top).collect(), |(band, pixels)| {
            cpu.run(Kindle { scene, sight, bulbs, band, stride, pixels });
        });
    }
}

// 升の四隅での倍率。どこも 1 なら None。青、緑、赤、1 の順の 16 ビットを、左の角と右の角の順に並べる
type Gains<V> = Option<[V; 2]>;

// face の、column 列 band 行の升での倍率と、右の上と下の角の、焼いた光。before は、左の角の焼いた光が分かっていれば、それ
#[inline(always)]
fn gains<L: Lanes>(scene: &Scene, sight: &Sight, bulbs: &[Bulb], face: usize, (column, band): (usize, usize), before: Option<[L::V; 2]>) -> (Gains<L::V>, Option<[L::V; 2]>) {
    let (shape, setup) = (&scene.faces[face], &sight.setups[face]);
    let all = L::allf;
    let (zero, one, side) = (L::zero(), all(1.0), CELL as f32);
    let (x, y) = (small(column) * side, small(band) * side);
    let (xs, ys) = (L::addf(all(x), L::setf([0.0, side, 0.0, side])), L::addf(all(y), L::setf([0.0, 0.0, side, side])));
    let at = |line: Linear| L::addf(L::addf(L::mulf(xs, all(line.x)), L::mulf(ys, all(line.y))), all(line.at));
    let z = L::over(L::maxf(at(setup.w), all(1.0 / 512.0)));
    let along = |line: Linear, most: f32| L::minf(L::maxf(L::mulf(at(line), z), zero), all(most));
    let (s, t) = (along(setup.s, shape.width), along(setup.t, shape.height));
    let place = |from: f32, s1: f32, t1: f32| L::addf(all(from), L::addf(L::mulf(s, all(s1)), L::mulf(t, all(t1))));
    let p = [place(shape.origin.x, shape.s.x, shape.t.x), place(shape.origin.y, shape.s.y, shape.t.y), place(shape.origin.z, shape.s.z, shape.t.z)];
    let mut sum = [zero; 3];
    for Bulb { lamp, cells: [left, right, top, bottom] } in bulbs {
        let high = shape.normal.dot(lamp.at) - shape.distance; // 面から明かりまでの高さ。負なら面の裏にある
        let limit = lamp.limit();
        if column < *left || column >= *right || band < *top || band >= *bottom || high * high > limit {
            continue;
        }
        let gap = [L::subf(all(lamp.at.x), p[0]), L::subf(all(lamp.at.y), p[1]), L::subf(all(lamp.at.z), p[2])];
        let far = L::addf(L::addf(L::mulf(gap[0], gap[0]), L::mulf(gap[1], gap[1])), L::mulf(gap[2], gap[2]));
        let fade = L::maxf(L::subf(one, L::mulf(far, all(1.0 / limit))), zero);
        if L::signs(L::moref(fade, zero)) == 0 {
            continue;
        }
        let mut facing = all(REST);
        if high > 0.0 {
            let mut direct = L::mulf(all(high * (1.0 - REST)), L::over(L::sqrtf(L::maxf(far, all(1e-4)))));
            if let Some(dark) = &lamp.dark {
                direct = L::mulf(direct, dark.open::<L>(p, [all(shape.normal.x), all(shape.normal.y), all(shape.normal.z)]));
            }
            facing = L::addf(facing, direct);
        }
        let share = L::mulf(L::mulf(facing, L::mulf(fade, fade)), L::over(L::addf(far, all(lamp.size * lamp.size))));
        sum = [L::addf(sum[0], L::mulf(share, all(lamp.power.x))), L::addf(sum[1], L::mulf(share, all(lamp.power.y))), L::addf(sum[2], L::mulf(share, all(lamp.power.z)))];
    }
    if L::signs(L::moref(L::addf(L::addf(sum[0], sum[1]), sum[2]), zero)) == 0 {
        return (None, None);
    }
    let (s, t) = (L::getf(L::mulf(s, all(CELLS as f32))), L::getf(L::mulf(t, all(CELLS as f32))));
    let count = (cells(shape.width), cells(shape.height));
    let light = |i: usize| mean::<L>(scene, shape, count, s[i], t[i]);
    let right = [light(1), light(3)];
    let left = match before {
        Some(left) => left,
        None => [light(0), light(2)],
    };
    // 角ごとの (赤, 緑, 青, 0) を、色ごとに並べ替える
    let (a, b) = (L::low32s(left[0], left[1]), L::low32s(right[0], right[1]));
    let (c, d) = (L::up32s(left[0], left[1]), L::up32s(right[0], right[1]));
    let own = [L::low32s(a, b), L::up32s(a, b), L::low32s(c, d)]; // 上の左、上の右、下の左、下の右
    let gain = |c: usize| {
        let more = L::mulf(sum[c], L::over(L::addf(own[c], all(DIM))));
        L::whole(cbrt::<L>(L::addf(one, L::minf(more, all(MOST))), ONE))
    };
    let (blue_green, red) = (L::pack32(gain(2), gain(1)), L::pack32(gain(0), L::all32(ONE as i32)));
    let (blue_red, green) = (L::low16(blue_green, red), L::up16(blue_green, red));
    (Some([L::low16(blue_red, green), L::up16(blue_red, green)]), Some(right))
}

// 1 つの帯（CELL 行）の画素に、倍率を掛ける
struct Kindle<'a> {
    scene: &'a Scene,
    sight: &'a Sight,
    bulbs: &'a [Bulb<'a>],
    band: usize,
    stride: usize,
    pixels: &'a mut [u32],
}

// 升の中の、面 1 つ分の倍率。画素 2 つずつ
#[derive(Clone, Copy)]
struct Slope<V> {
    edges: V, // 一番上の行での、左右の端の倍率
    down: V,  // 1 行下がるごとの増え方
}

impl Job for Kindle<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Kindle { scene, sight, bulbs, band, stride, pixels } = self;
        let (width, top) = (sight.width, band * CELL);
        let rows = &sight.rows[top..(top + CELL).min(sight.height)];
        let line = width.next_multiple_of(4);
        assert!(stride % 4 == 0 && stride >= line && !rows.is_empty() && pixels.len() + stride >= rows.len() * stride + line);
        let here = |bulb: &&Bulb| (bulb.cells[2]..bulb.cells[3]).contains(&band);
        let (Some(first), Some(last)) = (bulbs.iter().filter(here).map(|bulb| bulb.cells[0]).min(), bulbs.iter().filter(here).map(|bulb| bulb.cells[1]).max()) else { return };
        let half = L::all8(0x80);
        // 1 行の中で、画素の色に倍率を掛ける。x は 4 の倍数、gain は x の画素での倍率、step は 2 画素進むごとの増え方
        let tint = |at: *mut u8, gain: L::V, step: L::V| unsafe {
            let old = L::load_a(at);
            let next = L::add16(gain, step);
            let (low, up) = (L::high16(L::low8(half, old), gain), L::high16(L::up8(half, old), next));
            (old, L::pack16(L::shr16::<4>(low), L::shr16::<4>(up)), L::add16(next, step))
        };
        let ends = |edges: L::V| {
            let from = L::low64(edges, edges);
            let gap = L::sub16(L::up64(edges, edges), from);
            // 左の端から半画素入った所と、2 画素ごとの増え方
            (L::add16(from, L::sar16::<4>(gap)), L::mulr16(gap, L::all16(4096)))
        };
        let mut before: [(usize, Option<[L::V; 2]>); WAYS] = [(usize::MAX, None); WAYS];
        let mut spans = [0; CELL]; // 行ごとの、今の升にかかる最初の区間
        for column in first..last {
            let (left, right) = (column * CELL, ((column + 1) * CELL).min(width));
            let mut whole = true; // 升の全体が、1 つの面か
            let mut face = usize::MAX;
            for (span, row) in spans.iter_mut().zip(rows) {
                while row[*span + 1].from() as usize <= left {
                    *span += 1;
                }
                let own = row[*span].face() as usize;
                whole &= row[*span + 1].from() as usize >= right && (face == usize::MAX || own == face);
                face = own;
            }
            let mut now: [(usize, Option<[L::V; 2]>); WAYS] = [(usize::MAX, None); WAYS];
            let mut slopes: [Option<Slope<L::V>>; WAYS] = [None; WAYS];
            let mut count = 0;
            let mut y = 0;
            while y < rows.len() {
                let row = &rows[y][spans[y]..];
                for two in row.windows(2) {
                    let (from, to, face) = ((two[0].from() as usize).max(left), (two[1].from() as usize).min(right), two[0].face() as usize);
                    if from >= right {
                        break;
                    }
                    if face >= FOG as usize || from >= to {
                        continue;
                    }
                    let i = now.iter().position(|(other, _)| *other == face).unwrap_or_else(|| {
                        let i = count % WAYS;
                        count += 1;
                        let shape = &scene.faces[face];
                        now[i] = (face, None);
                        slopes[i] = None;
                        if shape.emit == Vec3::default() {
                            let known = before.iter().find(|(other, _)| *other == face).and_then(|(_, light)| *light);
                            let (gains, light) = gains::<L>(scene, sight, bulbs, face, (column, band), known);
                            now[i].1 = light;
                            slopes[i] = gains.map(|[above, below]| {
                                let gap = L::sub16(below, above);
                                Slope { edges: L::add16(above, L::sar16::<5>(gap)), down: L::mulr16(gap, L::all16(2048)) }
                            });
                        }
                        i
                    });
                    let Some(Slope { mut edges, down }) = slopes[i] else { continue };
                    if whole {
                        for y in 0..rows.len() {
                            let (mut gain, step) = ends(edges);
                            edges = L::add16(edges, down);
                            for x in (left..right).step_by(4) {
                                unsafe {
                                    let at = pixels.as_mut_ptr().add(y * stride + x).cast();
                                    let (_, new, next) = tint(at, gain, step);
                                    L::store_a(at, new);
                                    gain = next;
                                }
                            }
                        }
                        break;
                    }
                    let (gain, step) = ends(L::add16(edges, L::mul16(down, L::all16(y as i16))));
                    let start = from & !3;
                    let mut gain = L::add16(gain, L::mul16(step, L::all16(((start - left) / 2) as i16)));
                    for x in (start..to).step_by(4) {
                        unsafe {
                            let at = pixels.as_mut_ptr().add(y * stride + x).cast();
                            let (old, mut new, next) = tint(at, gain, step);
                            if x < from || x + 4 > to {
                                // 区間の外の画素は変えない
                                let place = L::add32(L::all32(x as i32), L::set32([0, 1, 2, 3]));
                                new = L::pick(L::or(L::more32(L::all32(from as i32), place), L::more32(place, L::all32(to as i32 - 1))), old, new);
                            }
                            L::store_a(at, new);
                            gain = next;
                        }
                    }
                }
                y += if whole { rows.len() } else { 1 };
            }
            before = now;
        }
    }
}
