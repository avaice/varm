// 日なたに落ちる影。人物の形を日の光の向きに沿って面に写し、焼いてある光のうち、日の光の分だけを暗くする。
// 建物の影の中には日の光が焼かれていないので、影に影が重なって二重に暗くなることはない。壁や箱に掛かる影も同じ計算で落ちる。
//
// 影の座標 (u, v) は、日の光に沿って高さ 0 の水平な面に写した所。u は影の伸びる向きに垂直な横、v は影の伸びる向き。
// 同じ (u, v) の点は、日の光の同じ 1 本の上に並ぶ
use crate::baked::{self, CELLS, cells};
use crate::lanes::{Aligned, Job, Lanes};
use crate::light::{BASIS, SPREAD};
use crate::math::{Camera, Vec3, ceil, floor, v3};
use crate::model::{Bone, Mesh, Moved, Shape, UNIT};
use crate::render::Draw;
use crate::scene::{Face, Scene};
use crate::shade::{CELL, SIDE, Shade};
use crate::simd::Cpu;
use alloc::vec;
use alloc::vec::Vec;

const LEAST: f32 = 0.06; // 日の光の向きとの内積がこれより小さい面は、ほとんど日が当たらないので調べない
const SCAN: usize = 4; // 日の当たる所を探すときの、光の点を飛ばす数
const COARSE: f32 = 2.2; // 影の絵の 1 画素の、画面での大きさ（画素）
const ROOM: f32 = 0.35; // 探した点から、日が当たっているとみなす範囲（m）

// マップの、日の光の当たる面
#[derive(Default)]
pub struct Sunlit {
    side: Vec3,  // u の向き
    down: Vec3,  // v は p · down
    along: Vec3, // 影の伸びる向き
    slant: f32,  // 1 m 高くなるごとに、影が伸びる長さ
    high: f32,   // 日の光の向きの、上への成分
    color: Vec3, // 日の光の強さ
    slopes: Vec<Slope>, // 面の番号の小さい順
}

struct Slope {
    face: u16,
    // 影の座標での、日の当たる所の範囲
    low: [f32; 2],
    high: [f32; 2],
    rise: [f32; 3], // 影の座標 (u, v) での面の高さは rise[0] + rise[1] * u + rise[2] * v
    part: [f32; 3], // 焼いた 3 方向の光に掛けて足すと、日の光だけで照らされた明るさになる重み
    facing: f32,    // 日の光の向きと、面の向きの内積
}

impl Slope {
    fn height(&self, u: f32, v: f32) -> f32 {
        self.rise[0] + self.rise[1] * u + self.rise[2] * v
    }
}

impl Sunlit {
    // color は日の光の強さ。0 なら日の光はない
    pub fn new(scene: &Scene, color: Vec3) -> Sunlit {
        let sun = scene.sun;
        if sun.y < 0.05 || color.x.min(color.y).min(color.z) <= 0.0 {
            return Sunlit::default();
        }
        let flat = v3(sun.x, 0.0, sun.z);
        let along = if flat.length() < 1e-3 { v3(0.0, 0.0, 1.0) } else { -flat.unit() };
        let side = v3(along.z, 0.0, -along.x);
        let slant = flat.length() / sun.y;
        let mut lit = Sunlit { side, down: along + v3(0.0, slant, 0.0), along, slant, high: sun.y, color, slopes: Vec::new() };
        lit.slopes = scene.faces.iter().enumerate().filter_map(|(i, face)| lit.slope(scene, face, i as u16)).collect();
        lit
    }

    fn slope(&self, scene: &Scene, face: &Face, index: u16) -> Option<Slope> {
        let sun = scene.sun;
        let facing = face.normal.dot(sun);
        if facing < LEAST || face.emit != Vec3::default() {
            return None;
        }
        // 日の光が 3 方向に分けて焼かれるときの割合。凹凸のない面での明るさが facing になるようにそろえてある
        let n = face.normal;
        let t = (face.t - n * n.dot(face.t)).unit();
        let frame = [t.cross(n), t, n];
        let ways = BASIS.map(|b| (frame[0] * b.x + frame[1] * b.y + frame[2] * b.z).dot(sun).max(0.0));
        let scale = facing * 3.0 / (ways[0] + ways[1] + ways[2]);
        let ways = ways.map(|way| way * scale);
        // まわりからの光は 3 方向でほぼ同じなので、方向ごとの違いから日の光の分が分かる
        let apart = ways.map(|way| way - facing);
        let power = apart.iter().map(|v| v * v).sum::<f32>();
        if power < 1e-3 {
            return None;
        }
        let part = apart.map(|v| v * facing / power);
        let k = facing / sun.y;
        let rise = [face.distance / k, -n.dot(self.side) / k, -n.dot(self.along) / k];
        let mut slope = Slope { face: index, low: [f32::MAX; 2], high: [f32::MIN; 2], rise, part, facing };
        let (wide, tall) = (cells(face.width), cells(face.height));
        for y in (0..=tall).step_by(SCAN) {
            for x in (0..=wide).step_by(SCAN) {
                if slope.sun(&baked::blend(scene, face, x as f32, y as f32), self.color) > 0.12 {
                    let p = face.origin + face.s * (x as f32 / CELLS as f32) + face.t * (y as f32 / CELLS as f32);
                    let at = self.place(p);
                    for k in 0..2 {
                        (slope.low[k], slope.high[k]) = (slope.low[k].min(at[k]), slope.high[k].max(at[k]));
                    }
                }
            }
        }
        if slope.low[0] > slope.high[0] {
            return None;
        }
        let far = ROOM / self.high;
        for (k, reach) in [ROOM, far].into_iter().enumerate() {
            (slope.low[k], slope.high[k]) = (slope.low[k] - reach, slope.high[k] + reach);
        }
        Some(slope)
    }

    fn place(&self, p: Vec3) -> [f32; 2] {
        [p.dot(self.side), p.dot(self.down)]
    }

    // 影の座標 (u, v) を通る日の光の、高さ y の点
    fn point(&self, u: f32, v: f32, y: f32) -> Vec3 {
        self.side * u + self.along * (v - y * self.slant) + v3(0.0, y, 0.0)
    }

    // 点 p のまわりの床 floors に置く、柔らかい影の濃さ。日なたでは、日の光の影だけで足りるので 0
    pub fn dim(&self, scene: &Scene, floors: &[u16], p: Vec3) -> f32 {
        const SUNNY: f32 = 0.8; // 日の光がこの割合より多ければ、日なたとみなす
        (1.0 - self.around(scene, floors, p) / SUNNY).max(0.0)
    }

