// マップの上に重ねる、動く物の描画。Renderer::draw の後に呼ぶ
use crate::light::{decode, encode, pack};
use crate::math::{Camera, Vec3, v3};
use crate::render::{DEPTH, DONE, NEAR, Renderer, SKY, deepen, first};
use crate::simd::mix;
use crate::sprite::{Disc, OFF, Sprite};
use crate::work::{Alone, BAND, Workers};
use alloc::vec;
use alloc::vec::Vec;

// 透けることのある画像と、その縮小版。画素は 0xAARRGGBB（色は light::encode した値）
pub struct Picture {
    pub width: usize,
    pub height: usize,
    levels: Vec<Vec<u32>>,
}

impl Picture {
    // 幅も高さも 2 の累乗の 16 倍以上
    pub fn new(width: usize, height: usize, pixels: Vec<u32>) -> Picture {
        assert!(width % 16 == 0 && height % 16 == 0 && pixels.len() == width * height);
        let mut picture = Picture { width, height, levels: vec![pixels] };
        picture.shrink();
        picture
    }

    pub fn pixels(&self) -> &[u32] {
        &self.levels[0]
    }

    // 画素を書き換え、縮小版にも反映する
    pub fn change(&mut self, change: impl FnOnce(&mut [u32])) {
        change(&mut self.levels[0]);
        self.shrink();
    }

    fn shrink(&mut self) {
        self.levels.truncate(1);
        for level in 1..5 {
            let from = &self.levels[level - 1];
            let (width, height, stride) = (self.width >> level, self.height >> level, self.width >> (level - 1));
            let pixels = (0..width * height).map(|i| {
                let at = i / width * 2 * stride + i % width * 2;
                average([from[at], from[at + 1], from[at + stride], from[at + stride + 1]])
            }).collect();
            self.levels.push(pixels);
        }
    }
}

// 4 点の平均。色は、見えている分だけを平均する
pub fn average(four: [u32; 4]) -> u32 {
    let cover: u32 = four.iter().map(|p| p >> 24).sum();
    if cover == 0 {
        return 0;
    }
    let channel = |shift: u32| four.iter().map(|p| (p >> shift & 255) * (p >> 24)).sum::<u32>() / cover;
    (cover / 4) << 24 | channel(16) << 16 | channel(8) << 8 | channel(0)
}

// 画素の色に掛ける明るさ（256 で等倍）
#[derive(Clone, Copy)]
pub struct Tint([u32; 3]);

impl Tint {
    pub fn factors(self) -> [f32; 3] {
        self.0.map(|v| v as f32 / 256.0)
    }

    // 色は 3 乗根で詰めてあるので、掛ける明るさも 3 乗根にする
    pub fn new(light: Vec3) -> Tint {
        Tint([light.x, light.y, light.z].map(|v| (libm::cbrtf(v.clamp(0.0, 3.0)) * 256.0) as u32))
    }

    fn apply(self, p: u32) -> u32 {
        let channel = |shift: u32, i: usize| ((p >> shift & 255) * self.0[i] >> 8).min(255) << shift;
        channel(16, 0) | channel(8, 1) | channel(0, 2)
    }
}

// 詰めた色のまま光を足すための表。sums[a << 8 | b] は、a と b の明るさの和
pub struct Sums(Vec<u8>);

impl Sums {
    pub fn new() -> Sums {
        Sums((0..1u32 << 16).map(|i| encode(decode((i >> 8) as u8) + decode(i as u8))).collect())
    }

    fn add(&self, a: u32, b: u32) -> u32 {
        let channel = |shift: u32| (self.0[((a >> shift & 255) << 8 | b >> shift & 255) as usize] as u32) << shift;
        channel(16) | channel(8) | channel(0)
    }
}

// 明るさを part 倍（256 で等倍）にした色
fn dim(color: u32, part: u32) -> u32 {
    let root = (libm::cbrtf(part as f32 / 256.0) * 256.0) as u32;
    mix(0, color, root)
}

