// 対戦中に重ねる表示
use crate::actor::Actor;
use crate::app::Lang;
use crate::bot::flat;
use crate::chat;
use crate::emblem::{Emblems, Kills};
use crate::game::{ATTACK, BADGE, Bomb, Game, HIT, Mode, PLANT, Phase, Why, beep};
use crate::math::{Camera, Vec3, v3};
use crate::radio::{KEEP, LINES, Line, Say};
use crate::render::{HALF_WIDTH, half_height};
use crate::screen::{Screen, Side, mix};
use crate::weapon::{ALL, Weapon};
use alloc::format;
use alloc::vec;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;
use crate::minimap::{Minimap, View};
use crate::nav::Nav;

pub const WHITE: u32 = 0x00F4_F2E8;
pub const GRAY: u32 = 0x00A8_ACB0;
pub const RED: u32 = 0x00FF_5A46;
pub const DARK: u32 = 0x0008_0A0E;
const LIST: f32 = 2.5; // 持ち替えてから、武器の一覧を出しておく秒数
pub const COLORS: [u32; 2] = [0x00FF_9A3C, 0x0058_B4FF]; // 攻撃側、防御側

// 上から見たマップの絵。手書きのミニマップがあれば、それを使う
pub struct Chart {
    cells: Vec<bool>,
    width: usize,
    height: usize,
    corner: (f32, f32),
    cell: f32, // 1 升の長さ（m）
    map: Option<Rc<Minimap>>,
    fit: RefCell<(f32, Vec<Vec<u32>>)>, // 画面に合わせて縮めた絵と、そのときの大きさ
    small: RefCell<(f32, Vec<Vec<u32>>)>, // デバッグの表示に使う、小さく縮めた絵
}

impl Chart {
    pub fn new(game: &Game) -> Chart {
        match &game.minimap {
            Some(map) => Self::picture_map(map.clone()),
            None => Self::from_nav(&game.nav),
        }
    }

    pub fn preview(scene: &crate::scene::Scene) -> Chart {
        match &scene.minimap {
            Some(map) => {
                let mut map = map.clone();
                // 試合中の絵はそのままに、プレビューだけ背景の線が透けるようにする。
                let view = map.view(0.0);
                for pixel in &mut map.views[view].pixels {
                    let alpha = (*pixel >> 24) * 3 / 4;
                    *pixel = (*pixel & 0x00FF_FFFF) | (alpha << 24);
                }
                Self::picture_map(Rc::new(map))
            }
            None => Self::from_nav(&Nav::new(scene)),
        }
    }

    fn picture_map(map: Rc<Minimap>) -> Chart {
        Chart { cells: Vec::new(), width: 0, height: 0, corner: (0.0, 0.0), cell: 1.0, map: Some(map), fit: RefCell::default(), small: RefCell::default() }
    }

    pub fn from_nav(nav: &Nav) -> Chart {
        let nodes = &nav.nodes;
        let (mut low, mut high) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for node in nodes {
            low = (low.0.min(node.at.x), low.1.min(node.at.z));
            high = (high.0.max(node.at.x), high.1.max(node.at.z));
        }
        let long = (high.0 - low.0).max(high.1 - low.1).max(1.0);
        let cell = (long / 160.0).max(0.25);
        let corner = (low.0 - cell * 0.5, low.1 - cell * 0.5);
        let (width, height) = (((high.0 - low.0) / cell) as usize + 1, ((high.1 - low.1) / cell) as usize + 1);
        let mut cells = vec![false; width * height];
        for node in nodes {
            let (x, z) = (((node.at.x - corner.0) / cell) as usize, ((node.at.z - corner.1) / cell) as usize);
            cells[z.min(height - 1) * width + x.min(width - 1)] = true;
        }
        Chart { cells, width, height, corner, cell, map: None, fit: RefCell::default(), small: RefCell::default() }
    }

    // 読み込み中は、縦長・横長どちらの絵でも中央に置く。
    pub fn overview(&self, screen: &mut Screen, size: f32) {
        let (w, h) = match &self.map {
            Some(map) => (map.views[0].width, map.views[0].height),
            None => (self.width, self.height),
        };
        let scale = size / w.max(h) as f32;
        let left = (screen.width as f32 - w as f32 * scale) * 0.5;
        let top = (screen.height as f32 - h as f32 * scale) * 0.5;
        if let Some(map) = &self.map {
            self.picture(map, map.view(0.0), screen, left, top, size);
        } else {
            self.grid(screen, left, top, size, true);
        }
    }

    // 升目の絵を描いて、座標を画面に移す (x0, y0, 1 m の画素数) を返す
    fn grid(&self, screen: &mut Screen, left: f32, top: f32, size: f32, preview: bool) -> (f32, f32, f32) {
        let unit = size / 190.0;
        let scale = size / self.width.max(self.height) as f32; // 1 升の画素数
        let (wide, tall) = (self.width as f32 * scale, self.height as f32 * scale);
        if !preview {
            screen.fill(left - 6.0 * unit, top - 6.0 * unit, wide + 12.0 * unit, tall + 12.0 * unit, DARK, 0.45);
        }
        let alpha = if preview { 152 } else { 87 };
        // z の大きい方を上にする
        let columns: Vec<usize> = (0..wide as usize).map(|x| ((x as f32 / scale) as usize).min(self.width - 1)).collect();
        for y in 0..tall as usize {
            let row = self.height - 1 - ((y as f32 / scale) as usize).min(self.height - 1);
            let cells = &self.cells[row * self.width..][..self.width];
            let line = screen.row(top as usize + y);
            for (p, column) in line.iter_mut().skip(left as usize).zip(&columns) {
                if cells[*column] {
                    *p = mix(*p, 0x00C8_CCD2, alpha);
                }
            }
        }
        let meter = scale / self.cell;
        (left - self.corner.0 * meter, top + tall + self.corner.1 * meter, meter)
    }

