// 効果音。録音（sounds/ の 48kHz・16bit・1ch の WAV）を、聞く位置に合わせて左右に振って重ねる
// 録音は opengameart.org の CC0 の素材から切り出した:
//   shot                      Gunshots (kurt)。rifle と sniper は、これを crates/tools/rifle.py と sniper.py で加工した
//   magazine_out, magazine_in Gun Reload Sound Effects (BMacZero)
//   blast                     Explosion
//   rumble                    Muffled Distant Explosion (NenadSimic)
//   step1〜4                  Fantozzi's Footsteps (Grass/Sand & Stone)
//   beep                      Beep Tone Sound SFX
// menu、hit、hurt と kill1〜5 は録音でなく、crates/tools/sounds.py で作った
// confirm、back、forward、reverse は crates/tools/menu.py で作った
// record と vocal はモノラル。支給された AIFF を 48kHz・16bit の WAV に変換した。
use crate::math::{Camera, Vec3};
use alloc::rc::Rc;
use alloc::vec::Vec;

pub const RATE: usize = 48_000;
const VOICES: usize = 32; // 同時に鳴らす数
const ONE: i32 = 256; // 大きさ 1

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sound {
    Rifle,
    Hit, // 弾を当てた
    Hurt, // 撃たれた
    MagazineOut,
    MagazineIn,
    Blast,
    Rumble,
    Step(usize), // 何歩目か
    Beep,
    Menu,
    Confirm,
    Back,
    Scratch(bool), // true で前へ送る
    Pop, // 投げ物が開く
    Pistol,
    Sniper,
    Bolt, // スナイパーの、次の弾を送る音
    Vocal, // ターンテーブルで鳴らす声
    Kill(u32), // 敵を倒した。このラウンドで何人目か（1〜5）
}

static STEPS: [&[u8]; 4] = [include_bytes!("../sounds/step1.wav"), include_bytes!("../sounds/step2.wav"), include_bytes!("../sounds/step3.wav"), include_bytes!("../sounds/step4.wav")];
static KILLS: [&[u8]; 5] = [include_bytes!("../sounds/kill1.wav"), include_bytes!("../sounds/kill2.wav"), include_bytes!("../sounds/kill3.wav"), include_bytes!("../sounds/kill4.wav"), include_bytes!("../sounds/kill5.wav")];

impl Sound {
    fn file(self) -> &'static [u8] {
        match self {
            Sound::Hit => include_bytes!("../sounds/hit.wav"),
            Sound::Hurt => include_bytes!("../sounds/hurt.wav"),
            Sound::Rifle => include_bytes!("../sounds/rifle.wav"),
            Sound::Sniper => include_bytes!("../sounds/sniper.wav"),
            Sound::Pistol => include_bytes!("../sounds/shot.wav"),
            Sound::MagazineOut | Sound::Bolt => include_bytes!("../sounds/magazine_out.wav"),
            Sound::MagazineIn => include_bytes!("../sounds/magazine_in.wav"),
            Sound::Vocal => include_bytes!("../sounds/vocal.wav"),
            Sound::Kill(count) => KILLS[(count as usize).clamp(1, KILLS.len()) - 1],
            Sound::Blast | Sound::Pop => include_bytes!("../sounds/blast.wav"),
            Sound::Rumble => include_bytes!("../sounds/rumble.wav"),
            Sound::Step(count) => STEPS[count % STEPS.len()],
            Sound::Confirm => include_bytes!("../sounds/confirm.wav"),
            Sound::Back => include_bytes!("../sounds/back.wav"),
            Sound::Scratch(true) => include_bytes!("../sounds/forward.wav"),
            Sound::Scratch(false) => include_bytes!("../sounds/reverse.wav"),
            Sound::Menu => include_bytes!("../sounds/menu.wav"),
            Sound::Beep => include_bytes!("../sounds/beep.wav"),
        }
    }

    // 耳元で鳴ったときの大きさと、大きさが半分になる距離（m）
    fn level(self) -> (f32, f32) {
        match self {
            Sound::Hit => (0.65, 1.0),
            Sound::Hurt => (0.55, 1.0),
            Sound::Rifle => (0.5, 12.0),
            Sound::MagazineOut | Sound::MagazineIn => (0.35, 3.0),
            Sound::Blast | Sound::Rumble => (0.9, 30.0),
            Sound::Step(_) => (0.15, 3.0),
            Sound::Confirm => (0.52, 1.0),
            Sound::Back => (0.51, 1.0),
            Sound::Scratch(_) => (0.38, 1.0),
            Sound::Menu => (0.32, 1.0),
            Sound::Beep => (0.3, 8.0),
            Sound::Pop => (0.45, 10.0),
            Sound::Pistol => (0.4, 9.0),
            Sound::Sniper => (0.8, 20.0),
            Sound::Bolt => (0.3, 3.0),
            Sound::Vocal => (0.8, 3.0),
            Sound::Kill(_) => (0.6, 1.0),
        }
    }

    // 録音を鳴らす速さ。ONE で元のまま。同じ録音を、速さを変えて別の音に使う
    fn rate(self) -> u32 {
        match self {
            Sound::Pistol => 340,
            Sound::Bolt => 200,
            _ => ONE as u32,
        }
    }
}