// 平らな絵。origin から s の向きに横、t の向きに縦が並ぶ
pub struct Panel<'a> {
    pub picture: &'a Picture,
    pub origin: Vec3,
    pub s: Vec3, // 絵の幅の分の長さ
    pub t: Vec3,
    pub tint: Tint,
    pub solid: bool, // 後から描く物を隠す
}

// 煙のムラ。上下左右がつながる 64×64 の模様
static CLOUD: [u8; 64 * 64] = cloud();

const fn cloud() -> [u8; 64 * 64] {
    const fn hash(x: usize, y: usize, seed: u32) -> i32 {
        let v = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_147_483_647);
        let v = (v ^ v >> 13).wrapping_mul(1_274_126_177);
        ((v ^ v >> 16) & 255) as i32
    }
    let mut out = [0; 64 * 64];
    let mut i = 0;
    while i < out.len() {
        let (x, y) = (i % 64, i / 64);
        let (mut sum, mut cell, mut share) = (0, 16, 128);
        while cell > 2 {
            let (count, ax, ay) = (64 / cell, x / cell, y / cell);
            let (fx, fy, c) = ((x % cell) as i32, (y % cell) as i32, cell as i32);
            let (bx, by) = ((ax + 1) % count, (ay + 1) % count);
            let top = hash(ax, ay, cell as u32) * (c - fx) + hash(bx, ay, cell as u32) * fx;
            let low = hash(ax, by, cell as u32) * (c - fx) + hash(bx, by, cell as u32) * fx;
            sum += (top * (c - fy) + low * fy) / (c * c) * share;
            cell /= 2;
            share /= 2;
        }
        out[i] = (sum / 224) as u8;
        i += 1;
    }
    out
}

impl Renderer {
    fn depth_row(&mut self, y: usize) {
        if !core::mem::replace(&mut self.deep[y], true) {
            deepen(&mut self.depth[y * self.width..][..self.width], &self.rows[y], &self.setups, y);
        }
    }

