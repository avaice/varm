// タイトルで流すオープニングのデータを作る
//   opening <出力.bin> <台本.txt> <曲.m4a>
// 台本は opening/timeline.py が書く、1 行 1 コマ（24 fps）。曲は 48kHz・左右の AAC で、頭から 1 周分を使う
#[allow(dead_code)]
#[path = "models/shape.rs"]
mod shape;
#[allow(dead_code)]
#[path = "models/outfit.rs"]
mod outfit;

use varm::body::WAIST;
use varm::cast::{self, CAST};
use varm::math::{Vec3, v3};
use varm::model::{Mesh, Models, Part};
use varm::opening::{MAGIC, PARTS, SNIPER};
use shape::Shape;

// 手に持つ ASW.338。寸法は一人称の絵（gun.rs）と同じ mm で、握りを小銃の握りの位置に合わせる
fn sniper(level: usize) -> Mesh {
    let mut s = Shape::new(level);
    let at = |x: f32, y: f32, z: f32| v3(100. + x, 1490. + y, 310. + z);
    // z に沿った丸い部品。(z, 半径)
    let round = |s: &mut Shape, stuff, y: f32, points: &[(f32, f32)]| {
        let mut path: Vec<(Vec3, f32)> = vec![(at(0., y, points[0].0 - 0.5), 0.5)];
        path.extend(points.iter().map(|&(z, r)| (at(0., y, z), r)));
        let last = points[points.len() - 1].0;
        path.push((at(0., y, last + 0.5), 0.5));
        s.tube(stuff, &path);
    };
    // z に沿った角張った部品。(z, 下, 上, 半幅)
    let bar = |s: &mut Shape, stuff, points: &[(f32, f32, f32, f32)]| {
        let (first, last) = (points[0], points[points.len() - 1]);
        let mut rows = vec![((first.0 - 0.5, first.1, first.2, first.3), 0.02)];
        rows.extend(points.iter().map(|&p| (p, 1.)));
        rows.push(((last.0 + 0.5, last.1, last.2, last.3), 0.02));
        let square = |v: f32| v.signum() * v.abs().powf(0.35);
        s.rings(stuff, rows.len(), [16, 12, 8, 8][level], |j, a| {
            let ((z, low, high, wide), k) = rows[j];
            at(wide * k * square(a.sin()), (low + high) * 0.5 + (high - low) * 0.5 * k * square(a.cos()), z)
        });
    };
    let (gun, sand) = (cast::GUN, cast::TAN);
    // 銃身、マズルブレーキ、機関部、レール、ボルト
    round(&mut s, gun, 0., &[(95., 14.), (766., 11.)]);
    round(&mut s, gun, 0., &[(766., 13.5), (846., 13.5)]);
    round(&mut s, gun, 0., &[(-165., 13.5), (-135., 17.5), (95., 17.5)]);
    bar(&mut s, gun, &[(-130., 14., 25., 10.5), (100., 14., 25., 10.5)]);
    s.tube(gun, &[(at(12., 1., -118.), 5.5), (at(56., -10., -126.), 4.5)]);
    s.ball(gun, at(64., -12., -127.), v3(11., 11., 11.));
    // スコープ
    round(&mut s, gun, 60., &[(-175., 20.5), (-110., 20.5), (-75., 15.), (125., 15.), (175., 31.), (245., 31.)]);
    round(&mut s, cast::GLASS, 60., &[(-177., 17.), (-175.6, 17.)]);
    round(&mut s, cast::GLASS, 60., &[(245.6, 27.), (247., 27.)]);
    s.tube(gun, &[(at(0., 66., 25.), 14.5), (at(0., 101., 25.), 14.5), (at(0., 102., 25.), 0.5)]);
    s.tube(gun, &[(at(10., 60., 25.), 13.), (at(40., 60., 25.), 13.), (at(41., 60., 25.), 0.5)]);
    for z in [-50., 85.] {
        round(&mut s, sand, 60., &[(z - 9., 19.5), (z + 9., 19.5)]);
        bar(&mut s, sand, &[(z - 9., 22., 46., 12.), (z + 9., 22., 46., 12.)]);
    }
    // 砂色のストック。前の台、機関部の下、頬当て、床尾
    bar(&mut s, sand, &[(0., -53., 15., 26.), (355., -53., 15., 26.), (398., -18., 15., 23.)]);
    bar(&mut s, gun, &[(105., -28., -2., 26.8), (375., -28., -2., 26.8)]);
    bar(&mut s, sand, &[(-135., -60., -12., 26.), (30., -60., -12., 26.)]);
    bar(&mut s, sand, &[(-290., -44., 4., 21.), (-120., -44., 4., 21.)]);
    bar(&mut s, sand, &[(-307., 8., 26., 18.5), (-183., 8., 26., 18.5)]);
    for z in [-285., -205.] {
        s.tube(gun, &[(at(0., 0., z), 3.5), (at(0., 10., z), 3.5)]);
    }
    bar(&mut s, sand, &[(-383., -124., 8., 23.), (-275., -124., 8., 23.), (-247., -60., 5., 21.)]);
    bar(&mut s, gun, &[(-401., -125., 9.5, 22.5), (-383., -125., 9.5, 22.5)]);
    // 握り、弾倉、用心鉄
    s.tube(gun, &[(at(0., -54., -102.5), 0.5), (at(0., -55., -103.), 19.5), (at(0., -150., -135.), 18.5), (at(0., -151., -135.5), 0.5)]);
    bar(&mut s, gun, &[(0., -100., -50., 14.), (68., -100., -50., 14.)]);
    bar(&mut s, gun, &[(-82., -91., -84., 5.5), (-10., -91., -84., 5.5)]);
    s.finish(WAIST)
}