    // 点 p のまわりの床 floors に届く光のうち、日の光の割合
    pub fn around(&self, scene: &Scene, floors: &[u16], p: Vec3) -> f32 {
        const WIDE: f32 = 0.2; // 影の境目をまたぐときに、だんだん変わるようにする幅（m）
        if self.slopes.is_empty() {
            return 0.0;
        }
        let (mut sum, mut count) = (0.0, 0.0f32);
        for (x, z) in [(-WIDE, -WIDE), (WIDE, -WIDE), (-WIDE, WIDE), (WIDE, WIDE)] {
            let share = floors.iter().filter_map(|index| {
                let face = &scene.faces[*index as usize];
                let at = p + v3(x, 0.0, z) - face.origin;
                let (s, t) = (at.dot(face.s), at.dot(face.t));
                (s >= 0.0 && s <= face.width && t >= 0.0 && t <= face.height).then(|| {
                    let slope = self.slopes.binary_search_by_key(index, |slope| slope.face).ok()?;
                    let left = self.slopes[slope].left(&baked::blend(scene, face, s * CELLS as f32, t * CELLS as f32), self.color);
                    Some(1.0 - (left[0] + left[1] + left[2]) / 3.0)
                }).map(|share| share.unwrap_or(0.0))
            }).reduce(f32::max);
            if let Some(share) = share {
                (sum, count) = (sum + share, count + 1.0);
            }
        }
        sum / count.max(1.0)
    }
}

impl Slope {
    // 影の座標の範囲 from〜to に、日の当たる所があるか
    fn shines(&self, scene: &Scene, from: [f32; 2], to: [f32; 2]) -> bool {
        const GAP: f32 = 0.2; // 調べる点の間隔（m）
        let (sun, face) = (&scene.sunlit, &scene.faces[self.face as usize]);
        let steps: [usize; 2] = core::array::from_fn(|k| ceil((to[k] - from[k]) / [GAP, GAP / sun.high][k]) as usize);
        (0..=steps[1]).flat_map(|y| (0..=steps[0]).map(move |x| [x, y])).any(|at| {
            let [u, v] = core::array::from_fn(|k| from[k] + (to[k] - from[k]) * at[k] as f32 / steps[k].max(1) as f32);
            let p = sun.point(u, v, self.height(u, v)) - face.origin;
            let (s, t) = (p.dot(face.s), p.dot(face.t));
            let near = |v: f32, size: f32| v > -GAP && v < size + GAP;
            near(s, face.width) && near(t, face.height) && self.sun(&baked::blend(scene, face, s * CELLS as f32, t * CELLS as f32), sun.color) > 0.08
        })
    }

    // 焼いた光の中の、日の光の割合。日の光が全部届いていれば 1
    fn sun(&self, light: &[[f32; 3]; 3], color: Vec3) -> f32 {
        let of = |c: usize| (0..3).map(|i| light[i][c] * self.part[i]).sum::<f32>();
        (of(0) / color.x).min(of(1) / color.y).min(of(2) / color.z) / self.facing
    }

    // 日の光がなくなったときに残る光の割合（赤、緑、青）
    #[inline(always)]
    fn left(&self, light: &[[f32; 3]; 3], color: Vec3) -> [f32; 3] {
        // 照明などで方向ごとに違うだけの光は、日の光とみなさない
        let real = ((self.sun(light, color) - 0.06) * 6.0).clamp(0.0, 1.0);
        core::array::from_fn(|c| {
            let (sun, all) = (0..3).fold((0.0, 0.0), |(sun, all), i| (sun + light[i][c] * self.part[i], all + light[i][c]));
            1.0 - (sun * 3.0 / all.max(1e-6)).clamp(0.0, 0.97) * real
        })
    }
}

