use super::*;

fn xyz(p: Vec3) -> [f32; 3] {
    [p.x, p.y, p.z]
}
const WHITE: Vec3 = v3(1., 1., 1.);

// 同じ高さに近い面を横に詰める。広大なマップでも 4096 四方に収まるまで間引く。
const WIDTH: usize = 4096;
fn layout(scene: &Scene) -> (usize, usize, Vec<[usize; 4]>) {
    let mut step = 2;
    loop {
        let mut rects: Vec<_> = scene
            .faces
            .iter()
            .map(|face| {
                let side = |d| baked::cells(d).div_ceil(step) + 1;
                [0, 0, side(face.width), side(face.height)]
            })
            .collect();
        let mut indices: Vec<_> = (0..rects.len()).collect();
        indices.sort_unstable_by_key(|&i| std::cmp::Reverse(rects[i][3]));
        let (mut x, mut y, mut bottom) = (0, 0, 0);
        for i in indices {
            let [_, _, w, h] = rects[i];
            if x + w > WIDTH {
                x = 0;
                y = bottom;
            }
            rects[i] = [x, y, w, h];
            x += w;
            bottom = bottom.max(y + h);
        }
        if bottom <= WIDTH {
            return (step, bottom.max(1), rects);
        }
        step *= 2;
    }
}

impl Map {
    pub(super) fn new(ctx: &Context, scene: &Scene) -> Self {
        let (step, height, rects) = layout(scene);
        let density = baked::CELLS as f32 / step as f32;
        let mut lights = vec![0u8; WIDTH * height * 4];
        let mut batch = Batch::default();
        let mut by_texture = vec![Vec::new(); scene.textures.len()];
        for (i, f) in scene.faces.iter().enumerate() {
            by_texture[f.texture].push(i);
        }
        let mut materials = Vec::new();
        for (id, faces) in by_texture.iter().enumerate() {
            let tex = &scene.textures[id];
            let mut bytes = Vec::new();
            let mut size = tex.size;
            for [r, g, b] in tex.colors() {
                bytes.extend([b, g, r, 255]);
            }
            // 遠くの床と壁でちらつかないよう、縮小版も一度だけ作る。
            let mut base = 0;
            while size > 1 {
                for y in 0..size / 2 {
                    for x in 0..size / 2 {
                        let i = base + (y * size + x) * 8;
                        for c in 0..4 {
                            let sum = [0, 4, size * 4, size * 4 + 4].iter().map(|d| bytes[i + c + d] as u32).sum::<u32>();
                            bytes.push((sum / 4) as u8);
                        }
                    }
                }
                base += size * size * 4;
                size /= 2;
            }
            materials.push(ctx.material(&ctx.image(tex.size, tex.size, &bytes, tex.size.ilog2() + 1)));
            for &i in faces {
                let face = &scene.faces[i];
                let [ox, oy, w, h] = rects[i];
                for y in 0..h {
                    for x in 0..w {
                        let rgb = if face.emit != Vec3::default() {
                            xyz(face.emit)
                        } else {
                            let l = baked::light(scene, face, x * step, y * step);
                            std::array::from_fn(|k| (l[k] + l[k + 3] + l[k + 6]) as f32 / (3. * 65536.))
                        };
                        let at = ((oy + y) * WIDTH + ox + x) * 4;
                        let [r, g, b] = rgb.map(|c| (c.sqrt() * 63.75 + 0.5) as u8);
                        lights[at..at + 4].copy_from_slice(&[b, g, r, 255]);
                    }
                }
                let start = batch.vertices.len() as u32;
                for &p in &face.points {
                    let d = p - face.origin;
                    let (s, t) = (d.dot(face.s), d.dot(face.t));
                    let [u, du, v, dv] = face.uv;
                    let light = [(ox as f32 + 0.5 + s * density) / WIDTH as f32, (oy as f32 + 0.5 + t * density) / height as f32];
                    batch.vertices.push(Vertex { at: xyz(p), uv: [u + s * du, v + t * dv], light, color: [1.; 4], kind: 0 });
                }
                for j in 2..face.points.len() as u32 {
                    batch.indices.extend([start, start + j - 1, start + j]);
                }
            }
            batch.finish(id);
        }
        let mut buffers = Buffers::default();
        buffers.upload(ctx, &batch);
        let atlas = ctx.image(WIDTH, height, &lights, 1);
        let groups = std::array::from_fn(|i| {
            bind(
                &ctx.device,
                &ctx.opaque.get_bind_group_layout(0),
                &[
                    ctx.uniform.as_entire_binding(),
                    w::BindingResource::TextureView(&atlas),
                    w::BindingResource::Sampler(&ctx.linear),
                    w::BindingResource::Sampler(&ctx.repeat[i]),
                ],
            )
        });
        Self { buffers, draws: batch.draws, materials, groups, key: scene.faces.as_ptr() as usize }
    }
}

