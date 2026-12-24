// マップ。面の形、焼いた光、模様、空は 1 度だけ GPU に送り、弾痕と霞だけを後から書き換える
use super::{pipes::*, twigs::Leaves, *};
use varm::{
    air::{Mist, SLICES, COLUMNS},
    baked::{self, BLOCK},
    dome::{self, Dome},
    glow::Glow,
    light::{MAX, pack},
    overlay::{Scout, Skins},
    scene::{Face, Texture},
    simd::Cpu,
    surface::{GRAIN, texels},
};

const WIDE: usize = 4096; // 焼いた光を詰める絵の幅
const MARKS: usize = 256; // 弾痕の数

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Corner {
    at: [f32; 3],
    st: [f32; 2],
    face: u32,
}

// map.wgsl の Slab
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Slab {
    plane: [f32; 4],
    uv: [f32; 4],
    emit: [f32; 4],
    skin: [f32; 4],
    glow: [f32; 4],
    light: [u32; 4],
}

pub(super) struct Map {
    pub key: usize, // どのマップか
    pub scout: Scout,
    pub leaves: Option<Leaves>,
    corners: w::Buffer,
    indices: w::Buffer,
    draws: Vec<Range<u32>>, // 模様ごとの、indices の範囲
    pictures: Vec<w::BindGroup>,
    groups: [w::BindGroup; 2], // tiled の順
    marks: Vec<(usize, Mark)>,
    marked: w::Buffer,
    spots: w::Buffer,
    mist: Mist,
}

impl Map {
    pub fn new(ctx: &Context, scene: &Scene) -> Map {
        let scout = Scout::new(scene);
        let skins = Skins::new(scene);
        let (lights, blocks) = lights(ctx, scene);
        let slabs: Vec<Slab> = scene.faces.iter().zip(scout.floors()).map(|(face, floor)| {
            let texture = &scene.textures[face.texture];
            let ((grain, mean), gloss) = (skins.looks[face.texture], texture.skin.mirror());
            let columns = baked::cells(face.width).div_ceil(BLOCK);
            // 自分で光る材質の、一番細かい段の 1 m に並ぶ升の数（2 を底とする対数）と、使う段と、読んでよい範囲
            let (emit, glow) = texture.glow.as_ref().filter(|_| !lamp(face)).map_or((rgba(root(face.emit), lamp(face) as u8 as f32), [0.0; 4]), |glow| {
                let (level, half) = glow.level(&face.uv, 1.0 / baked::CELLS as f32);
                let (wide, tall, _) = glow.levels[0];
                let many = wide as f32 * face.uv[1].abs() * tall as f32 * face.uv[3].abs();
                let ends = |axis: usize, length: f32| {
                    let [a, b] = [0.0, length].map(|at| face.uv[axis * 2] + Glow::inside(at, half[axis], length) * face.uv[axis * 2 + 1]);
                    (a.min(b), a.max(b))
                };
                let ((left, right), (top, bottom)) = (ends(0, face.width), ends(1, face.height));
                ([many.max(1e-9).log2() * 0.5, level as f32, 0.0, -1.0], [left, top, right, bottom])
            });
            Slab {
                plane: rgba(face.normal, face.distance),
                uv: face.uv,
                emit,
                glow,
                skin: [
                    4.0 * texture.bump.max(0.01) / texels(&face.uv, (texture.wide, texture.tall)),
                    gloss * (1.0 - mean / 160.0),
                    gloss * 255.0 / 160.0,
                    if skins.grains[grain].is_empty() { -1.0 } else { grain as f32 },
                ],
                light: [face.light as u32, columns as u32, (baked::cells(face.width) | baked::cells(face.height) << 16) as u32, *floor as u32],
            }
        }).collect();

        // 同じ模様の面を続けて描く
        let mut order: Vec<usize> = (0..scene.faces.len()).collect();
        order.sort_by_key(|i| scene.faces[*i].texture);
        let ranks = ranks(&scene.faces);
        let (mut corners, mut indices, mut draws): (Vec<Corner>, Vec<u32>, _) = (Vec::new(), Vec::new(), vec![0..0; scene.textures.len()]);
        for i in order {
            let face = &scene.faces[i];
            let (first, start) = (corners.len() as u32, indices.len() as u32);
            corners.extend(face.points.iter().map(|p| {
                let (d, at) = (*p - face.origin, *p - face.normal * (ranks[i] as f32 * 1e-3));
                Corner { at: [at.x, at.y, at.z], st: [d.dot(face.s), d.dot(face.t)], face: i as u32 }
            }));
            indices.extend((2..face.points.len() as u32).flat_map(|k| [first, first + k - 1, first + k]));
            let draw = &mut draws[face.texture];
            *draw = if draw.end == 0 { start } else { draw.start }..indices.len() as u32;
        }

        let table = w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST;
        let (marked, spots) = (ctx.buffer(table, &vec![0; scene.faces.len().max(1) * 4]), ctx.buffer(table, &[0; MARKS * 16]));
        let [slabs, blocks] = [cast_slice(&slabs), cast_slice(&blocks)].map(|data| ctx.buffer(w::BufferUsages::STORAGE, data));
        let (lights, grains, sky) = (stacked(&lights), stacked(&grains(ctx, &skins)), sky(ctx, scene));
        let groups = ctx.tiled.each_ref().map(|tiled| ctx.bind(&ctx.ground, &[
            slabs.as_entire_binding(),
            blocks.as_entire_binding(),
            marked.as_entire_binding(),
            spots.as_entire_binding(),
            w::BindingResource::TextureView(&lights),
            w::BindingResource::TextureView(&grains),
            w::BindingResource::TextureView(&sky),
            w::BindingResource::Sampler(tiled),
            w::BindingResource::Sampler(&ctx.wrap),
        ]));
        Map {
            key: scene.faces.as_ptr() as usize,
            scout,
            leaves: Leaves::new(ctx, &scene.air.twigs),
            corners: ctx.buffer(w::BufferUsages::VERTEX, cast_slice(&corners)),
            indices: ctx.buffer(w::BufferUsages::INDEX, cast_slice(&indices)),
            draws,
            pictures: scene.textures.iter().map(|texture| picture(ctx, texture)).collect(),
            groups,
            marks: Vec::new(),
            marked,
            spots,
            mist: Mist::default(),
        }
    }

