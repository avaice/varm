// GPU で描く側（varm-tools の gpu）のための窓口。CPU の描画と同じ絵になるように、模様と定数と、映す床の決め方を貸す
pub use crate::air::{FAR, SHIFT, SKY};
pub use crate::figure::CALM;
pub use crate::flare::{MOST, PALE};
pub use crate::mirror::{BASE, FAINT, SHRINK, Scout};
pub use crate::objects::{CLOUD, FLARE, LEAST, LUMPS, flare};
pub use crate::post::{CELL, CURVE, EXPOSURE, GAIN, GRAIN, LIFT, SHARE, TOP, grains};
pub use crate::surface::Skins;
use alloc::vec::Vec;

// 煙のムラ。CLOUD 四方で、上下左右がつながる。青と緑に、別々のムラが入っている
pub fn cloud() -> Vec<u32> {
    let wide = crate::objects::cloud();
    wide.chunks_exact(wide.len() / (CLOUD + 1)).take(CLOUD).flat_map(|row| &row[..CLOUD]).copied().collect()
}
