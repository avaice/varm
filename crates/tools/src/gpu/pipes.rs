// GPU への命令の型（パイプライン）と、絵や表を作る道具
use super::*;
use varm::{air, baked, flare, light, muzzle, objects, overlay as own, puff, shade::SIDE, sprite, surface};

pub(super) const COLOR: w::TextureFormat = w::TextureFormat::Rgb10a2Unorm; // 明るさの 3 乗根
pub(super) const CLOSE: w::TextureFormat = w::TextureFormat::Rg16Float; // 1/z と、霞の区切りの上での位置
pub(super) const LIGHT: w::TextureFormat = w::TextureFormat::Rgba16Float;
pub(super) const DEPTH: w::TextureFormat = w::TextureFormat::Depth32Float;
pub(super) const PICTURE: w::TextureFormat = w::TextureFormat::Bgra8Unorm; // 0xAARRGGBB
pub(super) const SAMPLES: u32 = 4; // 1 画素を何点で描くか。形のふちをなめらかにする
pub(super) const NEAR: f32 = 0.05;
pub(super) const LAMPS: usize = flare::LAMPS; // 一度に点く明かりの数
pub(super) const SHADES: usize = 256; // 一度に影を落とす面の数。同じ面に 2 つ落ちれば 2 と数える
pub(super) const SHEETS: usize = 96; // 影の絵の数。平らにつながった床では、1 枚を何枚もの面に使う
pub(super) const GRIPS: usize = 4; // 一度に手に持つ物の数

// 画面全体を塗る、仕上げの段。finish.wgsl の関数と同じ名前
#[derive(Clone, Copy)]
pub(super) enum Wash {
    Blur,
    Shrink,
    Halve,
    Spread,
    Develop,
}

pub(super) struct Context {
    pub device: w::Device,
    pub queue: w::Queue,
    pub soft: w::Sampler,
    pub wrap: w::Sampler,
    pub tiled: [w::Sampler; 2], // 一番近い 1 点の色で塗るものと、なめらかに塗るもの
    pub frame: w::BindGroupLayout,
    pub ground: w::BindGroupLayout,
    pub figure: w::BindGroupLayout,
    pub coat: w::BindGroupLayout, // マップの材質。模様と、自分で光る強さ
    pub skin: w::BindGroupLayout,
    pub effect: w::BindGroupLayout,
    pub grip: w::BindGroupLayout,
    pub heap: w::BindGroupLayout, // 重ね終わった煙
    pub leaves: w::BindGroupLayout, // 枝先と、その絵
    pub depths: w::RenderPipeline, // マップの奥行きだけを先に描く。隠れる所を塗らずに済む
    pub maps: [w::RenderPipeline; 2], // 画面と、床に映る側。下の 2 つも同じ
    pub skies: [w::RenderPipeline; 2],
    pub people: [[w::RenderPipeline; 2]; 2], // 中の 2 つは、右回りの面が表のものと、左回りの面が表のもの
    pub leafy: w::RenderPipeline, // 枝先
    pub strokes: [w::RenderPipeline; 4], // effects::Kind の順
    pub daub: w::RenderPipeline, // 煙の塊を重ねておくもの
    pub billow: w::RenderPipeline, // それを画面に重ねるもの
    pub glint: w::RenderPipeline, // 床に映る電球
    pub hand: w::RenderPipeline,
    pub washes: [w::RenderPipeline; 5], // Wash の順
    pub expose: w::ComputePipeline,
    pub flare: w::TextureView, // 銃口の火
    pub lumps: w::TextureView, // 煙の塊
    pub grains: w::TextureView,
    pub air: w::Texture, // 目から見た霞。1 枚の絵ごとに書き換える。下の 4 つも同じ
    pub views: [w::Buffer; 2], // 画面と、床に映る側
    pub shades: w::Buffer,
    pub shadows: w::Texture,
    pub dark: w::Texture, // 爆発の光の、物の陰
}

