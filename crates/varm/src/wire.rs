// 読み込み画面で回す、マップのワイヤーフレーム
use crate::math::{Vec3, v3};
use crate::screen::Screen;
use alloc::vec::Vec;

const SPEED: f32 = 0.085; // 回る速さ（ラジアン/秒）
const PITCH: f32 = 0.055; // 見下ろす角度（ラジアン）
const AWAY: f32 = 1.18; // 目から真ん中までの距離。マップの半径が 1
const COLOR: u32 = 0x003B_BBD0;

pub struct Wire(Vec<[Vec3; 2]>); // 線の端。地面の中央が原点で、水平半径が 1

impl Wire {
    pub fn new(mut edges: Vec<[Vec3; 2]>) -> Wire {
        let points = || edges.iter().flatten();
        let (min, max) = points().fold((v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9)), |(min, max), p| {
            (v3(min.x.min(p.x), min.y.min(p.y), min.z.min(p.z)), v3(max.x.max(p.x), max.y.max(p.y), max.z.max(p.z)))
        });
        let center = v3((min.x + max.x) * 0.5, min.y, (min.z + max.z) * 0.5);
        let radius = points().map(|p| libm::hypotf(p.x - center.x, p.z - center.z)).fold(1e-3, f32::max);
        // 低層の街でも壁面が見えるよう、高さだけ少し誇張する。
        let stretch = (radius * 0.48 / (max.y - min.y).max(0.01)).clamp(1.0, 2.2);
        for p in edges.iter_mut().flatten() {
            *p = (*p - center) * (1.0 / radius);
            p.y *= stretch;
        }
        Wire(edges)
    }

    // 始めてから seconds 秒の向きで、middle を真ん中に半径 size 画素ほどで描く
    pub fn draw(&self, screen: &mut Screen, seconds: f32, middle: (f32, f32), size: f32, width: f32) {
        let (turn, tilt) = ((libm::sinf(seconds * SPEED - 0.28), libm::cosf(seconds * SPEED - 0.28)), (libm::sinf(PITCH), libm::cosf(PITCH)));
        let project = |p: Vec3| {
            let (x, z) = (p.x * turn.1 + p.z * turn.0, p.z * turn.1 - p.x * turn.0);
            let y = p.y - 0.17;
            let (y, z) = (y * tilt.1 + z * tilt.0, z * tilt.1 - y * tilt.0);
            let scale = size * AWAY / (AWAY + z).max(0.12);
            (middle.0 + x * scale, middle.1 - y * scale, z)
        };
        for edge in &self.0 {
            let [a, b] = edge.map(project);
            // 奥の線ほど薄くする
            let near = (0.5 - (a.2 + b.2) * 0.25).clamp(0.0, 1.0);
            let cover = 0.41 + 0.67 * near;
            for (w, alpha) in [(width * 4.0, cover * 0.14), (width, cover)] {
                line(screen, (a.0, a.1), (b.0, b.1), w, alpha);
            }
        }
    }
}

// 幅 width 画素の線。長い方の軸に沿って進み、短い方は線に掛かる割合で塗る
fn line(screen: &mut Screen, a: (f32, f32), b: (f32, f32), width: f32, cover: f32) {
    let steep = (b.1 - a.1).abs() > (b.0 - a.0).abs();
    let flip = |p: (f32, f32)| if steep { (p.1, p.0) } else { p };
    let (a, b) = (flip(a), flip(b));
    let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) };
    let slope = (b.1 - a.1) / (b.0 - a.0).max(1e-6);
    let half = width * 0.5 * libm::sqrtf(1.0 + slope * slope);
    let limit = if steep { screen.height } else { screen.width } as f32;
    let (from, to) = (libm::roundf(a.0.max(0.0)) as usize, libm::roundf(b.0.min(limit)).max(0.0) as usize);
    for i in from..to {
        let at = a.1 + (i as f32 + 0.5 - a.0) * slope;
        let (low, high) = ((at - half).max(0.0), at + half);
        let mut j = libm::floorf(low);
        while j < high {
            let part = high.min(j + 1.0) - low.max(j);
            if part > 0.0 {
                let (x, y) = if steep { (j as usize, i) } else { (i, j as usize) };
                screen.blend(x, y, COLOR, cover * part);
            }
            j += 1.0;
        }
    }
}