    // 手書きの絵を描いて、座標を画面に移す (x0, y0, 1 m の画素数) を返す
    fn picture(&self, map: &Minimap, view: usize, screen: &mut Screen, left: f32, top: f32, size: f32) -> (f32, f32, f32) {
        Chart::paint(&self.fit, map, view, screen, left, top, size)
    }

    fn paint(fit: &RefCell<(f32, Vec<Vec<u32>>)>, map: &Minimap, view: usize, screen: &mut Screen, left: f32, top: f32, size: f32) -> (f32, f32, f32) {
        let (width, height) = (map.views[0].width, map.views[0].height);
        let k = size / width.max(height) as f32;
        let mut fit = fit.borrow_mut();
        if fit.0 != size {
            *fit = (size, map.views.iter().map(|v| shrink(v, k)).collect());
        }
        let (wide, tall) = ((width as f32 * k) as usize, (height as f32 * k) as usize);
        let pixels = &fit.1[view.min(fit.1.len() - 1)];
        let (left, top) = (left as usize, top as usize);
        for y in 0..tall {
            let line = screen.row(top + y);
            for (x, p) in line.iter_mut().skip(left).take(wide).enumerate() {
                let c = pixels[y * wide + x];
                let a = c >> 24;
                if a > 0 {
                    *p = mix(*p, c & 0x00FF_FFFF, a + (a >> 7));
                }
            }
        }
        let meter = map.scale * k;
        (left as f32 - map.left * meter, top as f32 + map.top * meter, meter)
    }

    // デバッグの表示に使う、小さなマップ。高さ y の階を描いて、座標を画面に移す (x0, y0, 1 m の画素数) を返す
    pub fn small(&self, screen: &mut Screen, left: f32, top: f32, size: f32, y: f32) -> (f32, f32, f32) {
        match &self.map {
            Some(map) => Chart::paint(&self.small, map, map.view(y), screen, left, top, size),
            None => self.grid(screen, left, top, size, false),
        }
    }

    fn draw(&self, game: &Game, screen: &mut Screen, left: f32, top: f32, size: f32) {
        let unit = size / 190.0;
        let view = self.map.as_ref().map(|map| map.view(game.actors[game.watched].player.at.y));
        let (x0, y0, meter) = match (&self.map, view) {
            (Some(map), Some(view)) => self.picture(map, view, screen, left, top, size),
            _ => self.grid(screen, left, top, size, false),
        };
        let place = |p: Vec3| (x0 + p.x * meter, y0 - p.z * meter);
        for (i, (min, max)) in game.sites.iter().enumerate().filter(|_| !game.deathmatch()) {
            let at = place((*min + *max) * 0.5);
            let letter = ["A", "B", "C", "D"][i.min(3)];
            match (&self.map, view) {
                // 手書きの絵では、ほかの階のサイトは字だけ薄く出す
                (Some(map), Some(view)) => {
                    let here = map.view(min.y) == view;
                    let color = if here { 0x003C_3222 } else { 0x00D8_C79C };
                    screen.text(letter, (at.0, at.1 - 8.0 * unit), 15.0 * unit, color, if here { 1.0 } else { 0.85 }, Side::Middle);
                }
                _ => screen.text(letter, (at.0, at.1 - 9.0 * unit), 18.0 * unit, 0x00FF_E08A, 1.0, Side::Middle),
            }
        }
        let team = game.team();
        let all = game.me.is_none(); // 観戦なら、両方の陣営を出す
        for at in game.seen(team).filter(|_| !all) {
            screen.dot(place(at), 3.2 * unit, RED, 1.0);
        }
        for actor in game.actors.iter().enumerate().filter(|(i, a)| (all || a.team == team) && a.alive() && *i != game.watched).map(|(_, a)| a) {
            let color = COLORS[game.side(actor.team)];
            let at = place(actor.player.at);
            let (s, c) = (libm::sinf(actor.player.yaw), libm::cosf(actor.player.yaw));
            screen.line(at, (at.0 + s * 7.0 * unit, at.1 - c * 7.0 * unit), 1.0 * unit, color, 0.9);
            screen.dot(at, 3.2 * unit, color, 1.0);
        }
        // 爆弾。防御側には、置かれてから見える
        let spot = match game.bomb {
            Bomb::Dropped(at) if all || game.side(team) == ATTACK => Some((at, true)),
            Bomb::Held(i) if all || game.side(team) == ATTACK => Some((game.actors[i].player.at, true)),
            Bomb::Planted { at, left } => Some((at, beep(left))),
            _ => None,
        };
        if let Some((at, on)) = spot {
            let at = place(at);
            screen.fill(at.0 - 2.5 * unit, at.1 - 2.5 * unit, 5.0 * unit, 5.0 * unit, if on { RED } else { 0x0080_2018 }, 1.0);
        }
        // 目を借りている兵士は、見ている範囲と一緒に、ほかより上に大きく出す
        let me = &game.actors[game.watched];
        if me.alive() {
            let at = place(me.player.at);
            let half = libm::atanf(HALF_WIDTH / game.zoom());
            cone(screen, at, me.player.yaw, half, 40.0 * unit);
            screen.dot(at, 6.0 * unit, DARK, 0.85);
            screen.dot(at, 4.6 * unit, WHITE, 1.0);
            screen.dot(at, 2.4 * unit, COLORS[game.side(me.team)], 1.0);
        }
    }
}