// シェーダーで使う定数。CPU の描画で使う値を、そのまま渡す
fn constants() -> String {
    let f = |v: f32| format!("{v:?}");
    let vec = |v: &[f32]| format!("vec{}f({})", v.len(), v.iter().map(|v| f(*v)).collect::<Vec<_>>().join(", "));
    let list = |kind: &str, v: Vec<String>| format!("array<{kind}, {}>({})", v.len(), v.join(", "));
    // CPU の側では、青、緑、赤の順
    let rgb = |v: [f32; 3]| vec(&[v[2], v[1], v[0]]);
    [
        ("NEAR", f(NEAR)),
        ("LAMPS", format!("{LAMPS}")),
        ("SAMPLES", format!("{SAMPLES}")),
        ("MAX", f(light::MAX)),
        ("CELLS", f(baked::CELLS as f32)),
        ("BLOCK", format!("{}u", baked::BLOCK)),
        ("DENSITY", f(surface::DENSITY)),
        ("BASIS", vec(&[light::BASIS[0].x, light::BASIS[1].y, light::BASIS[0].z])),
        ("BASE", f(own::BASE)),
        ("FAINT", f(own::FAINT)),
        ("CALM", f(own::CALM)),
        ("REST", f(flare::REST)),
        ("WRAP", f(flare::WRAP)),
        ("DIM", f(flare::DIM)),
        ("MOST", f(flare::MOST)),
        ("ROUND", f(flare::ROUND as f32)),
        ("SOFT", vec(&[puff::SOFT.0, puff::SOFT.1])),
        ("SOLID", f(puff::SOLID)),
        ("SHUT", f(puff::SHUT)),
        ("REACH", f(puff::REACH)),
        ("DEEP", f(puff::DEEP)),
        ("FADE", f(puff::FADE)),
        ("LAYERS", format!("{}u", sprite::LAYERS)),
        ("SIDE", f(SIDE as f32)),
        ("FAR", f(own::FAR)),
        ("SKY", f(own::SKY)),
        ("SHIFT", f(own::SHIFT)),
        ("SLICES", f(air::SLICES as f32)),
        ("NODES", vec(&[air::COLUMNS.0 as f32, air::COLUMNS.1 as f32])),
        ("EXPOSURE", vec(&[own::EXPOSURE.0, own::EXPOSURE.1])),
        ("SHARE", list("f32", own::SHARE.map(f).to_vec())),
        ("CURVE", list("f32", own::CURVE.map(f).to_vec())),
        ("GAIN", rgb(own::GAIN)),
        ("LIFT", rgb(own::LIFT)),
        ("TOP", f(own::TOP)),
        ("GRAIN", format!("{}", own::GRAIN)),
    ].map(|(name, value)| format!("const {name} = {value};\n")).concat()
}

// シェーダーの全文
pub fn sources() -> [String; 4] {
    let head = constants() + include_str!("common.wgsl");
    let lamp = include_str!("lamp.wgsl");
    [[lamp, include_str!("map.wgsl")], [lamp, concat!(include_str!("figure.wgsl"), include_str!("twig.wgsl"))], ["", include_str!("effects.wgsl")], ["", include_str!("finish.wgsl")]].map(|own| head.clone() + &own.concat())
}

// 塗るパイプラインの、それぞれで違う所
struct Plan<'a> {
    module: &'a w::ShaderModule,
    enter: [&'a str; 2], // 頂点と画素の関数
    groups: &'a [&'a w::BindGroupLayout], // 空なら、シェーダーから決める
    buffers: &'a [w::VertexBufferLayout<'a>],
    targets: &'a [(w::TextureFormat, Option<w::BlendState>)],
    depth: Option<(bool, u32)>, // 奥行きを書くかと、1 画素の点の数
    front: Option<w::FrontFace>, // 表を向いた面だけを描くときの、表の回り方
}

fn pipeline(device: &w::Device, plan: Plan) -> w::RenderPipeline {
    let layout = (!plan.groups.is_empty()).then(|| device.create_pipeline_layout(&w::PipelineLayoutDescriptor { label: None, bind_group_layouts: plan.groups, push_constant_ranges: &[] }));
    let [vertex, fragment] = plan.enter;
    // 奥行きだけを描くときは、色を書かない
    let write_mask = if fragment == "nothing" { w::ColorWrites::empty() } else { w::ColorWrites::ALL };
    let targets: Vec<_> = plan.targets.iter().map(|&(format, blend)| Some(w::ColorTargetState { format, blend, write_mask })).collect();
    device.create_render_pipeline(&w::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: layout.as_ref(),
        vertex: w::VertexState { module: plan.module, entry_point: Some(vertex), buffers: plan.buffers, compilation_options: Default::default() },
        primitive: w::PrimitiveState {
            topology: if plan.buffers.is_empty() { w::PrimitiveTopology::TriangleStrip } else { w::PrimitiveTopology::TriangleList },
            front_face: plan.front.unwrap_or_default(),
            cull_mode: plan.front.map(|_| w::Face::Back),
            ..Default::default()
        },
        // 手前ほど大きい
        depth_stencil: plan.depth.map(|(write, _)| w::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: write,
            depth_compare: w::CompareFunction::GreaterEqual,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: w::MultisampleState { count: plan.depth.map_or(1, |(_, count)| count), ..Default::default() },
        fragment: Some(w::FragmentState { module: plan.module, entry_point: Some(fragment), compilation_options: Default::default(), targets: &targets }),
        multiview: None,
        cache: None,
    })
}

