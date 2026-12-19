// 仕上げた画面に重ねる、線、箱、字
use crate::math::floor;
use alloc::borrow::Cow;
use alloc::vec::Vec;
use core::cell::RefCell;
use font::Fonts;

// GPU に重ねるときだけ上位 8 ビットに背景の残る割合を入れる。通常の画面では常に 0。
#[cfg(feature = "overlay")]
pub(crate) fn mix(a: u32, b: u32, part: u32) -> u32 {
    crate::simd::mix(a, b, part) | ((((a >> 24) * (256 - part) + (b >> 24) * part) >> 8) << 24)
}
#[cfg(not(feature = "overlay"))]
pub(crate) use crate::simd::mix;

const KEPT: usize = 32; // 覚えておく字の大きさの数
// 字の縁を締める。濃さがこの範囲の外なら、塗らないか塗りつぶす
const EDGE: (i32, i32) = (56, 200);

pub struct Font(RefCell<(Fonts, Vec<u32>)>); // フォントと、使った大きさ

impl Font {
    pub fn read(data: impl Into<Cow<'static, [u8]>>) -> Option<Font> {
        let mut fonts = Fonts::new();
        fonts.add(data).ok()?;
        Some(Font(RefCell::new((fonts, Vec::new()))))
    }

    // size の大きさの字で f を行う
    fn with<T>(&self, size: f32, f: impl FnOnce(&mut Fonts, font::Font) -> T) -> Option<T> {
        let (fonts, sizes) = &mut *self.0.borrow_mut();
        let size = floor(size + 0.5) as u32;
        if !sizes.contains(&size) {
            if sizes.len() == KEPT {
                fonts.trim(|_| false);
                sizes.clear();
            }
            sizes.push(size);
        }
        let font = fonts.font(font::Style { bold: true, ..Default::default() }, size).ok()?;
        Some(f(fonts, font))
    }

    pub fn width(&self, text: &str, size: f32) -> f32 {
        self.with(size, |fonts, font| fonts.width(font, text) as f32 / font::UNIT as f32).unwrap_or(0.0)
    }
}

// 描く面。left は、画面の左端からこの面の左端までの画素。outer は画面全体の幅
// hole は、画面の端にあるカメラの穴の [左, 上, 右, 下]。この面の座標
pub struct Screen<'a> {
    pub pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub font: &'a Font,
    pub left: usize,
    pub outer: usize,
    pub hole: Option<[f32; 4]>,
}

// 文字を x のどちら側に並べるか
#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Middle,
    Right,
}

impl<'a> Screen<'a> {
    pub fn new(pixels: &'a mut [u32], width: usize, height: usize, stride: usize, font: &'a Font) -> Self {
        Screen { pixels, width, height, stride, font, left: 0, outer: width, hole: None }
    }

    // 左右の帯を除いた内側を、x = 0 から始まる面にする
    pub fn inset(self, left: usize, right: usize) -> Self {
        let left = left.min(self.width);
        let hole = self.hole.map(|[l, t, r, b]| [l - left as f32, t, r - left as f32, b]);
        Screen { width: self.width - left - right.min(self.width - left), left: self.left + left, hole, ..self }
    }

    // 帯を含めた画面全体の面
    pub fn whole(&mut self) -> Screen<'_> {
        let hole = self.hole.map(|[l, t, r, b]| [l + self.left as f32, t, r + self.left as f32, b]);
        Screen { pixels: self.pixels, width: self.outer, height: self.height, stride: self.stride, font: self.font, left: 0, outer: self.outer, hole }
    }

    // 左端に寄せて置くものの左端。top..bottom の高さで左端に穴があれば、端からと同じだけ穴から離す
    pub fn from_left(&self, x: f32, top: f32, bottom: f32) -> f32 {
        match self.hole {
            Some([l, t, r, b]) if l <= 0.0 && top < b && bottom > t => x + r,
            _ => x,
        }
    }

    // 右端に寄せて置くものの右端。from_left の右側
    pub fn from_right(&self, x: f32, top: f32, bottom: f32) -> f32 {
        let width = self.width as f32;
        match self.hole {
            Some([l, t, r, b]) if r >= width && top < b && bottom > t => x - (width - l),
            _ => x,
        }
    }

    // 帯を含めた画面全体を塗る
    pub fn veil(&mut self, color: u32, cover: f32) {
        let (wide, tall) = (self.outer as f32, self.height as f32);
        self.whole().fill(0.0, 0.0, wide, tall, color, cover);
    }
}