// 影を落とす物。部品を add で足してから、cast で影を落とす
pub struct Caster<'a> {
    scene: &'a Scene,
    foot: Vec3,
    texel: f32, // 影の絵の 1 画素の大きさ（m）
    regions: Vec<(&'a Slope, [f32; 2], [f32; 2])>, // 影が落ちるかもしれない面と、影の座標での範囲
    points: Vec<Moved>, // 頂点の u、v、高さ
    parts: Vec<(usize, &'a Mesh)>, // 部品の頂点が、points のどこから始まるか
    low: [f32; 3],
    high: [f32; 3],
}

impl<'a> Caster<'a> {
    // foot に立つ、箱 low〜high に収まる物。見えている所に影が落ちそうになければ None
    pub fn new(scene: &'a Scene, renderer: &impl Draw, camera: &Camera, foot: Vec3, low: Vec3, high: Vec3) -> Option<Caster<'a>> {
        let sun = &scene.sunlit;
        let (middle, half) = ((low + high) * 0.5, (high - low) * 0.5);
        let reach = |axis: Vec3| half.dot(v3(libm::fabsf(axis.x), libm::fabsf(axis.y), libm::fabsf(axis.z)));
        let (at, spread) = (sun.place(middle), [reach(sun.side), reach(sun.down)]);
        let mut close = f32::MAX;
        let regions: Vec<_> = sun.slopes.iter().filter_map(|slope| {
            let from: [f32; 2] = core::array::from_fn(|k| (at[k] - spread[k]).max(slope.low[k]));
            let to: [f32; 2] = core::array::from_fn(|k| (at[k] + spread[k]).min(slope.high[k]));
            if from[0] >= to[0] || from[1] >= to[1] {
                return None;
            }
            // 物より上にある面には落ちない。四隅の高さと、その場所
            let corners = [(from[0], from[1]), (to[0], from[1]), (from[0], to[1]), (to[0], to[1])].map(|(u, v)| (u, v, slope.height(u, v)));
            if corners.iter().all(|(.., y)| *y > high.y) {
                return None;
            }
            let (mut min, mut max) = (v3(f32::MAX, f32::MAX, f32::MAX), v3(f32::MIN, f32::MIN, f32::MIN));
            for (u, v, y) in corners {
                let p = sun.point(u, v, y);
                (min, max) = (v3(min.x.min(p.x), min.y.min(p.y), min.z.min(p.z)), v3(max.x.max(p.x), max.y.max(p.y), max.z.max(p.z)));
            }
            if !renderer.shows(camera, slope.face as usize, min, max) {
                return None;
            }
            // 日陰に立つ物の分は、形を作る前にやめる。日の当たる所を、飛ばしながら探す
            if !slope.shines(scene, from, to) {
                return None;
            }
            let gap = |eye: f32, low: f32, high: f32| (low - eye).max(eye - high).max(0.0);
            close = close.min(v3(gap(camera.eye.x, min.x, max.x), gap(camera.eye.y, min.y, max.y), gap(camera.eye.z, min.z, max.z)).length());
            Some((slope, from, to))
        }).collect();
        if regions.is_empty() {
            return None;
        }
        // 1 m 先の 1 m が、画面で何画素になるか。影のふちはぼけているので、画面の画素より粗くてよい
        let size = renderer.size_at(camera, camera.eye + camera.forward, 1.0).unwrap_or(1.0);
        let texel = (close.max(0.8) * COARSE / size).clamp(0.008, 0.06);
        Some(Caster { scene, foot, texel, regions, points: Vec::new(), parts: Vec::new(), low: [f32::MAX; 3], high: [f32::MIN; 3] })
    }

    // 影の形に使ってよいずれ（m）
    pub fn slack(&self) -> f32 {
        self.texel
    }

    pub fn add(&mut self, mesh: &'a Mesh, bone: &Bone, shape: Option<&dyn Shape>) {
        if mesh.faces.is_empty() {
            return;
        }
        let (sun, cpu) = (&self.scene.sunlit, Cpu::detect());
        let start = self.points.len();
        self.points.extend(mesh.fours.iter().map(|four| Moved(four.at.map(|v| v.map(|v| v as f32 * UNIT)))));
        let points = &mut self.points[start..];
        if let Some(shape) = shape {
            shape.bend(points, cpu);
        }
        let right = if bone.mirror { -bone.right } else { bone.right };
        let ways = [sun.side, sun.down, v3(0.0, 1.0, 0.0)];
        let axes = ways.map(|way| [right.dot(way), bone.up.dot(way), bone.forward.dot(way)]);
        cpu.run(Place { points, base: ways.map(|way| bone.at.dot(way)), axes, low: &mut self.low, high: &mut self.high });
        self.parts.push((start * 4, mesh));
    }

    // 影を shades に足す
    pub fn cast(&self, shades: &mut Vec<Shade>) {
        let (scene, sun, cpu) = (self.scene, &self.scene.sunlit, Cpu::detect());
        if self.parts.is_empty() {
            return;
        }
        let [u0, v0, _] = self.low;
        let [u1, v1, top] = self.high;
        // 日の光の広がりによるぼけ。高い所の影ほど広い
        let blur = |far: f32, texel: f32| 0.6 + far.max(0.0) / sun.high * (SPREAD * 0.577) / texel;
        let most = (top - self.foot.y).max(0.0);
        // 影が伸びる向きには、その分だけ画素も長くする
        let fit = |length: f32, texel: f32| {
            let mut texel = texel;
            loop {
                let pad = (ceil(blur(most, texel) * 2.5) + 2.0).min(24.0);
                let least = length / (SIDE as f32 - 2.0 * pad);
                if texel >= least {
                    return (texel, pad);
                }
                texel = least * 1.001;
            }
        };
        let (texel, pad) = fit((u1 - u0).max((v1 - v0) * sun.high), self.texel);
        let texels = [texel, texel / sun.high];
        let corner = [u0 - pad * texels[0], v0 - pad * texels[1]];
        let side = |length: f32, texel: f32, step: usize| (ceil(length / texel + pad * 2.0) as usize).next_multiple_of(step).clamp(step, SIDE);
        let size = (side(u1 - u0, texels[0], 16), side(v1 - v0, texels[1], CELL));

        // 頂点を、絵の上の位置（1/256 画素）にする
        let mut dots = Vec::with_capacity(self.points.len() * 4);
        cpu.run(Lay { points: &self.points, corner, scale: texels.map(|texel| 256.0 / texel), most: [size.0, size.1].map(|side| (side * 256 - 1) as f32), dots: &mut dots });
        // 形の全体の絵を 1 枚だけ作り、どの面にも、ここから切り出して使う
        let (mut turns, mut sums) = (Vec::new(), Aligned::default());
        let whole = Sheet::new(&self.parts, &dots, size, &mut turns, &mut sums, |_| true);

        let mut pictures = [Aligned::default(), Aligned::default()];
        for (slope, from, to) in &self.regions {
            let place = |x: usize, y: f32| [corner[0] + x as f32 * texels[0], corner[1] + y * texels[1]];
            // 絵の中の、この面に掛かる範囲（升の単位）
            let cell = |k: usize, at: f32| (at - corner[k]) / texels[k] / CELL as f32;
            let first: [usize; 2] = core::array::from_fn(|k| floor(cell(k, from[k])).max(0.0) as usize);
            let last: [usize; 2] = core::array::from_fn(|k| (ceil(cell(k, to[k])).max(0.0) as usize).min([size.0, size.1][k] / CELL));
            if first[0] >= last[0] || first[1] >= last[1] {
                continue;
            }
            // 面をまたいでいる物は、面より下にある部分が影を落とさないように、上にある三角形だけで絵を作り直す
            let part;
            let face = &scene.faces[slope.face as usize];
            let sheet = if cpu.run(Sunk::new(sun, slope, face, &self.points, texel * 3.0)) {
                let margin = [0.2, 0.2 / sun.high]; // 頂点が 1 つも範囲に入らない三角形も、少し外までは残す
                part = Sheet::new(&self.parts, &dots, size, &mut turns, &mut sums, |i| {
                    let Moved([u, v, y]) = &self.points[i / 4];
                    let (u, v, y) = (u[i % 4], v[i % 4], y[i % 4]);
                    y > slope.height(u, v) - 0.01 && u > from[0] - margin[0] && u < to[0] + margin[0] && v > from[1] - margin[1] && v < to[1] + margin[1]
                });
                &part
            } else {
                &whole
            };

            // 影が掛かるかもしれない升。ぼかすと、まわりに広がる
            let drop = [(from[0], from[1]), (to[0], from[1]), (from[0], to[1]), (to[0], to[1])].iter().fold(f32::MAX, |low, (u, v)| low.min(slope.height(*u, *v)));
            let reach = passes(blur(self.foot.y + most - drop, texels[0])).iter().sum::<u8>() as usize;
            let grow = reach.div_ceil(CELL);
            let columns = (1u32 << last[0]) - (1 << first[0]);
            let mut busy = [0u16; SIDE / CELL];
            for (y, busy) in busy.iter_mut().enumerate().take(last[1]).skip(first[1]) {
                let mut near = sheet.busy[y.saturating_sub(grow)..=(y + grow).min(SIDE / CELL - 1)].iter().fold(0, |all, row| all | *row);
                (0..grow).for_each(|_| near |= near << 1 | near >> 1);
                *busy = near & columns as u16;
            }
            // 面の外の升と、四隅のどこにも日が当たっていない升には、影のないことにする
            let mut nodes = Nodes::new(sun, scene, slope, |x, y| place(x * CELL, (y * CELL) as f32), texel);
            let (mut all, mut rows) = (0u16, (SIDE / CELL, 0));
            for (y, busy) in busy.iter_mut().enumerate() {
                let cells = *busy;
                for x in (0..SIDE / CELL).filter(|x| cells >> x & 1 != 0) {
                    if !nodes.lit(x, y) {
                        *busy &= !(1 << x);
                    }
                }
                if *busy != 0 {
                    (all, rows) = (all | *busy, (rows.0.min(y), y + 1));
                }
            }
            if all == 0 {
                continue;
            }

            // 残った升を囲む範囲を切り出す。横は 2 升ずつ
            let left = all.trailing_zeros() as usize & !1;
            let across = (SIDE / CELL - all.leading_zeros() as usize - left).next_multiple_of(2);
            let (wide, tall) = (across * CELL, (rows.1 - rows.0) * CELL);
            pictures.iter_mut().for_each(|picture| picture.resize(wide * tall / 4));
            let [picture, spare] = &mut pictures;
            // 行ごとのぼかし方。4 行ずつ同じにする
            let steps: Vec<[u8; 4]> = (0..tall / 4).map(|y| {
                let [u, v] = place(left * CELL + wide / 2, (rows.0 * CELL + y * 4 + 2) as f32);
                let stand = if sun.slant > 0.2 { ((v - self.foot.dot(sun.down)) / sun.slant).clamp(0.0, most) } else { most * 0.5 };
                passes(blur(self.foot.y + stand - slope.height(u, v), texels[0]))
            }).collect();
            cpu.run(Soften { sheet, first: (left * CELL, rows.0 * CELL), picture, spare, wide, tall, steps: &steps });
            let mut shade = Shade { faces: vec![slope.face], size: (wide, tall), ..Shade::default() };
            cpu.run(Scan { picture, wide, tall, busy: &mut shade.busy });
            shade.busy.iter_mut().zip(&busy[rows.0..rows.1]).for_each(|(own, busy)| *own &= busy >> left);
            if shade.busy.iter().all(|busy| *busy == 0) {
                continue;
            }
            shade.keep.resize(wide * tall);
            cpu.run(Blend { picture, wide, tall, busy: &shade.busy, nodes: &nodes.drops, first: (left, rows.0), keep: &mut shade.keep });
            // (u, v) を、絵の上の割合にする
            let [u, v] = place(left * CELL, (rows.0 * CELL) as f32);
            shade.corner = sun.side * u + sun.along * v;
            shade.across = sun.side * (1.0 / (texels[0] * wide as f32));
            shade.down = sun.down * (1.0 / (texels[1] * tall as f32));
            shades.push(shade);
        }
    }
}

// 物が落としている影。形から作るのは重いので、作った次の 1 枚では、物が動いた分だけずらして使う。姿勢は 1 枚分だけ遅れるが、見ても分からない
#[derive(Default)]
pub struct Cast {
    pub shades: Vec<Shade>,
    foot: Option<Vec3>, // 1 枚前に作った影なら、そのときの物の場所
}

impl Cast {
    // 1 枚前に作った影を、foot へ動いた分だけずらす。使えなければ false
    pub fn follow(&mut self, scene: &Scene, foot: Vec3) -> bool {
        let Some(step) = self.foot.take().map(|from| foot - from).filter(|step| step.length() < 0.5) else { return false };
        let sun = &scene.sunlit;
        let [u, v] = sun.place(step);
        self.shades.iter_mut().for_each(|shade| shade.corner = shade.corner + sun.side * u + sun.along * v);
        true
    }

    // foot に立つ物の影を作り直す
    pub fn renew(&mut self, caster: Option<Caster>, foot: Vec3) {
        self.shades.clear();
        if let Some(caster) = caster {
            caster.cast(&mut self.shades);
        }
        self.foot = Some(foot);
    }
}

// 物の形の、影の濃さの絵。まだぼかしていない
struct Sheet {
    picture: Aligned,
    size: (usize, usize),
    busy: [u16; SIDE / CELL], // 升の行ごとの、影のある升
}

impl Sheet {
    // above が 1 つの頂点でも真にならない三角形は使わない。sums は使い回す
    fn new(parts: &[(usize, &Mesh)], dots: &[[i32; 2]], size: (usize, usize), turns: &mut Vec<i8>, sums: &mut Aligned, above: impl Fn(usize) -> bool) -> Sheet {
        let (cpu, (wide, tall)) = (Cpu::detect(), size);
        sums.resize((tall + 2) * wide / 2);
        let at = sums.as_mut_ptr().cast::<i16>();
        // 点は、Lay が絵の中に収めてある
        folds(parts, dots, turns, above, |a, b, weight| unsafe { trace(at, wide, a, b, weight) });
        let mut sheet = Sheet { picture: Aligned::default(), size, busy: [0; SIDE / CELL] };
        sheet.picture.resize(wide * tall / 4);
        cpu.run(Fill { sums, wide, tall, picture: &mut sheet.picture });
        cpu.run(Scan { picture: &sheet.picture, wide, tall, busy: &mut sheet.busy });
        sheet
    }
}

// 影の輪郭と、折り目になる辺を、両端の位置と重みにして out に渡す。どの三角形も表を向いているとみなして重ねるので、隣と同じ向きの辺は、足しても消える。
// above が 1 つも真にならない三角形は使わない
fn folds(parts: &[(usize, &Mesh)], dots: &[[i32; 2]], turns: &mut Vec<i8>, above: impl Fn(usize) -> bool, mut out: impl FnMut([i32; 2], [i32; 2], i32)) {
    // 使う辺が不規則に並んでいて分岐の予想が外れるので、面いくつかの分を先に詰めてから渡す
    const GROUP: usize = 64;
    let mut ready = [([0; 2], [0; 2], 0); GROUP * 3 + 1];
    for (start, mesh) in parts {
        let own = &dots[*start..];
        turns.clear();
        turns.extend(mesh.faces.iter().map(|face| {
            let [a, b, c] = face.map(|i| own[i as usize]);
            // 位置は 15 ビットに収まるので、あふれない
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if face.iter().any(|i| above(start + *i as usize)) { area.signum() as i8 } else { 0 }
        }));
        // 隣が裏返しなら、両方の面の辺が同じ向きに重なるので、片方の面から 2 本分を渡す。
        // 表の番号は、面の向きと隣の向き（1 で表、0 で使わない、-1 で裏。隣がなければ 0）
        const WEIGHTS: [[i8; 3]; 3] = [[0, -1, 0], [0, 0, 0], [2, 1, 0]];
        turns.push(0);
        let last = mesh.faces.len();
        let weight = |turn: i8, side: u16| WEIGHTS[(turn + 1) as usize][(turns[(side as usize).min(last)] + 1) as usize] as i32;
        for ((faces, sides), turns) in mesh.faces.chunks(GROUP).zip(mesh.sides.chunks(GROUP)).zip(turns.chunks(GROUP)) {
            let mut count = 0;
            for ((face, sides), turn) in faces.iter().zip(sides).zip(turns) {
                let ends = face.map(|i| own[i as usize]);
                for k in 0..3 {
                    let weight = weight(*turn, sides[k]);
                    ready[count] = (ends[k], ends[(k + 1) % 3], weight);
                    count += (weight != 0) as usize;
                }
            }
            ready[..count].iter().for_each(|(a, b, weight)| out(*a, *b, *weight));
        }
        // 向こう側の面が別の面と組になっている辺は、いつも 1 本分になるように直す
        for (i, k) in mesh.loose.iter().map(|(i, k)| (*i as usize, *k as usize)) {
            let more = turns[i] as i32 - weight(turns[i], mesh.sides[i][k]);
            if more != 0 {
                let face = &mesh.faces[i];
                out(own[face[k] as usize], own[face[(k + 1) % 3] as usize], more);
            }
        }
    }
}

// 升の角ごとの、日の光がなくなったときに暗くなる分（1/64 段）。使う所だけ求める
struct Nodes<'a, P: Fn(usize, usize) -> [f32; 2]> {
    sun: &'a Sunlit,
    scene: &'a Scene,
    slope: &'a Slope,
    face: &'a Face,
    place: P,
    margin: f32, // 面の外でも、影の絵がいる幅（m）
    drops: [[[i16; 4]; NODES]; NODES], // 4 つ目は、面の外なら、外れている側（左、右、上、下のビット）
}

const NODES: usize = SIDE / CELL + 1;
const UNKNOWN: i16 = -1;

impl<'a, P: Fn(usize, usize) -> [f32; 2]> Nodes<'a, P> {
    fn new(sun: &'a Sunlit, scene: &'a Scene, slope: &'a Slope, place: P, margin: f32) -> Self {
        Nodes { sun, scene, slope, face: &scene.faces[slope.face as usize], place, margin, drops: [[[UNKNOWN; 4]; NODES]; NODES] }
    }

    // 角 (x, y) に日の光がほとんど届いていないかと、面のどちら側に外れているか
    fn dark(&mut self, x: usize, y: usize) -> (bool, i16) {
        let drop = &mut self.drops[y][x];
        if drop[0] == UNKNOWN {
            let ([u, v], face) = ((self.place)(x, y), self.face);
            let p = self.sun.point(u, v, self.slope.height(u, v)) - face.origin;
            let (s, t) = (p.dot(face.s), p.dot(face.t));
            let light = baked::blend(self.scene, face, s * CELLS as f32, t * CELLS as f32);
            let [r, g, b] = self.slope.left(&light, self.sun.color).map(|left| ((1.0 - libm::cbrtf(left)) * 255.0 * 64.0) as i16);
            let out = [s < -self.margin, s > face.width + self.margin, t < -self.margin, t > face.height + self.margin];
            *drop = [b, g, r, out.iter().rev().fold(0, |bits, out| bits << 1 | *out as i16)];
        }
        (drop[0].max(drop[1]).max(drop[2]) < 64 * 2, drop[3])
    }

    // 升 (x, y) の中の面に、日が当たっているか
    fn lit(&mut self, x: usize, y: usize) -> bool {
        let (dark, out) = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().fold((true, !0), |(dark, out), (i, j)| {
            let node = self.dark(x + i, y + j);
            (dark & node.0, out & node.1)
        });
        !dark && out == 0
    }
}

// 広がりが spread 画素（標準偏差）のぼけにする手順。間隔 d の 3 点を 1:2:1 で混ぜる計算を、d を増やしながら重ねる
fn passes(spread: f32) -> [u8; 4] {
    let mut left = spread * spread;
    [1.0f32, 2.0, 4.0, 8.0].map(|most| {
        // 1 回で、広がりの 2 乗が d * d / 2 増える
        let d = floor(libm::sqrtf(left.max(0.0) * 2.0) + 0.4).min(most);
        left -= d * d * 0.5;
        d as u8
    })
}

// 線分 a → b より下（y の大きい側）を覆う量の変化を、列ごとに足す。右へ進む線は足し、左へ進む線は引く。位置は 1/256 画素。
// Safety: 両端は幅 wide の絵の中にあること。sums は 1 行 wide 個で、絵より 1 行多いこと
#[inline(always)]
unsafe fn trace(sums: *mut i16, wide: usize, a: [i32; 2], b: [i32; 2], weight: i32) {
    let (a, b, weight) = if a[0] <= b[0] { (a, b, weight) } else { (b, a, -weight) };
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    if dx == 0 {
        return;
    }
    // 1 つの画素の中の切れ端。part は横の長さ、twice は両端の縦の位置の和
    let add = |column: i32, row: i32, part: i32, twice: i32| unsafe {
        let low = part * (twice - (row << 9)) >> 9;
        let at = sums.add(row as usize * wide + column as usize);
        *at += (part - low) as i16;
        *at.add(wide) += low as i16;
    };
    if (a[0] ^ b[0] | a[1] ^ b[1]) < 256 {
        add(a[0] >> 8, a[1] >> 8, dx * weight, a[1] + b[1]);
    } else if dy.abs() <= dx {
        // 横に長い線。1 列の中で通る行は、2 つまで。細かい位置は、下の 16 ビットに持つ
        let slope = dy as f32 / dx as f32;
        let (fall, along) = ((slope * 65536.0) as i32, if dy == 0 { 0.0 } else { 1.0 / slope });
        let (mut x, mut y) = (a[0], a[1] << 16);
        loop {
            let column = x >> 8;
            let next = (column + 1 << 8).min(b[0]);
            let to = if next == b[0] { b[1] << 16 } else { y + fall * (next - x) };
            let (y0, y1) = (y >> 16, to >> 16);
            let (first, last) = (y0 >> 8, y1 >> 8);
            if first == last {
                add(column, first, (next - x) * weight, y0 + y1);
            } else {
                let edge = first.max(last) << 8;
                let part = (((edge - y0) as f32 * along) as i32).clamp(0, next - x);
                add(column, first, part * weight, y0 + edge);
                add(column, last, (next - x - part) * weight, edge + y1);
            }
            if next == b[0] {
                return;
            }
            (x, y) = (next, to);
        }
    } else {
        // 縦に長い線。1 行の中で通る列は、2 つまで
        let (way, tall) = (dy.signum(), dy.abs());
        let (go, along) = ((dx as f32 / tall as f32 * 65536.0) as i32, tall as f32 / dx as f32);
        let (mut x, mut y) = (a[0] << 16, a[1]);
        loop {
            let row = (if way > 0 { y } else { y - 1 }) >> 8;
            let next = if way > 0 { (row + 1 << 8).min(b[1]) } else { (row << 8).max(b[1]) };
            let to = if next == b[1] { b[0] << 16 } else { x + go * (next - y).abs() };
            let (x0, x1) = (x >> 16, to >> 16);
            let (first, last) = (x0 >> 8, x1 >> 8);
            if first == last {
                add(first, row, (x1 - x0) * weight, y + next);
            } else {
                let edge = last << 8;
                let middle = y + way * (((edge - x0) as f32 * along) as i32).min((next - y).abs());
                add(first, row, (edge - x0) * weight, y + middle);
                add(last, row, (x1 - edge) * weight, middle + next);
            }
            if next == b[1] {
                return;
            }
            (x, y) = (to, next);
        }
    }
}

// 頂点を影の座標と高さにする。通った範囲も広げる
struct Place<'a> {
    points: &'a mut [Moved],
    base: [f32; 3],
    axes: [[f32; 3]; 3],
    low: &'a mut [f32; 3],
    high: &'a mut [f32; 3],
}