fn blend(color: w::BlendComponent, alpha: w::BlendComponent) -> Option<w::BlendState> {
    Some(w::BlendState { color, alpha })
}

impl Context {
    pub fn new(device: w::Device, queue: w::Queue, output: w::TextureFormat) -> Context {
        let sampler = |mode, filter, anisotropy_clamp| device.create_sampler(&w::SamplerDescriptor {
            address_mode_u: mode,
            address_mode_v: mode,
            address_mode_w: mode,
            mag_filter: filter,
            min_filter: filter,
            mipmap_filter: filter,
            anisotropy_clamp,
            ..Default::default()
        });
        let (clamp, repeat) = (w::AddressMode::ClampToEdge, w::AddressMode::Repeat);
        let (near, soft) = (w::FilterMode::Nearest, w::FilterMode::Linear);

        let table = w::BindingType::Buffer { ty: w::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None };
        let uniform = w::BindingType::Buffer { ty: w::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let image = |view_dimension| w::BindingType::Texture { sample_type: w::TextureSampleType::Float { filterable: true }, view_dimension, multisampled: false };
        let (flat, stack, cube) = (image(w::TextureViewDimension::D2), image(w::TextureViewDimension::D2Array), image(w::TextureViewDimension::Cube));
        let filter = w::BindingType::Sampler(w::SamplerBindingType::Filtering);
        let group = |types: &[w::BindingType]| {
            let entries: Vec<_> = types.iter().enumerate().map(|(i, ty)| w::BindGroupLayoutEntry { binding: i as u32, visibility: w::ShaderStages::VERTEX_FRAGMENT, ty: *ty, count: None }).collect();
            device.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: None, entries: &entries })
        };
        let frame = group(&[uniform, filter, flat, table, stack, flat]);
        let ground = group(&[table, table, table, table, stack, stack, cube, filter, filter]);
        let figure = group(&[table, table]);
        let (coat, skin) = (group(&[flat, flat]), group(&[flat]));
        let many = w::BindingType::Texture { sample_type: w::TextureSampleType::Float { filterable: false }, view_dimension: w::TextureViewDimension::D2, multisampled: true };
        let effect = group(&[uniform, filter, table, flat, flat, stack, table, table, many, many]);
        let (grip, heap, leaves) = (group(&[table, stack, flat]), group(&[flat, flat]), group(&[table, stack]));