const RATE: usize = 48_000;
const FPS: usize = 24;

// 曲を、左右の順に並ぶ 16bit の標本にする。符号化の遅れを落とし、frames 組にそろえる
fn decode(path: &str, frames: usize) -> Result<Vec<i16>, String> {
    let fail = |e: &dyn std::fmt::Debug| format!("{path}: {e:?}");
    let file = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let mp4 = mp4::Mp4File::open(&file).map_err(|e| fail(&e))?;
    let (index, track) = mp4.tracks().iter().enumerate().find(|(_, t)| t.kind == mp4::TrackKind::Audio).ok_or(format!("{path}: 音がありません"))?;
    let mp4::Codec::Aac { asc, .. } = &track.codec else { return Err(format!("{path}: AAC ではありません")) };
    let mut decoder = aac::Decoder::new(asc).map_err(|e| fail(&e))?;
    if decoder.sample_rate() != RATE as u32 || decoder.channels() != 2 {
        return Err(format!("{path}: 48kHz・左右ではありません"));
    }
    let (mut pcm, mut sample) = (Vec::new(), Vec::new());
    for i in 0..track.table.len() {
        mp4.read_sample(&file, index, i, &mut sample).map_err(|e| fail(&e))?;
        decoder.decode(&sample, &mut pcm).map_err(|e| fail(&e))?;
    }
    let skip = track.edit_media_time() as usize * 2;
    let mut pcm = pcm.split_off(skip.min(pcm.len()));
    // 曲より長い分は無音。切れ目で音が鳴らないよう、終わりを 30 ms で絞る
    if pcm.len() < frames * 2 {
        let fade = (RATE * 3 / 100).min(pcm.len() / 2);
        let start = pcm.len() - fade * 2;
        for (i, pair) in pcm[start..].chunks_exact_mut(2).enumerate() {
            pair.iter_mut().for_each(|v| *v = (*v as i32 * (fade - 1 - i) as i32 / fade as i32) as i16);
        }
    }
    pcm.resize(frames * 2, 0);
    Ok(pcm)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, script, music] = &args[..] else { return Err("opening <出力.bin> <台本.txt> <曲.m4a>".into()) };
    let script = std::fs::read_to_string(script).map_err(|e| format!("{script}: {e}"))?;

    let mut data = Vec::new();
    data.extend_from_slice(&MAGIC.to_le_bytes());
    let frames: Vec<Vec<f32>> = script.lines().map(|line| line.split_whitespace().map(|v| v.parse().map_err(|_| format!("台本の数が読めません: {v}"))).collect()).collect::<Result<_, _>>()?;
    data.extend_from_slice(&(frames.len() as u32).to_le_bytes());
    for frame in &frames {
        data.extend_from_slice(&(frame.len() as u16).to_le_bytes());
        frame.iter().for_each(|v| data.extend_from_slice(&v.to_le_bytes()));
    }

    // 部品: スナイパー、続いて 5 人の、両手を床へ下ろした上半身
    let mut parts: Vec<Part> = (0..PARTS).map(|_| Part::default()).collect();
    parts[SNIPER] = std::array::from_fn(sniper);
    for (i, who) in CAST.into_iter().enumerate() {
        parts[SNIPER + 1 + i] = std::array::from_fn(|level| {
            let (mut low, mut high) = (Shape::new(level), Shape::new(level));
            outfit::upper(&mut low, who);
            outfit::reaching(&mut high, who, 1.0);
            let (low, high) = (low.finish(WAIST), high.finish(WAIST));
            // 途中の姿勢は、伸ばす前の形と頂点ごとに混ぜて作る
            assert!(low.corners.len() == high.corners.len() && low.faces == high.faces, "{who:?}: 手を伸ばすと形のつながりが変わります");
            high
        });
    }
    let meshes = Models(parts).write();
    data.extend_from_slice(&(meshes.len() as u32).to_le_bytes());
    data.extend_from_slice(&meshes);

    let music = decode(music, frames.len() * RATE / FPS)?;
    data.extend_from_slice(&((music.len() / 2) as u32).to_le_bytes());
    music.iter().for_each(|v| data.extend_from_slice(&v.to_le_bytes()));
    std::fs::write(out, &data).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: {} コマ, {:.1} 秒の曲, {} KB", frames.len(), music.len() as f32 / 2.0 / RATE as f32, data.len() / 1024);
    Ok(())
}
