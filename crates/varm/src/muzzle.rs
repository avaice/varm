// 銃口の火。炎の舌と火の粉の絵を、撃つたびに回して、画面に足す
use crate::lanes::{Job, Lanes};
use crate::light::pack;
use crate::math::{Camera, Vec3, v3};
use crate::objects::Area;
use crate::render::Renderer;
use crate::sight::DEPTH;
use alloc::vec::Vec;

pub const SIDE: usize = 256; // 絵の一辺
pub const STEPS: usize = 5; // 半分ずつ縮めた段の数

// 炎の舌の、向き（ラジアン）、長さ、太さ
const TONGUES: [(f32, f32, f32); 7] = [(-0.17, 0.90, 0.24), (0.88, 0.68, 0.18), (1.75, 0.85, 0.21), (2.43, 0.58, 0.16), (3.83, 0.97, 0.22), (4.61, 0.66, 0.17), (5.60, 0.82, 0.20)];
// 火の粉の、向き、始まり、終わり
const SPARKS: [(f32, f32, f32); 11] = [
    (0.44, 0.41, 0.88), (0.73, 0.41, 0.67), (1.24, 0.48, 0.63), (2.02, 0.37, 0.65), (2.29, 0.36, 0.73), (3.01, 0.43, 0.92),
    (3.31, 0.44, 0.72), (4.31, 0.47, 0.64), (4.51, 0.47, 0.84), (5.08, 0.41, 0.70), (5.96, 0.55, 0.79),
];

// 明るさの 3 乗根の絵を、大きい段から順に。cloud は、上下左右がつながる 128 四方のむら（0〜1）
pub fn picture(cloud: impl Fn(usize, usize) -> (f32, f32)) -> Vec<u32> {
    let noise = |x: f32, y: f32| {
        let (left, top) = (x as usize, y as usize);
        let (fx, fy) = (x - left as f32, y - top as f32);
        let at = |i: usize, k: usize| cloud((left + i) % 128, (top + k) % 128);
        let mix = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        mix(mix(at(0, 0), at(1, 0), fx), mix(at(0, 1), at(1, 1), fx), fy)
    };
    let step = |v: f32| v.clamp(0.0, 1.0);
    let heat = |column: usize, row: usize| {
        let part = |v: usize| ((v as f32 + 0.5) / (SIDE / 2) as f32 - 1.0) * 1.03;
        let (x, y) = (part(column), part(row));
        let far = libm::sqrtf(x * x + y * y);
        if far >= 1.0 {
            return 0.0;
        }
        let (across, down) = (column as f32, row as f32);
        let (a, b) = noise(across * 0.5, down * 0.5);
        let rough = noise(across * 0.75 + 41.0, down * 0.75 + 17.0).0;
        // 真ん中から離れるほど大きく揺らして、炎の形にする
        let sway = 0.26 * step(far * 1.5);
        let (wx, wy) = (x + (a - 0.5) * sway, y + (b - 0.5) * sway);
        let mut body = 0.0;
        for (turn, long, wide) in TONGUES {
            let (c, s) = (libm::cosf(turn), libm::sinf(turn));
            let along = (wx * c + wy * s) / long;
            if along <= 0.0 || along >= 1.0 {
                continue;
            }
            // 根元で細く、少し先で一番太く、先へ行くほど細い
            let half = wide * 1.5 * libm::sqrtf(along + 0.02) * libm::powf(1.0 - along, 0.85) + 1e-4;
            let inside = 1.0 - libm::fabsf(wy * c - wx * s) / half;
            if inside > 0.0 {
                body += libm::powf(inside, 1.3) * 1.35 * (1.0 - along * 0.62);
            }
        }
        let core = libm::expf(-far * far * 34.6) * 2.2 + libm::expf(-far * far * 8.65) * 0.55;
        let mut heat = (core + body * (0.20 + rough * (0.35 + rough * 1.45))) * step((1.0 - far) * 3.0);
        for (turn, from, to) in SPARKS {
            let (c, s) = (libm::cosf(turn), libm::sinf(turn));
            let along = x * c + y * s;
            if along > from && along < to {
                heat += step(1.0 - libm::fabsf(y * c - x * s) * 100.0) * step((along - from) * 9.0) * step((to - along) * 9.0) * 0.8;
            }
        }
        heat + libm::expf(-far * far * 5.67) * 0.16 * step((1.0 - far) * 2.0)
    };
    let mut colors: Vec<Vec3> = (0..SIDE * SIDE).map(|i| {
        let heat = heat(i % SIDE, i / SIDE);
        // 弱い所は赤く、強い所ほど黄色から白になる
        v3((heat * 3.0).min(4.0), heat * (0.24 + heat * 0.52).min(1.0) * 2.2, heat * (0.02 + heat * heat * 0.22).min(1.0) * 1.6)
    }).collect();
    let mut out = Vec::with_capacity(first(STEPS));
    for level in 0..STEPS {
        out.extend(colors.iter().map(|color| pack(*color)));
        let side = SIDE >> level;
        colors = (0..side * side / 4).map(|i| {
            let at = i / (side / 2) * 2 * side + i % (side / 2) * 2;
            (colors[at] + colors[at + 1] + colors[at + side] + colors[at + side + 1]) * 0.25
        }).collect();
    }
    out
}