    // 弾痕を足す。古いものから消える
    pub fn mark(&mut self, ctx: &Context, face: usize, mark: Mark) {
        if self.marks.len() == MARKS {
            self.marks.remove(0);
        }
        self.marks.push((face, mark));
        // 面の順に並べ、面ごとの始まりと数を引けるようにする
        let mut order: Vec<&(usize, Mark)> = self.marks.iter().collect();
        order.sort_by_key(|(face, _)| *face);
        let mut marked = vec![0u32; self.marked.size() as usize / 4];
        for (i, (face, _)) in order.iter().enumerate() {
            let entry = &mut marked[*face];
            *entry = if *entry == 0 { (i as u32) << 16 } else { *entry } + 1;
        }
        let spots: Vec<[f32; 4]> = order.iter().map(|(_, mark)| [mark.s, mark.t, mark.size, mark.turn]).collect();
        ctx.queue.write_buffer(&self.marked, 0, cast_slice(&marked));
        ctx.queue.write_buffer(&self.spots, 0, cast_slice(&spots));
    }

    // 目から見た霞を求めて送る。half は、右端と上端の傾き。share は、霞の濃さに掛ける割合。霞のないマップなら false
    pub fn fog(&mut self, ctx: &Context, scene: &Scene, camera: &Camera, half: (f32, f32), share: f32) -> bool {
        if scene.air.clear() {
            return false;
        }
        self.mist.gather(&scene.air, camera, half, scene.sun, share, &[SLICES as u8; COLUMNS.0 * COLUMNS.1], Cpu::detect());
        // 点ごとに奥へ並ぶ値を、奥行きごとの絵に並べ替える。CPU の側では、青、緑、赤の順
        let nodes = &self.mist.nodes[..];
        let count = COLUMNS.0 * COLUMNS.1;
        let data: Vec<u16> = (0..count * (SLICES + 1)).flat_map(|i| {
            let node = &nodes[(i % count * (SLICES + 1) + i / count) * 4..][..4];
            [2, 1, 0, 3].map(|k| half_float(f32::from_bits(node[k])))
        }).collect();
        ctx.queue.write_texture(
            ctx.air.as_image_copy(),
            cast_slice(&data),
            w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(COLUMNS.0 as u32 * 8), rows_per_image: Some(COLUMNS.1 as u32) },
            ctx.air.size(),
        );
        true
    }

    // pipelines を順に使って描く。filter なら、模様をなめらかに塗る
    pub fn draw(&self, pass: &mut w::RenderPass, filter: bool, pipelines: &[&w::RenderPipeline]) {
        pass.set_bind_group(1, &self.groups[filter as usize], &[]);
        pass.set_vertex_buffer(0, self.corners.slice(..));
        pass.set_index_buffer(self.indices.slice(..), w::IndexFormat::Uint32);
        for pipeline in pipelines {
            pass.set_pipeline(pipeline);
            for (draw, picture) in self.draws.iter().zip(&self.pictures).filter(|(draw, _)| !draw.is_empty()) {
                pass.set_bind_group(2, picture, &[]);
                pass.draw_indexed(draw.clone(), 0, 0..1);
            }
        }
    }
}

