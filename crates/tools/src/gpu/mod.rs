// wgpu で描く。CPU の描画（varm の render）と同じ絵になるよう、式と定数を varm のものに合わせてある。
// 窓に出すもの（Display）と、窓を持たずに計測や確認に使うもの（Offscreen）がある。画素を読み戻すのは、確認のときだけ
use bytemuck::{Pod, Zeroable, cast_slice};
use std::{collections::HashMap, ops::Range};
use varm::{
    HEIGHT,
    flare::Lamp,
    held::Held,
    math::{Camera, Vec3, v3},
    model::{Bone, Glow, Mesh},
    overlay::Scout,
    post::{Grade, Look},
    scene::Scene,
    surface::Mark,
};
use wgpu::{self as w, util::DeviceExt};

mod draw;
mod effects;
mod map;
mod people;
mod pipes;
mod twigs;

use effects::Effects;
use map::Map;
use people::People;
use pipes::*;
use twigs::Sprigs;
pub use pipes::sources;
pub use wgpu::SurfaceTargetUnsafe;

const CELLS: usize = 48; // にじみの升の、縦の数。CPU の描画の 768 行と同じ広さの升になる
const HEAPS: usize = 3; // 煙を重ねておく絵の数
const LOW: usize = 384; // 床に映る側の、縦の画素の数。この半分の細かさにぼかして使う
const CLEAR: w::LoadOp<w::Color> = w::LoadOp::Clear(w::Color::TRANSPARENT);

fn rgba(v: Vec3, a: f32) -> [f32; 4] {
    [v.x, v.y, v.z, a]
}

fn extent(width: usize, height: usize) -> w::Extent3d {
    w::Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 }
}

// common.wgsl の View
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct View {
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    size: [f32; 4],
    floor: [f32; 4],
    look: [f32; 4],
    noise: [f32; 4],
    grade: [f32; 4],
    scope: [f32; 4],
    dark: [f32; 4],
    lamps: [[f32; 4]; LAMPS * 2],
}

// map.wgsl の Shade
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Shadow {
    corner: [f32; 4],
    across: [f32; 4],
    down: [f32; 4],
    size: [f32; 4],
}

// 仕上げの 1 段。画面全体を塗る。targets が空なら、出す絵に塗る
struct Step {
    wash: Wash,
    group: w::BindGroup,
    targets: Vec<w::TextureView>,
    level: u32,
}

// 描く先の絵。画面の大きさが変わったら作り直す
struct Targets {
    size: (usize, usize, bool), // 出す絵の大きさと、実寸で描くか
    drawn: (usize, usize),      // 描く絵の大きさ
    low: (usize, usize),        // 床に映る側の絵の大きさ
    cells: (usize, usize),      // にじみの升の数
    many: [w::TextureView; 3],  // 1 画素を SAMPLES 点で描く、色と 1/z と奥行き
    scene: w::TextureView,
    near: w::TextureView,
    glow: w::TextureView,
    veil: w::TextureView,
    heaps: [([w::TextureView; 2], w::BindGroup); HEAPS], // 煙の塊を重ねておく絵と、それを読む束
    heaped: (usize, usize), // その大きさ
    fold: f32, // その 1 画素の、描く絵での幅
    mirror: [w::TextureView; 2], // 床に映る側の、色と奥行き
    floors: w::Texture,          // 粗く見た画面の、映している床が見える所
    frames: [w::BindGroup; 2],   // 画面と、床に映る側を描くときの、共通の束
    blur: Step,
    steps: Vec<Step>,
    expose: w::BindGroup,
    hud: w::Texture,
}