impl Screen<'_> {
    pub fn blend(&mut self, x: usize, y: usize, color: u32, cover: f32) {
        if x < self.width && y < self.height && cover > 0.0 {
            let p = &mut self.pixels[y * self.stride + self.left + x];
            *p = mix(*p, color, (cover.min(1.0) * 256.0) as u32);
        }
    }

    // y 行目の画素。画面の外なら空
    pub fn row(&mut self, y: usize) -> &mut [u32] {
        if y < self.height { &mut self.pixels[y * self.stride + self.left..][..self.width] } else { &mut [] }
    }

    // 端の丸い線
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), radius: f32, color: u32, cover: f32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = (dx * dx + dy * dy).max(1e-6);
        let range = |a: f32, b: f32| (a.min(b) - radius - 1.0).max(0.0) as usize..(a.max(b) + radius + 2.0).max(0.0) as usize;
        for y in range(a.1, b.1) {
            for x in range(a.0, b.0) {
                let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let t = ((px * dx + py * dy) / length).clamp(0.0, 1.0);
                let (ex, ey) = (px - dx * t, py - dy * t);
                self.blend(x, y, color, (radius + 0.5 - libm::sqrtf(ex * ex + ey * ey)).clamp(0.0, 1.0) * cover);
            }
        }
    }

    pub fn dot(&mut self, at: (f32, f32), radius: f32, color: u32, cover: f32) {
        self.line(at, at, radius, color, cover);
    }

    pub fn fill(&mut self, left: f32, top: f32, width: f32, height: f32, color: u32, cover: f32) {
        let clamp = |v: f32, limit: usize| (floor(v + 0.5).max(0.0) as usize).min(limit);
        let (from, to) = (clamp(left, self.width), clamp(left + width, self.width));
        let part = (cover.clamp(0.0, 1.0) * 256.0) as u32;
        for y in clamp(top, self.height)..clamp(top + height, self.height) {
            for p in &mut self.pixels[y * self.stride + self.left..][from..to.max(from)] {
                *p = mix(*p, color, part);
            }
        }
    }

    // 字を書く。top は字の上端、size は字の大きさ
    pub fn text(&mut self, text: &str, at: (f32, f32), size: f32, color: u32, cover: f32, side: Side) {
        let width = self.font.width(text, size);
        let left = at.0 - match side { Side::Left => 0.0, Side::Middle => width * 0.5, Side::Right => width };
        let base = floor(at.1 + size * 0.88 + 0.5) as i32;
        let part = (cover.clamp(0.0, 1.0) * 256.0) as u32;
        let mut pen = floor(left + 0.5) as i32;
        self.font.with(size, |fonts, font| {
            for c in text.chars() {
                if let Some(glyph) = fonts.glyph(font, c) {
                    let (x0, y0) = (pen + glyph.left, base - glyph.top);
                    let wide = glyph.width as i32;
                    let (from, to) = ((-x0).clamp(0, wide) as usize, (self.width as i32 - x0).clamp(0, wide) as usize);
                    for (j, row) in glyph.data.chunks_exact(glyph.width).enumerate() {
                        let y = y0 + j as i32;
                        if y < 0 || y >= self.height as i32 {
                            continue;
                        }
                        let line = &mut self.pixels[y as usize * self.stride + self.left..][..self.width];
                        for (i, value) in row.iter().enumerate().take(to).skip(from).filter(|(_, value)| **value as i32 > EDGE.0) {
                            let p = &mut line[(x0 + i as i32) as usize];
                            let value = ((*value as i32 - EDGE.0) * 255 / (EDGE.1 - EDGE.0)).min(255) as u32;
                            *p = mix(*p, color, (value * part + 127) / 255);
                        }
                    }
                }
                pen += fonts.advance(font, c) / font::UNIT;
            }
        });
    }

    // 字を、横の軸のまわりに turn（ラジアン）だけ回して書く。軸は字ごとの高さの真ん中
    pub fn turned(&mut self, text: &str, at: (f32, f32), size: f32, color: u32, cover: f32, turn: f32) {
        let scale = libm::cosf(turn);
        if scale.abs() < 0.02 {
            return;
        }
        let base = floor(at.1 + size * 0.88 + 0.5) as i32;
        let part = (cover.clamp(0.0, 1.0) * 256.0) as u32;
        let mut pen = floor(at.0 + 0.5) as i32;
        self.font.with(size, |fonts, font| {
            for c in text.chars() {
                if let Some(glyph) = fonts.glyph(font, c) {
                    let (x0, y0) = (pen + glyph.left, base - glyph.top);
                    let (wide, tall) = (glyph.width as i32, (glyph.data.len() / glyph.width.max(1)) as i32);
                    let axis = y0 as f32 + tall as f32 * 0.5;
                    let reach = tall as f32 * 0.5 * scale.abs();
                    let (from, to) = ((-x0).clamp(0, wide), (self.width as i32 - x0).clamp(0, wide));
                    let top = (floor(axis - reach) as i32).max(0);
                    let bottom = (floor(axis + reach) as i32 + 1).min(self.height as i32);
                    for y in top..bottom {
                        // 画素の真ん中が、回す前の字のどの行に当たるか。隣の行と混ぜる
                        let source = (y as f32 + 0.5 - axis) / scale + axis - y0 as f32 - 0.5;
                        let j = floor(source) as i32;
                        let t = source - j as f32;
                        let row = |j: i32| (0..tall).contains(&j).then(|| &glyph.data[j as usize * glyph.width..][..glyph.width]);
                        let (upper, lower) = (row(j), row(j + 1));
                        let line = &mut self.pixels[y as usize * self.stride + self.left..][..self.width];
                        for i in from..to {
                            let pick = |r: Option<&[u8]>| r.map_or(0.0, |r| r[i as usize] as f32);
                            let value = pick(upper) * (1.0 - t) + pick(lower) * t;
                            if value as i32 > EDGE.0 {
                                let value = ((value as i32 - EDGE.0) * 255 / (EDGE.1 - EDGE.0)).min(255) as u32;
                                let p = &mut line[(x0 + i) as usize];
                                *p = mix(*p, color, (value * part + 127) / 255);
                            }
                        }
                    }
                }
                pen += fonts.advance(font, c) / font::UNIT;
            }
        });
    }
}

#[cfg(all(test, feature = "overlay"))]
#[test]
fn overlay_tracks_remaining_background() {
    let half = mix(0xff00_0000, 0x00ff_0000, 128);
    assert_eq!(half, 0x7f7f_0000);
    assert_eq!(mix(half, 0x0000_ff00, 128), 0x3f3f_7f00);
    assert_eq!(mix(half, 0, 256), 0);
}