// 見ている範囲の扇形。遠くほど薄くする
fn cone(screen: &mut Screen, at: (f32, f32), yaw: f32, half: f32, reach: f32) {
    let (x0, y0) = ((at.0 - reach).max(0.0) as usize, (at.1 - reach).max(0.0) as usize);
    let (x1, y1) = ((at.0 + reach + 1.0) as usize, (at.1 + reach + 1.0) as usize);
    let (s, c) = (libm::sinf(yaw), libm::cosf(yaw));
    let edge = libm::cosf(half);
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = (x as f32 + 0.5 - at.0, at.1 - (y as f32 + 0.5));
            let far = libm::sqrtf(dx * dx + dy * dy);
            if far > reach || far < 1.0 {
                continue;
            }
            // 向きとの角度の cos。扇の縁は 1 画素ほどぼかす
            let along = (dx * s + dy * c) / far;
            let side = ((along - edge) * far * 2.0).clamp(0.0, 1.0);
            let t = far / reach;
            screen.blend(x, y, WHITE, side * (1.0 - t * t) * 0.7);
        }
    }
}

// 絵を k 倍に縮める（面積で平均し、透明な所の色は混ぜない）
fn shrink(view: &View, k: f32) -> Vec<u32> {
    let (wide, tall) = ((view.width as f32 * k) as usize, (view.height as f32 * k) as usize);
    let span = |i: usize, limit: usize| ((i as f32 / k) as usize).min(limit - 1)..(((i + 1) as f32 / k) as usize).clamp(((i as f32 / k) as usize).min(limit - 1) + 1, limit);
    let mut out = vec![0u32; wide * tall];
    for y in 0..tall {
        let rows = span(y, view.height);
        for x in 0..wide {
            let columns = span(x, view.width);
            let (mut sum, mut alpha, mut count) = ([0u32; 3], 0u32, 0u32);
            for sy in rows.clone() {
                for sx in columns.clone() {
                    let c = view.pixels[sy * view.width + sx];
                    let a = c >> 24;
                    for (k, part) in sum.iter_mut().enumerate() {
                        *part += (c >> (16 - 8 * k) & 0xFF) * a;
                    }
                    alpha += a;
                    count += 1;
                }
            }
            if alpha > 0 {
                let color = sum.iter().fold(0, |c, part| c << 8 | part / alpha);
                out[y * wide + x] = (alpha / count) << 24 | color;
            }
        }
    }
    out
}

