// 読み込み画面で回すワイヤーフレームの線を書き出す（./dev.sh が呼ぶ）
//   wire <マップ.json> <materials.json> <出力>   線の端（x y z を 2 点ずつ、f32 のリトルエンディアン）
use std::path::Path;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, map, materials, out] = &args[..] else {
        return Err("wire <マップ.json> <materials.json> <出力>".into());
    };
    let (edges, _) = varm_tools::wire::preview(Path::new(map), Path::new(materials))?;
    let data: Vec<u8> = edges.iter().flatten().flat_map(|p| [p.x, p.y, p.z]).flat_map(f32::to_le_bytes).collect();
    std::fs::write(out, data).map_err(|e| format!("{out}: {e}"))
}
