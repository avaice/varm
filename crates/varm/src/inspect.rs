// デバッグの表示。カスタムの試合で、BOT の頭の中を左に攻撃側、右に防御側と並べて出す
use crate::app::Lang;
use crate::bot::{Chase, Doing, Look, Sight, flat};
use crate::game::{ATTACK, Game, SIZE};
use crate::hud::{COLORS, Chart, DARK, GRAY, RED, WHITE};
use crate::math::Vec3;
use crate::radio::letter;
use crate::roster::Traits;
use crate::screen::{Screen, Side};
use crate::tactics::{Plan, Step};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const ROSE: u32 = 0x00FF_A090; // 足音
const AMBER: u32 = 0x00FF_C040; // 味方の報告
const BLOOD: u32 = 0x0090_3024; // 撃ち合った敵のいた所
const CYAN: u32 = 0x0060_E0E8; // 見ている所
const FOCUS: u32 = 0x00FF_8A1C; // 目を借りている人の枠
const DENSE: f32 = 1100.0; // 出す画面の高さがこれを超えたら、画素の細かい画面とみなして 2 倍で描く

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Map,    // 小さなマップと考え
    Traits, // 能力
}

impl Page {
    // F3 を押したときの次
    pub fn next(page: Option<Page>) -> Option<Page> {
        match page {
            None => Some(Page::Map),
            Some(Page::Map) => Some(Page::Traits),
            Some(Page::Traits) => None,
        }
    }
}

pub fn draw(game: &Game, chart: &Chart, screen: &mut Screen, page: Page, lang: Lang) {
    let (width, height) = (screen.width as f32, screen.height as f32);
    // 画面が広くても大きくしない
    let unit: f32 = if height > DENSE { 2.0 } else { 1.0 };
    let margin = 8.0 * unit;
    let wide = (380.0 * unit).min(width * 0.32);
    let head = 24.0 * unit;
    let gap = 5.0 * unit;
    let tall = ((height - margin * 2.0 - head - gap * (SIZE as f32 - 1.0)) / SIZE as f32).min(140.0 * unit);
    // 爆破は攻撃側を左に置く。TDM は見ている人の陣営を左に置く
    let first = if game.deathmatch() { game.team() } else { (0..2).find(|team| game.side(*team) == ATTACK).unwrap_or(0) };
    for (column, team) in [first, 1 - first].into_iter().enumerate() {
        let left = if column == 0 { margin } else { width - margin - wide };
        screen.fill(left, margin, wide, head - 3.0 * unit, DARK, 0.9);
        screen.text(&summary(game, team, lang), (left + 6.0 * unit, margin + 3.0 * unit), 14.0 * unit, COLORS[game.side(team)], 1.0, Side::Left);
        for k in 0..SIZE {
            let top = margin + head + k as f32 * (tall + gap);
            let me = team * SIZE + k;
            screen.fill(left, top, wide, tall, DARK, 0.9);
            match page {
                Page::Map => pane(game, chart, screen, me, (left, top, wide, tall), unit, lang),
                Page::Traits => traits(game, screen, me, (left, top, wide, tall), unit, lang),
            }
            if me == game.watched {
                let edge = 3.0 * unit;
                screen.fill(left, top, wide, edge, FOCUS, 1.0);
                screen.fill(left, top + tall - edge, wide, edge, FOCUS, 1.0);
                screen.fill(left, top, edge, tall, FOCUS, 1.0);
                screen.fill(left + wide - edge, top, edge, tall, FOCUS, 1.0);
            }
        }
    }
}