        let [map, body, effects, finish] = sources().map(|code| device.create_shader_module(w::ShaderModuleDescriptor { label: None, source: w::ShaderSource::Wgsl(code.into()) }));
        let (both, one) = ([(COLOR, None), (CLOSE, None)], [(COLOR, None)]);
        let slot = |stride: usize, attributes| w::VertexBufferLayout { array_stride: stride as u64, step_mode: w::VertexStepMode::Vertex, attributes };
        let corner = w::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Uint32];
        let corner = [slot(size_of::<map::Corner>(), &corner)];
        let (place, look) = (w::vertex_attr_array![0 => Float32x3], w::vertex_attr_array![1 => Float32x3, 2 => Uint16x2, 3 => Uint8x4]);
        let parts = [slot(size_of::<[f32; 3]>(), &place), slot(size_of::<people::Look>(), &look)];

        let ground_plan = |fragment, targets, depth| pipeline(&device, Plan { module: &map, enter: ["face", fragment], groups: &[&frame, &ground, &coat], buffers: &corner, targets, depth: Some(depth), front: None });
        let sky_plan = |fragment, targets, count| pipeline(&device, Plan { module: &map, enter: ["horizon", fragment], groups: &[&frame, &ground], buffers: &[], targets, depth: Some((false, count)), front: None });
        let body_plan = |fragment, targets, count| [w::FrontFace::Cw, w::FrontFace::Ccw].map(|front| {
            pipeline(&device, Plan { module: &body, enter: ["body", fragment], groups: &[&frame, &figure, &skin], buffers: &parts, targets, depth: Some((true, count)), front: Some(front) })
        });
        // 色は、透け具合を掛けてあるものを重ねる。足す光も同じだが、霞の掛かる割合（a）は、手に持った物の分だけ減らす
        let over = w::BlendComponent::OVER;
        let keep = w::BlendComponent { src_factor: w::BlendFactor::Zero, dst_factor: w::BlendFactor::One, operation: w::BlendOperation::Add };
        let hide = w::BlendComponent { dst_factor: w::BlendFactor::OneMinusSrcAlpha, ..keep };
        let shared = [&effect];
        let stroke = |vertex, fragment, groups, alpha| pipeline(&device, Plan { module: &effects, enter: [vertex, fragment], groups, buffers: &[], targets: &[(COLOR, blend(over, over)), (LIGHT, blend(over, alpha)), (CLOSE, blend(over, over))], depth: None, front: None });
        let wash = |fragment, targets| pipeline(&device, Plan { module: &finish, enter: ["whole", fragment], groups: &[], buffers: &[], targets, depth: None, front: None });

        let flat = |size, format, data| picture(&device, &queue, size, 1, 1, format, data).create_view(&Default::default());
        let clouds = own::cloud();
        Context {
            soft: sampler(clamp, soft, 1),
            wrap: sampler(repeat, soft, 1),
            tiled: [sampler(repeat, near, 1), sampler(repeat, soft, 16)],
            depths: ground_plan("nothing", &both, (true, SAMPLES)),
            maps: [ground_plan("paved", &both, (true, SAMPLES)), ground_plan("mirrored", &one, (true, 1))],
            skies: [sky_plan("sky", &both, SAMPLES), sky_plan("mirrored_sky", &one, 1)],
            people: [body_plan("painted", &both, SAMPLES), body_plan("mirrored", &one, 1)],
            leafy: pipeline(&device, Plan { module: &body, enter: ["sprig", "leafy"], groups: &[&frame, &leaves], buffers: &[], targets: &[(COLOR, blend(over, over)), (CLOSE, blend(over, over))], depth: Some((false, SAMPLES)), front: None }),
            strokes: [("stroke", "blot"), ("mote", "blot"), ("stroke", "trail"), ("stroke", "flash")].map(|(vertex, fragment)| stroke(vertex, fragment, &shared, keep)),
            daub: {
                // 今まで重ねたものの後ろに足す
                let under = w::BlendComponent { src_factor: w::BlendFactor::OneMinusDstAlpha, dst_factor: w::BlendFactor::One, operation: w::BlendOperation::Add };
                let under = blend(under, under);
                pipeline(&device, Plan { module: &effects, enter: ["daub", "heaped"], groups: &shared, buffers: &[], targets: &[(LIGHT, under), (LIGHT, under)], depth: None, front: None })
            },
            billow: stroke("cloud", "billow", &[&effect, &heap], keep),
            // 3 乗根の明るさどうしは足せないので、明るい方を取る
            glint: {
                let most = w::BlendComponent { src_factor: w::BlendFactor::One, dst_factor: w::BlendFactor::One, operation: w::BlendOperation::Max };
                pipeline(&device, Plan { module: &effects, enter: ["glint", "sparkle"], groups: &shared, buffers: &[], targets: &[(COLOR, blend(most, most))], depth: Some((false, 1)), front: None })
            },
            hand: stroke("hand", "held", &[&effect, &grip], hide),
            washes: [
                wash("blur", &one),
                wash("shrink", &[(LIGHT, None)]),
                wash("halve", &[(LIGHT, None)]),
                wash("spread", &[(LIGHT, None)]),
                wash("develop", &[(output, None)]),
            ],
            expose: device.create_compute_pipeline(&w::ComputePipelineDescriptor { label: Some("expose"), layout: None, module: &finish, entry_point: Some("expose"), compilation_options: Default::default(), cache: None }),
            flare: picture(&device, &queue, (muzzle::SIDE, muzzle::SIDE), 1, muzzle::STEPS, PICTURE, cast_slice(&objects::flare(&clouds))).create_view(&Default::default()),
            lumps: {
                // 絵ごとに、大きい段から順に並べ替える
                let (sheets, side) = (objects::puffs(&clouds), puff::SIDE);
                let level = |kind: usize, level: usize| {
                    let count = (side >> level) * (side >> level);
                    &sheets[puff::first(level) + kind * count..][..count]
                };
                let data: Vec<u32> = (0..puff::KINDS).flat_map(|kind| (0..puff::STEPS).flat_map(move |step| level(kind, step))).copied().collect();
                stacked(&picture(&device, &queue, (side, side), puff::KINDS, puff::STEPS, PICTURE, cast_slice(&data)))
            },
            grains: flat((own::GRAIN, own::GRAIN), w::TextureFormat::R8Unorm, &own::grains()),
            air: device.create_texture(&w::TextureDescriptor {
                label: Some("air"),
                size: w::Extent3d { width: air::COLUMNS.0 as u32, height: air::COLUMNS.1 as u32, depth_or_array_layers: air::SLICES as u32 + 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D3,
                format: LIGHT,
                usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
                view_formats: &[],
            }),
            views: std::array::from_fn(|_| buffer(&device, w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST, &[0; size_of::<View>()])),
            shades: buffer(&device, w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST, &[0; SHADES * size_of::<Shadow>()]),
            shadows: picture(&device, &queue, (SIDE, SIDE), SHEETS, 1, PICTURE, &vec![255; SIDE * SIDE * SHEETS * 4]),
            dark: picture(&device, &queue, (flare::ROUND, flare::ROUND), 1, 1, w::TextureFormat::R16Float, &[0; flare::ROUND * flare::ROUND * 2]),
            frame,
            ground,
            figure,
            coat,
            skin,
            effect,
            grip,
            heap,
            leaves,
            device,
            queue,
        }
    }

    pub fn picture(&self, size: (usize, usize), layers: usize, mips: usize, format: w::TextureFormat, data: &[u8]) -> w::Texture {
        picture(&self.device, &self.queue, size, layers, mips, format, data)
    }

    pub fn buffer(&self, usage: w::BufferUsages, data: &[u8]) -> w::Buffer {
        buffer(&self.device, usage, data)
    }

    // 番号の順に並べた resources を束ねる
    pub fn bind(&self, layout: &w::BindGroupLayout, resources: &[w::BindingResource]) -> w::BindGroup {
        self.gather(layout, &resources.iter().cloned().enumerate().map(|(i, resource)| (i as u32, resource)).collect::<Vec<_>>())
    }

    pub fn gather(&self, layout: &w::BindGroupLayout, resources: &[(u32, w::BindingResource)]) -> w::BindGroup {
        let entries: Vec<_> = resources.iter().map(|(binding, resource)| w::BindGroupEntry { binding: *binding, resource: resource.clone() }).collect();
        self.device.create_bind_group(&w::BindGroupDescriptor { label: None, layout, entries: &entries })
    }
}

