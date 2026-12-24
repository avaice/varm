// 断面をつないで、腿の形を作る。造形中は mm、書き出し時に関節からの m に直す
use std::f32::consts::TAU;
use varm::math::{Vec3, v3};
use varm::model::{Corner, Mesh};

// 上から下に並んだ輪。rows は (中心 x, 高さ, 中心 z, 横半径, 奥行き半径)、sides は 1 周の角の数
pub fn loft(stuff: u8, rows: &[[f32; 5]], sides: usize, joint: Vec3) -> Mesh {
    let point = |j: usize, i: usize| {
        let ([x, y, z, w, d], angle) = (rows[j], TAU * i as f32 / sides as f32);
        v3(x + w * angle.sin(), y, z + d * angle.cos())
    };
    let id = |j: usize, i: usize| (j * sides + i % sides) as u16;
    let last = rows.len() - 1;
    let (mut corners, mut faces) = (Vec::new(), Vec::new());
    for j in 0..rows.len() {
        for i in 0..sides {
            // 隣り合う断面の接線から、傾きに沿った法線を求める
            let tangent = point(j, i + 1) - point(j, i + sides - 1);
            let along = point((j + 1).min(last), i) - point(j.saturating_sub(1), i);
            let normal = along.cross(tangent).unit();
            corners.push(Corner { at: point(j, i) * 0.001 - joint, normal, stuff, shade: 0.92 + normal.y * 0.08, uv: [0; 2] });
            if j > 0 {
                let (a, b, c, d) = (id(j - 1, i), id(j, i), id(j, i + 1), id(j - 1, i + 1));
                faces.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    for i in 1..sides - 1 {
        faces.extend([[id(0, 0), id(0, i), id(0, i + 1)], [id(last, 0), id(last, i + 1), id(last, i)]]);
    }
    Mesh::new(corners, faces)
}