impl Job for Place<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Place { points, base, axes, low, high } = self;
        let (base, axes) = (base.map(L::allf), axes.map(|axis| axis.map(L::allf)));
        let (mut least, mut most) = (low.map(L::allf), high.map(L::allf));
        for Moved(four) in points {
            let at = four.each_ref().map(|v| unsafe { L::load_a(v.as_ptr().cast()) });
            for k in 0..3 {
                let v = L::addf(L::addf(base[k], L::mulf(at[0], axes[k][0])), L::addf(L::mulf(at[1], axes[k][1]), L::mulf(at[2], axes[k][2])));
                (least[k], most[k]) = (L::minf(least[k], v), L::maxf(most[k], v));
                unsafe { L::store_a(four[k].as_mut_ptr().cast(), v) };
            }
        }
        for k in 0..3 {
            low[k] = L::getf(least[k]).into_iter().fold(f32::MAX, f32::min);
            high[k] = L::getf(most[k]).into_iter().fold(f32::MIN, f32::max);
        }
    }
}

// 影の座標を、絵の上の位置（1/256 画素）にする
struct Lay<'a> {
    points: &'a [Moved],
    corner: [f32; 2],
    scale: [f32; 2],
    most: [f32; 2], // 位置の上限。絵の外には出さない
    dots: &'a mut Vec<[i32; 2]>,
}

