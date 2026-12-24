// 目の前に来た人物にだけ使う、一番細かい模様。5 人分を持つと 60 MB になるので、近づいたときに少しずつ読み、使わなくなったら手放す
use crate::model::{Atlas, SHRINKS};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

const MEMORY: usize = 40 << 20; // 面の絵に使うメモリがこれより少なければ、1 人分だけ持つ
const LEFT: u32 = 1200; // この枚数の画面で使わなければ手放す

// 決まった行数ごとに区切り（RST）の入った JPEG。区切りから区切りまでを、1 枚の JPEG として読める
pub(crate) struct Strips {
    pub width: usize,
    pub height: usize,
    rows: usize, // 帯 1 つの行の数
    head: Vec<u8>, // 絵の前までの部分
    tall: usize, // head の中の、高さを書いた場所
    parts: Vec<(usize, usize)>, // 帯ごとの、絵の符号の範囲
}

impl Strips {
    // 区切りがないか、行の頭に揃っていなければ None
    pub fn new(jpeg: &[u8]) -> Option<Strips> {
        let word = |at: usize| Some(u16::from_be_bytes([*jpeg.get(at)?, *jpeg.get(at + 1)?]) as usize);
        let (mut at, mut size, mut every) = (2, None, 0);
        let start = loop {
            if !jpeg.starts_with(&[0xFF, 0xD8]) || *jpeg.get(at)? != 0xFF {
                return None;
            }
            let len = word(at + 2)?;
            match jpeg[at + 1] {
                0xC0 => {
                    // 色の成分ごとの、縦横の標本の数。一番多い成分に合わせた大きさが、符号の 1 まとまり
                    let factors = jpeg.get(at + 10..at + 10 + *jpeg.get(at + 9)? as usize * 3)?;
                    let most = |shift: u32| factors.chunks_exact(3).map(|c| (c[1] >> shift & 15) as usize).max();
                    size = Some((word(at + 7)?, word(at + 5)?, at + 5, most(4)?.max(1) * 8, most(0)?.max(1) * 8));
                }
                0xDD => every = word(at + 4)?,
                0xDA => break at + 2 + len,
                0xC1..=0xC3 | 0xC5..=0xCF => return None,
                _ => {}
            }
            at += 2 + len;
        };
        let (width, height, tall, wide_unit, tall_unit) = size?;
        let across = width.div_ceil(wide_unit);
        if every == 0 || across == 0 || every % across != 0 {
            return None;
        }
        let rows = every / across * tall_unit;
        let (mut parts, mut from) = (Vec::with_capacity(height.div_ceil(rows)), start);
        for (i, pair) in jpeg.get(start..)?.windows(2).enumerate() {
            if pair[0] == 0xFF && matches!(pair[1], 0xD0..=0xD7 | 0xD9) {
                parts.push((from, start + i));
                from = start + i + 2;
            }
        }
        (parts.len() == height.div_ceil(rows)).then(|| Strips { width, height, rows, head: jpeg[..start].to_vec(), tall, parts })
    }

    // 上から index 番目の帯の画素
    fn read(&self, jpeg: &[u8], index: usize) -> Option<Vec<u32>> {
        let (from, to) = self.parts[index];
        let rows = self.rows.min(self.height - index * self.rows);
        let mut own = Vec::with_capacity(self.head.len() + to - from + 2);
        own.extend_from_slice(&self.head);
        own[self.tall..self.tall + 2].copy_from_slice(&(rows as u16).to_be_bytes());
        own.extend_from_slice(&jpeg[from..to]);
        own.extend_from_slice(&[0xFF, 0xD9]);
        image::decode(&own, None).ok().map(|image| image.pixels).filter(|pixels| pixels.len() == rows * self.width)
    }
}

struct Closeup {
    whose: Arc<Atlas>, // まだ読んでいない絵
    strips: Strips,
    done: usize, // 読んだ帯の数
    levels: Vec<Vec<u32>>, // 読みかけの絵と、それを縮めたもの
    ready: Option<Arc<Atlas>>, // 全部読めた絵
    used: u32, // 最後に使った画面の番号
}

impl Closeup {
    fn new(whose: &Arc<Atlas>, used: u32) -> Option<Closeup> {
        let strips = Strips::new(&whose.encoded)?;
        let levels = (0..SHRINKS).map(|level| vec![0; (strips.width >> level) * (strips.height >> level)]).collect();
        Some(Closeup { whose: whose.clone(), strips, done: 0, levels, ready: None, used })
    }

    // 次の帯を読む
    fn step(&mut self) {
        let Closeup { whose, strips, done, levels, .. } = self;
        let start = *done * strips.rows * strips.width;
        if let Some(pixels) = strips.read(&whose.encoded, *done) {
            levels[0][start..].iter_mut().zip(&pixels).for_each(|(to, p)| *to = p | 0xFF00_0000);
        }
        for level in 1..SHRINKS {
            let (fine, coarse) = levels.split_at_mut(level);
            let (from, wide) = (&fine[level - 1], strips.width >> (level - 1));
            let rows = (*done * strips.rows >> level)..((*done + 1) * strips.rows).min(strips.height) >> level;
            for (y, row) in rows.clone().zip(coarse[0].chunks_exact_mut(wide / 2).skip(rows.start)) {
                let (above, below) = from[y * 2 * wide..][..wide * 2].split_at(wide);
                for (out, (a, b)) in row.iter_mut().zip(above.as_chunks::<2>().0.iter().zip(below.as_chunks::<2>().0)) {
                    let sum = |mask: u32, half: u32| (a[0] & mask) + (a[1] & mask) + (b[0] & mask) + (b[1] & mask) + half >> 2 & mask;
                    *out = sum(0xFF00FF, 0x020002) | sum(0x00FF00, 0x000200) | 0xFF00_0000;
                }
            }
        }
        *done += 1;
        if *done == strips.parts.len() {
            self.ready = Some(Arc::new(Atlas { width: strips.width, height: strips.height, levels: core::mem::take(levels), encoded: Vec::new() }));
        }
    }
}

pub(crate) struct Closeups {
    list: Vec<Closeup>,
    kept: usize, // 一度に持つ数
    frame: u32,
}

impl Closeups {
    // memory は、面の絵に使ってよいメモリ（byte）
    pub fn new(memory: usize) -> Closeups {
        Closeups { list: Vec::new(), kept: if memory < MEMORY { 1 } else { 2 }, frame: 0 }
    }

    // 新しい画面を描き始める。読みかけの絵があれば、1 帯だけ進める
    pub fn begin(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        let frame = self.frame;
        self.list.retain(|own| frame.wrapping_sub(own.used) < LEFT);
        if let Some(next) = self.list.iter_mut().find(|own| own.ready.is_none()) {
            next.step();
        }
    }

    pub fn settled(&self) -> bool {
        self.list.iter().all(|own| own.ready.is_some())
    }

    // 読み終わった絵。まだなら、読み始める
    pub fn get(&mut self, atlas: &Arc<Atlas>) -> Option<Arc<Atlas>> {
        let frame = self.frame;
        if let Some(own) = self.list.iter_mut().find(|own| Arc::ptr_eq(&own.whose, atlas)) {
            own.used = frame;
            return own.ready.clone();
        }
        if self.list.len() >= self.kept {
            // 今の画面で使っていない中で、一番長く使っていないものと入れ替える
            let age = |i: &usize| frame.wrapping_sub(self.list[*i].used);
            let old = (0..self.list.len()).filter(|i| age(i) > 1).max_by_key(age)?;
            self.list.swap_remove(old);
        }
        self.list.push(Closeup::new(atlas, frame)?);
        None
    }
}
