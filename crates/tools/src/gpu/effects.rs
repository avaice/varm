// マップと人物の上に重ねる物。描く範囲と値だけを並べて送り、1 画素ずつの計算は effects.wgsl がする
use super::{pipes::*, *};
use varm::{puff::{self, Core, Stack}, sprite::LAYERS};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Blot,
    Mote,
    Trail,
    Flash,
    Cloud, // 爆発の煙と炎、煙玉の煙。strokes の代わりに、clouds を描く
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

// effects.wgsl の Cloud と Daub
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Cloud {
    rect: [f32; 4],
    fold: [f32; 4],
    core: [f32; 4],
    deep: [f32; 4],
    base: [f32; 4],
    across: [f32; 4],
    down: [f32; 4],
    low: [f32; 4],
    high: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Daub {
    place: [f32; 4],
    turn: [f32; 4],
    base: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    gain: [f32; 4],
    loss: [f32; 4],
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
    clouds: Vec<Cloud>,
    daubs: Vec<Daub>,
    spans: Vec<Range<u32>>, // clouds ごとの、daubs の範囲
    runs: Vec<(Kind, Range<u32>)>, // 続けて描ける strokes か clouds の範囲
    grips: Vec<(usize, Grip)>, // どの絵かと、置き方
    guns: HashMap<usize, Gun>,
    table: Table,
    cloud: Table,
    daub: Table,
    lower: Table, // glints
    grip: Table,
    label: Vec<u32>,
}

impl Effects {
    pub fn new(ctx: &Context) -> Effects {
        Effects {
            glints: Vec::new(),
            strokes: Vec::new(),
            clouds: Vec::new(),
            daubs: Vec::new(),
            spans: Vec::new(),
            runs: Vec::new(),
            grips: Vec::new(),
            guns: HashMap::new(),
            table: Table::new(ctx, w::BufferUsages::STORAGE, 1 << 16),
            cloud: Table::new(ctx, w::BufferUsages::STORAGE, 1 << 12),
            daub: Table::new(ctx, w::BufferUsages::STORAGE, 1 << 16),
            lower: Table::new(ctx, w::BufferUsages::STORAGE, 1 << 12),
            grip: Table::new(ctx, w::BufferUsages::STORAGE, size_of::<Grip>() * GRIPS),
            label: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        (self.glints.clear(), self.strokes.clear(), self.runs.clear(), self.grips.clear());
        (self.clouds.clear(), self.daubs.clear(), self.spans.clear());
    }

    pub fn push(&mut self, kind: Kind, stroke: Stroke) {
        self.strokes.push(stroke);
        self.run(kind, self.strokes.len() as u32);
    }

    // ひと続きの煙と炎を重ねる。eye は目の高さ
    pub fn heap(&mut self, targets: &Targets, stack: &Stack, core: Option<&Core>, eye: f32) {
        let (wide, tall) = (targets.drawn.0 as f32, targets.drawn.1 as f32);
        let rect = [stack.left.max(0.0), stack.top.max(0.0), stack.right.min(wide), stack.bottom.min(tall)];
        if rect[0] >= rect[2] || rect[1] >= rect[3] {
            return;
        }
        let scale = targets.fold * stack.scale(wide, targets.fold).min(4) as f32;
        let (first, cloud) = (self.daubs.len() as u32, self.clouds.len() as f32);
        // 芯を、濃さ share で重ねる
        let fill = |share: f32, front: bool| Daub {
            place: [(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5, (rect[2] - rect[0]).max(rect[3] - rect[1]) * 0.5 + scale * 2.0, share],
            turn: [0.0, 0.0, -1.0, 0.0],
            right: [0.0, 0.0, 0.0, front as u8 as f32],
            up: [0.0, 0.0, 0.0, cloud],
            ..Daub::zeroed()
        };
        self.daubs.extend((stack.veil > 0.0).then(|| fill(stack.veil, true)));
        for (i, seen) in stack.list.iter().enumerate() {
            self.daubs.extend((core.is_some() && i == stack.middle).then(|| fill(1.0, false)));
            let (puff, (s, c)) = (seen.puff, seen.puff.turn.sin_cos());
            let (level, step) = puff::level(seen.size / scale);
            let [gain, loss] = puff::flame(puff.heat);
            self.daubs.push(Daub {
                place: [seen.x, seen.y, seen.size, seen.cover],
                turn: [c * step / scale, s * step / scale, (puff.kind % puff::KINDS) as f32, level as f32],
                base: rgba(puff.base, seen.near),
                right: rgba(puff.right * c - puff.up * s, (i < stack.middle) as u8 as f32),
                up: rgba(puff.right * s + puff.up * c, cloud),
                gain: rgba(gain, 0.0),
                loss: rgba(loss, 0.0),
            });
        }
        self.daubs.extend((core.is_some() && stack.middle == stack.list.len()).then(|| fill(1.0, false)));
        self.spans.push(first..self.daubs.len() as u32);
        let wash = &stack.wash;
        self.clouds.push(Cloud {
            rect,
            fold: [scale, 1.0 / (scale * targets.heaped.0 as f32), 1.0 / (scale * targets.heaped.1 as f32), core.map_or(1.0, |core| core.cover)],
            core: core.map_or([0.0; 4], |core| rgba(core.at, core.radius)),
            deep: [stack.deep, core.map_or(0.0, |core| (eye - core.floor).max(0.0)), self.clouds.is_empty() as u32 as f32, 0.0],
            base: rgba(wash.base, 0.0),
            across: rgba(wash.across, 0.0),
            down: rgba(wash.down, 0.0),
            low: rgba(wash.low, 0.0),
            high: rgba(wash.high, 0.0),
        });
        self.run(Kind::Cloud, self.clouds.len() as u32);
    }

    // 種類が kind で、番号が end - 1 のものを、描く順に並べる
    fn run(&mut self, kind: Kind, end: u32) {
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
            w::BindingResource::TextureView(&ctx.flare),
            w::BindingResource::TextureView(&ctx.lumps),
            self.daub.buffer.as_entire_binding(),
            self.cloud.buffer.as_entire_binding(),
            w::BindingResource::TextureView(&targets.many[0]),
            w::BindingResource::TextureView(&targets.many[1]),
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

    // 画素の中の点ごとに、物の手前か奥かを調べる物があるか
    pub fn fine(&self) -> bool {
        self.runs.iter().any(|(kind, _)| *kind != Kind::Mote)
    }

    pub fn draw(&mut self, ctx: &Context, encoder: &mut w::CommandEncoder, targets: &Targets) {
        self.table.write(ctx, &self.strokes);
        (self.cloud.write(ctx, &self.clouds), self.daub.write(ctx, &self.daubs));
        self.grip.write(ctx, &self.grips.iter().map(|(_, grip)| *grip).collect::<Vec<_>>());
        let group = self.group(ctx, targets, 0);
        // 足す光はなく、霞は全部に掛かる所から始める
        let glow = w::LoadOp::Clear(w::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
        let main = |encoder: &mut w::CommandEncoder, glow, veil| {
            let mut pass = pass(encoder, &[(&targets.scene, None, w::LoadOp::Load), (&targets.glow, None, glow), (&targets.veil, None, veil)], None, false).forget_lifetime();
            pass.set_bind_group(0, &group, &[]);
            pass
        };
        // 煙は、先に別の絵に重ねておく。絵の数より多ければ、画面を描くのを途中で止めて、続きを重ねる
        let heap = |encoder: &mut w::CommandEncoder, from: usize| (from..self.clouds.len().min(from + HEAPS)).for_each(|i| self.pile(ctx, encoder, targets, &group, i));
        heap(encoder, 0);
        let mut pass = main(encoder, glow, CLEAR);
        for (kind, range) in &self.runs {
            if *kind != Kind::Cloud {
                pass.set_pipeline(&ctx.strokes[*kind as usize]);
                pass.draw(0..4, range.clone());
                continue;
            }
            for i in range.clone() {
                let own = i as usize % HEAPS;
                if i > 0 && own == 0 {
                    drop(pass);
                    heap(encoder, i as usize);
                    pass = main(encoder, w::LoadOp::Load, w::LoadOp::Load);
                }
                pass.set_pipeline(&ctx.billow);
                pass.set_bind_group(1, &targets.heaps[own].1, &[]);
                pass.draw(0..4, i..i + 1);
            }
        }
        for (i, (key, _)) in self.grips.iter().enumerate() {
            pass.set_pipeline(&ctx.hand);
            pass.set_bind_group(1, &self.guns[key].group, &[]);
            pass.draw(0..4, i as u32..i as u32 + 1);
        }
    }
}

impl Effects {
    // i 番目の煙の塊を、画面に重ねる前に、別の絵に重ねておく
    fn pile(&self, ctx: &Context, encoder: &mut w::CommandEncoder, targets: &Targets, group: &w::BindGroup, i: usize) {
        let Cloud { rect, fold: [scale, ..], .. } = self.clouds[i];
        let [left, top] = [rect[0], rect[1]].map(|v| (v / scale) as u32).map(|v| v.saturating_sub(1));
        let (right, bottom) = ((rect[2] / scale) as u32 + 2, (rect[3] / scale) as u32 + 2);
        let (right, bottom) = (right.min(targets.heaped.0 as u32), bottom.min(targets.heaped.1 as u32));
        let [color, near] = &targets.heaps[i % HEAPS].0;
        let mut pass = pass(encoder, &[(color, None, CLEAR), (near, None, CLEAR)], None, false);
        pass.set_scissor_rect(left, top, right - left, bottom - top);
        pass.set_pipeline(&ctx.daub);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..4, self.spans[i].clone());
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
