// 動く物の形。頂点は形ごとに 1 度だけ GPU に送り、描くときは、関節の位置と光だけを送る。
// 形を変えながら描くもの（髪や裾）だけは、頂点の位置も毎回送る
use super::{map::skin, pipes::*, *};
use std::sync::{Arc, mpsc};
use varm::{
    cast::{ACCENT, ROSE, SHINE, SKIN},
    model::{self, Atlas, Moved, Shape},
    simd::Cpu,
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Look {
    normal: [f32; 3],
    uv: [u16; 2],
    look: [u8; 4], // 材質の番号と、濃さ
}

// figure.wgsl の Draw
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Record {
    base: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    soft: [f32; 4],
    hard: [f32; 4],
    sun: [f32; 4],
}

struct Form {
    at: Vec<Moved>, // 頂点の位置。形を変えるときに使う
    count: usize,
    places: w::Buffer,
    looks: w::Buffer,
    indices: w::Buffer,
    atlas: usize,
}

enum Picture {
    Reading(mpsc::Receiver<Option<Atlas>>),
    Ready(w::BindGroup),
}

struct Call {
    form: Key,
    flip: bool, // 裏返しに写るか
    record: u32,
    moved: Option<u64>, // 変えた位置の、moved の中の始まり
}

type Key = (usize, usize);

pub(super) struct People {
    forms: HashMap<Key, Form>,
    pictures: HashMap<usize, Picture>, // 模様の番地ごと。0 は、模様のない形に貼る白
    records: Vec<Record>,
    paints: Vec<[f32; 4]>, // 材質ごとの色とつや。形によって違う分だけ並べる
    bent: Vec<Moved>, // 形を変えている途中の頂点
    moved: Vec<[f32; 3]>,
    calls: [Vec<Call>; 2], // 画面と、床に映る側
    tables: [Table; 3], // records, paints, moved を送る先
}

impl People {
    pub fn new(ctx: &Context) -> People {
        let white = Picture::Ready(skin(ctx, &ctx.picture((1, 1), 1, 1, PICTURE, &[255; 4])));
        let table = |usage| Table::new(ctx, usage, 1 << 14);
        People {
            forms: HashMap::new(),
            pictures: HashMap::from([(0, white)]),
            records: Vec::new(),
            paints: Vec::new(),
            bent: Vec::new(),
            moved: Vec::new(),
            calls: Default::default(),
            tables: [table(w::BufferUsages::STORAGE), table(w::BufferUsages::STORAGE), table(w::BufferUsages::VERTEX)],
        }
    }

    // 次の 1 枚を始める
    pub fn clear(&mut self) {
        (self.records.clear(), self.paints.clear(), self.moved.clear());
        self.calls.iter_mut().for_each(Vec::clear);
    }

    // 形に貼る絵が使えるか。使うときに読む大きな絵なら、裏で読み始める
    pub fn ready(&mut self, ctx: &Context, atlas: &Arc<Atlas>) -> bool {
        let picture = self.pictures.entry(Arc::as_ptr(atlas) as usize).or_insert_with(|| {
            if !atlas.levels.is_empty() {
                return Picture::Ready(paint(ctx, atlas));
            }
            let (atlas, (send, receive)) = (atlas.clone(), mpsc::channel());
            std::thread::spawn(move || send.send(Atlas::read(atlas.encoded.clone())));
            Picture::Reading(receive)
        });
        if let Picture::Reading(receive) = picture {
            let Ok(Some(atlas)) = receive.try_recv() else { return false };
            *picture = Picture::Ready(paint(ctx, &atlas));
        }
        true
    }

    // 大きな絵を読んでいる途中か
    pub fn waiting(&self) -> bool {
        self.pictures.values().any(|picture| matches!(picture, Picture::Reading(_)))
    }

    pub fn add(&mut self, ctx: &Context, side: usize, flipped: bool, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow, shape: Option<&dyn Shape>) {
        if mesh.atlas.as_ref().is_some_and(|atlas| !self.ready(ctx, atlas)) {
            return;
        }
        let form = (mesh.faces.as_ptr() as usize, mesh.count());
        let own = self.forms.entry(form).or_insert_with(|| Form::new(ctx, mesh));
        let moved = shape.map(|shape| {
            let start = self.moved.len() * size_of::<[f32; 3]>();
            self.bent.clone_from(&own.at);
            shape.bend(&mut self.bent, Cpu::detect());
            self.moved.extend(self.bent.iter().flat_map(|Moved([x, y, z])| (0..4).map(|i| [x[i], y[i], z[i]])).take(own.count));
            start as u64
        });
        // 模様のある形では、色は模様が持つ。人物の色を付ける所だけは、模様に掛ける
        let color = |stuff: usize| if mesh.atlas.is_some() && stuff != ACCENT as usize { v3(1.0, 1.0, 1.0) } else { colors[stuff] };
        let paints: [_; SHINE.len()] = std::array::from_fn(|stuff| rgba(color(stuff), SHINE[stuff]));
        let first = self.paints.chunks_exact(SHINE.len()).position(|used| used == paints).unwrap_or_else(|| {
            self.paints.extend(paints);
            self.paints.len() / SHINE.len() - 1
        });
        self.calls[side].push(Call { form, flip: bone.mirror != flipped, record: self.records.len() as u32, moved });
        self.records.push(Record {
            base: rgba(bone.at, (first * SHINE.len()) as f32),
            right: rgba(if bone.mirror { -bone.right } else { bone.right }, 0.0),
            up: rgba(bone.up, 0.0),
            forward: rgba(bone.forward, 0.0),
            soft: rgba(glow.soft, 0.0),
            hard: rgba(glow.hard, 0.0),
            sun: rgba(glow.dir, 0.0),
        });
    }

    // 溜めたものを送り、描くときに使う束を返す
    pub fn upload(&mut self, ctx: &Context) -> w::BindGroup {
        let [records, paints, moved] = &mut self.tables;
        (records.write(ctx, &self.records), paints.write(ctx, &self.paints), moved.write(ctx, &self.moved));
        ctx.bind(&ctx.figure, &[records.buffer.as_entire_binding(), paints.buffer.as_entire_binding()])
    }

    pub fn draw(&self, ctx: &Context, pass: &mut w::RenderPass, group: &w::BindGroup, side: usize) {
        if self.calls[side].is_empty() {
            return;
        }
        pass.set_bind_group(1, group, &[]);
        for call in &self.calls[side] {
            let form = &self.forms[&call.form];
            let Picture::Ready(picture) = &self.pictures[&form.atlas] else { continue };
            pass.set_pipeline(&ctx.people[side][call.flip as usize]);
            pass.set_bind_group(2, picture, &[]);
            pass.set_vertex_buffer(0, match call.moved {
                Some(start) => self.tables[2].buffer.slice(start..),
                None => form.places.slice(..),
            });
            pass.set_vertex_buffer(1, form.looks.slice(..));
            pass.set_index_buffer(form.indices.slice(..), w::IndexFormat::Uint32);
            pass.draw_indexed(0..form.indices.size() as u32 / 4, 0, call.record..call.record + 1);
        }
    }
}

impl Form {
    fn new(ctx: &Context, mesh: &Mesh) -> Form {
        let mut corners: Vec<model::Corner> = (0..mesh.count()).map(|i| mesh.corner(i)).collect();
        let mut indices = Vec::with_capacity(mesh.faces.len() * 3);
        for face in &mesh.faces {
            let [a, b, c] = face.map(|i| corners[i as usize]);
            let stuff = [a.stuff, b.stuff, c.stuff];
            let soft = mesh.atlas.is_some() || stuff.iter().all(|s| *s == stuff[0]) || stuff.iter().all(|s| [SKIN, ROSE].contains(s));
            if soft {
                indices.extend(face.map(u32::from));
                continue;
            }
            // 材質の違う頂点が混ざる三角形は、色を混ぜずに 1 つの頂点の色で塗り、境目をくっきりさせる。頬だけは肌の色へなだらかにぼかす
            let one = if b.stuff == c.stuff { b } else { a };
            for at in [a.at, b.at, c.at] {
                indices.push(corners.len() as u32);
                corners.push(model::Corner { at, ..one });
            }
        }
        let places: Vec<[f32; 3]> = corners.iter().map(|c| [c.at.x, c.at.y, c.at.z]).collect();
        let looks: Vec<Look> = corners.iter().map(|c| Look { normal: [c.normal.x, c.normal.y, c.normal.z], uv: c.uv, look: [c.stuff, (c.shade * 255.0).round() as u8, 0, 0] }).collect();
        Form {
            at: places.chunks(4).map(|four| Moved(std::array::from_fn(|k| std::array::from_fn(|i| four.get(i).map_or(0.0, |at| at[k]))))).collect(),
            count: places.len(),
            places: ctx.buffer(w::BufferUsages::VERTEX, cast_slice(&places)),
            looks: ctx.buffer(w::BufferUsages::VERTEX, cast_slice(&looks)),
            indices: ctx.buffer(w::BufferUsages::INDEX, cast_slice(&indices)),
            atlas: mesh.atlas.as_ref().map_or(0, |atlas| Arc::as_ptr(atlas) as usize),
        }
    }
}

fn paint(ctx: &Context, atlas: &Atlas) -> w::BindGroup {
    skin(ctx, &ctx.picture((atlas.width, atlas.height), 1, atlas.levels.len(), PICTURE, cast_slice(&atlas.levels.concat())))
}