impl Job for Lay<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Lay { points, corner, scale, most, dots } = self;
        dots.clear();
        dots.reserve(points.len() * 4);
        let out = dots.as_mut_ptr().cast::<u8>();
        let (corner, scale, most) = (corner.map(L::allf), scale.map(L::allf), most.map(L::allf));
        for (i, Moved(four)) in points.iter().enumerate() {
            let [x, y] = core::array::from_fn(|k| unsafe { L::whole(L::minf(L::maxf(L::mulf(L::subf(L::load_a(four[k].as_ptr().cast()), corner[k]), scale[k]), L::zero()), most[k])) });
            unsafe {
                L::store(out.add(i * 32), L::low32s(x, y));
                L::store(out.add(i * 32 + 16), L::up32s(x, y));
            }
        }
        // Safety: 上で全部書いた
        unsafe { dots.set_len(points.len() * 4) };
    }
}

// 日の光の来る側から見て、面の裏に隠れている頂点があるか
struct Sunk<'a> {
    points: &'a [Moved],
    rise: [f32; 3],
    ways: [[f32; 3]; 2], // 影の座標 (u, v) に当たる面の上の場所は、[at, u の係数, v の係数]
    size: [f32; 2],
    margin: f32,
}

impl<'a> Sunk<'a> {
    fn new(sun: &Sunlit, slope: &Slope, face: &Face, points: &'a [Moved], margin: f32) -> Sunk<'a> {
        let ways = [face.s, face.t].map(|way| {
            let at = |u: f32, v: f32| (sun.point(u, v, slope.height(u, v)) - face.origin).dot(way);
            let zero = at(0.0, 0.0);
            [zero, at(1.0, 0.0) - zero, at(0.0, 1.0) - zero]
        });
        Sunk { points, rise: slope.rise, ways, size: [face.width, face.height], margin }
    }
}

impl Job for Sunk<'_> {
    type Out = bool;
    #[inline(always)]
    fn run<L: Lanes>(self) -> bool {
        let line = |[at, u, v]: [f32; 3]| (L::allf(at), L::allf(u), L::allf(v));
        let (rise, ways) = (line(self.rise), self.ways.map(line));
        let (least, most) = (L::allf(-self.margin), self.size.map(|size| L::allf(size + self.margin)));
        let mut sunk = L::zero();
        for Moved(four) in self.points {
            let [u, v, high] = four.each_ref().map(|v| unsafe { L::load_a(v.as_ptr().cast()) });
            let on = |(at, x, y): (L::V, L::V, L::V)| L::addf(at, L::addf(L::mulf(u, x), L::mulf(v, y)));
            let inside = |k: usize| L::and(L::moref(on(ways[k]), least), L::moref(most[k], on(ways[k])));
            let under = L::moref(L::allf(-0.04), L::subf(high, on(rise)));
            sunk = L::or(sunk, L::and(under, L::and(inside(0), inside(1))));
        }
        L::signs(sunk) != 0
    }
}

