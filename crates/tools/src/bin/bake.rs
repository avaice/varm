// マップの光を焼いて、ゲームが読むファイルにする
//   bake <マップ.json> <出力.bin> [--samples 数]
//   bake <マップ.json> <焼いてあるファイル.bin> --air    空気の明るさだけを焼き直す
use varm::baked::blocks;
use varm::dome;
use varm::scene::{Face, MAX_FACES, Scene, Vis};
use varm_tools::{air, clouds, map, pack::{Baked, Packed, pack}, texture, trace::{Tracer, stage}, twigs, vis};
use std::mem::take;
use std::path::Path;

// 焼く時間のうち、見える面、面の粗い明るさ、面の光が、ここまでに終わる。残りは空気の明るさ。空の絵は、その前に作る
const VIS_PART: f32 = 0.30;
const GLOW_PART: f32 = 0.35;
const LIGHT_PART: f32 = 0.90;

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
        let glows = tracer.glow();
        let mut air = air::bake(&tracer, &glows, samples);
        air.twigs = twigs::bake(&tracer, &glows, samples, &folder)?;
        let data = [varm::air::cut(&old), &air.tail(), &dome::tail(&scene.dome)].concat();
        println!("{out}: 空気 {:?} 升（{:.2} m）、枝先 {}、{} KB", air.levels[0].0, air.cell, air.twigs.list.len(), air.tail().len() / 1024);
        return std::fs::write(out, data).map_err(|e| e.to_string());
    }
    let sky = clouds::picture(&clouds::weather(&level, Path::new(input)), samples < 24);
    let (attack, defend, sites, links) = (take(&mut level.attack), take(&mut level.defend), take(&mut level.sites), take(&mut level.links));
    let tracer = Tracer::new(&level, coats);

    // 先に、目の届く所を調べる。届かない所の光は、焼かずに粗く済ませる
    stage(0.0, VIS_PART);
    let open = tracer.open();
    let parts = || level.parts.iter().zip(&open).filter(|(_, open)| **open).map(|(part, _)| part);
    let faces: Vec<Face> = parts().map(|part| part.face.clone()).collect();
    if faces.len() > MAX_FACES {
        return Err(format!("面が多すぎます（{}。{MAX_FACES} まで）", faces.len()));
    }
    let solids = level.solids[..level.solids.len() - level.loose].to_vec();
    let mut scene = Scene { sun: level.sun, sky: level.sky, attack, defend, sites, links, textures, faces, solids, blocks: vec![], points: vec![], vis: Vis::default(), index: Default::default(), sunlit: Default::default(), minimap: None, dome: vec![], air: Default::default() };
    let (vis, near) = vis::bake(&scene, &parts().map(|part| part.solid).collect::<Vec<_>>());
    scene.vis = vis;
    let mut near = near.into_iter();
    let shown: Vec<Vec<bool>> = level.parts.iter().zip(&open).map(|(part, open)| { let (wide, tall) = blocks(&part.face); near.by_ref().take(if *open { wide * tall } else { 0 }).collect() }).collect();

    stage(VIS_PART, GLOW_PART);
    let glows = tracer.glow();
    stage(GLOW_PART, LIGHT_PART);
    let grids = tracer.bake(&glows, samples, &shown);
    let worn = tracer.wear(&grids, &shown);
    let lights = grids.into_iter().zip(worn).zip(&shown).filter_map(|((grid, worn), shown)| Some((grid?, worn, shown)));
    let lights: Vec<Baked> = scene.faces.iter().zip(lights).map(|(face, (light, stained, shown))| Baked { face, light, stained, shown }).collect();
    let Packed { firsts, blocks, points, loose } = pack(&lights);
    drop(lights);
    scene.faces.iter_mut().zip(firsts).for_each(|(face, first)| face.light = first);
    (scene.blocks, scene.points) = (blocks, points);
    stage(LIGHT_PART, 1.0);
    let mut air = air::bake(&tracer, &glows, samples);
    air.twigs = twigs::bake(&tracer, &glows, samples, &folder)?;
    let twigs = air.twigs.list.len();
    scene.air = air.into();
    eprintln!();
    let data = [scene.write(texture::pack), scene.air.tail(), dome::tail(&sky)].concat();
    if let Some(folder) = Path::new(out).parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::write(out, &data).map_err(|e| e.to_string())?;
    let (all, seen) = (shown.iter().map(Vec::len).sum::<usize>(), shown.iter().flatten().filter(|shown| **shown).count());
    println!("{out}: {} 面, {} KB（光 {} KB、許した違い {loose:.1} 倍、見える面 {} KB、枝先 {twigs}、目の届く所 {} %）", scene.faces.len(), data.len() / 1024, scene.points.len() * 4 / 1024, scene.vis.bits.len() * 4 / 1024, seen * 100 / all.max(1));
    Ok(())
}