// 段 level の絵の始まり
pub fn first(level: usize) -> usize {
    (0..level).map(|level| (SIDE >> level) * (SIDE >> level)).sum()
}

// 画面の上での、火の形
#[derive(Clone, Copy)]
pub struct Burst {
    pub at: (f32, f32), // 真ん中（画素）
    pub reach: f32,     // 真ん中から端まで（画素）
    pub across: (f32, f32), // 右へ 1 画素進むごとに、絵（-1〜1）の上で進む量
    pub down: (f32, f32),   // 下へ 1 画素進むごとに、進む量
    pub near: f32, // 1/z。これより手前にある物に隠れる
}

impl Burst {
    // 手に持った銃の火。at は画面の中心からの位置、size は半径（どちらも画面の高さに対する割合）
    pub fn held((width, height): (f32, f32), at: (f32, f32), size: f32, turn: f32) -> Burst {
        let step = 1.0 / (size * height);
        let (c, s) = (libm::cosf(turn) * step, libm::sinf(turn) * step);
        Burst { at: (width * 0.5 + at.0 * height, height * 0.5 + at.1 * height), reach: size * height, across: (c, s), down: (-s, c), near: f32::MAX }
    }

    // ほかの人の銃の火。place は銃口の、画面の上の位置と 1/z。size は、そこでの半径（画素）。横から見るほど、銃の向き way へ伸びる
    pub fn seen(camera: &Camera, place: (f32, f32, f32), way: Vec3, size: f32, turn: f32) -> Burst {
        let side = (way.dot(camera.right), -way.dot(camera.up));
        let long = libm::sqrtf(side.0 * side.0 + side.1 * side.1);
        let (x, y) = if long > 1e-3 { (side.0 / long, side.1 / long) } else { (1.0, 0.0) };
        let stretch = 1.0 + long * 0.7;
        // 画素のずれを、銃の向きの成分（伸ばす）と、横の成分に分けてから、絵の上で回す
        let (c, s) = (libm::cosf(turn) / size, libm::sinf(turn) / size);
        let turned = |along: f32, off: f32| (along * c - off * s, along * s + off * c);
        Burst {
            at: (place.0 + x * long * size * 0.45, place.1 + y * long * size * 0.45),
            reach: size * stretch,
            across: turned(x / stretch, -y),
            down: turned(y / stretch, x),
            near: place.2,
        }
    }

    // 使う絵の段。絵の 1 点が、画面の 1 画素に近いもの
    pub fn level(&self) -> usize {
        let texels = libm::sqrtf(self.across.0 * self.across.0 + self.across.1 * self.across.1) * (SIDE as f32 * 0.5);
        (0..STEPS - 1).find(|level| texels < 1.4 * (1 << level) as f32).unwrap_or(STEPS - 1)
    }
}

struct Flare<'a> {
    area: Area<'a>,
    burst: Burst,
    picture: &'a [u32], // side 四方
    side: usize,
    power: f32, // 明るさの 3 乗根
}