// 覆う量の変化を上から足して、0〜255 の濃さにする。使い終わった sums は 0 に戻す
struct Fill<'a> {
    sums: &'a mut [u32], // 16 ビットずつ、1 行に wide 個
    wide: usize,
    tall: usize,
    picture: &'a mut [u32],
}

impl Job for Fill<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Fill { sums, wide, tall, picture } = self;
        assert!(wide % 16 == 0 && wide <= SIDE && sums.len() * 2 >= (tall + 2) * wide && picture.len() * 4 >= wide * tall);
        let (from, to) = (sums.as_mut_ptr().cast::<u8>(), picture.as_mut_ptr().cast::<u8>());
        let (zero, most) = (L::zero(), L::all16(255));
        let mut all = [zero; SIDE / 8];
        for y in 0..tall + 2 {
            for x in 0..wide / 16 {
                let two = [0, 1].map(|k| unsafe {
                    let at = from.add((y * wide + x * 16 + k * 8) * 2);
                    let sum = L::add16(all[x * 2 + k], L::load_a(at));
                    L::store_a(at, zero);
                    all[x * 2 + k] = sum;
                    L::min16(sum, most)
                });
                if y < tall {
                    unsafe { L::store_a(to.add(y * wide + x * 16), L::pack16(two[0], two[1])) };
                }
            }
        }
    }
}

