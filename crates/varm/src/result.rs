// 試合の精算は済んでいる。表示・音・振動だけを同じ時計で進める。
use crate::emblem::Emblems;
use crate::game::Haptics;
use crate::hud::WHITE;
use crate::ladder::{self, DIAMOND, Outcome, PRO, STEP};
use crate::screen::{Screen, Side};
use crate::sound::{Mixer, Sound};
use alloc::format;

const START: f32 = 0.28;
const UP: f32 = 1.08;
const DOWN: f32 = 0.76;
const FLASH: f32 = UP + 0.32;
const NEXT: f32 = 0.58;
const MINT: u32 = 0x0f7a42;
const RED: u32 = 0xff8275;
const GOLD: u32 = 0xffcf64;

pub(crate) struct Reveal {
    change: Outcome,
    old: &'static str,
    new: &'static str,
    time: f32,
}

impl Reveal {
    pub fn new(change: Outcome, old: &'static str, new: &'static str) -> Self {
        Self { change, old, new, time: 0.0 }
    }

    fn delta(&self) -> i32 {
        self.change.after - self.change.before
    }

    fn promotion(&self) -> bool {
        self.new != self.old && (self.new == PRO || (self.old != PRO && self.delta() > 0))
    }

    fn end(&self) -> f32 {
        if self.delta() < 0 { DOWN } else { UP }
    }

    fn skipped(&self) -> i32 {
        (self.change.after / STEP - self.change.before / STEP - 1).max(0)
    }

    fn final_flash(&self) -> f32 {
        FLASH + self.skipped() as f32 * NEXT
    }

    pub fn active(&self) -> bool {
        self.time < if self.promotion() { self.final_flash() + 1.25 } else { self.end() + 0.55 }
    }

    fn progress(&self, t: f32) -> f32 {
        ((t - START) / (self.end() - START)).clamp(0.0, 1.0)
    }

    pub fn step(&mut self, seconds: f32, mixer: &mut Mixer, h: &mut Haptics) {
        if !self.active() {
            return;
        }
        let prev = self.time;
        self.time += seconds;
        let crosses = |at| prev < at && self.time >= at;
        if self.promotion() && (0..=self.skipped()).any(|i| crosses(FLASH + i as f32 * NEXT)) {
            h.promoted = true;
            mixer.menu(Sound::Confirm);
            mixer.menu(Sound::Bolt);
        } else if self.promotion()
            && self.change.after < DIAMOND
            && ladder::inside(self.change.after) > 0
            && (0..4).any(|i| crosses(self.final_flash() + 0.52 + i as f32 * 0.071))
        {
            h.rank_tick = 2;
            mixer.rank_tick(1.4);
        } else if crosses(self.end()) {
            if self.delta() < 0 {
                h.lost = true;
                mixer.menu(Sound::Back);
            } else if self.delta() > 0 && !self.promotion() {
                h.gained = true;
                mixer.menu(Sound::Confirm);
            }
        } else if self.time >= START && self.time < self.end() && self.delta() != 0 {
            // 伸びるほど間隔を詰める。描画が遅れたときも一度に鳴らすのは一音だけ。
            let beat = |p: f32| if self.delta() > 0 { p * (7.0 + 5.0 * p) } else { p * 6.0 };
            let p = self.progress(self.time);
            if crosses(START) || beat(p) as i32 != beat(self.progress(prev)) as i32 {
                if self.delta() > 0 {
                    h.rank_tick = 1 + (p * 3.0) as u8;
                    mixer.rank_tick(0.78 + p * 0.95);
                } else {
                    h.rank_tick = 4;
                    mixer.rank_tick(1.1 - p * 0.52);
                }
            }
        }
    }