// inspect なら、デバッグの表示と重なるミニマップ、無線、チャットを出さない
/// keys: 操作のキー（E 設置、G 爆弾など）を添える。画面のボタンで遊ぶときは添えない
pub fn draw(game: &Game, chart: &Chart, kills: &Kills, camera: &Camera, screen: &mut Screen, radio_lang: Lang, inspect: bool, keys: bool) {
    let lang = Lang::En;
    let (width, height) = (screen.width as f32, screen.height as f32);
    let (x, y) = (libm::floorf(width * 0.5), libm::floorf(height * 0.5));
    let unit = (height / 768.0).max(0.45);
    let actor = &game.actors[game.watched];
    let team = game.team();
    let map = screen.from_left(24.0 * unit, 0.0, 261.5 * unit); // ミニマップの左端

    if game.mode == Mode::Walk {
        chart.draw(game, screen, map, 24.0 * unit, 237.5 * unit);
        return;
    }
    if game.blast > 0.6 {
        screen.veil(0x00FF_F0D0, (game.blast - 0.6) * 2.2);
    }
    if actor.blind > 0.0 && actor.alive() {
        screen.veil(0x00FF_FFFF, (actor.blind * 0.9).min(0.97));
    }
    // 3D に重ねるものは、画面全体の真ん中に合わせる
    {
        let screen = &mut screen.whole();
        let (x, y) = (libm::floorf(screen.width as f32 * 0.5), y);
        if actor.alive() && actor.scoped {
            scope(screen, (x, y), unit);
        }
        names(game, camera, screen, unit);
        if actor.alive() {
            sight(game, actor, screen, (x, y), unit);
        }
        // 撃たれた方向
        for (from, left) in &game.hurt {
            let way = *from - camera.eye;
            let angle = libm::atan2f(way.dot(camera.right), way.dot(camera.forward));
            let at = |angle: f32| (x + libm::sinf(angle) * 120.0 * unit, y - libm::cosf(angle) * 120.0 * unit);
            for i in -3..3 {
                let part = |i: i32| angle + i as f32 * 0.09;
                screen.line(at(part(i)), at(part(i + 1)), 3.5 * unit, RED, (left * 1.2).min(0.8));
            }
        }
    }

    if !inspect {
        chart.draw(game, screen, map, 24.0 * unit, 237.5 * unit);
    }
    top(game, screen, x, unit);
    badge(game, kills, screen, x, unit);
    feed(game, screen, width, unit);
    if !inspect {
        radio(game, screen, height, unit, radio_lang);
        chat(game, screen, height - 262.0 * unit, 8, lang);
    }

    // 体力と弾
    let bottom = height - 26.0 * unit;
    let right = screen.from_right(width, bottom - 50.0 * unit, height);
    if actor.alive() {
        let health = actor.health.max(0);
        let color = if health <= 30 { RED } else { WHITE };
        screen.text(&format!("{health}"), (30.0 * unit, bottom - 50.0 * unit), 46.0 * unit, color, 1.0, Side::Left);
        screen.fill(120.0 * unit, bottom - 20.0 * unit, 130.0 * unit, 7.0 * unit, DARK, 0.5);
        screen.fill(120.0 * unit, bottom - 20.0 * unit, 1.3 * health as f32 * unit, 7.0 * unit, color, 0.95);
        if actor.weapon.gun() {
            let spare = format!("{}", actor.spare);
            screen.text(&spare, (right - 30.0 * unit, bottom - 28.0 * unit), 24.0 * unit, GRAY, 1.0, Side::Right);
            let left = right - 46.0 * unit - screen.font.width("000", 24.0 * unit);
            let color = if actor.ammo <= actor.weapon.spec().magazine / 6 { RED } else { WHITE };
            screen.text(&format!("{}", actor.ammo), (left, bottom - 50.0 * unit), 46.0 * unit, color, 1.0, Side::Right);
        }
        // 持てる武器。持ち替えた後と、ラウンドの始まりに出す。今持っているものが明るい
        let shown = game.me == Some(game.watched) && (game.phase == Phase::Ready || game.swapped < LIST);
        for (i, weapon) in ALL.into_iter().enumerate().filter(|_| shown) {
            let name = match weapon {
                Weapon::Rifle => lang.tr("RIFLE", "ライフル"),
                Weapon::Sniper => "ASW.338",
                Weapon::Pistol => "BERETTA 92",
                Weapon::Turntable => lang.tr("TURNTABLE", "ターンテーブル"),
            };
            let (color, cover) = if weapon == actor.weapon { (WHITE, 0.95) } else { (GRAY, 0.6) };
            let text = if keys { format!("{}  {name}", i + 1) } else { name.into() };
            screen.text(&text, (right - 30.0 * unit, y + (i as f32 * 28.0 - 20.0) * unit), 20.0 * unit, color, cover, Side::Right);
        }
        for (i, (count, key, text)) in [(actor.flashes, "F", lang.tr("FLASH", "閃光")), (actor.smokes, "Q", lang.tr("SMOKE", "煙"))].into_iter().enumerate() {
            let text = if keys && game.me == Some(game.watched) { format!("{key}  {text}") } else { text.into() };
            let (color, cover) = if count > 0 { (WHITE, 0.9) } else { (GRAY, 0.3) };
            screen.text(&text, (right - (200.0 + i as f32 * 100.0) * unit, bottom - 28.0 * unit), 20.0 * unit, color, cover, Side::Right);
        }
        if game.bomb == Bomb::Held(game.watched) {
            let text = if keys && game.me == Some(game.watched) { format!("G  {}", lang.tr("BOMB", "爆弾")) } else { lang.tr("BOMB", "爆弾").into() };
            screen.text(&text, (right - 30.0 * unit, bottom - 82.0 * unit), 22.0 * unit, COLORS[ATTACK], 1.0, Side::Right);
        }
    }
    if game.me.is_some_and(|me| !game.actors[me].alive()) {
        combat_report(game, screen, unit.min(width / 960.0));
    }
    // TDM で倒れている間は、生き返るまでの秒数
    if game.deathmatch() && game.me == Some(game.watched) && !actor.alive() && game.phase == Phase::Fight {
        let left = libm::ceilf(game.revive[game.watched].max(0.0)) as u32;
        screen.text(&format!("{} {left}", lang.tr("Respawn", "復活まで")), (x, y + 96.0 * unit), 26.0 * unit, WHITE, 1.0, Side::Middle);
    }
    if game.me != Some(game.watched) {
        screen.text(actor.name, (x, bottom - 34.0 * unit), 28.0 * unit, COLORS[game.side(actor.team)], 1.0, Side::Middle);
    }
    // 観戦では、今の熱さも見せる。右が熱く、左が落ち込み
    if let Some(brain) = actor.brain.as_ref().filter(|_| game.me.is_none()) {
        let (long, top) = (70.0 * unit, bottom - 2.0 * unit);
        let wide = long * brain.heat.abs();
        screen.fill(x - long, top, long * 2.0, 5.0 * unit, DARK, 0.55);
        screen.fill(if brain.heat < 0.0 { x - wide } else { x }, top, wide, 5.0 * unit, if brain.heat < 0.0 { COLORS[1] } else { RED }, 0.95);
    }

    // 爆弾の操作
    if let Some(long) = game.chance(game.watched) {
        let plant = long == PLANT;
        let (wide, at) = (220.0 * unit, y + 96.0 * unit);
        if actor.act > 0.0 {
            screen.text(if plant { lang.tr("PLANTING", "設置中") } else { lang.tr("DEFUSING", "解除中") }, (x, at), 22.0 * unit, WHITE, 1.0, Side::Middle);
            screen.fill(x - wide * 0.5, at + 32.0 * unit, wide, 8.0 * unit, DARK, 0.6);
            screen.fill(x - wide * 0.5, at + 32.0 * unit, wide * (actor.act / long).min(1.0), 8.0 * unit, WHITE, 1.0);
        } else if keys && game.me == Some(game.watched) {
            screen.text(if plant { lang.tr("E  PLANT", "E  設置") } else { lang.tr("E  DEFUSE", "E  解除") }, (x, at), 24.0 * unit, WHITE, 1.0, Side::Middle);
        }
    }

    // ラウンドの始まりと終わり
    let (big, small) = (60.0 * unit, 26.0 * unit);
    // 決着の文字は、最後に倒した印と重ならないように下げる
    let line = height * if game.phase == Phase::Over { 0.32 } else { 0.22 };
    let round;
    let (title, color, detail) = match game.phase {
        Phase::Ready if game.deathmatch() => ("TDM", COLORS[game.side(team)], ""),
        Phase::Ready => {
            let side = game.side(team);
            let title = if game.me.is_none() { "" } else if side == ATTACK { "ATTACK" } else { "DEFEND" };
            round = format!("ROUND {}", game.round + 1);
            (title, COLORS[side], round.as_str())
        }
        Phase::Over => {
            let all = game.me.is_none();
            let won = all || game.won.0 == team;
            let text = if all {
                if game.side(game.won.0) == ATTACK { "ATTACK WON" } else { "DEFENSE WON" }
            } else if won { "ROUND WON" } else { "ROUND LOST" };
            let why = match game.won.1 {
                Why::Killed if won && !all => "Enemies eliminated",
                Why::Killed => "Team eliminated",
                Why::Exploded => "Bomb exploded",
                Why::Defused => "Bomb defused",
                Why::Time => "Time ran out",
            };
            (text, if won { WHITE } else { RED }, why)
        }
        _ => return,
    };
    let second = line + big * 1.25;
    let top = if title.is_empty() { second } else { line };
    let bottom = if detail.is_empty() { line + big } else { second + small };
    let wide = screen.font.width(title, big).max(screen.font.width(detail, small)) + 64.0 * unit;
    screen.fill(x - wide * 0.5, top - 14.0 * unit, wide, bottom - top + 32.0 * unit, DARK, 0.68);
    if !title.is_empty() {
        screen.text(title, (x, line), big, color, 1.0, Side::Middle);
    }
    if !detail.is_empty() {
        screen.text(detail, (x, second), small, WHITE, 1.0, Side::Middle);
    }
}

