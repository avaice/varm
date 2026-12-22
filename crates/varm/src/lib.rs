#![no_std]

extern crate alloc;

pub mod actor;
pub mod app;
pub mod around;
pub mod baked;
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
pub mod model;
pub mod nav;
pub mod objects;
pub mod opening;
pub mod player;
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
pub mod surface;
pub mod tactics;
pub mod weapon;
pub mod wire;
pub mod work;

// 描く大きさの標準。画面へは 2 倍に拡大して出す
pub const WIDTH: usize = 512;
pub const HEIGHT: usize = 384;
const PIXELS: usize = 270_000; // 描く画素の数の上限。広い画面には、拡大する割合を上げて出す

// 描く大きさ（4 の倍数）と、画面へ出すときに拡大する割合
#[derive(Clone, Copy, PartialEq)]
pub struct View {
    pub width: usize,
    pub height: usize,
    pub scale: usize,
}

impl View {
    // width × height 画素の画面いっぱいに出す
    pub fn fit(width: usize, height: usize) -> View {
        let scale = (2..8).find(|scale| (width / scale) * (height / scale) <= PIXELS).unwrap_or(8);
        View { width: width / scale / 4 * 4, height: height / scale / 4 * 4, scale }
    }

    // 拡大する割合を 1 つ上げて、粗く描く。出す画面は、同じか少し小さい
    pub fn coarse(self) -> View {
        let (width, height) = self.out();
        let scale = (self.scale + 1).min(8);
        View { width: width / scale / 4 * 4, height: height / scale / 4 * 4, scale }
    }

    // 出す画面の画素数
    pub fn out(self) -> (usize, usize) {
        (self.width * self.scale, self.height * self.scale)
    }
}

#[cfg(test)]
mod tests {
    use super::View;

    #[test]
    fn view_keeps_the_drawn_size_small() {
        for (screen, drawn) in [((1024, 768), (512, 384, 2)), ((1366, 768), (680, 384, 2)), ((1920, 1080), (640, 360, 3)), ((2560, 1440), (640, 360, 4)), ((3840, 2160), (640, 360, 6))] {
            let view = View::fit(screen.0, screen.1);
            assert_eq!((view.width, view.height, view.scale), drawn);
        }
    }

    #[test]
    fn coarse_view_fits_in_the_same_screen() {
        let view = View::fit(1400, 1050).coarse();
        assert_eq!((view.width, view.height, view.scale), (348, 260, 4));
        let view = View { width: 160, height: 120, scale: 8 }.coarse();
        assert_eq!(view.out(), (1280, 960));
    }
}
