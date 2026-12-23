// 木や生け垣の枝先。見えるものの選び方と形は、CPU の描画と同じもの（varm の twigs）を使い、塗るところだけを GPU に任せる
use super::{pipes::*, *};
use varm::twigs::{Canopy, SIDE, STEPS, Stand, Twigs, place};

// twig.wgsl の Twig
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Leaf {
    rect: [f32; 4],
    turn: [f32; 4],
    at: [f32; 4],
    color: [f32; 4],
}

// マップごとの、枝先の絵
pub(super) struct Leaves {
    picture: w::TextureView,
}

impl Leaves {
    pub fn new(ctx: &Context, twigs: &Twigs) -> Option<Leaves> {
        // 段ごとに並んでいるものを、絵ごとに並べ替える
        let data: Vec<u32> = (0..twigs.kinds).flat_map(|kind| (0..STEPS).flat_map(move |level| {
            let side = SIDE >> level;
            &twigs.pictures[place(twigs.kinds, level, kind)..][..side * side]
        })).copied().collect();
        (twigs.kinds > 0).then(|| Leaves { picture: stacked(&ctx.picture((SIDE, SIDE), twigs.kinds, STEPS, PICTURE, cast_slice(&data))) })
    }
}

pub(super) struct Sprigs {
    canopy: Canopy,
    count: u32,
    table: Table,
}

impl Sprigs {
    pub fn new(ctx: &Context) -> Sprigs {
        Sprigs { canopy: Canopy::default(), count: 0, table: Table::new(ctx, w::BufferUsages::STORAGE, 1 << 16) }
    }

    pub fn clear(&mut self) {
        self.count = 0;
    }

    pub fn gather(&mut self, ctx: &Context, twigs: &Twigs, stand: &Stand) {
        self.canopy.gather(twigs, stand, varm::simd::Cpu::detect());
        let list: Vec<Leaf> = self.canopy.sprays().map(|spray| Leaf {
            rect: [0, 2, 1, 3].map(|i| spray.sides[i] as f32),
            turn: [spray.across[0], spray.across[1], spray.down[0], spray.down[1]],
            at: [spray.at[0], spray.at[1], spray.near, spray.kind as f32],
            color: [16, 8, 0, 24].map(|shift| (spray.color >> shift & 255) as f32 / 255.0),
        }).collect();
        self.count = list.len() as u32;
        self.table.write(ctx, &list);
    }

    // 人物の後に描く。葉のふちが後ろの物と混ざるように、遠いものから重ねる
    pub fn draw(&self, ctx: &Context, pass: &mut w::RenderPass, leaves: Option<&Leaves>) {
        if let (Some(leaves), true) = (leaves, self.count > 0) {
            pass.set_pipeline(&ctx.leafy);
            pass.set_bind_group(1, &ctx.bind(&ctx.leaves, &[self.table.buffer.as_entire_binding(), w::BindingResource::TextureView(&leaves.picture)]), &[]);
            pass.draw(0..4, 0..self.count);
        }
    }
}