fn combat_report(game: &Game, screen: &mut Screen, u: f32) {
    let rows = game.actors.iter().zip(game.report).filter(|&(_, damage)| damage != (0, 0));
    let count = rows.clone().count();
    if count == 0 {
        return;
    }
    let right = screen.width as f32 - 30.0 * u;
    let left = right - 298.0 * u;
    let top = screen.height as f32 * 0.5 - 64.0 * u;
    screen.fill(left, top, 298.0 * u, (52.0 + count as f32 * 32.0) * u, DARK, 0.84);
    let name = left + 14.0 * u;
    let dealt = right - 90.0 * u;
    let taken = right - 14.0 * u;
    for (label, x, side) in [("DAMAGE", name, Side::Left), ("DEALT", dealt, Side::Right), ("TAKEN", taken, Side::Right)] {
        screen.text(label, (x, top + 12.0 * u), 16.0 * u, GRAY, 1.0, side);
    }
    screen.fill(name, top + 36.0 * u, 270.0 * u, u, GRAY, 0.5);
    for (i, (actor, (outgoing, incoming))) in rows.enumerate() {
        let y = top + (46.0 + i as f32 * 32.0) * u;
        let size = 19.0 * u;
        let fit = (128.0 * u / screen.font.width(actor.name, size)).min(1.0);
        screen.text(actor.name, (name, y), size * fit, WHITE, 1.0, Side::Left);
        for (value, x, color) in [(outgoing, dealt, 0x007F_E6CC), (incoming, taken, 0x00FF_947F)] {
            screen.text(&format!("{value}"), (x, y), size, if value == 0 { GRAY } else { color }, 1.0, Side::Right);
        }
    }
}

// スコープの中。丸の外を黒く塗り、十字の線を引く
fn scope(screen: &mut Screen, (x, y): (f32, f32), unit: f32) {
    let (width, radius) = (screen.width, screen.height as f32 * 0.47);
    for row in 0..screen.height {
        let dy = row as f32 + 0.5 - y;
        let half = libm::sqrtf((radius * radius - dy * dy).max(0.0));
        let (left, right) = ((x - half).max(0.0) as usize, ((x + half) as usize).min(width));
        let line = screen.row(row);
        line[..left].fill(0);
        line[right..width].fill(0);
    }
    screen.line((x - radius, y), (x + radius, y), 0.8 * unit, 0, 0.9);
    screen.line((x, y - radius), (x, y + radius), 0.8 * unit, 0, 0.9);
}

// 照準と、当たった印
fn sight(game: &Game, actor: &Actor, screen: &mut Screen, (x, y): (f32, f32), unit: f32) {
    // 弾が散るほど開く。スコープの中には出さない
    let gap = (actor.spread() * actor.zoom() * game.view / (half_height(screen.width, screen.height) * 2.0) * screen.height as f32).max(4.0 * unit);
    let long = 9.0 * unit;
    // リロード中は十字の代わりに、上から時計回りに埋まる輪
    if actor.reload > 0.0 {
        let done = 1.0 - actor.reload / actor.weapon.spec().reload;
        ring(screen, (x, y), 8.0 * unit, 3.2 * unit, 0x0010_1010, 0.45);
        arc(screen, (x, y), 8.0 * unit, 1.4 * unit, 0x00D8_FFD8, 0.95, done);
    }
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].into_iter().filter(|_| !actor.scoped && actor.reload <= 0.0) {
        let at = |far: f32| (x + dx * far, y + dy * far);
        screen.line(at(gap), at(gap + long), 1.6 * unit, 0x0010_1010, 0.45);
        screen.line(at(gap), at(gap + long), 0.7 * unit, 0x00D8_FFD8, 0.95);
    }
    if game.hit > 0.0 {
        let color = if game.lethal { RED } else { 0x00FF_FFFF };
        for (dx, dy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            let at = |far: f32| (x + dx * far * unit, y + dy * far * unit);
            screen.line(at(8.0), at(16.0), 1.0 * unit, color, game.hit / HIT);
        }
    }
}

// 味方の頭の上の印と名前
fn names(game: &Game, camera: &Camera, screen: &mut Screen, unit: f32) {
    let (width, height) = (screen.width as f32, screen.height as f32);
    let team = game.team();
    for (i, actor) in game.actors.iter().enumerate() {
        if i == game.watched || game.me.is_some() && actor.team != team || !actor.alive() {
            continue;
        }
        let p = actor.player.foot() + v3(0.0, 2.05 - actor.player.duck, 0.0) - camera.eye;
        let z = p.dot(camera.forward);
        if z < 0.3 {
            continue;
        }
        let scale = height * game.zoom() / (half_height(screen.width, screen.height) * 2.0 * z);
        let (x, y) = (width * 0.5 + p.dot(camera.right) * scale, height * 0.5 - p.dot(camera.up) * scale);
        if !(0.0..width).contains(&x) || !(0.0..height).contains(&y) {
            continue;
        }
        let color = COLORS[game.side(actor.team)];
        for side in [-1.0, 1.0] {
            screen.line((x + side * 6.0 * unit, y - 5.0 * unit), (x, y), 1.4 * unit, color, 0.9);
        }
        if (x - width * 0.5).abs() < 130.0 * unit && flat(p) < 20.0 {
            screen.text(actor.name, (x, y - 26.0 * unit), 16.0 * unit, color, 0.95, Side::Middle);
        }
    }
}

