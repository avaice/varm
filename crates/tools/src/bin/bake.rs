// マップの光を焼いて、ゲームが読むファイルにする
//   bake <マップ.json> <出力.bin> [--samples 数]
use varm::dome;
use varm::scene::{Face, MAX_FACES, Scene, Vis};
use varm_tools::{clouds, map, pack::pack, texture, trace::{Tracer, stage}, vis};
use std::path::Path;

const LIGHT_PART: f32 = 0.55; // 焼く時間のうち、光の分。残りは見える面。空の絵は、その前に作る

fn main() {
    if let Err(error) = bake() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn bake() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (input, out, samples) = match &args[..] {
        [input, out] => (input, out, 48),
        [input, out, option, samples] if option == "--samples" => (input, out, samples.parse().map_err(|_| "--samples は数で書きます")?),
        _ => return Err("bake <マップ.json> <出力.bin> [--samples 数]".into()),
    };
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("textures");
    let level = map::load(Path::new(input), &map::materials(&folder.join("materials.json"))?)?;
    let (textures, albedo) = (0..level.used.len()).map(|i| match level.settings(i) {
        Some(material) => texture::load(&folder.join(format!("{}.png", level.used[i])), material),
        None => Ok(texture::white()),
    }).collect::<Result<Vec<_>, _>>()?.into_iter().unzip();
    let sky = clouds::picture(&clouds::weather(&level, Path::new(input)), samples < 24);
    let tracer = Tracer::new(&level, albedo);

    stage(0.0, LIGHT_PART);
    let grids = tracer.bake(samples);

    let (mut blocks, mut points) = (Vec::new(), Vec::new());
    let (mut faces, mut solids) = (Vec::new(), Vec::new());
    for (part, grid) in level.parts.into_iter().zip(grids) {
        let Some(grid) = grid else { continue };
        faces.push(Face { light: blocks.len(), ..part.face });
        solids.push(part.solid);
        pack(grid, &mut blocks, &mut points);
    }
    if faces.len() > MAX_FACES {
        return Err(format!("面が多すぎます（{}。{MAX_FACES} まで）", faces.len()));
    }
    let mut scene = Scene { sun: level.sun, sky: level.sky, attack: level.attack, defend: level.defend, sites: level.sites, links: level.links, textures, faces, solids: level.solids, blocks, points, vis: Vis::default(), index: Default::default(), minimap: None, dome: vec![] };
    stage(LIGHT_PART, 1.0);
    scene.vis = vis::bake(&scene, &solids);
    eprintln!();
    let data = [scene.write(texture::pack), dome::tail(&sky)].concat();
    if let Some(folder) = Path::new(out).parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::write(out, &data).map_err(|e| e.to_string())?;
    println!("{out}: {} 面, {} KB（光 {} KB、見える面 {} KB）", scene.faces.len(), data.len() / 1024, scene.points.len() * 4 / 1024, scene.vis.bits.len() * 4 / 1024);
    Ok(())
}