// 陣営の作戦
fn summary(game: &Game, team: usize, lang: Lang) -> String {
    let ja = lang == Lang::Ja;
    if game.deathmatch() {
        return "TDM".into();
    }
    let tactics = &game.tactics;
    let captain = game.minds[team].captain.map_or(String::new(), |i| format!("{} {}", lang.tr("lead", "まとめ役"), game.actors[i].name));
    if game.side(team) == ATTACK {
        let plan = match (tactics.plan, ja) {
            (Plan::Probe, true) => "様子見",
            (Plan::Lure, true) => "陽動",
            (Plan::Split, true) => "挟み撃ち",
            (Plan::Rush, true) => "ラッシュ",
            (Plan::Probe, false) => "Probe",
            (Plan::Lure, false) => "Lure",
            (Plan::Split, false) => "Split",
            (Plan::Rush, false) => "Rush",
        };
        let step = match (tactics.step, ja) {
            (Step::Spread, true) => "散開",
            (Step::Gather, true) => "集合",
            (Step::Push, true) => "突入",
            (Step::Spread, false) => "spread",
            (Step::Gather, false) => "gather",
            (Step::Push, false) => "push",
        };
        let site = letter(tactics.site);
        let lure = if tactics.plan == Plan::Lure { format!(" ({})", letter(tactics.other)) } else { String::new() };
        format!("{plan} {site}{lure}  {step}  {captain}")
    } else {
        let mut text = captain;
        if let Some(site) = tactics.heavy {
            text += &if ja { format!("  {} を厚く", letter(site)) } else { format!("  heavy {}", letter(site)) };
        }
        if tactics.wary {
            text += lang.tr("  wary", "  陽動を疑う");
        }
        if let Some(site) = game.alarm {
            text += &if ja { format!("  {} に寄る", letter(site)) } else { format!("  to {}", letter(site)) };
        }
        if tactics.retake {
            text += lang.tr("  retake", "  取り返す");
        }
        text
    }
}

// 1 行目。名前、体力、弾
fn title(game: &Game, screen: &mut Screen, me: usize, (left, top): (f32, f32), size: f32, lang: Lang) {
    let actor = &game.actors[me];
    name(game, screen, me, (left, top), size);
    let rest = if !actor.alive() {
        lang.tr("down", "倒れた").into()
    } else if actor.weapon.gun() {
        format!("{}  {}/{}", actor.health, actor.ammo, actor.spare)
    } else {
        format!("{}", actor.health)
    };
    let x = left + screen.font.width(actor.name, size * 1.15) + size * 0.8;
    screen.text(&rest, (x, top + size * 0.15), size, if actor.alive() { WHITE } else { GRAY }, 1.0, Side::Left);
}

fn name(game: &Game, screen: &mut Screen, me: usize, (left, top): (f32, f32), size: f32) {
    let actor = &game.actors[me];
    let color = if actor.alive() { COLORS[game.side(actor.team)] } else { GRAY };
    screen.text(actor.name, (left, top), size * 1.15, color, 1.0, Side::Left);
}

// 小さなマップと考え
fn pane(game: &Game, chart: &Chart, screen: &mut Screen, me: usize, (left, top, _, tall): (f32, f32, f32, f32), unit: f32, lang: Lang) {
    let actor = &game.actors[me];
    let size = tall - 8.0 * unit;
    let (x0, y0, meter) = chart.small(screen, left + 4.0 * unit, top + 4.0 * unit, size, actor.player.at.y);
    let place = |p: Vec3| (x0 + p.x * meter, y0 - p.z * meter);
    let text = left + size + 14.0 * unit;
    let line = 19.0 * unit;
    let small = 13.0 * unit;
    title(game, screen, me, (text, top + 5.0 * unit), small, lang);
    let Some(brain) = &actor.brain else {
        screen.text(lang.tr("player", "人が操作"), (text, top + 5.0 * unit + line * 1.2), small, GRAY, 1.0, Side::Left);
        return;
    };
    if !actor.alive() {
        return;
    }
    let sight = brain.sight(me, game);
    marks(game, screen, me, &sight, &place, unit);
    let lines = [doing(game, &sight, lang), looking(game, &sight, lang), clues(game, &sight, lang)];
    for (i, words) in lines.iter().enumerate() {
        screen.text(words, (text, top + 5.0 * unit + line * (i as f32 + 1.2)), small, if i == 0 { WHITE } else { GRAY }, 1.0, Side::Left);
    }
}

