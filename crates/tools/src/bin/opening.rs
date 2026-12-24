// タイトルで流すオープニングのデータを作る
//   opening <出力.bin> <台本.txt> <曲.m4a>
// 台本は opening/timeline.py が書く、1 行 1 コマ（24 fps）。曲は 48kHz・左右の AAC で、頭から 1 周分を使う
#[path = "models/carve.rs"]
mod carve;
#[path = "models/parallel.rs"]
mod parallel;
#[path = "models/props.rs"]
#[allow(dead_code)] // 残りは models が使う
mod props;
#[path = "models/sheet.rs"]
mod sheet;
#[path = "models/simplify.rs"]
#[allow(dead_code)]
mod simplify;
#[path = "models/tree.rs"]
#[allow(dead_code)]
mod tree;
#[path = "models/unwrap.rs"]
mod unwrap;

use varm::model::Models;
use varm::opening::MAGIC;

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

    // 小銃の代わりに持つ狙撃銃
    let meshes = Models(vec![props::sniper()]).write();
    data.extend_from_slice(&(meshes.len() as u32).to_le_bytes());
    data.extend_from_slice(&meshes);

    let music = decode(music, frames.len() * RATE / FPS)?;
    data.extend_from_slice(&((music.len() / 2) as u32).to_le_bytes());
    music.iter().for_each(|v| data.extend_from_slice(&v.to_le_bytes()));
    std::fs::write(out, &data).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: {} コマ, {:.1} 秒の曲, {} KB", frames.len(), music.len() as f32 / 2.0 / RATE as f32, data.len() / 1024);
    Ok(())
}