// 鳴った音。at がなければ、耳元で鳴る
#[derive(Clone, Copy)]
pub struct Noise {
    pub sound: Sound,
    pub at: Option<Vec3>,
    pub level: f32,
}

// WAV の中の標本
fn samples(file: &'static [u8]) -> &'static [u8] {
    let mut at = 12;
    while at + 8 <= file.len() {
        let size = u32::from_le_bytes([file[at + 4], file[at + 5], file[at + 6], file[at + 7]]) as usize;
        if &file[at..at + 4] == b"data" {
            return &file[at + 8..(at + 8 + size).min(file.len())];
        }
        at += 8 + size + size % 2;
    }
    &[]
}

struct Voice {
    data: &'static [u8],
    at: u32, // 次に鳴らす標本の番号の ONE 倍
    rate: u32, // 1 つ鳴らすごとに at を進める量
    left: i32,
    right: i32,
    vocal: bool,
    fade: Option<usize>, // 止めてから、消えるまでに鳴らす数
}

const HUSH: usize = RATE / 25; // 声を止めてから消えるまで 40ms
const REMOTE: usize = 4; // 同時に鳴らす、ほかの兵士のターンテーブルの数
const TABLE: (f32, f32) = (0.9, 5.0); // ほかの兵士のターンテーブルの、耳元での大きさと、半分になる距離

impl Voice {
    // あと何回鳴らせるか
    fn rest(&self) -> usize {
        let rest = ((self.data.len() / 2 * ONE as usize).saturating_sub(self.at as usize)).div_ceil(self.rate as usize);
        rest.min(self.fade.unwrap_or(usize::MAX))
    }
}

// 繰り返し鳴らす曲。左右の順に並ぶ標本
struct Track {
    data: Rc<[i16]>,
    at: usize, // 次に鳴らす組の番号
}

const RISE: usize = RATE * 12 / 10; // 曲を入れ替えるときの、フェードの組の数
const TAIL: usize = RATE * 3 / 2; // 読み込みの曲が、小節の終わりで消えるまでの組の数

// 音量を変えながら鳴らす、繰り返す曲
struct Fading {
    track: Track,
    gain: f32,
    step: f32,           // 1 組ごとに gain に足す量
    until: Option<usize>, // この組の数を鳴らしたら、TAIL かけて消す
}

impl Fading {
    fn add(&mut self, out: &mut [i16]) {
        let frames = self.track.data.len() / 2;
        for frame in out.chunks_exact_mut(2) {
            match &mut self.until {
                Some(0) => (self.until, self.step) = (None, -1.0 / TAIL as f32),
                Some(left) => *left -= 1,
                None => {}
            }
            self.gain = (self.gain + self.step).clamp(0.0, 1.0);
            for (value, sample) in frame.iter_mut().zip(&self.track.data[self.track.at * 2..][..2]) {
                *value = (*value as i32 + (*sample as f32 * self.gain) as i32).clamp(-32768, 32767) as i16;
            }
            self.track.at = (self.track.at + 1) % frames;
        }
    }

    fn over(&self) -> bool {
        self.gain <= 0.0 && self.step < 0.0
    }
}

// ターンテーブルに載せたレコード。針の位置を、回る速さか手の動きで進める
struct Deck {
    data: &'static [u8],
    at: f64,     // 針の位置（標本）
    speed: f64,  // 1 つ鳴らすごとに進む標本の数。1 で元の速さ
    goal: f64,   // 手で動かした先の位置
    smooth: f64, // goal をなめらかにしたもの。針はこれを追う
    motor: bool,
    hand: bool,
    turned: f64, // 回った角度（標本）。1 周で LAP
    grab: f64,   // 手で押さえた位置。離すとここへ戻す
    glide: Option<Glide>,
}

// 手で決まった所までレコードを動かす途中。押さえたら少し戻し、離したら押さえた位置へ送る
struct Glide {
    from: f64,
    to: f64,
    time: f64, // 動かし始めてからの標本の数
}

const SPIN_UP: f64 = 1.0 / (0.12 * RATE as f64); // 回り始めてから元の速さになるまで 0.12 秒
const BRAKE: f64 = 1.0 / (0.25 * RATE as f64); // 止めてから止まるまで 0.25 秒
const LAP: f64 = 1.8 * RATE as f64; // 毎分 33 と 1/3 回で 1 周する標本の数
const FOLLOW: f64 = 1.0 / (0.012 * RATE as f64); // 手の動きに 12ms 遅れてついていく
const BACK: f64 = 0.24 * RATE as f64; // 押さえたときに戻す量。8 分音符 1 つ
const GLIDE: f64 = 0.12 * RATE as f64; // 戻す、送るのにかける標本の数

impl Default for Deck {
    fn default() -> Deck {
        Deck { data: samples(include_bytes!("../sounds/record.wav")), at: 0.0, speed: 0.0, goal: 0.0, smooth: 0.0, motor: false, hand: false, turned: 0.0, grab: 0.0, glide: None }
    }
}

impl Deck {
    fn frames(&self) -> usize {
        self.data.len() / 2
    }

    // 針を 1 標本ぶん進めて、そこの音を返す
    fn step(&mut self) -> i32 {
        if let Some(glide) = &mut self.glide {
            glide.time += 1.0;
            let x = (glide.time / GLIDE).min(1.0);
            self.goal = glide.from + (glide.to - glide.from) * (1.0 - libm::cos(core::f64::consts::PI * x)) * 0.5;
            if x >= 1.0 {
                self.glide = None;
            }
        }
        if self.hand || self.glide.is_some() {
            self.smooth += (self.goal - self.smooth) * FOLLOW;
            let next = self.at + (self.smooth - self.at) * FOLLOW;
            self.speed = next - self.at;
        } else {
            let target = if self.motor { 1.0 } else { 0.0 };
            let rate = if target > self.speed { SPIN_UP } else { BRAKE };
            self.speed += (target - self.speed).clamp(-rate, rate);
        }
        if self.speed == 0.0 {
            return 0;
        }
        // 1 周したら頭へ戻る。手で戻せば終わりへ回る
        let frames = self.frames();
        self.at += self.speed;
        self.turned += self.speed;
        self.turned -= libm::floor(self.turned / LAP) * LAP;
        let length = frames as f64;
        let lap = (self.at / length) as i64 - (self.at < 0.0) as i64;
        if lap != 0 {
            let back = lap as f64 * length;
            (self.at, self.goal, self.smooth, self.grab) = (self.at - back, self.goal - back, self.smooth - back, self.grab - back);
            if let Some(glide) = &mut self.glide {
                (glide.from, glide.to) = (glide.from - back, glide.to - back);
            }
        }
        let whole = (self.at as usize).min(frames - 1);
        let value = |i: usize| i16::from_le_bytes([self.data[i % frames * 2], self.data[i % frames * 2 + 1]]) as f64;
        let (a, b) = (value(whole), value(whole + 1));
        // 止まりかけの針からは、音がほとんど出ない
        ((a + (b - a) * (self.at - whole as f64)) * (self.speed.abs() * 3.0).min(1.0)) as i32
    }
}

// ほかの兵士が回しているターンテーブル
struct Remote {
    who: usize,
    deck: Deck,
    left: f32,
    right: f32,
}

pub struct Mixer {
    pub bgm: i32, // 曲の大きさ。0〜10
    voices: Vec<Voice>,
    music: Option<Track>,
    leaving: Option<Fading>, // 止めて、消えていく途中の曲
    song: Option<Fading>,    // 読み込みの間の曲
    deck: Deck,
    remote: Vec<Remote>,
}

impl Default for Mixer {
    fn default() -> Mixer {
        Mixer { bgm: 10, voices: Vec::new(), music: None, leaving: None, song: None, deck: Deck::default(), remote: Vec::new() }
    }
}

// camera の位置で、at で鳴った音を聞く左右の大きさ。at がなければ耳元。hidden は、鳴った所が壁の向こうか
fn place(at: Option<Vec3>, (level, half): (f32, f32), camera: &Camera, hidden: bool) -> (f32, f32) {
    let mut gain = level;
    let mut side = 0.0;
    if let Some(at) = at {
        let way = at - camera.eye;
        let far = way.length();
        gain *= half / (half + far) * if hidden { 0.5 } else { 1.0 };
        side = way.dot(camera.right) / far.max(0.5);
    }
    (gain * (1.0 - side.max(0.0) * 0.7), gain * (1.0 + side.min(0.0) * 0.7))
}

impl Mixer {
    // camera の位置で聞く。hidden は、鳴った所が壁の向こうか
    pub fn hear(&mut self, noise: &Noise, camera: &Camera, hidden: bool) {
        let (level, half) = noise.sound.level();
        let (left, right) = place(noise.at, (level * noise.level, half), camera, hidden);
        if left.max(right) < 0.004 {
            return;
        }
        // 止められるのは、見ている人の声だけ
        self.play(noise.sound, left, right, noise.at.is_none());
    }

    pub fn menu(&mut self, sound: Sound) {
        let gain = sound.level().0;
        self.play(sound, gain, gain, true);
    }

    pub(crate) fn rank_tick(&mut self, pitch: f32) {
        self.play(Sound::Menu, 0.21, 0.21, true).rate = (ONE as f32 * pitch) as u32;
    }

    fn play(&mut self, sound: Sound, left: f32, right: f32, own: bool) -> &mut Voice {
        if self.voices.len() >= VOICES {
            // 一番鳴り終わりに近いものを止める
            let oldest = (0..self.voices.len()).min_by_key(|i| self.voices[*i].rest());
            self.voices.swap_remove(oldest.unwrap_or(0));
        }
        self.voices.push(Voice { data: samples(sound.file()), at: 0, rate: sound.rate(), left: (left * ONE as f32) as i32, right: (right * ONE as f32) as i32, vocal: own && sound == Sound::Vocal, fade: None });
        self.voices.last_mut().unwrap()
    }

    // ターンテーブルの声を止める
    pub fn hush(&mut self) {
        for voice in self.voices.iter_mut().filter(|voice| voice.vocal) {
            voice.fade.get_or_insert(HUSH);
        }
    }

    pub fn clear(&mut self) {
        self.voices.clear();
    }

    // 曲を頭から鳴らす。None で、消しながら止める
    pub fn music(&mut self, data: Option<Rc<[i16]>>) {
        if let Some(track) = self.music.take() {
            self.leaving = Some(Fading { track, gain: 1.0, step: -1.0 / RISE as f32, until: None });
        }
        self.music = data.filter(|data| data.len() >= 2).map(|data| Track { data, at: 0 });
    }

    // 読み込みの間の曲を、頭から大きくしながら鳴らす
    pub fn cue(&mut self, data: Rc<[i16]>) {
        self.song = (data.len() >= 2).then(|| Fading { track: Track { data, at: 0 }, gain: 0.0, step: 1.0 / RISE as f32, until: None });
    }

    // 読み込みの曲を、聞こえている小節の次の小節の終わりまで鳴らして消す。
    // first は最初の小節の頭、bar は 1 小節の長さ、ahead は渡したうちまだ聞こえていない長さ（どれも組の数）
    pub fn finish(&mut self, first: f64, bar: f64, ahead: usize) {
        let Some(song) = &mut self.song else { return };
        let frames = song.track.data.len() / 2;
        let heard = ((song.track.at + frames - ahead % frames) % frames) as f64;
        let end = first + (libm::floor((heard - first) / bar) + 2.0) * bar;
        song.until = Some(((end - heard) as usize).saturating_sub(ahead));
    }

    // 読み込みの曲を、すぐに消し始める
    pub fn cut(&mut self) {
        if let Some(song) = &mut self.song {
            (song.until, song.step) = (None, -1.0 / RISE as f32);
        }
    }

    // ターンテーブルを動かす。motor は回すか、hand はレコードを手で押さえているか、push は手で動かした量（秒）
    pub fn spin(&mut self, motor: bool, hand: bool, push: f32) {
        let deck = &mut self.deck;
        // 回し直すときは、曲の頭から
        if motor && !deck.motor {
            (deck.at, deck.speed, deck.turned, deck.glide) = (0.0, 0.0, 0.0, None);
        }
        if hand && !deck.hand {
            (deck.goal, deck.smooth, deck.grab) = (deck.at, deck.at, deck.at);
            deck.glide = Some(Glide { from: deck.at, to: deck.at - BACK, time: 0.0 });
        } else if !hand && deck.hand {
            deck.glide = Some(Glide { from: deck.goal, to: deck.grab, time: 0.0 });
        }
        (deck.motor, deck.hand) = (motor, hand);
        let push = push as f64 * RATE as f64;
        deck.goal += push;
        if let Some(glide) = &mut deck.glide {
            (glide.from, glide.to) = (glide.from + push, glide.to + push);
        }
    }

    // ほかの兵士のターンテーブル。回している人と、その場所。ここにない人のレコードは止まっていく
    pub fn remote(&mut self, playing: &[(usize, Vec3, bool)], camera: &Camera) {
        self.remote.iter_mut().for_each(|remote| remote.deck.motor = false);
        for &(who, at, hidden) in playing {
            let (left, right) = place(Some(at), TABLE, camera, hidden);
            match self.remote.iter().position(|remote| remote.who == who) {
                Some(i) => (self.remote[i].deck.motor, self.remote[i].left, self.remote[i].right) = (true, left, right),
                None if self.remote.len() < REMOTE => self.remote.push(Remote { who, deck: Deck { motor: true, ..Deck::default() }, left, right }),
                None => {}
            }
        }
        self.remote.retain(|remote| remote.deck.motor || remote.deck.speed != 0.0);
    }

    // レコードが回った角度（周、0〜1）
    pub fn turned(&self) -> f32 {
        (self.deck.turned / LAP) as f32
    }

    // 押さえた位置からの移動量。押した直後の巻き戻しと、離した後の送りも含む
    pub fn scratch(&self) -> f32 {
        let deck = &self.deck;
        if deck.hand || deck.glide.is_some() { ((deck.at - deck.grab) / BACK) as f32 } else { 0.0 }
    }

    // 曲のどこまでを渡したか（組の数）。曲がなければ None
    pub fn played(&self) -> Option<usize> {
        self.music.as_ref().map(|track| track.at)
    }

    // 鳴らさずに曲を進める（音を出せないとき）
    pub fn skip(&mut self, frames: usize) {
        if let Some(track) = &mut self.music {
            track.at = (track.at + frames) % (track.data.len() / 2);
        }
        let mut silence = [0i16; 512];
        for fading in [&mut self.leaving, &mut self.song] {
            let mut left = if fading.is_some() { frames } else { 0 };
            while let (Some(playing), true) = (fading.as_mut(), left > 0) {
                let part = left.min(silence.len() / 2);
                playing.add(&mut silence[..part * 2]);
                left -= part;
            }
            fading.take_if(|fading| fading.over());
        }
        for _ in 0..frames {
            self.deck.step();
            self.remote.iter_mut().for_each(|remote| _ = remote.deck.step());
        }
        self.remote.retain(|remote| remote.deck.motor || remote.deck.speed != 0.0);
    }

    // out を、左右の順に並ぶ音で埋める。鳴っている音がなければ false
    pub fn mix(&mut self, out: &mut [i16]) -> bool {
        out.fill(0);
        let sounding = !self.voices.is_empty() || self.music.is_some() || self.leaving.is_some() || self.song.is_some() || self.deck.speed != 0.0 || self.deck.hand || self.deck.motor || self.deck.glide.is_some() || !self.remote.is_empty();
        if let Some(track) = &mut self.music {
            let frames = track.data.len() / 2;
            for frame in out.chunks_exact_mut(2) {
                frame.copy_from_slice(&track.data[track.at * 2..][..2]);
                track.at = (track.at + 1) % frames;
            }
        }
        for fading in [&mut self.leaving, &mut self.song] {
            if let Some(playing) = fading {
                playing.add(out);
            }
            fading.take_if(|fading| fading.over());
        }
        // ここまでに入れたのは曲だけ
        if self.bgm != 10 {
            out.iter_mut().for_each(|value| *value = (*value as i32 * self.bgm / 10) as i16);
        }
        if sounding {
            for frame in out.chunks_exact_mut(2) {
                let value = self.deck.step();
                frame[0] = (frame[0] as i32 + value).clamp(-32768, 32767) as i16;
                frame[1] = (frame[1] as i32 + value).clamp(-32768, 32767) as i16;
            }
        }
        for remote in &mut self.remote {
            for frame in out.chunks_exact_mut(2) {
                let value = remote.deck.step() as f32;
                frame[0] = (frame[0] as i32 + (value * remote.left) as i32).clamp(-32768, 32767) as i16;
                frame[1] = (frame[1] as i32 + (value * remote.right) as i32).clamp(-32768, 32767) as i16;
            }
        }
        self.remote.retain(|remote| remote.deck.motor || remote.deck.speed != 0.0);
        for voice in &mut self.voices {
            for frame in out.chunks_exact_mut(2).take(voice.rest()) {
                let i = (voice.at / ONE as u32) as usize * 2;
                let mut value = i16::from_le_bytes([voice.data[i], voice.data[i + 1]]) as i32;
                if let Some(left) = &mut voice.fade {
                    value = value * *left as i32 / HUSH as i32;
                    *left -= 1;
                }
                frame[0] = (frame[0] as i32 + value * voice.left / ONE).clamp(-32768, 32767) as i16;
                frame[1] = (frame[1] as i32 + value * voice.right / ONE).clamp(-32768, 32767) as i16;
                voice.at += voice.rate;
            }
        }
        self.voices.retain(|voice| voice.rest() > 0);
        sounding
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 読み込みの曲は、聞こえている小節の次の小節の終わりまで、元の大きさで鳴る
    #[test]
    fn song_ends_after_the_next_bar() {
        let (first, bar) = (1000, 48_000);
        for (heard, ahead) in [(first + 10, 2400), (first + bar * 3 / 2, 28_800), (first + bar * 3 - 10, 2400)] {
            let mut mixer = Mixer::default();
            mixer.cue(alloc::vec![10_000i16; RATE * 20 * 2].into());
            let mut out = alloc::vec![0i16; (heard + ahead) * 2];
            mixer.mix(&mut out);
            mixer.finish(first as f64, bar as f64, ahead);
            let end = first + ((heard - first) / bar + 2) * bar;
            let mut rest = alloc::vec![0i16; (end + TAIL + RATE - heard - ahead) * 2];
            mixer.mix(&mut rest);
            let at = |frame: usize| rest[(frame - heard - ahead) * 2];
            assert_eq!(at(end - 1), 10_000, "{heard}");
            assert!(at(end + TAIL / 2) > 4000 && at(end + TAIL / 2) < 6000, "{heard}");
            assert_eq!(at(end + TAIL + RATE / 10), 0, "{heard}");
        }
    }

    // ほかの兵士のターンテーブルは、遠いほど小さく聞こえ、止めると消える
    #[test]
    fn remote_table_fades_with_distance_and_stops() {
        let camera = Camera::new(Vec3::default(), 0.0, 0.0);
        let loud = |far: f32| {
            let mut mixer = Mixer::default();
            mixer.remote(&[(3, camera.forward * far, false)], &camera);
            let mut out = alloc::vec![0i16; RATE];
            mixer.mix(&mut out);
            out.iter().map(|v| (*v as i64).abs()).sum::<i64>()
        };
        assert!(loud(2.0) > loud(30.0) * 3);
        let mut mixer = Mixer::default();
        mixer.remote(&[(3, camera.forward * 2.0, false)], &camera);
        let mut out = alloc::vec![0i16; RATE];
        mixer.mix(&mut out);
        mixer.remote(&[], &camera);
        mixer.mix(&mut out);
        assert!(!mixer.mix(&mut out));
    }

    // 声は、止めるとすぐに消える
    #[test]
    fn hushed_vocal_stops() {
        let mut mixer = Mixer::default();
        mixer.menu(Sound::Vocal);
        let mut out = [0i16; 512];
        assert!(mixer.mix(&mut out));
        mixer.hush();
        let blocks = (0..).take_while(|_| mixer.mix(&mut out)).count();
        assert_eq!(blocks, HUSH.div_ceil(256));
    }

    // レコードは、回し直すと頭から鳴る
    #[test]
    fn record_restarts() {
        let mut mixer = Mixer::default();
        mixer.spin(true, false, 0.0);
        mixer.skip(RATE);
        mixer.spin(false, false, 0.0);
        mixer.skip(RATE);
        assert!(mixer.deck.at > RATE as f64 * 0.5);
        mixer.spin(true, false, 0.0);
        assert_eq!(mixer.deck.at, 0.0);
    }

    #[test]
    fn scratch_follows_click_drag_and_release() {
        let mut mixer = Mixer::default();
        mixer.spin(true, true, 0.0);
        mixer.skip(RATE / 5);
        assert!((mixer.scratch() + 1.0).abs() < 0.01);
        mixer.spin(true, true, 0.12);
        mixer.skip(RATE / 5);
        assert!((mixer.scratch() + 0.5).abs() < 0.01);
        mixer.spin(true, false, 0.0);
        mixer.skip(RATE / 5);
        assert_eq!(mixer.scratch(), 0.0);
    }

    // 遅く鳴らす音は、その分だけ長く鳴る
    #[test]
    fn slow_sound_lasts_longer() {
        let blocks = |sound: Sound| {
            let mut mixer = Mixer::default();
            mixer.hear(&Noise { sound, at: None, level: 1.0 }, &Camera::new(Vec3::default(), 0.0, 0.0), false);
            let mut out = [0i16; 512];
            (0..).take_while(|_| mixer.mix(&mut out)).count() as i32
        };
        let (out, bolt) = (blocks(Sound::MagazineOut), blocks(Sound::Bolt));
        assert!((bolt - out * ONE / Sound::Bolt.rate() as i32).abs() <= 1, "{out} {bolt}");
    }
}
