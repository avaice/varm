// 手書きのミニマップを焼いた絵。マップのデータの末尾に付く（varm-tools の minimap が書く）
use alloc::vec::Vec;
use compression::deflate::Deflate;
use compression::inflate::{Format, Inflate};

pub const MAGIC: u32 = 0x314D_4D4B; // "KMM1"

#[derive(Clone)]
pub struct Minimap {
    pub left: f32,  // 絵の左端の x
    pub top: f32,   // 絵の上端の z（z の大きい方が上）
    pub scale: f32, // 1 m の画素数
    pub views: Vec<View>,
}

// 足元の高さが from 以上のときに見せる絵。画素は 0xAARRGGBB
#[derive(Clone)]
pub struct View {
    pub from: f32,
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

impl Minimap {
    // 足元の高さ y で見せる絵の番号
    pub fn view(&self, y: f32) -> usize {
        self.views.iter().rposition(|view| view.from <= y + 0.5).unwrap_or(0)
    }

    pub fn place(&self, x: f32, z: f32) -> (f32, f32) {
        ((x - self.left) * self.scale, (self.top - z) * self.scale)
    }

    pub fn write(&self) -> Vec<u8> {
        let mut data = Vec::new();
        let put = |data: &mut Vec<u8>, v: u32| data.extend_from_slice(&v.to_le_bytes());
        for v in [self.left, self.top, self.scale] {
            put(&mut data, v.to_bits());
        }
        put(&mut data, self.views.len() as u32);
        for view in &self.views {
            let mut deflate = Deflate::new(Format::Zlib);
            let bytes: Vec<u8> = view.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
            deflate.feed(&bytes);
            let packed = deflate.finish();
            for v in [view.from.to_bits(), view.width as u32, view.height as u32, packed.len() as u32] {
                put(&mut data, v);
            }
            data.extend(packed);
        }
        let len = data.len() as u32;
        put(&mut data, len);
        put(&mut data, MAGIC);
        data
    }

    // マップのデータを、本体と末尾のミニマップに分ける
    pub fn split(data: &[u8]) -> (&[u8], Option<Minimap>) {
        let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        if data.len() < 8 || word(data.len() - 4) != MAGIC {
            return (data, None);
        }
        let len = word(data.len() - 8) as usize;
        let Some(start) = (data.len() - 8).checked_sub(len) else { return (data, None) };
        (&data[..start], Minimap::read(&data[start..data.len() - 8]))
    }

    fn read(mut data: &[u8]) -> Option<Minimap> {
        let mut u32 = || {
            let (head, rest) = data.split_at_checked(4)?;
            data = rest;
            Some(u32::from_le_bytes(head.try_into().ok()?))
        };
        let (left, top, scale) = (f32::from_bits(u32()?), f32::from_bits(u32()?), f32::from_bits(u32()?));
        let count = u32()?;
        let mut views = Vec::new();
        for _ in 0..count {
            let mut next = || {
                let (head, rest) = data.split_at_checked(4)?;
                data = rest;
                Some(u32::from_le_bytes(head.try_into().ok()?))
            };
            let (from, width, height, len) = (f32::from_bits(next()?), next()? as usize, next()? as usize, next()? as usize);
            let (packed, rest) = data.split_at_checked(len)?;
            data = rest;
            let size = width.checked_mul(height)?.checked_mul(4)?;
            let mut bytes = Vec::new();
            bytes.try_reserve_exact(size).ok()?;
            let (mut inflate, mut over) = (Inflate::new(Format::Zlib), false);
            inflate.feed(packed, &mut |chunk| {
                over |= bytes.len() + chunk.len() > size;
                if !over {
                    bytes.extend_from_slice(chunk);
                }
            }).ok()?;
            inflate.finish().ok()?;
            if over || bytes.len() != size {
                return None;
            }
            let pixels = bytes.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
            views.push(View { from, width, height, pixels });
        }
        Some(Minimap { left, top, scale, views })
    }
}