impl Targets {
    fn new(ctx: &Context, width: usize, height: usize, fine: bool) -> Targets {
        let target = |(width, height): (usize, usize), format, sample_count| {
            ctx.device.create_texture(&w::TextureDescriptor {
                label: None,
                size: extent(width, height),
                mip_level_count: 1,
                sample_count,
                dimension: w::TextureDimension::D2,
                format,
                usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }).create_view(&Default::default())
        };
        let across = |tall: usize| (tall * width / height).max(2).next_multiple_of(2);
        let drawn = if fine { (width, height) } else { ((width / 2).max(1), (height / 2).max(1)) };
        let (low, cells) = ((across(LOW), LOW), (across(CELLS), CELLS));
        let [scene, near, glow, veil] = [COLOR, CLOSE, LIGHT, CLOSE].map(|format| target(drawn, format, 1));
        let [mirror, deep] = [COLOR, DEPTH].map(|format| target(low, format, 1));
        let glass = target((low.0 / 2, low.1 / 2), COLOR, 1);
        // 煙の塊は、CPU で描く絵と同じ細かさで重ねる。もっと細かいと、ふちが固く見える
        let fold = (drawn.1 as f32 / HEIGHT as f32).max(1.0);
        let heaped = ((drawn.0 as f32 / fold).ceil() as usize, (drawn.1 as f32 / fold).ceil() as usize);
        let heaps = [(); HEAPS].map(|_| {
            let heap = [(); 2].map(|_| target(heaped, LIGHT, 1));
            let group = ctx.bind(&ctx.heap, &heap.each_ref().map(w::BindingResource::TextureView));
            (heap, group)
        });
        // 絵ごとに書き込むもの
        let [hud, floors] = [((width, height), PICTURE), (Scout::size(drawn.0, drawn.1), w::TextureFormat::R8Unorm)].map(|((width, height), format)| {
            ctx.device.create_texture(&w::TextureDescriptor {
                label: None,
                size: extent(width, height),
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format,
                usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        });

        let view = |view| w::BindingResource::TextureView(view);
        let (soft, main) = (w::BindingResource::Sampler(&ctx.soft), ctx.views[0].as_entire_binding());
        // 番号は、finish.wgsl のもの
        let step = |wash: Wash, own: &[(u32, w::BindingResource)], targets: &[&w::TextureView], level| {
            let group = ctx.gather(&ctx.washes[wash as usize].get_bind_group_layout(0), own);
            Step { wash, group, targets: targets.iter().copied().cloned().collect(), level }
        };
        let air = ctx.air.create_view(&Default::default());
        let picked = [(0, main.clone()), (1, soft.clone()), (2, view(&scene)), (3, view(&near)), (4, view(&glow)), (5, view(&air)), (13, view(&veil))];
        // 半分ずつ縮めた升と、それを粗い方から広げて足していくもの
        let mut sizes = vec![cells];
        for i in 0..varm::overlay::SHARE.len() - 1 {
            sizes.push((sizes[i].0.div_ceil(2), sizes[i].1.div_ceil(2)));
        }
        let light = |size: &(usize, usize)| target(*size, LIGHT, 1);
        let (small, wide): (Vec<_>, Vec<_>) = (sizes.iter().map(light).collect(), sizes[..sizes.len() - 1].iter().map(light).collect());
        let mut steps = vec![step(Wash::Shrink, &picked, &[&small[0]], 0)];
        steps.extend((1..small.len()).map(|i| step(Wash::Halve, &[(6, view(&small[i - 1]))], &[&small[i]], 0)));
        steps.extend((0..wide.len()).rev().map(|i| {
            step(Wash::Spread, &[(1, soft.clone()), (6, view(&small[i])), (7, view(wide.get(i + 1).unwrap_or(&small[i + 1])))], &[&wide[i]], i as u32)
        }));
        let exposure = ctx.buffer(w::BufferUsages::STORAGE, &[0; 4]);
        let hud_view = hud.create_view(&Default::default());
        let last = [(6, view(&wide[0])), (9, view(&ctx.grains)), (10, view(&hud_view)), (11, exposure.as_entire_binding())];
        steps.push(step(Wash::Develop, &[&picked[..], &last].concat(), &[], 0));

        let (shadows, dark) = (stacked(&ctx.shadows), ctx.dark.create_view(&Default::default()));
        Targets {
            size: (width, height, fine),
            drawn,
            low,
            cells,
            many: [COLOR, CLOSE, DEPTH].map(|format| target(drawn, format, SAMPLES)),
            frames: std::array::from_fn(|i| {
                // 床に映る側では、床に映る景色は使わない
                let glass = if i == 0 { &glass } else { &ctx.grains };
                ctx.bind(&ctx.frame, &[ctx.views[i].as_entire_binding(), soft.clone(), view(glass), ctx.shades.as_entire_binding(), view(&shadows), view(&dark)])
            }),
            blur: step(Wash::Blur, &[(1, soft.clone()), (2, view(&mirror)), (14, view(&floors.create_view(&Default::default())))], &[&glass], 0),
            expose: ctx.gather(&ctx.expose.get_bind_group_layout(0), &[(0, main.clone()), (6, view(&small[0])), (12, exposure.as_entire_binding())]),
            steps,
            scene,
            near,
            glow,
            veil,
            heaps,
            heaped,
            fold,
            mirror: [mirror, deep],
            floors,
            hud,
        }
    }
}

pub struct Gpu {
    ctx: Context,
    targets: Targets,
    map: Option<Map>,
    people: People,
    sprigs: Sprigs,
    effects: Effects,
    active: bool, // この絵で、マップを描くか
    view: View,
    low: View, // 床に映る側
    mirror: Option<Camera>,
    turned: bool, // 床に映る側に描いているか
    filter: bool,
    fine: bool,
    glow: bool,
    haze: f32, // 霞の濃さに掛ける割合
    lamps: Vec<Lamp>, // 次の begin から始まる絵で点く明かり
    clock: f32, // その絵の時刻（秒）
    shades: Vec<Shadow>,
    sheets: usize, // 使った影の絵の数
    seed: u32, // 粒子の模様を、1 枚ごとにずらす
}

// 奥行きは、描き終わったら捨てる。1 画素を何点かで描くときは、平均したものを 2 つめの絵に残し、元の点は keep でなければ捨てる
fn pass<'a>(encoder: &'a mut w::CommandEncoder, colors: &[(&w::TextureView, Option<&w::TextureView>, w::LoadOp<w::Color>)], depth: Option<&w::TextureView>, keep: bool) -> w::RenderPass<'a> {
    let attachments: Vec<_> = colors.iter().map(|&(view, resolve_target, load)| {
        let store = if resolve_target.is_some() && !keep { w::StoreOp::Discard } else { w::StoreOp::Store };
        Some(w::RenderPassColorAttachment { view, resolve_target, ops: w::Operations { load, store } })
    }).collect();
    encoder.begin_render_pass(&w::RenderPassDescriptor {
        color_attachments: &attachments,
        depth_stencil_attachment: depth.map(|view| w::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(w::Operations { load: w::LoadOp::Clear(0.0), store: w::StoreOp::Discard }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

impl Gpu {
    async fn new(instance: &w::Instance, surface: Option<&w::Surface<'_>>, width: usize, height: usize) -> Result<(Gpu, Option<w::SurfaceConfiguration>), String> {
        // CPU で動く偽の GPU は、確認のときだけ使う
        let soft = std::env::var_os("VARM_SOFT").is_some();
        let adapter = instance
            .request_adapter(&w::RequestAdapterOptions { power_preference: w::PowerPreference::HighPerformance, compatible_surface: surface, force_fallback_adapter: soft })
            .await
            .ok_or("VARM: GPU が見つかりません")?;
        let info = adapter.get_info();
        if info.device_type == w::DeviceType::Cpu && !soft {
            return Err("VARM: ハードウェア GPU が見つかりません".into());
        }
        eprintln!("VARM: {} ({:?})", info.name, info.backend);
        let (device, queue) = adapter.request_device(&w::DeviceDescriptor::default(), None).await.map_err(|e| e.to_string())?;
        let config = if let Some(s) = surface {
            let mut config = s.get_default_config(&adapter, width as u32, height as u32).ok_or("GPU surface unavailable")?;
            config.format = s
                .get_capabilities(&adapter)
                .formats
                .into_iter()
                .find(|f| matches!(f, w::TextureFormat::Bgra8Unorm | w::TextureFormat::Rgba8Unorm))
                .ok_or("GPU surface format unsupported")?;
            config.present_mode = w::PresentMode::AutoNoVsync;
            s.configure(&device, &config);
            Some(config)
        } else {
            None
        };
        let ctx = Context::new(device, queue, config.as_ref().map_or(PICTURE, |c| c.format));
        let gpu = Gpu {
            targets: Targets::new(&ctx, width, height, true),
            map: None,
            people: People::new(&ctx),
            sprigs: Sprigs::new(&ctx),
            effects: Effects::new(&ctx),
            ctx,
            active: false,
            view: View::zeroed(),
            low: View::zeroed(),
            mirror: None,
            turned: false,
            filter: true,
            fine: true,
            glow: true,
            haze: 1.0,
            lamps: Vec::new(),
            clock: 0.0,
            shades: Vec::new(),
            sheets: 0,
            seed: 1,
        };
        Ok((gpu, config))
    }

    // 次の 1 枚を始める
    fn reset(&mut self, width: usize, height: usize) {
        (self.active, self.haze) = (false, 1.0);
        self.view = View::zeroed();
        (self.people.clear(), self.sprigs.clear(), self.effects.clear(), self.lamps.clear(), self.shades.clear());
        self.sheets = 0;
        if self.targets.size != (width, height, self.fine) {
            self.targets = Targets::new(&self.ctx, width, height, self.fine);
        }
        self.seed = self.seed.wrapping_mul(0x9E37_79B1).wrapping_add(0x85EB_CA6B);
    }

    fn look(&mut self, look: Look) {
        self.view.look = [if self.glow { look.bloom } else { 0.0 }, look.grain, look.target, look.corner];
    }

    fn submit(&mut self, output: &w::TextureView, hud: &[u32], seconds: f32) {
        let Gpu { ctx, targets, map, people, sprigs, effects, .. } = self;
        ctx.queue.write_texture(
            targets.hud.as_image_copy(),
            cast_slice(hud),
            w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(targets.hud.width() * 4), rows_per_image: None },
            targets.hud.size(),
        );
        self.view.eye[3] = (seconds * 1.8).clamp(0.0, 1.0);
        // 面ごとの範囲をシェーダーで探せるように、面の番号の順に並べる
        self.shades.sort_by(|a, b| a.corner[3].total_cmp(&b.corner[3]));
        self.view.floor[2] = self.shades.len() as f32;
        ctx.queue.write_buffer(&ctx.views[0], 0, cast_slice(&[self.view]));
        ctx.queue.write_buffer(&ctx.shades, 0, cast_slice(&self.shades[..]));
        let mut encoder = ctx.device.create_command_encoder(&Default::default());
        let wash = |encoder: &mut w::CommandEncoder, step: &Step| {
            let views: Vec<_> = if step.targets.is_empty() { vec![output] } else { step.targets.iter().collect() };
            let mut pass = pass(encoder, &views.iter().map(|view| (*view, None, CLEAR)).collect::<Vec<_>>(), None, false);
            pass.set_pipeline(&ctx.washes[step.wash as usize]);
            pass.set_bind_group(0, &step.group, &[]);
            pass.draw(0..3, step.level..step.level + 1);
        };
        if let (true, Some(map)) = (self.active, &map) {
            let bodies = people.upload(ctx);
            // 画面では、奥行きだけを先に描く。side が 1 なら、床に映る側
            let layers = [&[&ctx.depths, &ctx.maps[0]][..], &[&ctx.maps[1]]];
            let world = |pass: &mut w::RenderPass, side: usize| {
                pass.set_bind_group(0, &targets.frames[side], &[]);
                map.draw(pass, self.filter, layers[side]);
                pass.set_pipeline(&ctx.skies[side]);
                pass.draw(0..3, 0..1);
                people.draw(ctx, pass, &bodies, side);
                if side == 0 {
                    sprigs.draw(ctx, pass, map.leaves.as_ref());
                }
            };
            if self.mirror.is_some() {
                ctx.queue.write_buffer(&ctx.views[1], 0, cast_slice(&[self.low]));
                let mut pass = pass(&mut encoder, &[(&targets.mirror[0], None, CLEAR)], Some(&targets.mirror[1]), false);
                world(&mut pass, 1);
                effects.reflect(ctx, &mut pass, targets);
                drop(pass);
                wash(&mut encoder, &targets.blur);
            }
            let [color, near, depth] = &targets.many;
            world(&mut pass(&mut encoder, &[(color, Some(&targets.scene), CLEAR), (near, Some(&targets.near), CLEAR)], Some(depth), effects.fine()), 0);
            effects.draw(ctx, &mut encoder, targets);
            for step in &targets.steps {
                wash(&mut encoder, step);
                if let Wash::Shrink = step.wash {
                    let mut pass = encoder.begin_compute_pass(&Default::default());
                    pass.set_pipeline(&ctx.expose);
                    pass.set_bind_group(0, &targets.expose, &[]);
                    pass.dispatch_workgroups(1, 1, 1);
                }
            }
        } else {
            *map = None;
            wash(&mut encoder, targets.steps.last().unwrap());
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
        format: PICTURE,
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