// 同じ平面に重なる面は、CPU の描画と同じく、番号の小さい方を残す。残さない方を奥へ下げる段の数（1 段が 1mm）
fn ranks(faces: &[Face]) -> Vec<u32> {
    let mut order: Vec<usize> = (0..faces.len()).collect();
    order.sort_by(|a, b| faces[*a].distance.total_cmp(&faces[*b].distance));
    let mut pairs = Vec::new();
    for (i, &a) in order.iter().enumerate() {
        let face = &faces[a];
        for &b in order[i + 1..].iter().take_while(|b| faces[**b].distance - face.distance < 5e-4) {
            let over = |axis: Vec3, size: f32| {
                let ends = faces[b].points.iter().map(|p| (*p - face.origin).dot(axis));
                ends.clone().fold(f32::MAX, f32::min) < size - 1e-3 && ends.fold(f32::MIN, f32::max) > 1e-3
            };
            if face.normal.dot(faces[b].normal) > 0.99999 && over(face.s, face.width) && over(face.t, face.height) {
                pairs.push((a.max(b), a.min(b)));
            }
        }
    }
    pairs.sort_unstable();
    let mut ranks = vec![0; faces.len()];
    pairs.into_iter().for_each(|(under, over)| ranks[under] = ranks[under].max(ranks[over] + 1));
    ranks
}

fn lamp(face: &Face) -> bool {
    face.emit != Vec3::default()
}

// 焼いた光の点のまとまり（2m 四方）を、3 方向ごとの絵に詰める。戻り値の 2 つめは、まとまりごとの、絵の上の位置と粗さ
fn lights(ctx: &Context, scene: &Scene) -> (w::Texture, Vec<u32>) {
    // まとまりごとの、横と縦の点の数
    let mut sizes = vec![(0, 0); scene.blocks.len().max(1)];
    for face in scene.faces.iter().filter(|face| !lamp(face)) {
        let (wide, tall) = (baked::cells(face.width), baked::cells(face.height));
        let columns = wide.div_ceil(BLOCK);
        for i in 0..columns * tall.div_ceil(BLOCK) {
            let shift = scene.blocks[face.light + i] & 7;
            sizes[face.light + i] = (baked::points(wide, i % columns, shift), baked::points(tall, i / columns, shift));
        }
    }
    // 高さの揃ったものから順に、横へ並べる
    let mut order: Vec<usize> = (0..scene.blocks.len()).filter(|i| sizes[*i].0 > 0).collect();
    order.sort_by_key(|i| std::cmp::Reverse(sizes[*i].1));
    let (mut left, mut top, mut bottom) = (0, 0, 1);
    let places: Vec<(usize, usize, usize)> = order.into_iter().map(|i| {
        if left + sizes[i].0 > WIDE {
            (left, top) = (0, bottom);
        }
        let place = (i, left, top);
        (left, bottom) = (left + sizes[i].0, bottom.max(top + sizes[i].1));
        place
    }).collect();
    let (mut words, mut data) = (vec![0u32; sizes.len()], vec![0u32; WIDE * bottom * 3]);
    for (i, left, top) in places {
        let block = scene.blocks[i];
        words[i] = (left | top << 12) as u32 | (block & 7) << 26;
        for (k, point) in scene.points[(block >> 3) as usize * 3..].chunks_exact(3).take(sizes[i].0 * sizes[i].1).enumerate() {
            let at = (top + k / sizes[i].0) * WIDE + left + k % sizes[i].0;
            for (way, color) in point.iter().enumerate() {
                // 赤と青の並びだけが違う
                data[way * WIDE * bottom + at] = color >> 18 & 511 | color & 0xF803_FE00 | (color & 511) << 18;
            }
        }
    }
    (ctx.picture((WIDE, bottom), 3, 1, w::TextureFormat::Rgb9e5Ufloat, cast_slice(&data)), words)
}