// マップに、知っている敵と、見ている所を描く
fn marks(game: &Game, screen: &mut Screen, me: usize, sight: &Sight, place: &impl Fn(Vec3) -> (f32, f32), unit: f32) {
    let actor = &game.actors[me];
    let team = actor.team;
    let at = place(actor.player.at);
    // これから歩く道
    let mut from = at;
    for p in &sight.path {
        let to = place(*p);
        screen.line(from, to, 0.6 * unit, GRAY, 0.55);
        from = to;
    }
    // 味方
    for other in game.actors.iter().enumerate().filter(|(i, other)| *i != me && other.team == team && other.alive()).map(|(_, other)| other) {
        screen.dot(place(other.player.at), 1.8 * unit, COLORS[game.side(team)], 0.6);
    }
    // 陣営の記憶と、味方の報告
    for p in &game.minds[team].haunts {
        screen.dot(place(*p), 1.3 * unit, BLOOD, 0.8);
    }
    for rumor in game.rumors[team].iter().flatten().filter(|rumor| rumor.age < 4.0) {
        screen.dot(place(rumor.at), 1.8 * unit, AMBER, 0.9);
    }
    // 本当の敵の位置で、この人が知らないもの
    let known = |i: usize| sight.seen.iter().any(|(j, _)| *j == i) || sight.target.is_some_and(|(j, _, lost)| j == i && lost == 0.0);
    for (_, other) in game.actors.iter().enumerate().filter(|(i, other)| other.team != team && other.alive() && !known(*i)) {
        let p = place(other.player.at);
        screen.dot(p, 2.6 * unit, GRAY, 0.7);
        screen.dot(p, 1.5 * unit, DARK, 0.9);
    }
    if let Some(noise) = sight.noise {
        let (x, y) = place(noise);
        let r = 2.6 * unit;
        screen.line((x - r, y - r), (x + r, y + r), 0.6 * unit, RED, 0.9);
        screen.line((x - r, y + r), (x + r, y - r), 0.6 * unit, RED, 0.9);
    }
    if let Some((_, p)) = sight.steps {
        screen.dot(place(p), 2.0 * unit, ROSE, 0.9);
    }
    for (_, p) in &sight.seen {
        screen.dot(place(*p), 2.6 * unit, RED, 1.0);
    }
    if let Some((_, p, lost)) = sight.target {
        let p = place(p);
        screen.dot(p, 3.8 * unit, RED, 1.0);
        screen.dot(p, 2.6 * unit, if lost == 0.0 { RED } else { DARK }, 1.0);
    }
    if let Some(cover) = sight.cover {
        let p = place(cover);
        screen.fill(p.0 - 2.0 * unit, p.1 - 2.0 * unit, 4.0 * unit, 4.0 * unit, WHITE, 0.8);
    }
    // 気にしている所。今向いている所は太くする
    let main = sight.look.map(|(_, p)| p);
    for (p, color) in [(sight.angle, CYAN), (sight.stare, AMBER), (sight.emerge, ROSE), (sight.avert, WHITE), (sight.trade, COLORS[game.side(team)])] {
        if let Some(p) = p {
            let wide = if main.is_some_and(|m| flat(m - p) < 0.01) { 1.0 } else { 0.5 };
            screen.line(at, place(p), wide * unit, color, 0.85);
        }
    }
    if let Some((Look::Post, p)) = sight.look {
        screen.line(at, place(p), 1.0 * unit, CYAN, 0.6);
    }
    // 本人。向きを短い線で出す
    let (s, c) = (libm::sinf(actor.player.yaw), libm::cosf(actor.player.yaw));
    screen.line(at, (at.0 + s * 7.0 * unit, at.1 - c * 7.0 * unit), 0.9 * unit, WHITE, 0.95);
    screen.dot(at, 3.4 * unit, WHITE, 1.0);
    screen.dot(at, 2.0 * unit, COLORS[game.side(team)], 1.0);
}

