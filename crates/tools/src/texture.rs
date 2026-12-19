// 模様の画像（textures/<材質>.png）を読む
use crate::map::Material;
use varm::math::{Vec3, v3};
use varm::scene::Texture;
use std::path::Path;
use std::process::{Command, Stdio};

// 画像を size × size の反射率にする
fn read(path: &Path, size: usize) -> Result<Vec<Vec3>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let image = image::decode(&data, None).map_err(|e| format!("{e:?}"))?;
    let (w, h) = (image.width as usize, image.height as usize);
    if w < size || h < size {
        return Err(format!("{size}x{size} 以上が必要です（{w}x{h}）"));
    }
    let linear: Vec<f32> = (0..256).map(|v| (v as f32 / 255.0).powf(2.2)).collect();
    Ok((0..size * size).map(|i| {
        let (x, y) = (i % size, i / size);
        let (xs, ys) = (x * w / size..(x + 1) * w / size, y * h / size..(y + 1) * h / size);
        let count = (xs.len() * ys.len()) as f32;
        let mut sum = Vec3::default();
        for y in ys {
            for x in xs.clone() {
                let p = image.pixels[y * w + x];
                sum = sum + v3(linear[(p >> 16 & 255) as usize], linear[(p >> 8 & 255) as usize], linear[(p & 255) as usize]);
            }
        }
        sum * (1.0 / count)
    }).collect())
}

// 模様と、その平均の反射率（照り返しの計算に使う）
pub fn load(path: &Path, material: &Material) -> Result<(Texture, Vec3), String> {
    let size = material.size;
    let mut colors = read(path, size).map_err(|e| format!("{}: {e}", path.display()))?;
    // 世界座標で貼った床を隣の下地とつなぐ。凹凸と照り返しも合成後に計算する。
    if let Some(tile) = &material.edge_tile {
        let half = size / 2;
        let base = read(&path.with_file_name(format!("{tile}.png")), half)?;
        for (i, color) in colors.iter_mut().enumerate() {
            let (x, y) = (i % size, i / size);
            let u = (x as f32 + 0.5) / size as f32;
            let v = (y as f32 + 0.5) / size as f32;
            let edge = u.min(1.0 - u).min(v.min(1.0 - v));
            let t = ((edge - 0.04) / 0.23).clamp(0.0, 1.0);
            let weight = t * t * (3.0 - 2.0 * t);
            let ground = base[(y % half) * half + x % half];
            *color = ground + (*color - ground) * weight;
        }
    }
    let sum = colors.iter().fold(Vec3::default(), |sum, c| sum + *c);
    let bytes: Vec<[u8; 3]> = colors.iter().map(|c| [c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0).sqrt() * 255.0 + 0.5) as u8)).collect();
    Ok((Texture::new(size, material.bump, &bytes), sum * (1.0 / (size * size) as f32)))
}

// 光っている面に貼る、真っ白な模様
pub fn white() -> (Texture, Vec3) {
    (Texture::new(1, 1.0, &[[255; 3]]), v3(1.0, 1.0, 1.0))
}

// 模様の色を、JPEG と PNG の小さい方にする。文字や無地は PNG の方が小さくて、にじまない
pub fn pack(texture: &Texture) -> Vec<u8> {
    let pixels: Vec<u32> = texture.colors().map(|[r, g, b]| 0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32).collect();
    let png = canvas::encode_png(texture.size, texture.size, &pixels);
    let jpeg = jpeg(&png).expect("sips が JPEG を作れません");
    if png.len() <= jpeg.len() { png } else { jpeg }
}

fn jpeg(png: &[u8]) -> std::io::Result<Vec<u8>> {
    let path = |kind: &str| std::env::temp_dir().join(format!("fps-texture-{}.{kind}", std::process::id()));
    let (from, to) = (path("png"), path("jpg"));
    std::fs::write(&from, png)?;
    let status = Command::new("sips").args(["-s", "format", "jpeg", "-s", "formatOptions", "90"]).arg(&from).arg("--out").arg(&to).stdout(Stdio::null()).stderr(Stdio::null()).status()?;
    let data = if status.success() { std::fs::read(&to) } else { Err(std::io::Error::other("sips")) };
    let _ = (std::fs::remove_file(from), std::fs::remove_file(to));
    data
}
