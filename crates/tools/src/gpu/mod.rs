// 窓とオフスクリーン計測で共用する wgpu 描画。画素の読み戻しは計測時の確認用のみ。
use bytemuck::{Pod, Zeroable, cast_slice};
use varm::{
    baked,
    math::{Camera, Vec3, v3},
    model::{Bone, Glow, Mesh},
    objects::{Held, Panel, Tint},
    post::Grade,
    render::{Draw, HALF_WIDTH},
    scene::Scene,
    surface::Mark,
    work::Workers,
};
use std::{collections::HashMap, ops::Range};
use wgpu::{self as w, util::DeviceExt};
mod geometry;

pub use wgpu::SurfaceTargetUnsafe;

const HDR: w::TextureFormat = w::TextureFormat::Rgba16Float;
const COLOR: w::TextureFormat = w::TextureFormat::Bgra8Unorm;
const DEPTH: w::TextureFormat = w::TextureFormat::Depth32Float;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    at: [f32; 3],
    uv: [f32; 2],
    light: [f32; 2],
    color: [f32; 4],
    kind: u32,
}

fn rgba(v: Vec3, a: f32) -> [f32; 4] {
    [v.x, v.y, v.z, a]
}

#[derive(Default)]
struct Batch {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    draws: Vec<(usize, Range<u32>)>,
}

impl Batch {
    fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.draws.clear();
    }

    fn finish(&mut self, texture: usize) {
        let end = self.indices.len() as u32;
        let mut start = 0;
        if let Some((last, range)) = self.draws.last_mut() {
            if *last == texture {
                range.end = end;
                return;
            }
            start = range.end;
        }
        if end > start {
            self.draws.push((texture, start..end));
        }
    }
}

#[derive(Default)]
struct Buffers {
    vertex: Option<w::Buffer>,
    index: Option<w::Buffer>,
}