fn buffer(device: &w::Device, usage: w::BufferUsages, contents: &[u8]) -> w::Buffer {
    device.create_buffer_init(&w::util::BufferInitDescriptor { label: None, contents, usage })
}

// data は、重ねた絵 1 枚ごとに、細かい段から順に並べた画素
fn picture(device: &w::Device, queue: &w::Queue, (width, height): (usize, usize), layers: usize, mips: usize, format: w::TextureFormat, data: &[u8]) -> w::Texture {
    device.create_texture_with_data(queue, &w::TextureDescriptor {
        label: None,
        size: w::Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: layers as u32 },
        mip_level_count: mips as u32,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format,
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
    }, w::util::TextureDataOrder::LayerMajor, data)
}

// 重ねた絵を、まとめて読む窓
pub(super) fn stacked(texture: &w::Texture) -> w::TextureView {
    texture.create_view(&w::TextureViewDescriptor { dimension: Some(w::TextureViewDimension::D2Array), ..Default::default() })
}

// 1 枚の絵ごとに書き換える表。足りなくなったら、大きく作り直す
pub(super) struct Table {
    usage: w::BufferUsages,
    pub buffer: w::Buffer,
}

impl Table {
    pub fn new(ctx: &Context, usage: w::BufferUsages, size: usize) -> Table {
        let usage = usage | w::BufferUsages::COPY_DST;
        Table { usage, buffer: ctx.device.create_buffer(&w::BufferDescriptor { label: None, size: size as u64, usage, mapped_at_creation: false }) }
    }

    pub fn write<T: Pod>(&mut self, ctx: &Context, data: &[T]) {
        let data: &[u8] = cast_slice(data);
        if self.buffer.size() < data.len() as u64 {
            *self = Table::new(ctx, self.usage, data.len().next_power_of_two());
        }
        ctx.queue.write_buffer(&self.buffer, 0, data);
    }
}

// 小数を、16 ビットの小数にする。小さすぎる値は 0 にする
pub(super) fn half_float(v: f32) -> u16 {
    let (bits, sign) = (v.abs().to_bits(), if v.is_sign_negative() { 0x8000 } else { 0 });
    sign | (bits.saturating_sub(112 << 23) >> 13).min(0x7BFF) as u16
}