impl Job for Flare<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        let Flare { mut area, burst: Burst { at, across, down, near, .. }, picture, side, power } = self;
        assert!(picture.len() == side * side && side <= SIDE);
        let all = L::allf;
        let order = L::order();
        let (limit, stride) = (L::all32((side as i32 - 2) << 16 | (side as i32 - 2)), L::all32((side as i32) << 16 | 1));
        let (above, below) = (picture.as_ptr(), picture[side..].as_ptr());
        let columns = area.columns();
        let ramp = L::setf([0.5, 1.5, 2.5, 3.5]);
        let power = L::all16((power * 65535.0) as u16 as i16);
        let near = all((near as f64 * DEPTH as f64).min(1e30) as f32);
        // 絵の -1〜1 を、1/128 点の刻みに直す。絵の外は、ふちの点（黒）で止まる
        let half = side as f32 * 0.5;
        area.rows(|y, line, depth| {
            let py = y as f32 + 0.5 - at.1;
            let (u, v) = ((py * down.0 + 1.0) * half - 0.5, (py * down.1 + 1.0) * half - 0.5);
            for x in columns.clone() {
                let px = L::addf(all(x as f32 - at.0), ramp);
                let fixed = |start: f32, step: f32| L::whole(L::mulf(L::addf(all(start), L::mulf(px, all(step * half))), all(128.0)));
                let (u, v) = (fixed(u, across.0), fixed(v, across.1));
                let spot = L::or(L::and(u, L::all32(0xFFFF)), L::shl32::<16>(v));
                unsafe {
                    let color = L::four(above, below, spot, limit, stride, order, None);
                    let color = L::pack16(L::high16(L::low8(color, L::zero()), power), L::high16(L::up8(color, L::zero()), power));
                    let color = L::and(color, L::moref(near, L::small(L::load_a(depth.add(x).cast()))));
                    let to = line.add(x).cast();
                    L::store_a(to, L::glow(L::load_a(to), color));
                }
            }
        });
    }
}

impl Renderer {
    pub(crate) fn burst(&mut self, burst: Burst, power: f32) {
        let ((x, y), reach, cpu) = (burst.at, burst.reach, self.cpu);
        self.veil([x - reach, x + reach, y - reach, y + reach], burst.near);
        let props = core::mem::take(&mut self.props);
        if let (Some(props), Some(area)) = (&props, self.area((x - reach, x + reach), (y - reach, y + reach))) {
            let level = burst.level();
            let side = SIDE >> level;
            cpu.run(Flare { area, burst, picture: &props.flare[first(level)..][..side * side], side, power: libm::cbrtf(power.clamp(0.0, 1.0)) });
        }
        self.props = props;
    }

    // 手に持った銃の火。at は画面の中心からの位置、size は半径（どちらも画面の高さに対する割合）
    pub fn flash(&mut self, at: (f32, f32), size: f32, turn: f32, power: f32) {
        self.outline();
        self.burst(Burst::held((self.width as f32, self.height as f32), at, size, turn), power);
    }

    // ほかの人の銃の火。way は銃の向き、size は半径（m）
    pub fn blaze(&mut self, camera: &Camera, at: Vec3, way: Vec3, size: f32, turn: f32, power: f32) {
        let Some(place) = self.project(camera, at) else { return };
        let size = (size * place.2 / self.pitch()).clamp(1.5, self.height as f32);
        self.burst(Burst::seen(camera, place, way, size, turn), power);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burst_stays_inside_its_square() {
        let camera = Camera::new(v3(0.0, 1.6, 0.0), 0.0, 0.0);
        for (i, way) in [camera.right, camera.up * -1.0, camera.forward, (camera.right + camera.up + camera.forward).unit()].into_iter().enumerate() {
            let burst = Burst::seen(&camera, (500.0, 300.0, 0.25), way, 20.0, i as f32);
            // 四角の外では、絵も終わっている
            for k in 0..64 {
                let turn = k as f32 * 0.1;
                let (x, y) = (libm::cosf(turn) * burst.reach * 1.01, libm::sinf(turn) * burst.reach * 1.01);
                let (u, v) = (x * burst.across.0 + y * burst.down.0, x * burst.across.1 + y * burst.down.1);
                assert!(u * u + v * v > 1.0, "{i} {k}: {u} {v}");
            }
        }
        let sizes = [300.0, 100.0, 50.0, 25.0, 12.0, 3.0].map(|size| Burst::seen(&camera, (0.0, 0.0, 1.0), camera.forward, size, 0.3).level());
        assert_eq!(sizes, [0, 0, 1, 2, 3, 4]);
    }

    #[test]
    fn picture_is_dark_at_the_edge() {
        let picture = picture(|x, y| ((x * 7 + y * 13) as f32 % 11.0 / 11.0, 0.5));
        assert_eq!(picture.len(), first(STEPS));
        for level in 0..STEPS {
            let side = SIDE >> level;
            let part = &picture[first(level)..][..side * side];
            // 縮めた絵の端には、すぐ内側の火が少しだけ混ざる
            let edge = (0..side).flat_map(|i| [part[i], part[i * side], part[i * side + side - 1], part[side * side - 1 - i]]).map(|v| v >> 16 & 0xFF).max().unwrap();
            assert!(edge <= [0, 0, 24, 24, 48][level], "{level}: {edge}");
            assert!(part[side * side / 2 + side / 2] & 0xFF > 0xC0);
        }
    }
}