impl Buffers {
    fn upload(&mut self, ctx: &Context, batch: &Batch) {
        for (slot, usage, data) in [
            (&mut self.vertex, w::BufferUsages::VERTEX, cast_slice::<_, u8>(&batch.vertices)),
            (&mut self.index, w::BufferUsages::INDEX, cast_slice(&batch.indices)),
        ] {
            if data.is_empty() {
                continue;
            }
            if slot.as_ref().is_none_or(|b| b.size() < data.len() as u64) {
                *slot = Some(ctx.device.create_buffer(&w::BufferDescriptor {
                    label: None,
                    size: data.len().next_power_of_two() as u64,
                    usage: usage | w::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            ctx.queue.write_buffer(slot.as_ref().unwrap(), 0, data);
        }
    }

    fn draw(&self, pass: &mut w::RenderPass, draws: &[(usize, Range<u32>)], textures: &[w::BindGroup]) {
        if draws.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, self.vertex.as_ref().unwrap().slice(..));
        pass.set_index_buffer(self.index.as_ref().unwrap().slice(..), w::IndexFormat::Uint32);
        for (id, range) in draws {
            pass.set_bind_group(1, &textures[*id], &[]);
            pass.draw_indexed(range.clone(), 0, 0..1);
        }
    }
}

struct Context {
    device: w::Device,
    queue: w::Queue,
    uniform: w::Buffer,
    linear: w::Sampler,
    repeat: [w::Sampler; 2],
    expose: w::ComputePipeline,
    opaque: w::RenderPipeline,
    transparent: w::RenderPipeline,
    smoke: w::RenderPipeline,
    finish: w::RenderPipeline,
}

fn bind(device: &w::Device, layout: &w::BindGroupLayout, resources: &[w::BindingResource]) -> w::BindGroup {
    let entries: Vec<_> = resources.iter().enumerate().map(|(i, r)| w::BindGroupEntry { binding: i as u32, resource: r.clone() }).collect();
    device.create_bind_group(&w::BindGroupDescriptor { label: None, layout, entries: &entries })
}

impl Context {
    fn new(device: w::Device, queue: w::Queue, format: w::TextureFormat) -> Self {
        let uniform = device.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("view"),
            contents: &[0; 160],
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
        });
        let sampler = |mode, filter| {
            device.create_sampler(&w::SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter: filter,
                ..Default::default()
            })
        };
        let linear = sampler(w::AddressMode::ClampToEdge, w::FilterMode::Linear);
        let repeat = [w::FilterMode::Nearest, w::FilterMode::Linear].map(|f| sampler(w::AddressMode::Repeat, f));
        let shader = |code: &'static str| {
            device.create_shader_module(w::ShaderModuleDescriptor { label: None, source: w::ShaderSource::Wgsl(code.into()) })
        };
        let world = shader(include_str!("world.wgsl"));
        let expose = device.create_compute_pipeline(&w::ComputePipelineDescriptor {
            label: Some("auto exposure"),
            layout: None,
            module: &shader(include_str!("exposure.wgsl")),
            entry_point: Some("expose"),
            compilation_options: Default::default(),
            cache: None,
        });
        let post = shader(include_str!("finish.wgsl"));
        let attributes = w::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x2,3=>Float32x4,4=>Uint32];
        let vertex = [w::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: w::VertexStepMode::Vertex,
            attributes: &attributes,
        }];
        #[derive(Clone, Copy, PartialEq)]
        enum Pass {
            World,
            Effects,
            Smoke,
            Finish,
        }
        let pipeline = |module: &w::ShaderModule, layout: Option<&w::PipelineLayout>, pass: Pass| {
            let finish = pass == Pass::Finish;
            let blend = matches!(pass, Pass::Effects | Pass::Smoke);
            device.create_render_pipeline(&w::RenderPipelineDescriptor {
                label: None,
                layout,
                vertex: w::VertexState {
                    module,
                    entry_point: Some("vertex"),
                    buffers: if finish { &[] } else { &vertex },
                    compilation_options: Default::default(),
                },
                primitive: Default::default(),
                depth_stencil: (!finish).then_some(w::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: !blend,
                    depth_compare: w::CompareFunction::GreaterEqual,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(w::FragmentState {
                    module,
                    entry_point: Some(if pass == Pass::Smoke { "with_smoke" } else { "fragment" }),
                    compilation_options: Default::default(),
                    targets: &[Some(w::ColorTargetState {
                        format: if finish { format } else { HDR },
                        blend: blend.then_some(w::BlendState::ALPHA_BLENDING),
                        write_mask: w::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        // 不透明・半透明のパスで同じテクスチャを使う。
        let texture = w::BindingType::Texture {
            sample_type: w::TextureSampleType::Float { filterable: true },
            view_dimension: w::TextureViewDimension::D2,
            multisampled: false,
        };
        let filter = w::BindingType::Sampler(w::SamplerBindingType::Filtering);
        let group = |types: &[w::BindingType]| {
            device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
                label: None,
                entries: &types
                    .iter()
                    .enumerate()
                    .map(|(i, ty)| w::BindGroupLayoutEntry {
                        binding: i as u32,
                        visibility: w::ShaderStages::VERTEX_FRAGMENT,
                        ty: *ty,
                        count: None,
                    })
                    .collect::<Vec<_>>(),
            })
        };
        let camera = group(&[
            w::BindingType::Buffer { ty: w::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            texture,
            filter,
            filter,
        ]);
        let material = group(&[texture]);
        let layout = device.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&camera, &material],
            push_constant_ranges: &[],
        });
        let depth = group(&[w::BindingType::Texture {
            sample_type: w::TextureSampleType::Depth,
            view_dimension: w::TextureViewDimension::D2,
            multisampled: false,
        }]);
        let smoke_layout = device.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&camera, &material, &depth],
            push_constant_ranges: &[],
        });
        let opaque = pipeline(&world, Some(&layout), Pass::World);
        let transparent = pipeline(&world, Some(&layout), Pass::Effects);
        let smoke = pipeline(&world, Some(&smoke_layout), Pass::Smoke);
        let finish = pipeline(&post, None, Pass::Finish);
        Self { device, queue, uniform, linear, repeat, expose, opaque, transparent, smoke, finish }
    }

    fn image(&self, width: usize, height: usize, data: &[u8], mips: u32) -> w::TextureView {
        self.texture(width, height, data, mips).create_view(&Default::default())
    }

    fn texture(&self, width: usize, height: usize, data: &[u8], mips: u32) -> w::Texture {
        self.device.create_texture_with_data(
            &self.queue,
            &w::TextureDescriptor {
                label: None,
                size: extent(width, height),
                mip_level_count: mips,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: COLOR,
                usage: w::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            w::util::TextureDataOrder::LayerMajor,
            data,
        )
    }

    fn material(&self, image: &w::TextureView) -> w::BindGroup {
        bind(&self.device, &self.opaque.get_bind_group_layout(1), &[w::BindingResource::TextureView(image)])
    }
}

fn extent(width: usize, height: usize) -> w::Extent3d {
    w::Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 }
}

