// 画面に出す字だけの、小さなフォントを作る
//   font <TTF> <出力.ttf> <使う字の入ったファイル...>
// 太さを 700 に決めて、字の形を書き直す。crates/font が読む表だけを入れる
use skrifa::instance::Size;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
    on: bool,
}

#[derive(Default)]
struct Glyph {
    contours: Vec<Vec<Point>>,
    advance: i32,
}

// 字の形を、整数の点の並びで受け取る
#[derive(Default)]
struct Pen(Vec<Vec<Point>>);

impl Pen {
    fn add(&mut self, x: f32, y: f32, on: bool) {
        self.0.last_mut().unwrap().push(Point { x: x.round() as i32, y: y.round() as i32, on });
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(Vec::new());
        self.add(x, y, true);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y, true);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.add(cx0, cy0, false);
        self.add(x, y, true);
    }

    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        panic!("3 次の曲線は書けません");
    }

    fn close(&mut self) {}
}

fn put16(out: &mut Vec<u8>, value: impl Into<i64>) {
    out.extend_from_slice(&(value.into() as u16).to_be_bytes());
}

fn put32(out: &mut Vec<u8>, value: impl Into<i64>) {
    out.extend_from_slice(&(value.into() as u32).to_be_bytes());
}

fn align(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, out, texts @ ..] = &args[..] else { return Err("font <TTF> <出力.ttf> <使う字の入ったファイル...>".into()) };
    let mut letters: BTreeSet<u32> = (0x20..=0x7E).collect();
    for path in texts {
        let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
        // 注釈は画面に出ない
        for line in text.split('\n') {
            let code = line.find("//").map_or(line, |at| &line[..at]);
            letters.extend(code.chars().map(u32::from).filter(|&c| c > 0x7E));
        }
    }
    let codes: Vec<u32> = letters.into_iter().collect();

    let data = std::fs::read(source).map_err(|error| format!("{source}: {error}"))?;
    let font = FontRef::new(&data).map_err(|error| format!("{source}: {error}"))?;
    let bold = font.axes().location([("wght", 700.0)]);
    // 1 単位を 1 にして、フォントの単位のまま読む
    let size = Size::unscaled();
    let metrics = font.metrics(size, &bold);
    let units = metrics.units_per_em;
    let advances = font.glyph_metrics(size, &bold);
    let outlines = font.outline_glyphs();
    let charmap = font.charmap();
    let read = |id: GlyphId| -> Result<Glyph, String> {
        let mut pen = Pen::default();
        let outline = outlines.get(id).ok_or_else(|| format!("no outline: {id}"))?;
        outline.draw(DrawSettings::unhinted(size, &bold), &mut pen).map_err(|error| error.to_string())?;
        // 始めの点に戻ってきた点は、重ねて書かない
        for contour in &mut pen.0 {
            if let [first, .., last] = contour[..]
                && last.on
                && (last.x, last.y) == (first.x, first.y)
            {
                contour.pop();
            }
        }
        pen.0.retain(|contour| contour.len() >= 3);
        Ok(Glyph { contours: pen.0, advance: advances.advance_width(id).unwrap_or(0.0).round() as i32 })
    };
    let mut glyphs = vec![Glyph { contours: Vec::new(), advance: units as i32 }];
    for &code in &codes {
        let id = char::from_u32(code).and_then(|c| charmap.map(c)).ok_or_else(|| format!("no glyph: {code}"))?;
        glyphs.push(read(id)?);
    }
    // 数字は、どれも同じ幅で並べる
    let digits: Vec<usize> = (0..codes.len()).filter(|&i| (0x30..=0x39).contains(&codes[i])).map(|i| i + 1).collect();
    let digit = digits.iter().map(|&i| glyphs[i].advance).max().unwrap();
    for &i in &digits {
        let shift = (digit - glyphs[i].advance) / 2;
        glyphs[i].advance = digit;
        glyphs[i].contours.iter_mut().flatten().for_each(|point| point.x += shift);
    }

    let (mut glyf, mut loca, mut hmtx) = (Vec::new(), Vec::new(), Vec::new());
    for glyph in &glyphs {
        put32(&mut loca, glyf.len() as u32);
        let points: Vec<Point> = glyph.contours.iter().flatten().copied().collect();
        let x_min = points.iter().map(|point| point.x).min();
        put16(&mut hmtx, glyph.advance);
        put16(&mut hmtx, x_min.unwrap_or(0));
        let Some(x_min) = x_min else { continue };
        put16(&mut glyf, glyph.contours.len() as i32);
        put16(&mut glyf, x_min);
        put16(&mut glyf, points.iter().map(|point| point.y).min().unwrap());
        put16(&mut glyf, points.iter().map(|point| point.x).max().unwrap());
        put16(&mut glyf, points.iter().map(|point| point.y).max().unwrap());
        let mut end = -1;
        for contour in &glyph.contours {
            end += contour.len() as i32;
            put16(&mut glyf, end);
        }
        put16(&mut glyf, 0); // 命令なし
        // 1 バイトで書ける差は短く書く
        let (mut flags, mut xs, mut ys, mut before) = (Vec::new(), Vec::new(), Vec::new(), (0, 0));
        let delta = |value: i32, short: u8, same: u8, out: &mut Vec<u8>| -> u8 {
            if value == 0 {
                return same;
            }
            if value.abs() < 256 {
                out.push(value.unsigned_abs() as u8);
                return short | if value > 0 { same } else { 0 };
            }
            put16(out, value);
            0
        };
        for point in &points {
            flags.push(point.on as u8 | delta(point.x - before.0, 2, 16, &mut xs) | delta(point.y - before.1, 4, 32, &mut ys));
            before = (point.x, point.y);
        }
        glyf.extend(flags);
        glyf.extend(xs);
        glyf.extend(ys);
        align(&mut glyf);
    }
    put32(&mut loca, glyf.len() as u32);

    let (ascent, descent) = (metrics.ascent.round() as i16, metrics.descent.round() as i16);
    let (mut head, mut hhea, mut maxp, mut cmap, mut os2) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for value in [0x0001_0000u32, 0x0001_0000, 0, 0x5F0F_3CF5] {
        put32(&mut head, value);
    }
    put16(&mut head, 0);
    put16(&mut head, units);
    head.extend([0; 16]); // 日付
    for value in [0, 0, 0, 0, 1, 8, 2, 1, 0] {
        put16(&mut head, value); // 太字、loca は 4 バイト
    }
    put32(&mut hhea, 0x0001_0000);
    for value in [ascent, descent, 0] {
        put16(&mut hhea, value);
    }
    hhea.extend([0; 24]);
    put16(&mut hhea, glyphs.len() as u32);
    put32(&mut maxp, 0x0001_0000);
    put16(&mut maxp, glyphs.len() as u32);
    maxp.extend([0; 26]);
    for value in [0, 1, 3, 10] {
        put16(&mut cmap, value);
    }
    put32(&mut cmap, 12);
    put16(&mut cmap, 12);
    put16(&mut cmap, 0);
    for value in [16 + codes.len() as u32 * 12, 0, codes.len() as u32] {
        put32(&mut cmap, value);
    }
    for (i, &code) in codes.iter().enumerate() {
        for value in [code, code, i as u32 + 1] {
            put32(&mut cmap, value);
        }
    }
    for value in [0, 0, 700, 5] {
        put16(&mut os2, value);
    }
    os2.extend([0; 54]);
    put16(&mut os2, 0x20); // 62: 太字
    put16(&mut os2, codes[0].min(0xFFFF));
    put16(&mut os2, (*codes.last().unwrap()).min(0xFFFF));
    for value in [ascent, descent, 0] {
        put16(&mut os2, value);
    }
    put16(&mut os2, ascent);
    put16(&mut os2, -descent);

    let tables = [(b"OS/2", os2), (b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp)];
    let (mut file, mut body) = (Vec::new(), Vec::new());
    put32(&mut file, 0x0001_0000);
    for value in [tables.len() as u32, 128, 3, 0] {
        put16(&mut file, value);
    }
    for (name, table) in &tables {
        let mut padded = table.clone();
        align(&mut padded);
        let sum = padded.chunks(4).fold(0u32, |sum, word| sum.wrapping_add(u32::from_be_bytes(word.try_into().unwrap())));
        file.extend_from_slice(*name);
        put32(&mut file, sum);
        put32(&mut file, (12 + tables.len() * 16 + body.len()) as u32);
        put32(&mut file, table.len() as u32);
        body.extend(padded);
    }
    file.extend(body);
    std::fs::write(out, &file).map_err(|error| format!("{out}: {error}"))?;
    println!("{out}: {} 字, {} KB", codes.len(), file.len() / 1024);
    Ok(())
}