// 絵の一部を切り出して、行ごとに違う広がりで、縦と横にぼかす
struct Soften<'a> {
    sheet: &'a Sheet,
    first: (usize, usize), // 切り出す所の左上
    picture: &'a mut [u32],
    spare: &'a mut [u32],
    wide: usize,
    tall: usize,
    steps: &'a [[u8; 4]], // 4 行ごとの、ぼかす手順
}

impl Job for Soften<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Soften { sheet, first, picture, spare, wide, tall, steps } = self;
        assert!(wide % 16 == 0 && first.0 % 16 == 0 && first.0 + wide <= sheet.size.0 && first.1 + tall <= sheet.size.1 && sheet.picture.len() * 4 >= sheet.size.0 * sheet.size.1);
        assert!(wide <= SIDE && steps.len() * 4 == tall && picture.len() * 4 >= wide * tall && spare.len() * 4 >= wide * tall);
        let (picture, spare) = (picture.as_mut_ptr().cast::<u8>(), spare.as_mut_ptr().cast::<u8>());
        const EDGE: usize = 16;
        let mut line = Aligned::default();
        line.resize((SIDE + EDGE * 2) / 4);
        let line = line.as_mut_ptr().cast::<u8>();
        for pass in 0..4 {
            if pass > 0 && steps.iter().all(|step| step[pass] == 0) {
                break;
            }
            // 1 回目は元の絵から、2 回目からは、ぼかした絵から読む
            let (from, stride, above, rows) = if pass == 0 {
                (unsafe { sheet.picture.as_ptr().cast::<u8>().add(first.0) }, sheet.size.0, first.1, sheet.size.1)
            } else {
                (picture.cast_const(), wide, 0, tall)
            };
            for y in 0..tall {
                let d = steps[y / 4][pass] as usize;
                let row = |y: usize| unsafe { from.add(y * stride) };
                let at = above + y;
                let (up, here, down) = (row(at.saturating_sub(d)), row(at), row((at + d).min(rows - 1)));
                for x in (0..wide).step_by(16) {
                    unsafe {
                        let v = L::load_a(here.add(x));
                        L::store_a(spare.add(y * wide + x), if d == 0 { v } else { L::mean8(v, L::mean8(L::load_a(up.add(x)), L::load_a(down.add(x)))) });
                    }
                }
            }
            for y in 0..tall {
                let (from, to, d) = unsafe { (spare.add(y * wide), picture.add(y * wide), steps[y / 4][pass] as usize) };
                unsafe {
                    // 端の外は、端と同じ
                    L::store_a(line, L::all8(*from));
                    L::store_a(line.add(EDGE + wide), L::all8(*from.add(wide - 1)));
                    for x in (0..wide).step_by(16) {
                        L::store_a(line.add(EDGE + x), L::load_a(from.add(x)));
                    }
                    for x in (0..wide).step_by(16) {
                        let at = line.add(EDGE + x);
                        let v = L::load_a(at);
                        L::store_a(to.add(x), if d == 0 { v } else { L::mean8(v, L::mean8(L::load(at.sub(d)), L::load(at.add(d)))) });
                    }
                }
            }
        }
    }
}

// 升ごとに、影があるかを調べる
struct Scan<'a> {
    picture: &'a [u32],
    wide: usize,
    tall: usize,
    busy: &'a mut [u16; SIDE / CELL],
}

impl Job for Scan<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Scan { picture, wide, tall, busy } = self;
        assert!(wide % 16 == 0 && tall % CELL == 0 && picture.len() * 4 >= wide * tall);
        let picture = picture.as_ptr().cast::<u8>();
        let faint = L::all8(3); // これより薄い影は、ないことにする
        for (row, busy) in busy.iter_mut().enumerate().take(tall / CELL) {
            for x in 0..wide / 16 {
                let mut most = L::zero();
                for y in 0..CELL {
                    most = L::max8(most, unsafe { L::load_a(picture.add((row * CELL + y) * wide + x * 16)) });
                }
                let [a, b, c, d] = L::get32(L::subs8(most, faint));
                *busy |= ((a | b != 0) as u16 | ((c | d != 0) as u16) << 1) << (x * 2);
            }
        }
    }
}

// 影の濃さと、日の光の割合から、残る光の絵を作る
struct Blend<'a> {
    picture: &'a [u32],
    wide: usize,
    tall: usize,
    busy: &'a [u16; SIDE / CELL],
    nodes: &'a [[[i16; 4]; NODES]; NODES],
    first: (usize, usize), // 絵の左上の升
    keep: &'a mut [u32],
}