struct Targets {
    exposure: w::BindGroup,
    size: (usize, usize, bool),
    depth: w::TextureView,
    depth_group: w::BindGroup,
    scene: w::TextureView,
    hud: w::Texture,
    group: w::BindGroup,
}

impl Targets {
    fn new(ctx: &Context, width: usize, height: usize, fine: bool) -> Self {
        let target = |format, size, usage| {
            ctx.device.create_texture(&w::TextureDescriptor {
                label: None,
                format,
                size,
                usage,
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                view_formats: &[],
            })
        };
        let size = if fine { extent(width, height) } else { extent(width / 2, height / 2) };
        let depth =
            target(DEPTH, size, w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING).create_view(&Default::default());
        let depth_group = bind(&ctx.device, &ctx.smoke.get_bind_group_layout(2), &[w::BindingResource::TextureView(&depth)]);
        let scene =
            target(HDR, size, w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING).create_view(&Default::default());
        let hud = target(COLOR, extent(width, height), w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST);
        let value = ctx.device.create_buffer(&w::BufferDescriptor {
            label: Some("exposure"),
            size: 4,
            usage: w::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let exposure = bind(
            &ctx.device,
            &ctx.expose.get_bind_group_layout(0),
            &[w::BindingResource::TextureView(&scene), value.as_entire_binding(), ctx.uniform.as_entire_binding()],
        );
        let group = bind(
            &ctx.device,
            &ctx.finish.get_bind_group_layout(0),
            &[
                ctx.uniform.as_entire_binding(),
                w::BindingResource::TextureView(&scene),
                w::BindingResource::TextureView(&hud.create_view(&Default::default())),
                w::BindingResource::Sampler(&ctx.linear),
                value.as_entire_binding(),
            ],
        );
        Self { exposure, depth_group, size: (width, height, fine), depth, scene, hud, group }
    }
}

struct Map {
    key: usize,
    buffers: Buffers,
    draws: Vec<(usize, Range<u32>)>,
    materials: Vec<w::BindGroup>,
    groups: [w::BindGroup; 2],
}

pub struct Gpu {
    ctx: Context,
    targets: Targets,
    map: Option<Map>,
    active: bool,
    has_smoke: bool,
    view: [[f32; 4]; 10],
    filter: bool,
    fine: bool,
    glow: bool,
    opaque: Batch,
    effects: Batch,
    meshes: Buffers,
    sprites: Buffers,
    images: Vec<w::BindGroup>,
    cached: HashMap<usize, usize>,
    marks: Vec<(usize, Mark)>,
    record: Option<(w::Texture, usize, u8)>,
    label: Vec<u32>,
}

impl Gpu {
    async fn new(
        instance: &w::Instance,
        surface: Option<&w::Surface<'_>>,
        width: usize,
        height: usize,
    ) -> Result<(Self, Option<w::SurfaceConfiguration>), String> {
        let adapter = instance
            .request_adapter(&w::RequestAdapterOptions {
                power_preference: w::PowerPreference::HighPerformance,
                compatible_surface: surface,
                force_fallback_adapter: false,
            })
            .await
            .ok_or("VARM: GPU が見つかりません")?;
        let info = adapter.get_info();
        if info.device_type == w::DeviceType::Cpu {
            return Err("VARM: ハードウェア GPU が見つかりません".into());
        }
        eprintln!("VARM: {} ({:?})", info.name, info.backend);
        let (device, queue) = adapter.request_device(&w::DeviceDescriptor::default(), None).await.map_err(|e| e.to_string())?;
        let config = if let Some(s) = surface {
            let mut cfg = s.get_default_config(&adapter, width as u32, height as u32).ok_or("GPU surface unavailable")?;
            cfg.format = s
                .get_capabilities(&adapter)
                .formats
                .into_iter()
                .find(|f| matches!(f, w::TextureFormat::Bgra8Unorm | w::TextureFormat::Rgba8Unorm))
                .ok_or("GPU surface format unsupported")?;
            cfg.present_mode = w::PresentMode::AutoNoVsync;
            s.configure(&device, &cfg);
            Some(cfg)
        } else {
            None
        };
        let ctx = Context::new(device, queue, config.as_ref().map_or(COLOR, |c| c.format));
        let targets = Targets::new(&ctx, width, height, true);
        let white = ctx.material(&ctx.image(1, 1, &[255; 4], 1));
        Ok((
            Self {
                ctx,
                targets,
                map: None,
                active: false,
                has_smoke: false,
                view: [[0.; 4]; 10],
                filter: true,
                fine: true,
                glow: true,
                opaque: Batch::default(),
                effects: Batch::default(),
                meshes: Buffers::default(),
                sprites: Buffers::default(),
                images: vec![white],
                cached: HashMap::new(),
                marks: Vec::new(),
                record: None,
                label: Vec::new(),
            },
            config,
        ))
    }

    fn reset(&mut self, width: usize, height: usize) {
        self.active = false;
        self.has_smoke = false;
        self.view[8] = [0.; 4];
        self.view[9] = [0.; 4];
        self.opaque.clear();
        self.effects.clear();
        if self.targets.size != (width, height, self.fine) {
            self.targets = Targets::new(&self.ctx, width, height, self.fine);
        }
    }

    fn submit(&mut self, output: &w::TextureView, hud: &[u32], seconds: f32) {
        self.view[0][3] = (seconds * 1.8).clamp(0., 1.);
        let ctx = &self.ctx;
        let t = &self.targets;
        ctx.queue.write_texture(
            t.hud.as_image_copy(),
            cast_slice(hud),
            w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(t.hud.width() * 4), rows_per_image: None },
            t.hud.size(),
        );
        ctx.queue.write_buffer(&ctx.uniform, 0, cast_slice(&self.view));
        let mut encoder = ctx.device.create_command_encoder(&Default::default());
        let color = |view| {
            Some(w::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: w::Operations { load: w::LoadOp::Clear(w::Color::BLACK), store: w::StoreOp::Store },
            })
        };
        if self.active {
            let map = self.map.as_ref().unwrap();
            self.meshes.upload(ctx, &self.opaque);
            self.sprites.upload(ctx, &self.effects);
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[color(&t.scene)],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(0.),
                        store: if self.has_smoke { w::StoreOp::Store } else { w::StoreOp::Discard },
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&ctx.opaque);
            pass.set_bind_group(0, &map.groups[self.filter as usize], &[]);
            map.buffers.draw(&mut pass, &map.draws, &map.materials);
            self.meshes.draw(&mut pass, &self.opaque.draws, &self.images);
            if self.has_smoke {
                // 煙のあるフレームだけ深度を保存し、読み取り専用で再利用する。
                drop(pass);
                pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                    color_attachments: &[Some(w::RenderPassColorAttachment {
                        view: &t.scene,
                        resolve_target: None,
                        ops: w::Operations { load: w::LoadOp::Load, store: w::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                        view: &t.depth,
                        depth_ops: None,
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_pipeline(&ctx.smoke);
                pass.set_bind_group(0, &map.groups[self.filter as usize], &[]);
                pass.set_bind_group(2, &t.depth_group, &[]);
            } else {
                pass.set_pipeline(&ctx.transparent);
            }
            self.sprites.draw(&mut pass, &self.effects.draws, &self.images);
            drop(pass);
            let mut compute = encoder.begin_compute_pass(&Default::default());
            compute.set_pipeline(&ctx.expose);
            compute.set_bind_group(0, &t.exposure, &[]);
            compute.dispatch_workgroups(1, 1, 1);
        } else {
            self.map = None;
            self.marks.clear();
        }
        {
            let mut pass =
                encoder.begin_render_pass(&w::RenderPassDescriptor { color_attachments: &[color(output)], ..Default::default() });
            pass.set_pipeline(&ctx.finish);
            pass.set_bind_group(0, &t.group, &[]);
            pass.draw(0..3, 0..1);
        }
        ctx.queue.submit([encoder.finish()]);
    }
}

pub struct Display {
    surface: w::Surface<'static>,
    config: w::SurfaceConfiguration,
    pub gpu: Gpu,
}

impl Display {
    // target の窓や層は、Display より長く生かしておく
    pub unsafe fn open(target: wgpu::SurfaceTargetUnsafe, width: usize, height: usize) -> Result<Self, String> {
        let instance = w::Instance::default();
        let surface = unsafe { instance.create_surface_unsafe(target).map_err(|e| e.to_string())? };
        let (width, height) = (width.max(1), height.max(1));
        let (gpu, config) = pollster::block_on(Gpu::new(&instance, Some(&surface), width, height))?;
        Ok(Self { surface, config: config.unwrap(), gpu })
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        if (self.config.width, self.config.height) != (width as u32, height as u32) {
            self.config.width = width as u32;
            self.config.height = height as u32;
            self.surface.configure(&self.gpu.ctx.device, &self.config);
        }
        self.gpu.reset(width, height);
    }

    // 画面の書き換えに合わせて出すか
    pub fn vsync(&mut self, on: bool) {
        self.config.present_mode = if on { w::PresentMode::Fifo } else { w::PresentMode::AutoNoVsync };
        self.surface.configure(&self.gpu.ctx.device, &self.config);
    }

    pub fn present(&mut self, hud: &[u32], seconds: f32) -> Result<(), String> {
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(w::SurfaceError::Lost | w::SurfaceError::Outdated) => {
                self.surface.configure(&self.gpu.ctx.device, &self.config);
                return Ok(());
            }
            Err(w::SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        self.gpu.submit(&frame.texture.create_view(&Default::default()), hud, seconds);
        frame.present();
        Ok(())
    }
}

// 窓を持たずに描く先。計測と確認用
pub struct Offscreen {
    pub gpu: Gpu,
    out: w::Texture,
    view: w::TextureView,
}

impl Offscreen {
    pub fn new(width: usize, height: usize) -> Result<Self, String> {
        let (gpu, _) = pollster::block_on(Gpu::new(&w::Instance::default(), None, width, height))?;
        let out = output(&gpu.ctx, width, height);
        let view = out.create_view(&Default::default());
        Ok(Self { gpu, out, view })
    }

    pub fn reset(&mut self) {
        self.gpu.reset(self.out.width() as usize, self.out.height() as usize);
    }

    pub fn submit(&mut self, hud: &[u32], seconds: f32) {
        self.gpu.submit(&self.view, hud, seconds);
    }

    // 送った仕事が終わるまで待つ
    pub fn wait(&self) {
        self.gpu.ctx.device.poll(w::Maintain::Wait);
    }

    pub fn save(&self, path: &str) -> Result<(), String> {
        save(&self.gpu.ctx, &self.out, path)
    }
}

fn output(ctx: &Context, width: usize, height: usize) -> w::Texture {
    ctx.device.create_texture(&w::TextureDescriptor {
        label: None,
        size: extent(width, height),
        format: COLOR,
        usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        view_formats: &[],
    })
}

fn save(ctx: &Context, out: &w::Texture, path: &str) -> Result<(), String> {
    let (width, height) = (out.width() as usize, out.height() as usize);
    // 1 行のバイト数は COPY_BYTES_PER_ROW_ALIGNMENT の倍数にしなければならない
    let row = (width * 4).next_multiple_of(w::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
    let buffer = ctx.device.create_buffer(&w::BufferDescriptor {
        label: None,
        size: (row * height) as u64,
        usage: w::BufferUsages::MAP_READ | w::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = ctx.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        out.as_image_copy(),
        w::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: None },
        },
        out.size(),
    );
    ctx.queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(w::MapMode::Read, move |result| tx.send(result).unwrap());
    ctx.device.poll(w::Maintain::Wait);
    rx.recv().unwrap().map_err(|e| e.to_string())?;
    let pixels: Vec<u32> = buffer.slice(..).get_mapped_range().chunks(row).flat_map(|line| cast_slice::<u8, u32>(&line[..width * 4]).iter().copied()).collect();
    std::fs::write(path, canvas::encode_png(width, height, &pixels)).map_err(|e| e.to_string())?;
    Ok(())
}
