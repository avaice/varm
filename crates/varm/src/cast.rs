// 体の関節は共通。衣装や髪、顔は別の形を焼いておく。
use crate::math::{Vec3, v3};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Character {
    Nana,
    Ruri,
    Yuki,
    Shiori,
    Mia,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Expression {
    Rest,
    Blink,
    Focus,
    Hurt,
    Happy,
    Down,
}

pub struct Appearance {
    pub who: Character,
    pub side: usize,
    pub expression: Expression,
}

pub const CAST: [Character; 5] = [Character::Nana, Character::Ruri, Character::Yuki, Character::Shiori, Character::Mia];
pub const FACES: [Expression; 6] = [Expression::Rest, Expression::Blink, Expression::Focus, Expression::Hurt, Expression::Happy, Expression::Down];

// models.bin の順番。共通の形に続き、キャラごとに関節と表情を並べる。
pub const KNOT: Vec3 = v3(0.0, 1.64, 0.0);
pub const BOMB: usize = 0;
pub const HELD: usize = 1;
pub const THIGH: usize = 2;
pub const UPPER: usize = 0;
pub const HEAD: usize = 1;
pub const LOCKS: usize = 2;
pub const SKIRT: usize = 3;
pub const SHIN: usize = 4;
pub const SHOE: usize = 5;
pub const FACE: usize = 6;
pub const PARTS: usize = FACE + FACES.len();
pub const COUNT: usize = THIGH + 1 + CAST.len() * PARTS;
// New model banks may append one painted thigh per character. Old indices are unchanged.
pub const PAINTED_COUNT: usize = COUNT + CAST.len();
// その後ろに、手に持つターンテーブル
pub const TABLE: usize = PAINTED_COUNT;
pub const TABLE_COUNT: usize = TABLE + 1;

impl Character {
    pub const fn start(self) -> usize {
        THIGH + 1 + self as usize * PARTS
    }

    pub const fn painted_thigh(self) -> usize {
        COUNT + self as usize
    }

    // 裾が長いスカート。傾けずに、脚に当たる所を広げる
    pub const fn gown(self) -> bool {
        matches!(self, Character::Nana | Character::Ruri)
    }
}

// 材質ごとの反射率。陣営を変えても髪と瞳の色は変えない。
pub const CLOTH: u8 = 0;
pub const TRIM: u8 = 1;
pub const GEAR: u8 = 2;
pub const HAIR: u8 = 3;
pub const DARK: u8 = 4;
pub const SKIN: u8 = 5;
pub const GUN: u8 = 6;
pub const TAN: u8 = 7;
pub const LEATHER: u8 = 8;
pub const GLASS: u8 = 9;
pub const MARK: u8 = 10;
pub const LAMP: u8 = 11;
pub const IVORY: u8 = 12;
pub const ROSE: u8 = 13;
pub const IRIS: u8 = 14;
pub const HIGHLIGHT: u8 = 15;
pub const DEEP: u8 = 16;
pub const LASH: u8 = 17;
pub const MOUTH: u8 = 18;
pub const ACCENT: u8 = 19;
pub const LIGHT_HAIR: u8 = 20;
pub const TIGHTS: u8 = 21;
pub const GOLD: u8 = 22;

// 肌に当たる光の色（赤、緑、青）。まわりの青い光で灰色に見えないように、少し暖かくする
pub const WARM: Vec3 = v3(1.14, 1.0, 0.90);

pub const SHINE: [f32; 23] =
    [0.02, 0.03, 0.10, 0.20, 0.03, 0.02, 0.50, 0.30, 0.12, 0.0, 0.08, 0.0, 0.03, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.06, 0.24, 0.03, 0.48];

pub fn colors(who: Character, side: usize) -> [Vec3; SHINE.len()] {
    use Character::*;
    // 上着、縁、髪、毛先、瞳、瞳の上半分、リボン、靴
    let [cloth, trim, hair, tip, iris, deep, accent, shoe] = match who {
        Nana => [0xf6eee9, 0xb98fcb, 0x8a6178, 0xb38aa2, 0xa77ad6, 0x4b2d6e, 0xb07ccc, 0xf6eeee],
        Ruri => [0xba8ce6, 0x443158, 0xbe91ff, 0xe2bdff, 0xff70b5, 0x882567, 0xe2b6ff, 0xe5d3ff],
        Yuki => [0xfff2de, 0x83d5c0, 0xe8dff6, 0xfff8ff, 0x6bf5c4, 0x267167, 0x245961, 0xffefda],
        Shiori => [0xfff0d8, 0x9dbdff, 0x875145, 0xb47e65, 0x65baff, 0x303a95, 0x36589a, 0x88543b],
        Mia => [0xe587a7, 0x4b334e, 0x513549, 0xe077a4, 0xff85bd, 0x96265c, 0xff88ae, 0x352034],
    };
    let rgb = |hex: u32| {
        let c = |shift: u32| {
            let x = ((hex >> shift) & 255) as f32 / 255.0;
            x * x * x
        };
        v3(c(16), c(8), c(0))
    };
    [
        rgb(cloth),
        rgb(trim),
        rgb(0x413a55),
        rgb(hair),
        rgb(0x34293d),
        v3(1.22, 0.80, 0.68),
        v3(0.026, 0.027, 0.030),
        v3(0.39, 0.105, 0.032),
        rgb(shoe),
        rgb(0x25152e),
        if side == 0 { v3(1.65, 0.25, 0.018) } else { v3(0.035, 0.45, 1.75) },
        v3(2.4, 0.12, 0.05),
        v3(1.12, 1.06, 1.10),
        v3(1.18, 0.41, 0.43),
        rgb(iris),
        v3(2.5, 2.5, 2.5),
        rgb(deep),
        rgb(0x39172c),
        rgb(0xa23751),
        rgb(accent),
        rgb(tip),
        // 腿。模様を塗ったすねと、膝でつながる色にする
        rgb(match who { Nana => 0xfff6f4, Ruri => 0x4e4141, Yuki => 0xebcfc3, Shiori => 0xebe0dd, Mia => 0x4a3c44 }),
        rgb(0xffca6b),
    ]
}