// 残り時間、点数、生きている人数
fn top(game: &Game, screen: &mut Screen, x: f32, unit: f32) {
    // 観戦では、見る兵士が替わっても左右を入れ替えない
    let team = if game.me.is_none() { 0 } else { game.team() };
    let edge = 18.0 * unit;
    screen.fill(x - 52.0 * unit, edge, 104.0 * unit, 46.0 * unit, DARK, 0.55);
    if let Bomb::Planted { left, .. } = game.bomb {
        let on = beep(left);
        let at = (x, edge + 23.0 * unit);
        screen.dot(at, 13.0 * unit, if on { RED } else { 0x0070_1C14 }, 1.0);
        screen.dot(at, 5.0 * unit, if on { WHITE } else { 0x0030_0C08 }, 1.0);
    } else {
        let left = if game.phase == Phase::Fight || game.phase == Phase::Ready { libm::ceilf(game.time.max(0.0)) as u32 } else { 0 };
        let color = if game.phase == Phase::Fight && left <= 10 { RED } else { WHITE };
        screen.text(&format!("{}:{:02}", left / 60, left % 60), (x, edge + 6.0 * unit), 32.0 * unit, color, 1.0, Side::Middle);
    }
    // 1 人で残った場面
    let count = |team: usize| game.actors.iter().filter(|a| a.team == team && a.alive()).count();
    let (own, others) = (count(team), count(1 - team));
    if own.min(others) == 1 && own != others && game.phase == Phase::Fight && !game.deathmatch() {
        screen.text(&format!("{own} vs {others}"), (x, edge + 54.0 * unit), 24.0 * unit, WHITE, 1.0, Side::Middle);
    }
    for (team, side) in [(team, -1.0f32), (1 - team, 1.0)] {
        let color = COLORS[game.side(team)];
        let middle = x + side * 80.0 * unit;
        screen.fill(middle - 26.0 * unit, edge, 52.0 * unit, 46.0 * unit, DARK, 0.55);
        screen.text(&format!("{}", game.score[team]), (middle, edge + 4.0 * unit), 36.0 * unit, color, 1.0, Side::Middle);
        for (i, actor) in game.actors.iter().filter(|a| a.team == team).enumerate() {
            let at = x + side * (120.0 + i as f32 * 20.0) * unit;
            let (color, cover) = if actor.alive() { (color, 0.95) } else { (GRAY, 0.25) };
            screen.dot((at, edge + 15.0 * unit), 4.5 * unit, color, cover);
            screen.line((at - 3.0 * unit, edge + 29.0 * unit), (at + 3.0 * unit, edge + 29.0 * unit), 4.5 * unit, color, cover);
        }
    }
}

// 倒した印。倒した数ほどレア度の色が上がる菱形の板と、倒れた人の名前と、このラウンドで倒した数
fn badge(game: &Game, kills: &Kills, screen: &mut Screen, x: f32, unit: f32) {
    let Some(badge) = &game.badge else { return };
    let (age, level) = (badge.age, badge.count.clamp(1, 5));
    let cover = ((BADGE - age) * 2.5).clamp(0.0, 1.0);
    let color = rare(level, age);
    let base = (76.0 + level as f32 * 4.0) * unit;
    let y = 146.0 * unit;
    // 大きく出て、ばねのように弾んで止まる
    let size = base * (1.0 + 0.75 * libm::expf(-age * 11.0) * libm::cosf(age * 22.0));
    // 出た瞬間の光
    screen.dot((x, y), base * 0.6, 0x00FF_FFFF, (0.45 - age * 6.0).max(0.0));
    // 3 人目から、後ろで光の筋が回る
    if level >= 3 {
        let rays = level * 4;
        for i in 0..rays {
            let angle = (i as f32 / rays as f32) * core::f32::consts::TAU + age * 0.7;
            let long = if i % 2 == 0 { 1.0 } else { 0.7 };
            let at = |r: f32| (x + libm::cosf(angle) * r, y + libm::sinf(angle) * r);
            let reach = base * (0.55 + 0.1 * level as f32) * long * (1.0 - libm::expf(-age * 9.0));
            screen.line(at(base * 0.3), at(base * 0.3 + reach * 0.5), 3.0 * unit, color, cover * 0.35);
            screen.line(at(base * 0.3 + reach * 0.5), at(base * 0.3 + reach), 1.6 * unit, color, cover * 0.25);
        }
    }
    // 外へ広がる輪
    let spread = (age / 0.35).min(1.0);
    if spread < 1.0 {
        let r = base * (0.4 + 0.75 * (1.0 - (1.0 - spread) * (1.0 - spread)));
        ring(screen, (x, y), r, (1.0 - spread) * 5.0 * unit + 0.8 * unit, color, 1.0 - spread);
    }
    kills.draw(screen, level, badge.head, (x, y), size, cover);
    // 4 人目から、きらめく粒が飛び散る
    if level >= 4 {
        let count = (level - 2) * 6;
        for i in 0..count {
            let angle = i as f32 * 2.399 + level as f32;
            let speed = 0.8 + (i * 7 % 5) as f32 * 0.15;
            let r = base * (0.35 + speed * (1.0 - libm::expf(-age * 3.5)));
            let at = (x + libm::cosf(angle) * r, y + libm::sinf(angle) * r * 0.8);
            let fade = (1.0 - age / (1.2 + speed * 0.4)).max(0.0) * cover;
            let arm = (2.5 + (i % 3) as f32 * 1.5) * unit;
            screen.line((at.0 - arm, at.1), (at.0 + arm, at.1), 0.9 * unit, 0x00FF_FFFF, fade);
            screen.line((at.0, at.1 - arm), (at.0, at.1 + arm), 0.9 * unit, 0x00FF_FFFF, fade);
            screen.dot(at, 1.4 * unit, color, fade);
        }
    }
    let top = y + base * 0.5 + 6.0 * unit;
    screen.text(game.actors[badge.who].name, (x, top), 24.0 * unit, WHITE, cover, Side::Middle);
    for i in 0..badge.count {
        let at = x + (i as f32 - (badge.count - 1) as f32 * 0.5) * 16.0 * unit;
        // いま増えた 1 つだけ弾ませる
        let pop = if i + 1 == badge.count { 1.0 + 1.2 * libm::expf(-age * 10.0) } else { 1.0 };
        screen.dot((at, top + 38.0 * unit), 5.0 * unit * pop, if i + 1 == badge.count { color } else { WHITE }, cover);
    }
}

