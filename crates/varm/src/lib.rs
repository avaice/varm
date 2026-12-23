#![no_std]

extern crate alloc;

pub mod actor;
pub mod air;
pub mod app;
pub mod around;
pub mod baked;
mod bleed;
pub mod body;
pub mod bot;
pub mod cast;
pub mod chat;
mod closeup;
mod detail;
pub mod dome;
pub mod effects;
pub mod emblem;
pub mod game;
pub mod grenade;
mod figure;
pub mod flare;
pub mod fog;
pub mod glow;
pub mod held;
mod hud;
mod inspect;
mod lanes;
mod result;
pub mod light;
pub mod math;
pub mod mind;
pub mod minimap;
mod mirror;
pub mod motes;
pub mod muzzle;
pub mod model;
pub mod nav;
pub mod objects;
pub mod opening;
#[cfg(feature = "overlay")]
pub mod overlay;
pub mod player;
pub mod puff;
pub mod post;
pub mod radio;
pub mod render;
pub mod ladder;
pub mod people;
pub mod roster;
pub mod scene;
pub mod screen;
pub mod shade;
mod sight;
pub mod simd;
pub mod sound;
pub mod sprite;
mod squash;
mod store;
pub mod sweep;
mod tempo;
pub mod sunlit;
pub mod surface;
pub mod tactics;
pub mod twigs;
pub mod weapon;
pub mod wire;
pub mod work;

// 画面の大きさの標準
pub const WIDTH: usize = 1024;
pub const HEIGHT: usize = 768;
const PIXELS: usize = 800_000; // 描く画素の数の上限。広い画面には、これより小さく描いて拡大する

// 描く大きさ（width は 4 の倍数）と、画面へ出す大きさ
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub width: usize,
    pub height: usize,
    pub wide: usize,
    pub tall: usize,
}

impl View {
    // width × height 画素の画面いっぱいに出す
    pub fn fit(width: usize, height: usize) -> View {
        let (wide, tall) = (width.max(4) / 4 * 4, height.max(1));
        let share = libm::sqrtf(PIXELS as f32 / (wide * tall) as f32).min(1.0);
        View { width: wide, height: tall, wide, tall }.shrink(share)
    }

    // 出す大きさは変えずに、描く大きさの縦と横を share 倍（1 以下）にする
    pub fn shrink(self, share: f32) -> View {
        let width = ((self.width as f32 * share) as usize / 4 * 4).max(4);
        View { width, height: ((self.height as f32 * share) as usize).max(1), ..self }
    }

    // 画面へ出す大きさ
    pub fn out(self) -> (usize, usize) {
        (self.wide, self.tall)
    }
}

#[cfg(test)]
mod tests {
    use super::View;

    #[test]
    fn view_limits_the_drawn_size() {
        for (screen, drawn) in [((1024, 768), (1024, 768)), ((1280, 800), (1128, 707)), ((1366, 768), (1188, 671)), ((1920, 1080), (1192, 670))] {
            let view = View::fit(screen.0, screen.1);
            assert_eq!((view.width, view.height), drawn);
            assert_eq!(view.out(), (screen.0 / 4 * 4, screen.1));
        }
    }

    #[test]
    fn smaller_view_fills_the_same_screen() {
        let view = View::fit(1024, 768).shrink(0.75);
        assert_eq!((view.width, view.height, view.out()), (768, 576, (1024, 768)));
    }
}
