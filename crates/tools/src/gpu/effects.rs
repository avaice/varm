// マップと人物の上に重ねる物。描く範囲と値だけを並べて送り、1 画素ずつの計算は effects.wgsl がする
use super::{pipes::*, *};
use varm::sprite::LAYERS;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Blot,
    Mote,
    Trail,
    Flash,
    Smoke,
}

// effects.wgsl の Stroke
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Stroke {
    pub rect: [f32; 4],
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub c: [f32; 4],
}

// effects.wgsl の Grip
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Grip {
    pub place: [f32; 4],
    pub label: [f32; 4],
    pub tint: [f32; 4],
    pub weights: [[f32; 4]; LAYERS],
}

// 手に持つ物の絵
struct Gun {
    group: w::BindGroup,
    label: w::Texture, // レコードのラベルの、色に掛ける割合
    turn: Option<u8>,  // label を描いたときの、盤の向き
}

pub(super) struct Effects {
    pub glints: Vec<Stroke>, // 床に映る電球
    strokes: Vec<Stroke>,
    runs: Vec<(Kind, Range<u32>)>, // 続けて描ける strokes の範囲
    grips: Vec<(usize, Grip)>, // どの絵かと、置き方
    guns: HashMap<usize, Gun>,
    table: Table,
    lower: Table, // glints
    grip: Table,
    label: Vec<u32>,
}

impl Effects {
    pub fn new(ctx: &Context) -> Effects {
        Effects {
            glints: Vec::new(),
            strokes: Vec::new(),
            runs: Vec::new(),
            grips: Vec::new(),
            guns: HashMap::new(),
            table: Table::new(ctx, w::BufferUsages::STORAGE, 1 << 16),
            lower: Table::new(ctx, w::BufferUsages::STORAGE, 1 << 12),
            grip: Table::new(ctx, w::BufferUsages::STORAGE, size_of::<Grip>() * GRIPS),
            label: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        (self.glints.clear(), self.strokes.clear(), self.runs.clear(), self.grips.clear());
    }

    pub fn push(&mut self, kind: Kind, stroke: Stroke) {
        self.strokes.push(stroke);
        let end = self.strokes.len() as u32;
        match self.runs.last_mut() {
            Some((last, range)) if *last == kind => range.end = end,
            _ => self.runs.push((kind, end - 1..end)),
        }
    }

    // 手に持つ物を置く。turn は、レコードの向き
    pub fn hold(&mut self, ctx: &Context, gun: &Held, turn: u8, grip: Grip) {
        if self.grips.len() == GRIPS {
            return;
        }
        let key = gun.sprite.cover.as_ptr() as usize;
        let own = self.guns.entry(key).or_insert_with(|| Gun::new(ctx, gun, &self.grip.buffer));
        if gun.sprite.disc.is_some() && own.turn != Some(turn) {
            own.turn = Some(turn);
            gun.label_pixels(turn, &mut self.label);
            ctx.queue.write_texture(
                own.label.as_image_copy(),
                cast_slice(&self.label),
                w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(own.label.width() * 4), rows_per_image: None },
                own.label.size(),
            );
        }
        self.grips.push((key, grip));
    }

    // シェーダーに渡すものの束。side は、画面なら 0、床に映る側なら 1
    fn group(&self, ctx: &Context, targets: &Targets, side: usize) -> w::BindGroup {
        ctx.bind(&ctx.effect, &[
            ctx.views[side].as_entire_binding(),
            w::BindingResource::Sampler(&ctx.soft),
            [&self.table, &self.lower][side].buffer.as_entire_binding(),
            w::BindingResource::TextureView(&targets.near),
            w::BindingResource::Sampler(&ctx.wrap),
            w::BindingResource::TextureView(&ctx.cloud),
            w::BindingResource::TextureView(&ctx.flare),
        ])
    }

    // 床に映る電球を、映る側の絵に描く
    pub fn reflect(&mut self, ctx: &Context, pass: &mut w::RenderPass, targets: &Targets) {
        if !self.glints.is_empty() {
            self.lower.write(ctx, &self.glints);
            pass.set_pipeline(&ctx.glint);
            pass.set_bind_group(0, &self.group(ctx, targets, 1), &[]);
            pass.draw(0..4, 0..self.glints.len() as u32);
        }
    }

    pub fn draw(&mut self, ctx: &Context, encoder: &mut w::CommandEncoder, targets: &Targets) {
        self.table.write(ctx, &self.strokes);
        self.grip.write(ctx, &self.grips.iter().map(|(_, grip)| *grip).collect::<Vec<_>>());
        let group = self.group(ctx, targets, 0);
        // 足す光はなく、霞は全部に掛かる所から始める
        let glow = w::LoadOp::Clear(w::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
        let mut pass = pass(encoder, &[(&targets.scene, None, w::LoadOp::Load), (&targets.glow, None, glow), (&targets.veil, None, CLEAR)], None);
        pass.set_bind_group(0, &group, &[]);
        for (kind, range) in &self.runs {
            pass.set_pipeline(&ctx.strokes[*kind as usize]);
            pass.draw(0..4, range.clone());
        }
        for (i, (key, _)) in self.grips.iter().enumerate() {
            pass.set_pipeline(&ctx.hand);
            pass.set_bind_group(1, &self.guns[key].group, &[]);
            pass.draw(0..4, i as u32..i as u32 + 1);
        }
    }
}

impl Gun {
    fn new(ctx: &Context, gun: &Held, grips: &w::Buffer) -> Gun {
        // 光の来る向きごとの絵を、縮めた段まで送る。色には透け具合を掛けてあるので、そのまま平均できる
        let (width, height) = (gun.sprite.width, gun.sprite.height);
        let mips = width.min(height).ilog2() as usize;
        let data: Vec<u32> = gun.layers().into_iter().flat_map(|mut level| {
            let (mut wide, mut all) = (width, level.clone());
            for _ in 1..mips {
                let (half, tall) = (wide / 2, level.len() / wide / 2);
                level = (0..half * tall).map(|i| {
                    let at = i / half * 2 * wide + i % half * 2;
                    let four = [level[at], level[at + 1], level[at + wide], level[at + wide + 1]];
                    [24, 16, 8, 0].iter().map(|shift| (four.iter().map(|p| p >> shift & 255).sum::<u32>() + 2) / 4 << shift).sum()
                }).collect();
                all.extend_from_slice(&level);
                wide = half;
            }
            all
        }).collect();
        let layers = ctx.picture((width, height), LAYERS, mips, PICTURE, cast_slice(&data));
        let size = gun.sprite.disc.as_ref().map_or((1, 1), |disc| (disc.width, disc.height));
        let label = ctx.picture(size, 1, 1, PICTURE, &vec![255; size.0 * size.1 * 4]);
        let group = ctx.bind(&ctx.grip, &[
            grips.as_entire_binding(),
            w::BindingResource::TextureView(&stacked(&layers)),
            w::BindingResource::TextureView(&label.create_view(&Default::default())),
        ]);
        Gun { group, label, turn: None }
    }
}