// レア度の色。5 人目は時間で色が巡る
fn rare(level: u32, age: f32) -> u32 {
    match level {
        1 => 0x00DF_E4EA,
        2 => 0x005A_FF8C,
        3 => 0x005A_AAFF,
        4 => 0x00C8_78FF,
        _ => {
            let hue = (age * 4.8) % 6.0;
            let part = |shift: f32| ((libm::fabsf((hue + shift) % 6.0 - 3.0) - 1.0).clamp(0.0, 1.0) * 255.0) as u32;
            part(0.0) << 16 | part(4.0) << 8 | part(2.0)
        }
    }
}

// 線をつないだ輪
fn ring(screen: &mut Screen, at: (f32, f32), radius: f32, wide: f32, color: u32, cover: f32) {
    let parts = 40;
    let point = |i: u32| {
        let angle = i as f32 / parts as f32 * core::f32::consts::TAU;
        (at.0 + libm::cosf(angle) * radius, at.1 + libm::sinf(angle) * radius)
    };
    for i in 0..parts {
        screen.line(point(i), point(i + 1), wide * 0.5, color, cover);
    }
}

// 真上から時計回りに、full（0〜1）だけ引いた輪
fn arc(screen: &mut Screen, at: (f32, f32), radius: f32, wide: f32, color: u32, cover: f32, full: f32) {
    let parts = libm::ceilf(40.0 * full.clamp(0.0, 1.0)) as u32;
    let point = |i: u32| {
        let angle = (i as f32 / 40.0).min(full) * core::f32::consts::TAU - core::f32::consts::FRAC_PI_2;
        (at.0 + libm::cosf(angle) * radius, at.1 + libm::sinf(angle) * radius)
    };
    for i in 0..parts {
        screen.line(point(i), point(i + 1), wide * 0.5, color, cover);
    }
}

// キルログとチャットの名前の色。味方は白、敵は赤
fn friend(game: &Game, team: usize) -> u32 {
    if team == game.team() { WHITE } else { RED }
}

// 誰が誰を倒したか
fn feed(game: &Game, screen: &mut Screen, width: f32, unit: f32) {
    // 右に帯がなく画面の端まで描く機種（穴のある機種）では、右上の角丸をよける
    let edge = screen.hole.is_some() && screen.left + screen.width >= screen.outer;
    let margin = if edge { 64.0 } else { 30.0 } * unit;
    for (i, kill) in game.feed.iter().enumerate() {
        let (size, top) = (20.0 * unit, (28.0 + i as f32 * 32.0) * unit);
        let cover = (6.0 - kill.age).min(1.0);
        let color = |i: usize| friend(game, game.actors[i].team);
        let (by, who) = (&game.actors[kill.by], &game.actors[kill.who]);
        let right = width - margin;
        let middle = right - screen.font.width(who.name, size) - 24.0 * unit;
        let own = kill.by == kill.who;
        let left = middle - 24.0 * unit - if own { 0.0 } else { screen.font.width(by.name, size) };
        let mine = game.me.is_some_and(|me| me == kill.by || me == kill.who);
        screen.fill(left - 10.0 * unit, top - 3.0 * unit, right - left + 20.0 * unit, 29.0 * unit, if mine { 0x0040_1814 } else { DARK }, 0.6 * cover);
        screen.text(who.name, (right, top), size, color(kill.who), cover, Side::Right);
        let y = top + 12.0 * unit;
        if own {
            screen.dot((middle, y), 6.0 * unit, RED, cover);
        } else {
            screen.text(by.name, (left, top), size, color(kill.by), cover, Side::Left);
            // 弾の向きの矢印。頭なら赤い
            let color = if kill.head { RED } else { WHITE };
            screen.line((middle - 9.0 * unit, y), (middle + 8.0 * unit, y), 1.2 * unit, color, cover);
            for side in [-1.0, 1.0] {
                screen.line((middle + 3.0 * unit, y + side * 5.0 * unit), (middle + 8.0 * unit, y), 1.2 * unit, color, cover);
            }
        }
    }
}

// 文字のチャット。全体のものと、味方だけのもの。bottom から上へ、新しいものほど下
pub fn chat(game: &Game, screen: &mut Screen, bottom: f32, count: usize, lang: Lang) {
    let unit = (screen.height as f32 / 768.0).max(0.45);
    let (size, left, gap) = (18.0 * unit, 30.0 * unit, 8.0 * unit);
    let seen = |line: &&chat::Line| line.topic.open() || game.me.is_none() || game.actors[line.who].team == game.team();
    for (i, line) in game.chat.log.iter().rev().filter(seen).take(count).enumerate() {
        let top = bottom - (i + 1) as f32 * 25.0 * unit;
        let cover = (chat::KEEP - line.age).min(1.0);
        let actor = &game.actors[line.who];
        let color = friend(game, actor.team);
        let label = if line.topic.open() { lang.tr("[ALL]", "[全体]") } else { lang.tr("[TEAM]", "[味方]") };
        let text = line.display_text(lang);
        let name = left + screen.font.width(label, size) + gap;
        let words = name + screen.font.width(actor.name, size) + gap;
        let end = words + screen.font.width(&text, size);
        screen.fill(left - 8.0 * unit, top - 2.0 * unit, end - left + 16.0 * unit, 24.0 * unit, DARK, 0.45 * cover);
        screen.text(label, (left, top), size, WHITE, 0.8 * cover, Side::Left);
        screen.text(actor.name, (name, top), size, color, cover, Side::Left);
        screen.text(&text, (words, top), size, WHITE, cover, Side::Left);
    }
}

