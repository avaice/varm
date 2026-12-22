// 模様の画像（textures/<材質>.jpg か .png）を読む
use crate::map::Material;
use varm::math::{Vec3, v3};
use varm::scene::{Skin, Texture};
use std::path::Path;

// 材質の画像を size × size の反射率にする
fn read(folder: &Path, name: &str, size: usize) -> Result<Vec<Vec3>, String> {
    let path = ["jpg", "png"].map(|kind| folder.join(format!("{name}.{kind}")));
    let path = path.iter().find(|path| path.exists()).unwrap_or(&path[0]);
    decode(path, size).map_err(|e| format!("{}: {e}", path.display()))
}

fn decode(path: &Path, size: usize) -> Result<Vec<Vec3>, String> {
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
pub fn load(folder: &Path, name: &str, material: &Material) -> Result<(Texture, Vec3), String> {
    let size = material.size;
    let mut colors = read(folder, name, size)?;
    // 世界座標で貼った床を隣の下地とつなぐ。凹凸と照り返しも合成後に計算する。
    if let Some(tile) = &material.edge_tile {
        let half = size / 2;
        let base = read(folder, tile, half)?;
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
    let bytes = colors.iter().map(|c| [c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0).cbrt() * 255.0 + 0.5) as u8));
    Ok((Texture::new(size, material.bump, material.skin(), bytes), sum * (1.0 / (size * size) as f32)))
}

// 光っている面に貼る、真っ白な模様
pub fn white() -> (Texture, Vec3) {
    (Texture::new(1, 1.0, Skin::default(), [[255; 3]].into_iter()), v3(1.0, 1.0, 1.0))
}

// 模様の色を、JPEG と PNG の小さい方にする。文字や無地は PNG の方が小さくて、にじまない
pub fn pack(texture: &Texture) -> Vec<u8> {
    let colors: Vec<[u8; 3]> = texture.colors().collect();
    let pixels: Vec<u32> = colors.iter().map(|&[r, g, b]| 0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32).collect();
    let png = canvas::encode_png(texture.size, texture.size, &pixels);
    let jpeg = jpeg(texture.size, &colors);
    if png.len() <= jpeg.len() { png } else { jpeg }
}

// 品質 90 のベースラインの JPEG（crates/image が読める形）
fn jpeg(size: usize, colors: &[[u8; 3]]) -> Vec<u8> {
    let mut out = Vec::new();
    let side = u16::try_from(size).expect("模様が大きすぎます");
    jpeg_encoder::Encoder::new(&mut out, 90)
        .encode(colors.as_flattened(), side, side, jpeg_encoder::ColorType::Rgb)
        .expect("JPEG を作れません");
    out
}

#[cfg(test)]
mod tests {
    // 作った JPEG を、ゲームと同じ crates/image で読めて、元の色に近いこと
    #[test]
    fn jpeg_round_trip() {
        let size = 64;
        let colors: Vec<[u8; 3]> = (0..size * size).map(|i| [(i % size * 4) as u8, (i / size * 4) as u8, ((i * 7) % 256) as u8]).collect();
        let image = image::decode(&super::jpeg(size, &colors), None).unwrap();
        assert_eq!((image.width, image.height), (size as u32, size as u32));
        let error: u32 = image.pixels.iter().zip(&colors).map(|(&p, c)| {
            let got = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
            got.iter().zip(c).map(|(&a, &b)| a.abs_diff(b) as u32).sum::<u32>()
        }).sum();
        assert!(error / (size * size * 3) as u32 <= 6, "平均の差 {}", error / (size * size * 3) as u32);
    }
}