// 今していること
fn doing(game: &Game, sight: &Sight, lang: Lang) -> String {
    let ja = lang == Lang::Ja;
    let name = |i: usize| game.actors[i].name;
    let target = sight.target.map_or("", |(i, ..)| name(i));
    let mut text: String = match sight.doing {
        Doing::Ready => lang.tr("waiting for start", "開始を待つ").into(),
        Doing::Fight if ja => format!("{target} と撃ち合う"),
        Doing::Fight => format!("fighting {target}"),
        Doing::Blind => lang.tr("dodging a flash", "閃光から目をそらす").into(),
        Doing::Hide => lang.tr("taking cover", "物陰に引く").into(),
        Doing::Lost if ja => format!("見失った {target} を待つ"),
        Doing::Lost => format!("waiting for {target}"),
        Doing::Escort(i) if ja => format!("{} に付く", name(i)),
        Doing::Escort(i) => format!("covering {}", name(i)),
        Doing::Chase(Chase::Taunt) => lang.tr("answering a taunt", "挑発された所へ向かう").into(),
        Doing::Chase(Chase::Avenge) => lang.tr("avenging a teammate", "倒された味方の撃ち返し").into(),
        Doing::Chase(Chase::Pinch) => lang.tr("trading a teammate", "味方の撃ち合いを助ける").into(),
        Doing::Chase(Chase::Flash) => lang.tr("swinging off a flash", "閃光に合わせて飛び出す").into(),
        Doing::Chase(Chase::Vanish) => lang.tr("slipping away in smoke", "煙に巻いて裏へ回る").into(),
        Doing::Chase(Chase::Pierce) => lang.tr("pushing through smoke", "煙を抜けて不意を突く").into(),
        Doing::Plant(false) => lang.tr("planting", "爆弾を置く").into(),
        Doing::Plant(true) => lang.tr("fake plant", "置くふり").into(),
        Doing::Defuse(false) => lang.tr("defusing", "爆弾を解除する").into(),
        Doing::Defuse(true) => lang.tr("fake defuse", "解除のふり").into(),
        Doing::Bait => lang.tr("baiting", "ふりの後、待ち伏せる").into(),
        Doing::Flee => lang.tr("leaving the blast", "爆発から離れる").into(),
        Doing::Fetch => lang.tr("fetching the bomb", "爆弾を拾いに行く").into(),
        Doing::Hold(s, lane) if ja => format!("{} の入口で待つ（道 {}）", letter(s), lane + 1),
        Doing::Hold(s, lane) => format!("holding {} lane {}", letter(s), lane + 1),
        Doing::Enter(s) if ja => format!("{} に入る", letter(s)),
        Doing::Enter(s) => format!("entering {}", letter(s)),
        Doing::Carry(s) if ja => format!("爆弾を {} へ運ぶ", letter(s)),
        Doing::Carry(s) => format!("carrying to {}", letter(s)),
        Doing::Flank(s) if ja => format!("{} の裏へ回る", letter(s)),
        Doing::Flank(s) => format!("flanking {}", letter(s)),
        Doing::Guard => lang.tr("guarding the bomb", "置いた爆弾を守る").into(),
        Doing::Gather => lang.tr("waiting to retake", "取り返しの合図を待つ").into(),
        Doing::Retake => lang.tr("retaking", "取り返しに行く").into(),
        Doing::Base(Some(s)) if ja => format!("{} を守る", letter(s)),
        Doing::Base(Some(s)) => format!("holding {}", letter(s)),
        Doing::Base(None) => lang.tr("holding middle", "中央を守る").into(),
        Doing::Shift(s) if ja => format!("{} へ寄る", letter(s)),
        Doing::Shift(s) => format!("rotating to {}", letter(s)),
        Doing::Behind(s) if ja => format!("{} の敵の背後へ回る", letter(s)),
        Doing::Behind(s) => format!("flanking {}", letter(s)),
        Doing::Back(s) if ja => format!("{} の中まで下がる", letter(s)),
        Doing::Back(s) => format!("fell back to {}", letter(s)),
        Doing::Hunt => lang.tr("chasing a lead", "手がかりの方へ向かう").into(),
        Doing::Roam => lang.tr("roaming", "歩き回って探す").into(),
        Doing::Stay => lang.tr("idle", "止まっている").into(),
    };
    if sight.late > 0.0 && !matches!(sight.doing, Doing::Ready | Doing::Fight) {
        text += &if ja { format!("（あと {:.1} 秒）", sight.late) } else { format!(" (in {:.1}s)", sight.late) };
    }
    text
}

// 見ている所と、その理由
fn looking(game: &Game, sight: &Sight, lang: Lang) -> String {
    let Some((look, at)) = sight.look else { return lang.tr("look: -", "見る: なし").into() };
    let what = match look {
        Look::Enemy => lang.tr("enemy", "撃ち合う敵"),
        Look::Lost => lang.tr("lost enemy", "見失った敵"),
        Look::Flash => lang.tr("away from flash", "閃光の逆"),
        Look::Emerge => lang.tr("where they'll appear", "出てきそうな所"),
        Look::Noise => lang.tr("noise", "音のした所"),
        Look::Told => lang.tr("teammate call", "味方の報告"),
        Look::Corner => lang.tr("next corner", "次の角"),
        Look::Post => lang.tr("post", "持ち場の見張り"),
    };
    let area = game.area(at).text(lang);
    match lang {
        Lang::Ja => format!("見る: {what}（{}）", area.trim()),
        Lang::En => format!("look: {what} ({})", area.trim()),
    }
}