// 打っているチャットの文
pub fn typing(text: &str, open: bool, screen: &mut Screen, lang: Lang) {
    let unit = (screen.height as f32 / 768.0).max(0.45);
    let (size, left, gap) = (18.0 * unit, 30.0 * unit, 8.0 * unit);
    let top = screen.height as f32 - 102.0 * unit;
    let label = if open { lang.tr("[ALL]", "[全体]") } else { lang.tr("[TEAM]", "[味方]") };
    let words = left + screen.font.width(label, size) + gap;
    let line = format!("{text}_");
    let end = (words + screen.font.width(&line, size)).max(left + 300.0 * unit);
    screen.fill(left - 8.0 * unit, top - 2.0 * unit, end - left + 16.0 * unit, 24.0 * unit, DARK, 0.6);
    screen.text(label, (left, top), size, WHITE, 0.9, Side::Left);
    screen.text(&line, (words, top), size, WHITE, 1.0, Side::Left);
}

// 味方の無線。新しいものほど下
fn radio(game: &Game, screen: &mut Screen, height: f32, unit: f32, lang: Lang) {
    let size = 20.0 * unit;
    let mut log: Vec<&Line> = game.radio.log[game.team()].iter().collect();
    if game.me.is_none() {
        // 観戦では、両方の陣営の無線を出す。挑発は両方に届いている
        log.extend(game.radio.log[1 - game.team()].iter().filter(|line| line.say != Say::Taunt));
        log.sort_by(|a, b| b.age.total_cmp(&a.age));
    }
    for (i, line) in log.iter().rev().take(LINES).enumerate() {
        let top = height - (130.0 + i as f32 * 28.0) * unit;
        let cover = (KEEP - line.age).min(1.0);
        let name = game.actors[line.who].name;
        let text = line.say.text(lang);
        let (left, gap) = (30.0 * unit, 12.0 * unit);
        let middle = left + screen.font.width(name, size) + gap;
        let wide = middle + screen.font.width(&text, size) - left;
        screen.fill(left - 8.0 * unit, top - 2.0 * unit, wide + 16.0 * unit, 27.0 * unit, DARK, 0.5 * cover);
        screen.text(name, (left, top), size, COLORS[game.side(game.actors[line.who].team)], cover, Side::Left);
        screen.text(&text, (middle, top), size, WHITE, cover, Side::Left);
    }
}

// 無線で言えることの一覧
pub fn words(words: &[Say], screen: &mut Screen, lang: Lang) {
    let unit = (screen.height as f32 / 768.0).max(0.45);
    let (left, row) = (30.0 * unit, 30.0 * unit);
    let top = screen.height as f32 * 0.5 - row * words.len() as f32 * 0.5;
    screen.fill(left - 8.0 * unit, top - 8.0 * unit, 266.0 * unit, row * words.len() as f32 + 12.0 * unit, DARK, 0.72);
    for (i, say) in words.iter().enumerate() {
        let y = top + row * i as f32;
        let text = match say {
            Say::Seen(..) => lang.tr("Enemy spotted", "敵を見つけた").into(),
            Say::Help(_) => lang.tr("Help me", "援護して").into(),
            say => say.text(lang),
        };
        screen.text(&format!("{}", i + 1), (left, y), 21.0 * unit, COLORS[ATTACK], 1.0, Side::Left);
        screen.text(&text, (left + 28.0 * unit, y), 21.0 * unit, WHITE, 1.0, Side::Left);
    }
}

// 両陣営の成績表
pub fn board(game: &Game, screen: &mut Screen, top: f32, lang: Lang, emblems: &Emblems) {
    let unit = (screen.height as f32 / 768.0).max(0.45);
    let (x, wide) = (screen.width as f32 * 0.5, 620.0 * unit);
    let left = x - wide * 0.5;
    let row = 30.0 * unit;
    let mut y = top;
    for team in [game.team(), 1 - game.team()] {
        let color = COLORS[game.side(team)];
        // 試合の後は、画面全体を暗くしてある
        if game.phase != Phase::End {
            screen.fill(left, y, wide, row * 6.0 + 12.0 * unit, DARK, 0.72);
        }
        // 名前の横に、小さくランクを書く
        let mut line = |text: [&str; 4], y: f32, color: u32| {
            screen.text(text[0], (left + 24.0 * unit, y), 21.0 * unit, color, 1.0, Side::Left);
            emblems.draw(screen, text[3], left + wide * 0.42, y, 22.0 * unit);
            screen.text(text[3], (left + wide * 0.42 + 28.0 * unit, y + 3.0 * unit), 17.0 * unit, 0x0090_969C, 1.0, Side::Left);
            screen.text(text[1], (left + wide * 0.78, y), 21.0 * unit, color, 1.0, Side::Right);
            screen.text(text[2], (left + wide * 0.94, y), 21.0 * unit, color, 1.0, Side::Right);
        };
        line([&format!("{} / {}", game.score[team], game.goal()), lang.tr("Kills", "撃破"), lang.tr("Deaths", "死亡"), ""], y + 6.0 * unit, GRAY);
        let mut list: Vec<(usize, &Actor)> = game.actors.iter().enumerate().filter(|(_, a)| a.team == team).collect();
        list.sort_by_key(|(_, a)| (u32::MAX - a.kills, a.deaths));
        for (i, (index, actor)) in list.into_iter().enumerate() {
            let shade = if game.me == Some(index) { WHITE } else if actor.alive() || game.phase == Phase::End { color } else { 0x0070_7478 };
            let tag = game.tags.get(index).copied().unwrap_or("");
            line([actor.name, &format!("{}", actor.kills), &format!("{}", actor.deaths), tag], y + 6.0 * unit + row * (i + 1) as f32, shade);
        }
        y += row * 6.0 + 24.0 * unit;
    }
}
