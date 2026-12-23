// マップの光を焼いて、ゲームが読むファイルにする
//   bake <マップ.json> <出力.bin> [--samples 数]
//   bake <マップ.json> <焼いてあるファイル.bin> --air    空気の明るさだけを焼き直す
use varm::dome;
use varm::scene::{Face, MAX_FACES, Scene, Vis};
use varm_tools::{air, clouds, map, pack::pack, texture, trace::{Tracer, stage}, vis};
use std::path::Path;

// 焼く時間のうち、面の粗い明るさ、面の光、空気の明るさが、ここまでに終わる。残りは見える面。空の絵は、その前に作る
const GLOW_PART: f32 = 0.05;
const LIGHT_PART: f32 = 0.50;
const AIR_PART: f32 = 0.60;

fn main() {
    if let Err(error) = bake() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn bake() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (input, out, samples, only) = match &args[..] {
        [input, out] => (input, out, 48, false),
        [input, out, option] if option == "--air" => (input, out, 48, true),
        [input, out, option, samples] if option == "--samples" => (input, out, samples.parse().map_err(|_| "--samples は数で書きます")?, false),
        _ => return Err("bake <マップ.json> <出力.bin> [--samples 数]".into()),
    };
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("textures");
    let mut level = map::load(Path::new(input), &map::materials(&folder.join("materials.json"))?)?;
    let (textures, coats) = (0..level.used.len()).map(|i| match level.settings(i) {
        Some(material) => texture::load(&folder, &level.used[i], material, level.shape(i, material.size)),
        None => Ok(texture::white()),
    }).collect::<Result<Vec<_>, _>>()?.into_iter().unzip();
    if only {
        let old = std::fs::read(out).map_err(|e| format!("{out}: {e}"))?;
        let scene = Scene::read(&old).ok_or(format!("{out}: 読めません"))?;
        let tracer = Tracer::new(&level, coats);
        let air = air::bake(&tracer, &tracer.glow(), samples);
        let data = [varm::air::cut(&old), &air.tail(), &dome::tail(&scene.dome)].concat();
        println!("{out}: 空気 {:?} 升（{:.2} m）、{} KB", air.levels[0].0, air.cell, air.tail().len() / 1024);
        return std::fs::write(out, data).map_err(|e| e.to_string());
    }
    let sky = clouds::picture(&clouds::weather(&level, Path::new(input)), samples < 24);
    let tracer = Tracer::new(&level, coats);

    stage(0.0, GLOW_PART);
    let glows = tracer.glow();
    stage(GLOW_PART, LIGHT_PART);
    let mut grids = tracer.bake(&glows, samples);
    let mut worn = tracer.wear(&grids);
    tracer.kindle(&mut grids);
    tracer.kindle(&mut worn);
    stage(LIGHT_PART, AIR_PART);
    let air = air::bake(&tracer, &glows, samples);

    let (mut blocks, mut points) = (Vec::new(), Vec::new());
    let (mut faces, mut solids) = (Vec::new(), Vec::new());
    for ((part, grid), worn) in level.parts.into_iter().zip(grids).zip(worn) {
        let Some(grid) = grid else { continue };
        faces.push(Face { light: blocks.len(), ..part.face });
        solids.push(part.solid);
        pack(grid, worn, &mut blocks, &mut points);
    }
    if faces.len() > MAX_FACES {
        return Err(format!("面が多すぎます（{}。{MAX_FACES} まで）", faces.len()));
    }
    level.solids.truncate(level.solids.len() - level.loose);
    let mut scene = Scene { sun: level.sun, sky: level.sky, attack: level.attack, defend: level.defend, sites: level.sites, links: level.links, textures, faces, solids: level.solids, blocks, points, vis: Vis::default(), index: Default::default(), sunlit: Default::default(), minimap: None, dome: vec![], air: air.into() };
    stage(AIR_PART, 1.0);
    scene.vis = vis::bake(&scene, &solids);
    eprintln!();
    let data = [scene.write(texture::pack), scene.air.tail(), dome::tail(&sky)].concat();
    if let Some(folder) = Path::new(out).parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::write(out, &data).map_err(|e| e.to_string())?;
    println!("{out}: {} 面, {} KB（光 {} KB、見える面 {} KB）", scene.faces.len(), data.len() / 1024, scene.points.len() * 4 / 1024, scene.vis.bits.len() * 4 / 1024);
    Ok(())
}