// 知っている敵の手がかり
fn clues(game: &Game, sight: &Sight, lang: Lang) -> String {
    let ja = lang == Lang::Ja;
    let mut parts: Vec<String> = Vec::new();
    if !sight.seen.is_empty() {
        let names: Vec<&str> = sight.seen.iter().map(|(i, _)| game.actors[*i].name).collect();
        // 多いと欄からはみ出るので、人数にする
        parts.push(if names.len() > 2 { if ja { format!("{} 人", names.len()) } else { format!("{} seen", names.len()) } } else { names.join(" ") });
    }
    if sight.steps.is_some() {
        parts.push(lang.tr("steps", "足音").into());
    }
    if sight.noise.is_some() {
        parts.push(lang.tr("shot", "銃声").into());
    }
    if sight.react > 0.0 {
        parts.push(if ja { format!("撃つまで {:.2} 秒", sight.react) } else { format!("fires in {:.2}s", sight.react) });
    }
    if parts.is_empty() {
        return lang.tr("enemy: -", "敵: なし").into();
    }
    format!("{} {}", if ja { "敵:" } else { "enemy:" }, parts.join("  "))
}

// 能力。生まれつきの値を棒で、気分と調子で変わった今の値を印で出す。上がれば橙、下がれば青
fn traits(game: &Game, screen: &mut Screen, me: usize, (left, top, wide, tall): (f32, f32, f32, f32), unit: f32, lang: Lang) {
    let actor = &game.actors[me];
    let small = 12.0 * unit;
    name(game, screen, me, (left + 8.0 * unit, top + 4.0 * unit), small);
    let Some(brain) = &actor.brain else { return };
    let info = match lang {
        Lang::Ja => format!("気分 {:+.2}  調子 {:+.2}  連続 {}", brain.heat, brain.luck, brain.streak),
        Lang::En => format!("heat {:+.2}  luck {:+.2}  streak {}", brain.heat, brain.luck, brain.streak),
    };
    screen.text(&info, (left + wide - 8.0 * unit, top + 5.0 * unit), small, GRAY, 1.0, Side::Right);
    let rows = |t: &Traits| [[t.aim, t.react, t.recoil, t.sense, t.judge, t.craft], [t.drive, t.care, t.team, t.calm, t.talk, -1.0]];
    let names = if lang == Lang::Ja {
        [["狙い", "反応", "反動", "感覚", "判断", "経験"], ["積極", "慎重", "協調", "冷静", "会話", ""]]
    } else {
        [["aim", "react", "recoil", "sense", "judge", "craft"], ["drive", "care", "team", "calm", "talk", ""]]
    };
    let (base, now) = (rows(&brain.base), rows(&brain.traits));
    let first = top + 24.0 * unit;
    let row = ((tall - 28.0 * unit) / 6.0).max(small);
    let half = (wide - 16.0 * unit) * 0.5;
    let label = 40.0 * unit;
    let bar = half - label - 40.0 * unit;
    for column in 0..2 {
        for i in 0..6 {
            let (value, current) = (base[column][i], now[column][i]);
            if value < 0.0 {
                continue;
            }
            let shift = if current > value { AMBER } else { COLORS[1] };
            let x = left + 8.0 * unit + column as f32 * half;
            let y = first + i as f32 * row;
            screen.text(names[column][i], (x, y), small, GRAY, 1.0, Side::Left);
            let bx = x + label;
            let by = y + small * 0.3;
            let bh = small * 0.5;
            screen.fill(bx, by, bar, bh, 0x0030_3438, 0.9);
            screen.fill(bx, by, bar * value.clamp(0.0, 1.0), bh, WHITE, 0.75);
            if (current - value).abs() > 0.005 {
                screen.fill(bx + bar * current.clamp(0.0, 1.0) - unit, by - 2.0 * unit, 2.0 * unit, bh + 4.0 * unit, shift, 1.0);
            }
            screen.text(&format!("{:.2}", current), (bx + bar + 34.0 * unit, y), small, if (current - value).abs() > 0.005 { shift } else { WHITE }, 1.0, Side::Right);
        }
    }
}