// 細かい凹凸。CPU の側にある段より粗い所では、平らにする
fn grains(ctx: &Context, skins: &Skins) -> w::Texture {
    let count = skins.grains.iter().map(Vec::len).max().unwrap_or(0) + 1;
    let data: Vec<u16> = skins.grains.iter().flat_map(|levels| (0..count).flat_map(move |level| {
        let points = GRAIN >> level;
        (0..points * points).flat_map(move |i| {
            let [s, t, tint] = levels.get(level).map_or([0.0; 3], |level| level[i]);
            [s, t, tint, 0.0].map(half_float)
        })
    })).collect();
    ctx.picture((GRAIN, GRAIN), skins.grains.len(), count, LIGHT, cast_slice(&data))
}

// 模様と、自分で光る強さを、縮めた段まで送る。模様の上の 8 ビットは高さ
fn picture(ctx: &Context, texture: &Texture) -> w::BindGroup {
    let (size, mut data) = texture.finest();
    let mut mips = 1;
    if size.0 > texture.wide {
        data.extend_from_slice(&texture.texels);
        mips += 1;
    }
    let mut small = texture.half();
    while let Some(level) = small {
        data.extend_from_slice(&level.texels);
        mips += 1;
        small = level.half();
    }
    let image = ctx.picture(size, 1, mips, PICTURE, cast_slice(&data));
    let glow = texture.glow.as_ref().map_or(ctx.picture((1, 1), 1, 1, w::TextureFormat::R16Float, &[0; 2]), |glow| {
        let data: Vec<u16> = glow.levels.iter().flat_map(|(_, _, power)| power.iter().map(|v| half_float(*v))).collect();
        ctx.picture((glow.levels[0].0, glow.levels[0].1), 1, glow.levels.len(), w::TextureFormat::R16Float, cast_slice(&data))
    });
    let [image, glow] = [image, glow].map(|picture| picture.create_view(&Default::default()));
    ctx.bind(&ctx.coat, &[w::BindingResource::TextureView(&image), w::BindingResource::TextureView(&glow)])
}

// 空を、立方体の 6 面の絵にする
fn sky(ctx: &Context, scene: &Scene) -> w::TextureView {
    let dome = Dome::open(&scene.dome, 1);
    let side = if dome.is_some() { dome::SIDE } else { 128 };
    // 面ごとの、外と、右と、下の向き
    let down = v3(0.0, -1.0, 0.0);
    let (x, y, z) = (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0));
    let faces = [[x, -z, down], [-x, z, down], [y, x, z], [down, x, -z], [z, x, down], [-z, -x, down]];
    let data: Vec<u32> = faces.iter().flat_map(|[out, right, down]| {
        let dome = &dome;
        (0..side * side).map(move |i| {
            let at = |v: usize| (v as f32 + 0.5) * 2.0 / side as f32 - 1.0;
            let dir = *out + *right * at(i % side) + *down * at(i / side);
            match dome {
                Some(dome) => {
                    let (face, x, y) = dome::place(dir);
                    dome.texel(face, 0, x as i32, y as i32)
                }
                None => pack(scene.sky.color(dir.unit(), scene.sun)),
            }
        })
    }).collect();
    ctx.picture((side, side), 6, 1, PICTURE, cast_slice(&data)).create_view(&w::TextureViewDescriptor { dimension: Some(w::TextureViewDimension::Cube), ..Default::default() })
}

// 絵 1 枚の束。人物の模様に使う
pub(super) fn skin(ctx: &Context, picture: &w::Texture) -> w::BindGroup {
    ctx.bind(&ctx.skin, &[w::BindingResource::TextureView(&picture.create_view(&Default::default()))])
}

// 光の強さを、色の値にする
pub(super) fn root(color: Vec3) -> Vec3 {
    let root = |v: f32| (v.max(0.0) / MAX).cbrt();
    v3(root(color.x), root(color.y), root(color.z))
}
