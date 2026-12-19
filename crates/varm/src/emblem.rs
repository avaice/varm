// ランクの印と、倒した印。絵は crates/varm/badges（varm-tools の badges/badges.py が描く）
use crate::screen::Screen;
use alloc::vec::Vec;
use image::Image;

const FILES: [(&str, &[u8]); 15] = [
    ("Green", include_bytes!("../badges/green.png")),
    ("Bronze I", include_bytes!("../badges/bronze_1.png")),
    ("Bronze II", include_bytes!("../badges/bronze_2.png")),
    ("Bronze III", include_bytes!("../badges/bronze_3.png")),
    ("Silver I", include_bytes!("../badges/silver_1.png")),
    ("Silver II", include_bytes!("../badges/silver_2.png")),
    ("Silver III", include_bytes!("../badges/silver_3.png")),
    ("Gold I", include_bytes!("../badges/gold_1.png")),
    ("Gold II", include_bytes!("../badges/gold_2.png")),
    ("Gold III", include_bytes!("../badges/gold_3.png")),
    ("Platinum I", include_bytes!("../badges/platinum_1.png")),
    ("Platinum II", include_bytes!("../badges/platinum_2.png")),
    ("Platinum III", include_bytes!("../badges/platinum_3.png")),
    ("Diamond", include_bytes!("../badges/diamond.png")),
    ("Professional", include_bytes!("../badges/professional.png")),
];

pub struct Emblems(Vec<(&'static str, Image)>);

impl Emblems {
    pub fn new() -> Emblems {
        Emblems(FILES.iter().filter_map(|(rank, data)| Some((*rank, image::decode(data, None).ok()?))).collect())
    }

    // rank の印を、左上を (left, top) にして一辺 size で描く。縮めるときは、重なる画素を平均する
    pub fn draw(&self, screen: &mut Screen, rank: &str, left: f32, top: f32, size: f32) {
        let Some((_, image)) = self.0.iter().find(|(name, _)| *name == rank) else { return };
        draw(image, screen, left, top, size, size, 1.0);
    }
}

const KILLS: [&[u8]; 10] = [
    include_bytes!("../badges/kill_1.png"),
    include_bytes!("../badges/kill_1_head.png"),
    include_bytes!("../badges/kill_2.png"),
    include_bytes!("../badges/kill_2_head.png"),
    include_bytes!("../badges/kill_3.png"),
    include_bytes!("../badges/kill_3_head.png"),
    include_bytes!("../badges/kill_4.png"),
    include_bytes!("../badges/kill_4_head.png"),
    include_bytes!("../badges/kill_5.png"),
    include_bytes!("../badges/kill_5_head.png"),
];

// 倒した印。このラウンドで何人目か（1〜5）と、頭を撃ち抜いたかで絵が変わる
pub struct Kills(Vec<Option<Image>>);

impl Kills {
    pub fn new() -> Kills {
        Kills(KILLS.iter().map(|data| image::decode(data, None).ok()).collect())
    }

    // 真ん中を at にして、一辺 size で描く
    pub fn draw(&self, screen: &mut Screen, count: u32, head: bool, at: (f32, f32), size: f32, cover: f32) {
        let index = (count.clamp(1, 5) as usize - 1) * 2 + head as usize;
        let Some(image) = &self.0[index] else { return };
        draw(image, screen, at.0 - size * 0.5, at.1 - size * 0.5, size, size, cover);
    }
}

// タイトル画面のゲームの名前
pub struct Logo(Option<Image>);

impl Logo {
    pub fn new() -> Logo {
        Logo(image::decode(include_bytes!("../logo/title.png"), None).ok())
    }

    // 左上を (left, top) にして、高さ tall で描く
    pub fn draw(&self, screen: &mut Screen, left: f32, top: f32, tall: f32) {
        let Some(image) = &self.0 else { return };
        draw(image, screen, left, top, tall * image.width as f32 / image.height as f32, tall, 1.0);
    }
}

fn draw(image: &Image, screen: &mut Screen, left: f32, top: f32, wide: f32, tall: f32, fade: f32) {
    let (wide, tall) = ((wide + 0.5) as usize, (tall + 0.5) as usize);
    let (left, top) = ((left + 0.5) as i32, (top + 0.5) as i32);
    let (w, h) = (image.width as usize, image.height as usize);
    let span = |i: usize, n: usize, side: usize| {
        let from = i * n / side;
        from..((i + 1) * n / side).max(from + 1)
    };
    for j in 0..tall {
        let y = top + j as i32;
        if y < 0 {
            continue;
        }
        for i in 0..wide {
            let x = left + i as i32;
            if x < 0 {
                continue;
            }
            let (mut sum, mut cover, mut count) = ([0u32; 3], 0u32, 0u32);
            for sy in span(j, h, tall) {
                for sx in span(i, w, wide) {
                    let p = image.pixels[sy * w + sx];
                    let a = p >> 24;
                    for (k, s) in sum.iter_mut().enumerate() {
                        *s += (p >> (16 - 8 * k) & 0xFF) * a;
                    }
                    cover += a;
                    count += 1;
                }
            }
            if cover > 0 {
                let color = sum.iter().fold(0, |c, s| c << 8 | s / cover);
                screen.blend(x as usize, y as usize, color, fade * cover as f32 / (count * 255) as f32);
            }
        }
    }
}