impl Batch {
    fn quad(&mut self, points: [Vec3; 4], texture: usize, color: [f32; 4], kind: u32, param: f32) {
        let base = self.vertices.len() as u32;
        for (p, mut uv) in points.into_iter().zip([[0., 0.], [1., 0.], [1., 1.], [0., 1.]]) {
            if kind == 6 {
                uv = [p.x, p.y];
            }
            if kind == 7 {
                uv[1] *= param;
            }
            self.vertices.push(Vertex { at: xyz(p), uv, light: [param, 0.], color, kind });
        }
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        self.finish(texture);
    }
}
fn rect(origin: Vec3, s: Vec3, t: Vec3) -> [Vec3; 4] {
    [origin, origin + s, origin + s + t, origin + t]
}

impl Gpu {
    fn cached(&mut self, key: usize, image: impl FnOnce(&Context) -> w::TextureView) -> usize {
        *self.cached.entry(key).or_insert_with(|| {
            let id = self.images.len();
            self.images.push(self.ctx.material(&image(&self.ctx)));
            id
        })
    }

    fn aspect(&self) -> f32 {
        self.targets.size.0 as f32 / self.targets.size.1 as f32
    }
}

impl Draw for Gpu {
    fn layered_cloth(&self) -> bool {
        true
    }
    fn quality(&mut self, filter: bool, fine: bool, glow: bool) {
        (self.filter, self.fine, self.glow) = (filter, fine, glow);
    }

    fn grade(&mut self, g: Grade) {
        self.view[8] = [g.color[0] / 255., g.color[1] / 255., g.color[2] / 255., g.mix];
        self.view[9][1] = g.flash;
        self.view[9][2] = g.scope;
    }

    fn begin(&mut self, scene: &Scene, c: &Camera, zoom: f32, _: &impl Workers) {
        if self.map.as_ref().is_none_or(|map| map.key != scene.faces.as_ptr() as usize) {
            self.map = Some(Map::new(&self.ctx, scene));
            self.marks.clear();
        }
        self.active = true;
        let scale = zoom / HALF_WIDTH;
        self.view = [
            rgba(c.eye, 1.),
            rgba(c.right, scale),
            rgba(c.up, scale * self.aspect()),
            rgba(c.forward, 0.),
            rgba(scene.sky.horizon, 0.),
            rgba(scene.sky.zenith, 0.),
            rgba(scene.sun, 0.),
            rgba(scene.sky.glow, 0.),
            [0.; 4],
            [self.glow as u8 as f32, 0., 0., 1.],
        ];
        self.opaque.quad(rect(v3(-1., 1., 0.), v3(2., 0., 0.), v3(0., -2., 0.)), 0, [1.; 4], 6, 0.);
        for &(i, m) in &self.marks {
            let f = &scene.faces[i];
            let p = f.origin + f.s * m.s + f.t * m.t + f.normal * 0.002;
            let (s, t) = (f.s * (m.size * 1.8), f.t * (m.size * 1.8));
            self.effects.quad(rect(p - s - t, s * 2., t * 2.), 0, [0., 0., 0., 0.95], 3, 0.);
        }
    }