    // min と max を角とする箱が、マップの面に全部隠れているか。draw の後に呼ぶ
    pub fn hidden(&self, camera: &Camera, min: Vec3, max: Vec3) -> bool {
        let (mut left, mut right, mut top, mut bottom, mut near) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN, 0.0f32);
        for i in 0..8 {
            let pick = |bit: usize, a: f32, b: f32| if i >> bit & 1 == 0 { a } else { b };
            let Some((x, y, w)) = self.project(camera, v3(pick(0, min.x, max.x), pick(1, min.y, max.y), pick(2, min.z, max.z))) else { return false };
            (left, right, top, bottom, near) = (left.min(x), right.max(x), top.min(y), bottom.max(y), near.max(w));
        }
        let (from, to) = (first(left, self.width), first(right, self.width));
        (first(top, self.height)..first(bottom, self.height)).all(|y| {
            // 区間は左から並んでいて、間が空いていれば、そこは空
            let mut x = from;
            for span in &self.rows[y] {
                let (a, b) = ((span.from as usize).max(from), (span.to as usize).min(to));
                if a >= b {
                    continue;
                }
                let (at, step) = self.setups[span.face as usize].w.row(y);
                if a > x || at + step * a as f32 <= near || at + step * (b - 1) as f32 <= near {
                    return false;
                }
                x = b;
            }
            x >= to
        })
    }

    // 画面の上の位置と 1/z。目の近くか後ろなら None
    pub fn project(&self, camera: &Camera, p: Vec3) -> Option<(f32, f32, f32)> {
        let p = p - camera.eye;
        let z = p.dot(camera.forward);
        if z < NEAR {
            return None;
        }
        let scale = 1.0 / (z * self.pitch());
        Some((self.width as f32 * 0.5 + p.dot(camera.right) * scale, self.height as f32 * 0.5 - p.dot(camera.up) * scale, 1.0 / z))
    }

    pub fn panel(&mut self, camera: &Camera, panel: &Panel) {
        // 手前の面で切ってから、画面に写す
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(s, t)| {
            let p = panel.origin + panel.s * s + panel.t * t - camera.eye;
            v3(p.dot(camera.right), p.dot(camera.up), p.dot(camera.forward))
        });
        let scale = 1.0 / self.pitch();
        let mut points: Vec<(f32, f32)> = Vec::with_capacity(5);
        let mut add = |p: Vec3| points.push((self.width as f32 * 0.5 + p.x / p.z * scale, self.height as f32 * 0.5 - p.y / p.z * scale));
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            if a.z >= NEAR {
                add(a);
            }
            if (a.z >= NEAR) != (b.z >= NEAR) {
                add(a + (b - a) * ((NEAR - a.z) / (b.z - a.z)));
            }
        }
        if points.len() < 3 {
            return;
        }

        // 画素 (x, y) の先の点は eye + ray / w。w と s/z、t/z は x, y の一次式
        let normal = panel.s.cross(panel.t);
        let away = normal.dot(camera.eye - panel.origin);
        if away.abs() < 1e-5 {
            return;
        }
        let along = |axis: Vec3| {
            let (x, y) = (axis.dot(camera.right) / scale, -axis.dot(camera.up) / scale);
            (x, y, axis.dot(camera.forward) - x * self.width as f32 * 0.5 - y * self.height as f32 * 0.5)
        };
        let n = along(normal);
        let w = (-n.0 / away, -n.1 / away, -n.2 / away);
        let offset = camera.eye - panel.origin;
        let mapped = |axis: Vec3| {
            let axis = axis * (1.0 / axis.dot(axis));
            let (l, k) = (along(axis), axis.dot(offset));
            (l.0 + w.0 * k, l.1 + w.1 * k, l.2 + w.2 * k)
        };
        let (s, t) = (mapped(panel.s), mapped(panel.t));

        let (high, low) = points.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        for y in first(high, self.height)..first(low, self.height) {
            let center = y as f32 + 0.5;
            let (mut left, mut right) = (f32::MAX, f32::MIN);
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                if (a.1 <= center) != (b.1 <= center) {
                    let x = a.0 + (center - a.1) * (b.0 - a.0) / (b.1 - a.1);
                    (left, right) = (left.min(x), right.max(x));
                }
            }
            let (from, to) = (first(left, self.width), first(right, self.width));
            if from >= to {
                continue;
            }
            self.depth_row(y);
            let row = |l: (f32, f32, f32)| l.2 + l.1 * center + l.0 * 0.5;
            let (w0, s0, t0) = (row(w), row(s), row(t));
            // 絵の細かさは、この行の真ん中に合わせる
            let z = 1.0 / (w0 + w.0 * ((from + to) / 2) as f32).max(1e-6);
            let texels = panel.picture.height as f32 / panel.t.length() * z / scale;
            let level = ((texels * core::f32::consts::SQRT_2).max(1.0).to_bits() >> 23) as usize - 127;
            let level = level.min(panel.picture.levels.len() - 1);
            let (pixels, wide, tall) = (&panel.picture.levels[level], panel.picture.width >> level, panel.picture.height >> level);
            for x in from..to {
                let at = y * self.width + x;
                let w = w0 + w.0 * x as f32;
                if ((w * (1.002 * DEPTH)) as u32) < self.depth[at] {
                    continue;
                }
                let z = 1.0 / w;
                let fixed = |v: f32, size: usize| ((v * z * size as f32 - 0.5) * 256.0).clamp(0.0, ((size - 1) * 256 - 1) as f32) as usize;
                let (u, v) = (fixed(s0 + s.0 * x as f32, wide), fixed(t0 + t.0 * x as f32, tall));
                let i = (v >> 8) * wide + (u >> 8);
                let p = blend([pixels[i], pixels[i + 1], pixels[i + wide], pixels[i + wide + 1]], (u & 255) as u32, (v & 255) as u32);
                let cover = p >> 24;
                if cover == 0 {
                    continue;
                }
                self.pixels[at] = mix(self.pixels[at], panel.tint.apply(p), cover + (cover >> 7));
                if panel.solid && cover > 127 {
                    self.depth[at] = (w * DEPTH) as u32;
                    self.owners[at] = SKY | DONE;
                }
            }
        }
    }

    // ふちのぼけた丸。light なら光として足す
    pub fn disc(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, light: bool) {
        let Some((cx, cy, w)) = self.project(camera, at) else { return };
        let size = (radius * w / self.pitch()).clamp(0.7, self.height as f32);
        let color = pack(color);
        let cover = (cover * 256.0) as u32;
        let near = (w * DEPTH) as u32;
        for y in first(cy - size, self.height)..first(cy + size, self.height) {
            self.depth_row(y);
            for x in first(cx - size, self.width)..first(cx + size, self.width) {
                let i = y * self.width + x;
                if near < self.depth[i] {
                    continue;
                }
                let (dx, dy) = ((x as f32 + 0.5 - cx) / size, (y as f32 + 0.5 - cy) / size);
                let part = (1.0 - dx * dx - dy * dy).max(0.0);
                let part = (part * part * cover as f32) as u32;
                self.pixels[i] = if light { self.sums.add(self.pixels[i], dim(color, part)) } else { mix(self.pixels[i], color, part) };
            }
        }
    }

    // 煙。いくつかの球を重ね、目から見て通り抜ける長さだけ濃くする。2×2 画素ごとに 1 回だけ計る
    pub fn smoke(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, age: f32, workers: &impl Workers) {
        const LUMPS: [(Vec3, f32, f32); 5] = [
            (v3(0.55, -0.10, 0.20), 0.62, 0.92), (v3(-0.45, 0.05, 0.40), 0.66, 1.05), (v3(-0.15, 0.00, -0.55), 0.64, 0.96),
            (v3(0.15, 0.45, 0.05), 0.60, 1.14), (v3(0.0, 0.0, 0.0), 0.94, 1.0),
        ];
        // 中にいるときは、真ん中の球だけで画面が埋まる
        let inside = (camera.eye - at).length() < radius * 0.7;
        let pitch = self.pitch();
        let (middle_x, middle_y) = (self.width as f32 * 0.5, self.height as f32 * 0.5);
        let (mut left, mut right, mut top, mut bottom) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        // 目から見た球の位置、目からの距離の 2 乗 - 半径の 2 乗、濃さ、明るさ
        let mut balls = [(v3(0.0, 0.0, 0.0), 0.0, 0.0, 0.0); LUMPS.len()];
        let mut count = 0;
        for (place, size, shade) in LUMPS.into_iter().skip(if inside { 4 } else { 0 }) {
            let size = size * radius;
            let out = camera.eye - (at + place * radius);
            let ahead = -out.dot(camera.forward);
            if ahead < -size {
                continue;
            }
            if ahead > size * 1.2 {
                // 球の端は、真ん中の距離で計るより少し外に映る
                let reach = size / (ahead - size) / pitch;
                let (x, y) = (middle_x - out.dot(camera.right) / ahead / pitch, middle_y + out.dot(camera.up) / ahead / pitch);
                (left, right, top, bottom) = (left.min(x - reach), right.max(x + reach), top.min(y - reach), bottom.max(y + reach));
            } else {
                (left, right, top, bottom) = (0.0, self.width as f32, 0.0, self.height as f32);
            }
            balls[count] = (out, out.dot(out) - size * size, 9.0 / (size * size), shade);
            count += 1;
        }
        let balls = &balls[..count];
        let paint = pack(color * 1.14);
        let center = camera.eye - at;
        let (width, height) = (self.width, self.height);
        let (left, right, top, bottom) = (first(left, width) & !1, first(right, width), first(top, height) & !1, first(bottom, height));
        // 帯ごとに分けて塗る。BAND は偶数なので、2 行の組は帯をまたがない
        let (rows, setups, size) = (&self.rows, &self.setups, width * BAND);
        let strips = self.pixels.chunks_mut(size).zip(self.depth.chunks_mut(size)).zip(self.deep.chunks_mut(BAND)).enumerate();
        let strips: Vec<_> = strips.filter(|(band, _)| band * BAND < bottom && (band + 1) * BAND > top).collect();
        let paint_strip = |(band, ((pixels, depth), deep)): (usize, ((&mut [u32], &mut [u32]), &mut [bool]))| {
            let base = band * BAND;
            let lines = deep.len().min(bottom - base);
            let mut y = top.max(base) - base;
            while y < lines {
                let up = (middle_y - (base + y) as f32 - 1.0) * pitch;
                let (row, side) = (camera.forward + camera.up * up, camera.right);
                let row_long = 1.0 + up * up;
                let mut outs = [(0.0, 0.0); LUMPS.len()];
                for (out, ball) in outs.iter_mut().zip(balls) {
                    *out = (row.dot(ball.0), side.dot(ball.0));
                }
                // 下の行と右の列がなければ、同じ画素を指す
                let low = if y + 1 < deep.len() { width } else { 0 };
                for y in y..y + 1 + (low != 0) as usize {
                    if !core::mem::replace(&mut deep[y], true) {
                        deepen(&mut depth[y * width..][..width], &rows[base + y], setups, base + y);
                    }
                }
                let mut x = left;
                while x < right {
                    let side_step = (x + 1 < width) as usize;
                    let at = y * width + x;
                    let cells = [at, at + side_step, at + low, at + low + side_step];
                    x += 2;
                    // 4 画素のうち一番奥の面までを、煙の通る長さにする
                    let wall = cells.map(|i| depth[i]).into_iter().min().unwrap_or(0);
                    let limit = if wall > 671 { DEPTH / wall as f32 } else { f32::MAX };
                    let over = (x as f32 - 1.0 - middle_x) * pitch;
                    let long = row_long + over * over;
                    let flat = 1.0 / long;
                    let (mut front, mut lengths) = (f32::MAX, [0.0; LUMPS.len()]);
                    for ((length, ball), (row_out, side_out)) in lengths.iter_mut().zip(balls).zip(outs) {
                        let b = row_out + side_out * over;
                        let root = b * b - long * ball.1;
                        if root <= 0.0 {
                            continue;
                        }
                        let root = libm::sqrtf(root);
                        let (near, far) = (((-b - root) * flat).max(0.0), ((root - b) * flat).min(limit));
                        if far > near {
                            front = front.min(near);
                            *length = (far - near) * (far - near) * long * ball.2;
                        }
                    }
                    if front == f32::MAX {
                        continue;
                    }
                    // 入る所の高さとムラで、明るさと濃さを変える
                    let p = center + (row + side * over) * front;
                    let (u, v) = ((p.x + p.z * 0.6) * 11.0 + age * 1.5, (p.y + p.z * 0.45) * 11.0 - age * 2.5);
                    let spot = CLOUD[(v as i32 & 63) as usize * 64 + (u as i32 & 63) as usize] as f32 * (1.0 / 255.0);
                    let grain = 0.15 + spot * spot * 3.0;
                    let (mut through, mut lit, mut sum) = (1.0, 0.0, 1e-6);
                    for (length, ball) in lengths.iter().zip(balls) {
                        let dense = length * grain;
                        through *= 1.0 + dense;
                        lit += dense * ball.3;
                        sum += dense;
                    }
                    let part = (((1.0 - 1.0 / through) * 1.08).min(1.0) * cover * 256.0) as u32;
                    let shade = (0.72 + p.y / radius * 0.10 + spot * 0.24).clamp(0.0, 1.0) * lit / (sum * 1.14);
                    let color = mix(0, paint, (shade * 256.0) as u32);
                    // 煙より手前の面には塗らない。同じ画素は 1 回だけ
                    let near = if front > 0.0 { (DEPTH / front) as u32 } else { u32::MAX };
                    for (k, i) in cells.into_iter().enumerate() {
                        if (k & 1 == 0 || side_step != 0) && (k < 2 || low != 0) && depth[i] <= near {
                            pixels[i] = mix(pixels[i], color, part);
                        }
                    }
                }
                y += 2;
            }
        };
        // 狭ければ、分ける手間の方が掛かる
        if (bottom.saturating_sub(top)) * right.saturating_sub(left) < size * 2 {
            Alone.each(strips, paint_strip);
        } else {
            workers.each(strips, paint_strip);
        }
    }

    // 光る線。太さは画面の高さに対する割合
    pub fn streak(&mut self, camera: &Camera, from: Vec3, to: Vec3, width: f32, color: Vec3) {
        // 手前の面で切る
        let depth = |p: Vec3| (p - camera.eye).dot(camera.forward) - NEAR * 1.01;
        let (mut from, mut to) = (from, to);
        let (a, b) = (depth(from), depth(to));
        if a <= 0.0 && b <= 0.0 {
            return;
        }
        if a < 0.0 {
            from = from + (to - from) * (a / (a - b));
        } else if b < 0.0 {
            to = to + (from - to) * (b / (b - a));
        }
        let (Some(a), Some(b)) = (self.project(camera, from), self.project(camera, to)) else { return };
        let half = (width * self.height as f32).max(0.8);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = (dx * dx + dy * dy).max(1e-3);
        let color = pack(color);
        for y in first(a.1.min(b.1) - half, self.height)..first(a.1.max(b.1) + half, self.height) {
            // この行で線に近い所だけを調べる
            let center = y as f32 + 0.5;
            let (mut left, mut right) = (a.0.min(b.0) - half, a.0.max(b.0) + half);
            if dy.abs() > 1.0 {
                let x = a.0 + (center - a.1) / dy * dx;
                let reach = half * libm::sqrtf(length) / dy.abs() + 1.0;
                (left, right) = (left.max(x - reach), right.min(x + reach));
            }
            self.depth_row(y);
            for x in first(left, self.width)..first(right, self.width) {
                let (px, py) = (x as f32 + 0.5 - a.0, center - a.1);
                let t = ((px * dx + py * dy) / length).clamp(0.0, 1.0);
                let i = y * self.width + x;
                if (((a.2 + (b.2 - a.2) * t) * DEPTH) as u32) < self.depth[i] {
                    continue;
                }
                let (ex, ey) = (px - dx * t, py - dy * t);
                let part = (1.0 - (ex * ex + ey * ey) / (half * half)).max(0.0);
                if part > 0.0 {
                    self.pixels[i] = self.sums.add(self.pixels[i], dim(color, (part * 256.0) as u32));
                }
            }
        }
    }

    // 銃口の火。at は画面の中心からの位置、size は半径（どちらも画面の高さに対する割合）
    pub fn flash(&mut self, at: (f32, f32), size: f32, turn: f32, power: f32) {
        let tall = self.height as f32;
        let (cx, cy, size) = (self.width as f32 * 0.5 + at.0 * tall, tall * 0.5 + at.1 * tall, size * tall);
        for y in first(cy - size, self.height)..first(cy + size, self.height) {
            for x in first(cx - size, self.width)..first(cx + size, self.width) {
                let (dx, dy) = ((x as f32 + 0.5 - cx) / size, (y as f32 + 0.5 - cy) / size);
                let far = libm::sqrtf(dx * dx + dy * dy);
                if far >= 1.0 {
                    continue;
                }
                let angle = libm::atan2f(dy, dx) * 2.5 + turn;
                let ray = libm::fabsf(libm::cosf(angle));
                let ray = ray * ray * ray * ray * (0.75 + 0.25 * libm::cosf(angle * 0.8));
                let fade = 1.0 - far;
                let heat = fade * fade * fade * (0.035 / (far * far + 0.02) + ray * 1.3 / (far * 4.0 + 0.4)) * power;
                let color = pack(v3(heat * 2.6, heat * (0.5 + heat).min(1.0) * 1.7, heat * heat.min(1.0) * 0.8));
                let i = y * self.width + x;
                self.pixels[i] = self.sums.add(self.pixels[i], color);
            }
        }
    }

    // 手に持った銃。shift は画面の高さに対する割合でのずれ、zoom は大きさ
    // 手に持った物を描く。turn は、絵の中のレコードが回った角度（1 周 256）
    pub fn held(&mut self, gun: &Held, shift: (f32, f32), zoom: f32, tint: Tint, turn: u8) {
        let scale = self.height as f32 * zoom / gun.sprite.unit; // 絵の 1 画素が、画面で何画素になるか
        let small = scale < 0.71;
        let (pixels, wide, tall, scale) = if small { (&gun.half, gun.sprite.width / 2, gun.sprite.height / 2, scale * 2.0) } else { (&gun.sprite.pixels, gun.sprite.width, gun.sprite.height, scale) };
        let disc = if small { gun.half_disc.as_ref() } else { gun.sprite.disc.as_ref() };
        // ラベルの画素は、回った分だけずらした模様の色にする
        let spin = |p: u32, x: usize, y: usize| match disc.map(|disc| disc.spot(x, y)) {
            Some(spot) if spot != OFF => paint(p, gun.label[((spot >> 8) as u8).wrapping_add(turn) as usize * 32 + (spot & 255) as usize / 8]),
            _ => p,
        };
        let place = |at: f32, shift: f32, size: usize| size as f32 * 0.5 + at * self.height as f32 * zoom / gun.sprite.unit + shift * self.height as f32;
        let (left, top) = (place(gun.sprite.at.0, shift.0, self.width), place(gun.sprite.at.1, shift.1, self.height));
        let step = (65536.0 / scale) as i32;
        let start = |pixel: usize, edge: f32| (((pixel as f32 + 0.5 - edge) / scale - 0.5) * 65536.0) as i32;
        let (from, to) = (first(left, self.width), first(left + wide as f32 * scale, self.width));
        for y in first(top, self.height)..self.height {
            // 絵の下は画面の外に続いているので、はみ出したら一番下の行を使う
            let v = start(y, top).clamp(0, ((tall as i32 - 1) << 16) - 1);
            let rows = &pixels[(v >> 16) as usize * wide..][..wide * 2];
            let mut u = start(from, left);
            for x in from..to {
                let at = u.clamp(0, ((wide as i32 - 1) << 16) - 1);
                u += step;
                let i = (at >> 16) as usize;
                let mut four = [rows[i], rows[i + 1], rows[i + wide], rows[i + wide + 1]];
                if (four[0] | four[1] | four[2] | four[3]) >> 24 == 0 {
                    continue;
                }
                if disc.is_some() {
                    let row = (v >> 16) as usize;
                    four = [spin(four[0], i, row), spin(four[1], i + 1, row), spin(four[2], i, row + 1), spin(four[3], i + 1, row + 1)];
                }
                let p = blend(four, (at >> 8 & 255) as u32, (v >> 8 & 255) as u32);
                let cover = p >> 24;
                let at = y * self.width + x;
                self.pixels[at] = mix(self.pixels[at], tint.apply(p), cover + (cover >> 7));
                self.owners[at] = SKY | DONE;
            }
        }
    }
}

