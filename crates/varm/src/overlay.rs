// GPU で描く側（varm-tools の gpu）のための窓口。CPU の描画と同じ絵になるように、模様と定数と、映す床の決め方を貸す
pub use crate::air::{FAR, SHIFT, SKY};
pub use crate::figure::CALM;
pub use crate::mirror::{BASE, FAINT, SHRINK, Scout};
pub use crate::objects::{LEAST, cloud};
pub use crate::post::{CELL, CURVE, EXPOSURE, GAIN, GRAIN, LIFT, SHARE, TOP, grains};
pub use crate::surface::Skins;
