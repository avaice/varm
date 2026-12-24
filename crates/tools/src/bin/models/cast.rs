// 人物の形のファイル（.kpc）を読み書きする。中身は、模様と、段階ごとに PARTS 個（腿まで色を塗った人物は 1 つ多い）の形。
// Blender が書く元の形（KPC1、KPC2）は 4 段で、弾を当てる形がない。元の形の HITS 段目を写す
use std::sync::Arc;
use varm::cast::{HEAD, PARTS, SHIN, SHOE, UPPER};
use varm::math::v3;
use varm::model::{Atlas, Corner, HIT, Mesh, Part, SHAPES};

const BASE: usize = 4; // 元の形の段階の数
const HITS: usize = 2; // 弾を当てる形にする段階
const BODY: [usize; 4] = [UPPER, HEAD, SHIN, SHOE]; // 弾の当たる部位

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn bytes(&mut self, len: usize) -> Option<&[u8]> {
        let (head, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(head)
    }

    fn word(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?) as usize)
    }

    fn float(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }
}

// 形は部位の関節から見た位置で、x が右、y が上、z が前
pub fn read(data: &[u8]) -> Option<Vec<Part>> {
    let mut data = Reader(data);
    // 数が多い方は、最後に色を塗った腿がある
    let (count, shapes) = match data.bytes(4)? {
        b"KPC1" => (PARTS, BASE),
        b"KPC2" => (PARTS + 1, BASE),
        b"KPC5" => (PARTS, SHAPES),
        b"KPC6" => (PARTS + 1, SHAPES),
        _ => return None,
    };
    let atlases = (0..data.word()?).map(|_| {
        let len = data.word()?;
        Atlas::read(data.bytes(len)?.to_vec()).map(Arc::new)
    }).collect::<Option<Vec<_>>>()?;
    let mut parts: Vec<Part> = (0..count).map(|_| Default::default()).collect();
    for level in 0..shapes {
        for part in &mut parts {
            let (corners, faces, atlas) = (data.word()?, data.word()?, data.word()?);
            let corners = (0..corners).map(|_| {
                let mut f = [0.0; 8];
                for v in &mut f {
                    *v = data.float()?;
                }
                let tail = data.bytes(4)?;
                let normal = v3(f[3], f[4], f[5]);
                // つぶれた面にしか付かない頂点は、法線がない
                let normal = if normal.length() > 0.5 { normal.unit() } else { v3(0.0, 1.0, 0.0) };
                Some(Corner { at: v3(f[0], f[1], f[2]), normal, uv: [f[6], f[7]].map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16), stuff: tail[0], shade: tail[1] as f32 / 255.0 })
            }).collect::<Option<Vec<_>>>()?;
            let faces = data.bytes(faces * 6)?.chunks_exact(6).map(|f| [0, 2, 4].map(|i| u16::from_le_bytes([f[i], f[i + 1]]))).collect();
            part[level] = match atlases.get(atlas) {
                Some(atlas) => Mesh::painted(corners, faces, atlas.clone()),
                None => Mesh::new(corners, faces),
            };
        }
    }
    if shapes == BASE {
        for part in BODY {
            let Mesh { corners, faces, .. } = &parts[part][HITS];
            parts[part][HIT] = Mesh::new(corners.clone(), faces.clone());
        }
    }
    data.0.is_empty().then_some(parts)
}

#[allow(dead_code)] // 書くのは lods だけ
pub fn write(parts: &[Part]) -> Vec<u8> {
    let mut data = if parts.len() > PARTS { b"KPC6".to_vec() } else { b"KPC5".to_vec() };
    let mut atlases: Vec<&Arc<Atlas>> = Vec::new();
    for atlas in parts.iter().flatten().filter_map(|mesh| mesh.atlas.as_ref()) {
        if !atlases.iter().any(|a| Arc::ptr_eq(a, atlas)) {
            atlases.push(atlas);
        }
    }
    let word = |data: &mut Vec<u8>, v: usize| data.extend_from_slice(&(v as u32).to_le_bytes());
    word(&mut data, atlases.len());
    for atlas in &atlases {
        word(&mut data, atlas.encoded.len());
        data.extend_from_slice(&atlas.encoded);
    }
    for level in 0..SHAPES {
        for mesh in parts.iter().map(|part| &part[level]) {
            let atlas = mesh.atlas.as_ref().and_then(|atlas| atlases.iter().position(|a| Arc::ptr_eq(a, atlas)));
            [mesh.corners.len(), mesh.faces.len(), atlas.unwrap_or(u32::MAX as usize)].into_iter().for_each(|v| word(&mut data, v));
            for c in &mesh.corners {
                let floats = [c.at.x, c.at.y, c.at.z, c.normal.x, c.normal.y, c.normal.z, c.uv[0] as f32 / 65535.0, c.uv[1] as f32 / 65535.0];
                floats.into_iter().for_each(|v| data.extend_from_slice(&v.to_le_bytes()));
                data.extend_from_slice(&[c.stuff, (c.shade * 255.0).round() as u8, 0, 0]);
            }
            mesh.faces.iter().flatten().for_each(|i| data.extend_from_slice(&i.to_le_bytes()));
        }
    }
    data
}