    // 飛び級でも最初の境界で止め、昇格後は実際の段階内の残りを表示する。
    fn meter(&self) -> (&'static str, i32, i32, bool) {
        let Outcome { before, after } = self.change;
        let from = ladder::inside(before);
        let to = ladder::inside(after);
        let up = self.delta() > 0;
        let crossing = ladder::tier(before) != ladder::tier(after);
        if crossing && self.time >= self.end() {
            let start = if up { 0 } else { STEP };
            let at = if up { self.final_flash() + 0.5 } else { DOWN };
            let p = ((self.time - at) / 0.28).clamp(0.0, 1.0);
            return (self.new, start, start + libm::roundf((to - start) as f32 * p) as i32, after < DIAMOND);
        }
        let target = if !crossing {
            to
        } else if up {
            STEP
        } else {
            0
        };
        let rank = if self.time >= self.end() { self.new } else { self.old };
        (rank, from, from + libm::roundf((target - from) as f32 * self.progress(self.time)) as i32, before < DIAMOND)
    }

    fn bar(&self, s: &mut Screen, u: f32, y: f32) {
        let (_, from, now, capped) = self.meter();
        if !capped {
            return;
        }
        let x = s.width as f32 * 0.5 - 286.0 * u;
        let scale = 572.0 * u / STEP as f32;
        let edge = x + now as f32 * scale;
        let color = if self.delta() < 0 { RED } else { MINT };
        let stop = if self.promotion() { self.final_flash() + 0.78 } else { self.end() };
        let fade = (1.0 - (self.time - stop) / 0.52).clamp(0.0, 1.0);
        s.fill(x, y, 572.0 * u, 9.0 * u, WHITE, 0.18);
        s.fill(x, y, now as f32 * scale, 9.0 * u, WHITE, 0.95);
        s.fill(x + from.min(now) as f32 * scale, y, (now - from).abs() as f32 * scale, 9.0 * u, color, if now < from { 0.65 * fade } else { 1.0 });
        if self.time >= START && self.delta() != 0 && fade > 0.0 {
            let mid = y + 4.5 * u;
            for i in 1..=6 {
                s.dot((edge, mid), i as f32 * 4.0 * u, color, 0.09 * fade);
            }
            s.fill(edge - u, mid - 10.0 * u, 2.0 * u, 20.0 * u, WHITE, fade);
            for i in 0..12 {
                let p = (self.time * 3.4 + i as f32 * 0.37) % 1.0;
                let offset = (i * 7 % 13) as f32 - 6.0;
                let tail = edge - self.delta().signum() as f32 * p * 65.0 * u;
                let size = 3.0 * u;
                s.fill(tail - size * 0.5, mid + offset * (1.0 + 1.6 * p) * u - size * 0.5, size, size, color, fade * (1.0 - p));
            }
        }
    }

    pub fn draw(&self, s: &mut Screen, badges: &Emblems, u: f32) {
        let x = s.width as f32 * 0.5;
        let (rank, _, now, capped) = self.meter();
        badges.draw(s, rank, x - 205.0 * u, 104.0 * u, 60.0 * u);
        if rank != self.old {
            let path = format!("{} > {}", self.old, rank);
            let size = 23.0 * u;
            let fit = (235.0 * u / s.font.width(&path, size)).min(1.0);
            s.text(&path, (x - 132.0 * u, 108.0 * u), size * fit, WHITE, 1.0, Side::Left);
        } else {
            s.text(rank, (x - 132.0 * u, 102.0 * u), 30.0 * u, WHITE, 1.0, Side::Left);
        }
        let label = if capped { format!("{now} / {STEP} pt") } else { format!("{now} pt") };
        s.text(&label, (x - 132.0 * u, 137.0 * u), 21.0 * u, WHITE, 0.9, Side::Left);
        let delta = self.delta();
        let color = match delta.signum() {
            1 => MINT,
            -1 => RED,
            _ => WHITE,
        };
        let appear = ((self.time - START + 0.08) / 0.08).clamp(0.0, 1.0);
        s.text(&format!("{delta:+}"), (x + 205.0 * u, (105.0 + 10.0 * (1.0 - appear)) * u), 48.0 * u, color, appear, Side::Right);
        self.bar(s, u, 177.0 * u);
    }