    fn mark(&mut self, face: usize, mark: Mark) {
        if self.marks.len() >= 256 {
            self.marks.remove(0);
        }
        self.marks.push((face, mark));
    }

    fn size_at(&self, c: &Camera, p: Vec3, size: f32) -> Option<f32> {
        let d = p - c.eye;
        let z = d.dot(c.forward);
        let outside = |axis: Vec3, k: f32| d.dot(axis).abs() * k > z + size * (1. + k * k).sqrt();
        if z + size < 0.05 || outside(c.right, self.view[1][3]) || outside(c.up, self.view[2][3]) {
            return None;
        }
        let width = self.targets.size.0 as f32 * if self.fine { 1. } else { 0.5 };
        Some(width * 0.5 * self.view[1][3] * size / z.max(0.05))
    }

    // 前後関係は GPU の深度テストで判定する。
    fn hidden(&self, _: &Camera, _: Vec3, _: Vec3) -> bool {
        false
    }
    fn meshes(&mut self, _: &impl Workers) {}

    fn mesh(&mut self, c: &Camera, m: &Mesh, b: &Bone, colors: &[Vec3], g: &Glow) {
        self.bent(c, m, b, colors, g, None);
    }

    fn bent(&mut self, c: &Camera, m: &Mesh, b: &Bone, colors: &[Vec3], g: &Glow, shape: Option<(&dyn Fn(Vec3) -> Vec3, f32)>) {
        let mut bone = *b;
        if b.mirror {
            bone.right = -bone.right;
        }
        if m.faces.is_empty() || self.size_at(c, bone.place(m.middle), m.reach + shape.map_or(0., |v| v.1)).is_none() {
            return;
        }
        let id = m.atlas.as_ref().map_or(0, |atlas| {
            self.cached(atlas.pixels.as_ptr() as usize, |ctx| {
                let mut bytes = Vec::with_capacity(atlas.pixels.len() * 4);
                for &p in &atlas.pixels {
                    let p = p as u32;
                    bytes.extend([((p & 31) * 255 / 31) as u8, ((p >> 5 & 63) * 255 / 63) as u8, ((p >> 11) * 255 / 31) as u8, 255]);
                }
                ctx.image(atlas.width, atlas.height, &bytes, 1)
            })
        });
        let batch = &mut self.opaque;
        let base = batch.vertices.len() as u32;
        batch.vertices.extend(m.corners.iter().map(|v| {
            let p = bone.place(shape.map_or(v.at, |(f, _)| f(v.at)));
            let n = bone.turn(v.normal);
            let albedo = if id == 0 { colors[v.stuff as usize] } else { WHITE };
            let light = g.soft * (0.56 + 0.44 * n.y) + g.hard * n.dot(g.dir).max(0.);
            Vertex { at: xyz(p), uv: v.uv.map(|u| u as f32 / 65535.), light: [0.; 2], color: rgba(albedo * light * v.shade, 1.), kind: 1 }
        }));
        batch.indices.extend(m.faces.iter().flatten().map(|&i| base + i as u32));
        batch.finish(id);
    }

    fn panel(&mut self, _: &Camera, p: &Panel) {
        let pic = p.picture;
        let id = self.cached(pic.pixels().as_ptr() as usize, |ctx| ctx.image(pic.width, pic.height, cast_slice(pic.pixels()), 1));
        let [r, g, b] = p.tint.factors();
        self.effects.quad(rect(p.origin, p.s, p.t), id, [r, g, b, 1.], 2, 0.);
    }

    fn disc(&mut self, c: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, light: bool) {
        let (x, y) = (c.right * radius, c.up * radius);
        self.effects.quad(rect(at - x - y, x * 2., y * 2.), 0, rgba(color * if light { 1.5 } else { 1. }, cover), 3, 0.);
    }

