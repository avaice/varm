// 焼いたマップの、空の絵だけを作り直す。光は焼き直さない
//   sky <マップ.json> <焼いたマップ.bin>
//   sky <マップ.json> <絵.png> [--draft] 絵だけを見る。--draft なら、粗く速く作る
use std::path::Path;
use varm::dome::{self, HIGH, SIDE};
use varm::minimap::Minimap;
use varm_tools::{clouds, map};

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let (options, args): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|arg| arg.starts_with("--"));
    let [input, out] = &args[..] else { return Err("sky <マップ.json> <焼いたマップ.bin か 絵.png> [--draft]".into()) };
    let materials = map::materials(&Path::new(env!("CARGO_MANIFEST_DIR")).join("textures/materials.json"))?;
    let level = map::load(Path::new(input), &materials)?;
    let picture = clouds::picture(&clouds::weather(&level, Path::new(input)), options.iter().any(|option| option == "--draft"));
    let data = if out.ends_with(".png") {
        let image = image::decode(&picture, None).map_err(|e| format!("{e:?}"))?;
        canvas::encode_png(SIDE, HIGH, &image.pixels)
    } else {
        // 順に、マップの本体、空の絵、手書きのミニマップ
        let data = std::fs::read(out).map_err(|e| format!("{out}: {e}"))?;
        let (rest, minimap) = Minimap::split(&data);
        let (body, _) = dome::split(rest);
        [body, &dome::tail(&picture)[..], &minimap.map_or(Vec::new(), |minimap| minimap.write())].concat()
    };
    std::fs::write(out, data).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: 空の絵 {} KB", picture.len() / 1024);
    Ok(())
}