impl Job for Blend<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Blend { picture, wide, tall, busy, nodes, first, keep } = self;
        assert!(wide % CELL == 0 && tall % CELL == 0 && first.0 * CELL + wide <= SIDE && first.1 * CELL + tall <= SIDE && picture.len() * 4 >= wide * tall && keep.len() >= wide * tall);
        let (picture, keep) = (picture.as_ptr().cast::<u8>(), keep.as_mut_ptr());
        let ones = L::all32(!0);
        for y in 0..tall / CELL {
            for x in 0..wide / CELL {
                let to = |row: usize| unsafe { keep.add((y * CELL + row) * wide + x * CELL).cast::<u8>() };
                if busy[y] >> x & 1 == 0 {
                    for row in 0..CELL {
                        unsafe {
                            L::store_a(to(row), ones);
                            L::store_a(to(row).add(16), ones);
                        }
                    }
                    continue;
                }
                // 升の四隅の値を、縦、横の順に混ぜる
                let node = |i: usize, j: usize| unsafe { L::load8(nodes[first.1 + y + j][first.0 + x + i].as_ptr().cast()) };
                let (a, b) = (L::low64(node(0, 0), node(1, 0)), L::low64(node(0, 1), node(1, 1)));
                let fall = L::sar16::<3>(L::sub16(b, a)); // 1 行ごとの変化（左端と右端）
                let mut ends = L::add16(a, L::sar16::<1>(fall));
                for row in 0..CELL {
                    let (left, right) = (L::low64(ends, ends), L::up64(ends, ends));
                    let step = L::sar16::<3>(L::sub16(right, left)); // 1 画素ごとの変化
                    let half = L::sar16::<1>(step);
                    let first = L::add16(left, half);
                    // 2 画素ずつの組
                    let mut drop = L::low64(first, L::add16(first, step));
                    let two = L::add16(step, step);
                    let from = unsafe { picture.add((y * CELL + row) * wide + x * CELL) };
                    let cover = unsafe { L::load8(from) };
                    let cover = L::low8(cover, cover); // 257 倍
                    for (k, four) in [L::low16(cover, cover), L::up16(cover, cover)].into_iter().enumerate() {
                        let parts = [L::low32s(four, four), L::up32s(four, four)].map(|part| {
                            let dark = L::high16(drop, part);
                            drop = L::add16(drop, two);
                            L::shr16::<6>(dark)
                        });
                        unsafe { L::store_a(to(row).add(k * 16), L::xor(L::pack16(parts[0], parts[1]), ones)) };
                    }
                    ends = L::add16(ends, fall);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Corner;

    // 影の濃さが、画素の中を三角形が覆う割合（総当たりで数えたもの）と合う
    #[test]
    fn cover_matches_the_silhouette() {
        let mut seed = 7u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32
        };
        for round in 0..6 {
            // 曲がった筒に、向きがばらばらの三角形を足したもの
            let mut corners = Vec::new();
            let mut faces: Vec<[u16; 3]> = Vec::new();
            let spot = |x: f32, y: f32| Corner { at: v3(x, y, 0.0), normal: v3(0.0, 0.0, 1.0), stuff: 0, shade: 1.0, uv: [0; 2] };
            for i in 0..12 {
                let (a, r) = (i as f32 * 0.5236, 20.0 + round as f32);
                for y in [18.0, 60.0, 90.0] {
                    corners.push(spot(48.0 + r * libm::cosf(a) + y * 0.1, y + 6.0 * libm::sinf(a)));
                }
                for k in 0..2 {
                    let at = |i: u16, k: u16| i % 12 * 3 + k;
                    let (i, k) = (i as u16, k as u16);
                    faces.push([at(i, k), at(i + 1, k), at(i, k + 1)]);
                    faces.push([at(i + 1, k), at(i + 1, k + 1), at(i, k + 1)]);
                }
            }
            for _ in 0..8 {
                let first = corners.len() as u16;
                let (x, y) = (random() * 62.0, random() * 70.0);
                (0..3).for_each(|_| corners.push(spot(x + random() * 30.0, y + random() * 30.0)));
                faces.push([first, first + 1, first + 2]);
                // 1 本の辺に集まる、3 枚目と 4 枚目の面
                corners.push(spot(x + random() * 30.0, y + random() * 30.0));
                faces.extend([[first, first + 1, first + 3], [first + 1, first, first + 3], [first + 1, first, first + 2]]);
            }
            let dots: Vec<[i32; 2]> = corners.iter().map(|c| [(c.at.x * 256.0) as i32, (c.at.y * 256.0) as i32]).collect();
            let mesh = Mesh::new(corners, faces);
            let (wide, tall) = (96, 104);
            assert!(dots.iter().all(|[x, y]| (0..wide as i32 * 256).contains(x) && (0..tall as i32 * 256).contains(y)));
            for cpu in Cpu::every() {
                let mut sums = Aligned::default();
                sums.resize((tall + 2) * wide / 2);
                let at = sums.as_mut_ptr().cast::<i16>();
                folds(&[(0, &mesh)], &dots, &mut Vec::new(), |_| true, |a, b, weight| unsafe { trace(at, wide, a, b, weight) });
                let mut picture = Aligned::default();
                picture.resize(wide * tall / 4);
                cpu.run(Fill { sums: &mut sums, wide, tall, picture: &mut picture });
                assert!(sums.iter().all(|v| *v == 0));
                let got = |x: usize, y: usize| (picture[(y * wide + x) / 4] >> ((x % 4) * 8) & 255) as f32 / 255.0;
                for (x, y) in (0..tall).flat_map(|y| (0..wide).map(move |x| (x, y))) {
                    // 画素の中を 8 × 8 点で調べる
                    let layers = |i: usize, j: usize| {
                        let p = [(x * 256 + i * 32 + 16) as i64, (y * 256 + j * 32 + 16) as i64];
                        mesh.faces.iter().filter(|face| {
                            let [a, b, c] = face.map(|i| dots[i as usize].map(|v| v as i64));
                            let side = |a: [i64; 2], b: [i64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
                            let (u, v, w) = (side(a, b), side(b, c), side(c, a));
                            u > 0 && v > 0 && w > 0 || u < 0 && v < 0 && w < 0
                        }).count()
                    };
                    let sum: usize = (0..64).map(|k| layers(k % 8, k / 8)).sum();
                    let want = (sum as f32 / 64.0).min(1.0);
                    assert!((got(x, y) - want).abs() < 0.30, "{cpu:?} ({x}, {y}) {} {want}", got(x, y));
                }
            }
        }
    }
}
