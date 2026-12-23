// 模様の画像（textures/<材質>.jpg か .png）を読む
use crate::map::Material;
use crate::shine::{Coat, Shine};
use varm::glow::Glow;
use varm::math::{Vec3, v3};
use varm::scene::{Skin, Texture};
use std::path::Path;

// 材質の画像を、横と縦が size 画素の反射率にする
fn read(folder: &Path, name: &str, size: (usize, usize)) -> Result<Vec<Vec3>, String> {
    let path = ["jpg", "png"].map(|kind| folder.join(format!("{name}.{kind}")));
    let path = path.iter().find(|path| path.exists()).unwrap_or(&path[0]);
    decode(path, size).map_err(|e| format!("{}: {e}", path.display()))
}

fn decode(path: &Path, (wide, tall): (usize, usize)) -> Result<Vec<Vec3>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let image = image::decode(&data, None).map_err(|e| format!("{e:?}"))?;
    let (w, h) = (image.width as usize, image.height as usize);
    if w < wide || h < tall {
        return Err(format!("{wide}x{tall} 以上が必要です（{w}x{h}）"));
    }
    let linear: Vec<f32> = (0..256).map(|v| (v as f32 / 255.0).powf(2.2)).collect();
    Ok((0..wide * tall).map(|i| {
        let (x, y) = (i % wide, i / wide);
        let (xs, ys) = (x * w / wide..(x + 1) * w / wide, y * h / tall..(y + 1) * h / tall);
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

// 横と縦が (wide, tall) 画素の模様と、光の計算に使う色
pub fn load(folder: &Path, name: &str, material: &Material, (wide, tall): (usize, usize)) -> Result<(Texture, Coat), String> {
    let mut colors = read(folder, material.picture.as_deref().unwrap_or(name), (wide, tall))?;
    // 世界座標で貼った床を隣の下地とつなぐ。凹凸と照り返しも合成後に計算する。
    if let Some(tile) = &material.edge_tile {
        let half = wide / 2;
        let base = read(folder, tile, (half, half))?;
        for (i, color) in colors.iter_mut().enumerate() {
            let (x, y) = (i % wide, i / wide);
            let u = (x as f32 + 0.5) / wide as f32;
            let v = (y as f32 + 0.5) / tall as f32;
            let edge = u.min(1.0 - u).min(v.min(1.0 - v));
            let t = ((edge - 0.04) / 0.23).clamp(0.0, 1.0);
            let weight = t * t * (3.0 - 2.0 * t);
            let ground = base[(y % half) * half + x % half];
            *color = ground + (*color - ground) * weight;
        }
    }
    let glow = if material.light > 0.0 {
        // <名前>.glow.png があれば、その白い所だけが光る
        let (mask, size) = (folder.join(format!("{name}.glow.png")), Glow::size((wide, tall)));
        let power = match mask.exists() {
            true => decode(&mask, size).map_err(|e| format!("{}: {e}", mask.display()))?.iter().map(|part| part.x * material.light).collect(),
            false => vec![material.light; size.0 * size.1],
        };
        Some(Glow::new(size, power))
    } else {
        None
    };
    let shine = glow.as_ref().map(|glow| Shine::new(&colors, (wide, tall), glow));
    let sum = colors.iter().fold(Vec3::default(), |sum, c| sum + *c);
    let bytes = colors.iter().map(|c| [c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0).cbrt() * 255.0 + 0.5) as u8));
    let mut texture = Texture::new((wide, tall), material.bump, material.skin(), bytes);
    texture.glow = glow;
    Ok((texture, Coat { mean: sum * (1.0 / (wide * tall) as f32), shine }))
}

// 光っている面に貼る、真っ白な模様
pub fn white() -> (Texture, Coat) {
    (Texture::new((1, 1), 1.0, Skin::default(), [[255; 3]].into_iter()), Coat { mean: v3(1.0, 1.0, 1.0), shine: None })
}

// 模様の色を、JPEG と PNG の小さい方にする。文字や無地は PNG の方が小さくて、にじまない
pub fn pack(texture: &Texture) -> Vec<u8> {
    let colors: Vec<[u8; 3]> = texture.colors().collect();
    let pixels: Vec<u32> = colors.iter().map(|&[r, g, b]| 0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32).collect();
    let png = canvas::encode_png(texture.wide, texture.tall, &pixels);
    let jpeg = jpeg((texture.wide, texture.tall), &colors);
    if png.len() <= jpeg.len() { png } else { jpeg }
}

// 品質 90 のベースラインの JPEG（crates/image が読める形）
fn jpeg((wide, tall): (usize, usize), colors: &[[u8; 3]]) -> Vec<u8> {
    let mut out = Vec::new();
    let [wide, tall] = [wide, tall].map(|side| u16::try_from(side).expect("模様が大きすぎます"));
    jpeg_encoder::Encoder::new(&mut out, 90)
        .encode(colors.as_flattened(), wide, tall, jpeg_encoder::ColorType::Rgb)
        .expect("JPEG を作れません");
    out
}

#[cfg(test)]
mod tests {
    // 作った JPEG を、ゲームと同じ crates/image で読めて、元の色に近いこと
    #[test]
    fn jpeg_round_trip() {
        let (wide, tall) = (64, 32);
        let colors: Vec<[u8; 3]> = (0..wide * tall).map(|i| [(i % wide * 4) as u8, (i / wide * 8) as u8, ((i * 7) % 256) as u8]).collect();
        let image = image::decode(&super::jpeg((wide, tall), &colors), None).unwrap();
        assert_eq!((image.width, image.height), (wide as u32, tall as u32));
        let error: u32 = image.pixels.iter().zip(&colors).map(|(&p, c)| {
            let got = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
            got.iter().zip(c).map(|(&a, &b)| a.abs_diff(b) as u32).sum::<u32>()
        }).sum();
        assert!(error / (wide * tall * 3) as u32 <= 6, "平均の差 {}", error / (wide * tall * 3) as u32);
    }
}