    fn smoke(&mut self, c: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, age: f32, _: &impl Workers) {
        let d = at - c.eye;
        let z = d.dot(c.forward);
        if z + radius <= 0. || radius <= 0. || cover <= 0. {
            return;
        }
        // 球の投影を囲む矩形に限って、煙を通る距離を画素ごとに求める。
        let bounds = |axis: Vec3, scale: f32| {
            if z <= radius {
                return (-1., 1.);
            }
            let center = d.dot(axis) * scale / z;
            let extent = (scale + center.abs()) * radius / (z - radius);
            ((center - extent).max(-1.), (center + extent).min(1.))
        };
        let (l, r) = bounds(c.right, self.view[1][3]);
        let (b, t) = bounds(c.up, self.view[2][3]);
        if r <= l || t <= b {
            return;
        }
        self.has_smoke = true;
        let batch = &mut self.effects;
        let base = batch.vertices.len() as u32;
        for uv in [[l, b], [r, b], [r, t], [l, t]] {
            batch.vertices.push(Vertex { at: xyz(at), uv, light: [radius, age], color: rgba(color, cover), kind: 4 });
        }
        batch.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        batch.finish(0);
    }

    fn streak(&mut self, c: &Camera, from: Vec3, to: Vec3, width: f32, color: Vec3) {
        let axis = (to - from).cross(from - c.eye);
        if axis.dot(axis) < 1e-12 {
            return;
        }
        let side = axis.unit() * width.max((from - c.eye).length() * 0.0007);
        self.effects.quad(rect(from - side, to - from, side * 2.), 0, rgba(color, 0.85), 5, 0.);
    }

    fn flash(&mut self, at: (f32, f32), size: f32, _: f32, power: f32) {
        let a = self.aspect();
        self.effects.quad(
            rect(v3(2. * (at.0 - size) / a, -2. * (at.1 - size), 1.), v3(4. * size / a, 0., 0.), v3(0., -4. * size, 0.)),
            0,
            [6., 2., 0.5, power],
            8,
            0.,
        );
    }

    fn held(&mut self, gun: &Held, shift: (f32, f32), zoom: f32, tint: Tint, turn: u8) {
        let s = &gun.sprite;
        let id = if let Some(d) = &s.disc {
            let (texture, id, last) = self.record.get_or_insert_with(|| {
                let tex = self.ctx.texture(s.width, s.height, cast_slice(&s.pixels), 1);
                let id = self.images.len();
                self.images.push(self.ctx.material(&tex.create_view(&Default::default())));
                (tex, id, !turn)
            });
            if *last != turn && d.width > 0 && d.height > 0 && d.left + d.width <= s.width && d.top + d.height <= s.height {
                gun.label_pixels(turn, &mut self.label);
                let origin = w::Origin3d { x: d.left as u32, y: d.top as u32, z: 0 };
                self.ctx.queue.write_texture(
                    w::TexelCopyTextureInfo { origin, ..texture.as_image_copy() },
                    cast_slice(&self.label),
                    w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(d.width as u32 * 4), rows_per_image: None },
                    extent(d.width, d.height),
                );
                *last = turn;
            }
            *id
        } else {
            self.cached(s.pixels.as_ptr() as usize, |ctx| ctx.image(s.width, s.height, cast_slice(&s.pixels), 1))
        };
        let scale = zoom / s.unit;
        let a = self.aspect();
        let origin = v3(2. * (s.at.0 * scale + shift.0) / a, -2. * (s.at.1 * scale + shift.1), 1.);
        let [r, g, b] = tint.factors();
        let height = 2. * s.height as f32 * scale;
        let bottom = height.max(origin.y + 1.);
        self.effects.quad(
            rect(origin, v3(2. * s.width as f32 * scale / a, 0., 0.), v3(0., -bottom, 0.)),
            id,
            [r, g, b, 1.],
            7,
            bottom / height,
        );
    }
}