// 4 点を混ぜる。透けている点の色は混ぜない
fn blend(four: [u32; 4], fx: u32, fy: u32) -> u32 {
    if four[0] & four[1] & four[2] & four[3] >= 0xFF00_0000 {
        return 0xFF00_0000 | mix(mix(four[0], four[1], fx), mix(four[2], four[3], fx), fy);
    }
    let weights = [(256 - fx) * (256 - fy), fx * (256 - fy), (256 - fx) * fy, fx * fy].map(|v| v >> 8);
    let mut sum = [0u32; 4];
    for (p, weight) in four.iter().zip(weights) {
        let cover = (p >> 24) * weight;
        sum[3] += cover;
        for (sum, shift) in sum.iter_mut().zip([16, 8, 0]) {
            *sum += (p >> shift & 255) * (cover >> 4);
        }
    }
    let cover = sum[3] >> 4;
    if cover == 0 {
        return 0;
    }
    (sum[3] >> 8).min(255) << 24 | (sum[0] / cover).min(255) << 16 | (sum[1] / cover).min(255) << 8 | (sum[2] / cover).min(255)
}

pub struct Held {
    pub sprite: Sprite,
    half: Vec<u32>, // 半分に縮めたもの
    half_disc: Option<Disc>,
    label: Vec<u32>, // レコードのラベルの模様。角度 256 × 半径 32 の、色に掛ける割合（0x00RRGGBB、256 で 1）
}