    pub fn spotlight(&self, s: &mut Screen, badges: &Emblems, u: f32) -> bool {
        if !self.promotion() || !(UP..self.final_flash() + 1.25).contains(&self.time) {
            return false;
        }
        let stage = (((self.time - FLASH) / NEXT) as i32).min(self.skipped()).max(0);
        let t = self.time - (FLASH + stage as f32 * NEXT);
        let rank = if stage == self.skipped() { self.new } else { ladder::tier(self.change.before + (stage + 1) * STEP) };
        let x = s.width as f32 * 0.5;
        let y = 305.0 * u;
        s.veil(0x050911, 0.55);
        let power = (1.0 - t.max(0.0) / 1.25).max(0.0);
        for i in 0..10 {
            s.dot((x, y), (95.0 + i as f32 * 9.0) * u, GOLD, power * 0.085);
        }
        for i in 0..64 {
            let angle = i as f32 * 2.4;
            let reach = 160.0 + (i * 71 % 250) as f32;
            let r = if t < 0.0 { 70.0 - t * reach * 2.0 } else { 85.0 + reach * (1.0 - power * power * power) };
            let pos = |d: f32| (x + libm::cosf(angle) * d * u, y + libm::sinf(angle) * d * u * 0.72);
            if t >= 0.0 {
                s.line(pos(70.0), pos(r * 0.86), u, GOLD, power * 0.24);
            }
            let (px, py) = pos(r);
            let size = (3.0 + (i % 2) as f32) * u;
            s.fill(px - size * 0.5, py - size * 0.5, size, size, GOLD, power * 0.85);
        }
        for i in 1..=8 {
            let h = i as f32 * u;
            s.fill(x - 400.0 * u, y - h, 800.0 * u, 2.0 * h, GOLD, power * 0.1);
        }
        let size = if t < 0.0 { 120.0 - t * 140.0 } else { 192.0 + 70.0 * (1.0 - t / 0.18).max(0.0) } * u;
        badges.draw(s, if t < 0.0 { self.old } else { rank }, x - size * 0.5, y - size * 0.5, size);
        if t >= 0.0 {
            s.text("R A N K   U P", (x, 106.0 * u), 44.0 * u, GOLD, 1.0, Side::Middle);
            s.text(&format!("{}  >  {}", self.old, rank), (x, 448.0 * u), 41.0 * u, WHITE, 1.0, Side::Middle);
            let (_, _, now, _) = self.meter();
            s.text(&format!("{} pt    {:+}", now, self.delta()), (x, 516.0 * u), 32.0 * u, MINT, 1.0, Side::Middle);
            if stage == self.skipped() {
                self.bar(s, u, 576.0 * u);
            }
            s.veil(0xffedb1, 0.55 * (1.0 - t / 0.16).max(0.0));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_feedback() {
        for (before, after, bursts) in
            [(758, 782, 0), (730, 712, 0), (702, 684, 0), (682, 706, 1), (699, 900, 3), (1290, 1311, 1), (1432, 1450, 0), (0, 0, 0)]
        {
            let mut reveal = Reveal::new(Outcome { before, after }, ladder::tier(before), ladder::tier(after));
            let mut mixer = Mixer::default();
            let mut observed = (0, 0, 0);
            let mut ticks = [false; 5];
            for _ in 0..360 {
                let mut h = Haptics::default();
                reveal.step(1.0 / 60.0, &mut mixer, &mut h);
                observed.0 += h.promoted as i32;
                observed.1 += h.gained as i32;
                observed.2 += h.lost as i32;
                ticks[h.rank_tick as usize] = true;
            }
            assert_eq!(observed, (bursts, (after > before && bursts == 0) as i32, (after < before) as i32));
            assert_eq!(ticks, [true, after > before, after > before, after > before, after < before]);
            assert!(!reveal.active());
            let (rank, _, now, capped) = reveal.meter();
            assert_eq!((rank, now, capped), (ladder::tier(after), ladder::inside(after), after < DIAMOND));
        }
    }
}