impl Held {
    // GPU では回転したラベルの矩形だけを差し替える。
    #[cfg(feature = "overlay")]
    pub fn label_pixels(&self, turn: u8, out: &mut Vec<u32>) {
        let Some(d) = &self.sprite.disc else { return };
        out.clear();
        for (i, &spot) in d.spots.iter().enumerate() {
            let p = self.sprite.pixels[(d.top + i / d.width) * self.sprite.width + d.left + i % d.width];
            out.push(if spot == OFF { p } else {
                paint(p, self.label[((spot >> 8) as u8).wrapping_add(turn) as usize * 32 + (spot & 255) as usize / 8])
            });
        }
    }

    pub fn new(sprite: Sprite) -> Held {
        let (width, height) = (sprite.width / 2, sprite.height / 2);
        let half = (0..width * height).map(|i| {
            let at = i / width * 2 * sprite.width + i % width * 2;
            average([sprite.pixels[at], sprite.pixels[at + 1], sprite.pixels[at + sprite.width], sprite.pixels[at + sprite.width + 1]])
        }).collect();
        let half_disc = sprite.disc.as_ref().map(Disc::half);
        let label = (0..256 * 32).map(|i| label(i >> 5, i & 31)).collect();
        Held { sprite, half, half_disc, label }
    }
}

// ラベルの模様。回っているのが分かるように、片側に印刷を寄せる
fn label(angle: usize, radius: usize) -> u32 {
    const ORANGE: u32 = 0xFF_6A_1C;
    const CREAM: u32 = 0xFF_F2_D8;
    const INK: u32 = 0x34_2A_24;
    let r = radius as f32 / 31.0;
    let inside = |from: usize, to: usize, near: f32, far: f32| (from..to).contains(&angle) && r > near && r < far;
    if r > 0.93 || inside(8, 72, 0.34, 0.80) {
        CREAM
    } else if inside(104, 150, 0.56, 0.64) || inside(110, 140, 0.70, 0.76) || inside(150, 176, 0.40, 0.48) {
        INK
    } else if inside(196, 222, 0.50, 0.72) {
        0x80_14_0C
    } else {
        ORANGE
    }
}

// 色に割合を掛ける。透け具合はそのまま
fn paint(p: u32, f: u32) -> u32 {
    let channel = |shift: u32| ((p >> shift & 255) * (f >> shift & 255) >> 8) << shift;
    p & 0xFF00_0000 | channel(16) | channel(8) | channel(0)
}
