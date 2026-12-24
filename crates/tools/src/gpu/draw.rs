// 描画の命令（varm の Draw）を、GPU に送る形にして溜める。描くのは submit
use super::{
    effects::{Grip, Kind, Stroke},
    map::{Map, root},
    people::People,
    pipes::*,
    *,
};
use varm::{
    model::{Bone, Glow, Mesh, Shape},
    motes::Mote,
    opening,
    flare::{Lamp, ROUND},
    muzzle::Burst,
    overlay::LEAST,
    post::Look,
    puff::{Core, Puff, Stack},
    render::{Draw, HALF_WIDTH},
    held::Shine,
    shade::Shade,
    twigs::Stand,
    work::Workers,
};

impl Gpu {
    // 今描いている側（画面か、床に映る側）
    fn side(&self) -> &View {
        if self.turned { &self.low } else { &self.view }
    }

    // 絵の 1 画素が、1m 先で何 m になるか
    fn pitch(&self) -> f32 {
        let view = self.side();
        2.0 / (view.right[3] * view.size[0])
    }

    // 画面の上の位置と 1/z。目の近くか後ろなら None
    fn project(&self, camera: &Camera, p: Vec3) -> Option<(f32, f32, f32)> {
        let (d, [width, height, ..]) = (p - camera.eye, self.side().size);
        let z = d.dot(camera.forward);
        let scale = 1.0 / (z * self.pitch());
        (z >= NEAR).then(|| (width * 0.5 + d.dot(camera.right) * scale, height * 0.5 - d.dot(camera.up) * scale, 1.0 / z))
    }

    // 球が画面に掛かるか
    fn sees(&self, camera: &Camera, center: Vec3, reach: f32) -> bool {
        let (d, view) = (center - camera.eye, self.side());
        let z = d.dot(camera.forward);
        let inside = |axis: Vec3, scale: f32| d.dot(axis).abs() * scale - z <= reach * (1.0 + scale * scale).sqrt();
        z + reach >= NEAR && inside(camera.right, view.right[3]) && inside(camera.up, view.up[3])
    }

    // 一瞬の明かりを、見る側と、床に映る側に入れる
    fn kindle(&mut self) {
        let (mut rows, mut dark) = ([[0.0; 4]; LAMPS * 2], [0.0, 0.0, 0.0, -1.0]);
        for (i, lamp) in self.lamps.iter().enumerate() {
            rows[i * 2] = rgba(lamp.at, lamp.size);
            rows[i * 2 + 1] = rgba(lamp.power, 1.0 / lamp.limit().max(1e-6));
            // 物の陰を調べてあるのは、爆発の光だけ
            if let Some(shade) = &lamp.dark {
                dark = rgba(shade.at(), i as f32);
                let far: Vec<u16> = shade.far().iter().map(|far| half_float(*far)).collect();
                self.ctx.queue.write_texture(
                    self.ctx.dark.as_image_copy(),
                    cast_slice(&far),
                    w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ROUND as u32 * 2), rows_per_image: None },
                    self.ctx.dark.size(),
                );
            }
        }
        for view in [&mut self.view, &mut self.low] {
            (view.lamps, view.dark, view.noise[2]) = (rows, dark, self.lamps.len() as f32);
        }
        self.lamps.clear();
    }

    // 銃口の火
    fn burst(&mut self, burst: Burst, power: f32) {
        let ((x, y), (a, b), (c, d)) = (burst.at, burst.across, burst.down);
        self.effects.push(Kind::Flash, Stroke { rect: square((x, y), burst.reach), a: [x, y, burst.near, power.clamp(0.0, 1.0)], b: [a, b, c, d], c: [burst.level() as f32, 0.0, 0.0, 0.0] });
    }
}

fn square((x, y): (f32, f32), size: f32) -> [f32; 4] {
    [x - size, y - size, x + size, y + size]
}

// 光は 1 画素で表せる明るさまで、混ぜる色は 3 乗根で送る
fn ink(color: Vec3, light: bool) -> [f32; 4] {
    let most = |v: f32| v.min(varm::light::MAX);
    rgba(if light { v3(most(color.x), most(color.y), most(color.z)) } else { root(color) }, 0.0)
}

impl Draw for Gpu {
    fn quality(&mut self, filter: bool, fine: bool, glow: bool) {
        (self.filter, self.fine, self.glow) = (filter, fine, glow);
    }

    fn grade(&mut self, grade: Grade) {
        let [r, g, b] = grade.color.map(|v| v / 255.0);
        self.view.grade = [r, g, b, grade.mix];
        self.view.scope[..2].copy_from_slice(&[grade.flash, grade.scope]);
        self.view.noise[3] = 1.0;
        self.look(opening::LOOK);
    }

    fn haze(&mut self, share: f32) {
        self.haze = share;
    }

    fn lamps(&mut self, mut lamps: Vec<Lamp>) {
        lamps.truncate(LAMPS);
        self.lamps = lamps;
    }

    fn clock(&mut self, seconds: f32) {
        self.clock = seconds;
    }

    fn begin(&mut self, scene: &Scene, camera: &Camera, zoom: f32, _: &impl Workers) {
        if self.map.as_ref().is_none_or(|map| map.key != scene.faces.as_ptr() as usize) {
            self.map = Some(Map::new(&self.ctx, scene));
            self.people = People::new(&self.ctx);
        }
        let Gpu { ctx, map: Some(map), targets, .. } = self else { return };
        self.active = true;
        let (wide, tall) = targets.drawn;
        let half = (HALF_WIDTH / zoom, HALF_WIDTH / zoom * tall as f32 / wide as f32);
        self.view = View {
            eye: rgba(camera.eye, 0.0),
            right: rgba(camera.right, 1.0 / half.0),
            up: rgba(camera.up, 1.0 / half.1),
            forward: rgba(camera.forward, 0.0),
            size: [wide as f32, tall as f32, targets.cells.0 as f32, targets.cells.1 as f32],
            scope: [0.0, 0.0, targets.size.0 as f32, targets.size.1 as f32],
            noise: [(self.seed >> 20) as f32, (self.seed >> 8 & 0xFFF) as f32, 0.0, 0.0],
            ..View::zeroed()
        };
        self.view.floor[3] = map.fog(ctx, scene, camera, half, self.haze) as u8 as f32;
        // 床に映る側。床より下の物は描かない
        let rough = targets.floors.size();
        self.mirror = map.scout.look(scene, camera, half.1, (rough.width as usize, rough.height as usize)).map(|(below, floor, which, power)| {
            ctx.queue.write_texture(
                targets.floors.as_image_copy(),
                &map.scout.seen(),
                w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(rough.width), rows_per_image: None },
                rough,
            );
            self.view.floor[..2].copy_from_slice(&[which as f32, power]);
            self.low = View {
                eye: rgba(below.eye, 0.0),
                right: rgba(below.right, 1.0 / half.0),
                up: rgba(below.up, 1.0 / half.1),
                forward: rgba(below.forward, floor),
                size: [targets.low.0 as f32, targets.low.1 as f32, 0.0, 0.0],
                ..View::zeroed()
            };
            below
        });
        if !scene.air.twigs.list.is_empty() {
            let pitch = 2.0 / (self.view.right[3] * wide as f32);
            self.sprigs.gather(ctx, &scene.air.twigs, &Stand::new(scene, camera, (wide, tall), pitch, &self.lamps, self.clock));
        }
        self.kindle();
        self.look(Look::default());
    }

    fn settled(&self) -> bool {
        !self.people.waiting()
    }

    fn mark(&mut self, face: usize, mark: Mark) {
        if let Some(map) = &mut self.map {
            map.mark(&self.ctx, face, mark);
        }
    }

    fn size_at(&self, camera: &Camera, p: Vec3, size: f32) -> Option<f32> {
        let z = (p - camera.eye).dot(camera.forward);
        let side = (p - camera.eye).dot(camera.right).abs();
        (z > -size && side < z.max(0.0) / self.side().right[3] + size * 1.5).then(|| size / (z.max(NEAR) * self.pitch()))
    }

    fn fine(&mut self, mesh: &Mesh) -> bool {
        mesh.atlas.as_ref().is_none_or(|atlas| self.people.ready(&self.ctx, atlas))
    }

    fn mesh(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow) {
        self.bent(camera, mesh, bone, colors, glow, None);
    }

    fn bent(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow, shape: Option<(&dyn Shape, f32)>) {
        let right = if bone.mirror { -bone.right } else { bone.right };
        let middle = bone.at + right * mesh.middle.x + bone.up * mesh.middle.y + bone.forward * mesh.middle.z;
        if !mesh.faces.is_empty() && self.sees(camera, middle, mesh.reach + shape.map_or(0.0, |(_, slack)| slack)) {
            self.people.add(&self.ctx, self.turned as usize, camera.flipped(), mesh, bone, colors, glow, shape.map(|(shape, _)| shape));
        }
    }

    fn meshes(&mut self, _: &Camera, _: &impl Workers) {}

    fn mirror(&self, _: &Camera) -> Option<Camera> {
        self.mirror
    }

    fn turn(&mut self) {
        self.turned = !self.turned;
    }

    // 隠れるかは、GPU が 1 画素ずつ比べる
    fn hidden(&self, _: &Camera, _: Vec3, _: Vec3) -> bool {
        false
    }

    fn shows(&self, camera: &Camera, _: usize, min: Vec3, max: Vec3) -> bool {
        self.sees(camera, (min + max) * 0.5, (max - min).length() * 0.5)
    }

    fn shade(&mut self, _: &Camera, shade: &Shade) {
        let (sheet, (wide, tall)) = (self.sheets, shade.size);
        if sheet == SHEETS || self.shades.len() + shade.faces.len() > SHADES {
            return;
        }
        self.ctx.queue.write_texture(
            w::TexelCopyTextureInfo { origin: w::Origin3d { x: 0, y: 0, z: sheet as u32 }, ..self.ctx.shadows.as_image_copy() },
            cast_slice(&shade.keep[..]),
            w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(wide as u32 * 4), rows_per_image: None },
            extent(wide, tall),
        );
        self.sheets += 1;
        self.shades.extend(shade.faces.iter().map(|face| Shadow {
            corner: rgba(shade.corner, *face as f32),
            across: rgba(shade.across, sheet as f32),
            down: rgba(shade.down, 0.0),
            size: [wide as f32, tall as f32, 0.0, 0.0],
        }));
    }

    fn disc(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, light: bool) {
        let Some((x, y, near)) = self.project(camera, at) else { return };
        let size = (radius * near / self.pitch()).clamp(0.7, self.view.size[1]);
        // 壁や床にめり込む所は、だんだん薄くする
        let soft = radius.min(0.5) * if light { 0.5 } else { 0.25 };
        self.effects.push(Kind::Blot, Stroke { rect: square((x, y), size), a: [x, y, size, near], b: [1.0 / (near * near * soft), cover, light as u8 as f32, 0.0], c: ink(color, light) });
    }

    fn motes(&mut self, camera: &Camera, motes: &[Mote]) {
        let [width, height, ..] = self.side().size;
        for mote in motes {
            let Some((x, y, near)) = self.project(camera, mote.at) else { continue };
            // 1 画素ほどより小さい粒は、大きさの代わりに薄くする
            let size = mote.radius * near / self.pitch();
            let cover = mote.cover * (size * size / (LEAST * LEAST)).min(1.0);
            let size = size.max(LEAST);
            if cover > 0.01 && x > 0.0 && y > 0.0 && x < width && y < height {
                let stroke = Stroke { rect: square((x, y), size), a: [x, y, size, near], b: [0.0, cover, mote.light as u8 as f32, 0.0], c: ink(mote.color, mote.light) };
                if self.turned { self.effects.glints.push(stroke) } else { self.effects.push(Kind::Mote, stroke) }
            }
        }
    }

    fn puffs(&mut self, camera: &Camera, puffs: &[Puff], core: Option<&Core>) {
        let [width, height, ..] = self.view.size;
        if let Some(stack) = Stack::new(camera, puffs, core, (width, height), self.pitch(), |p| self.project(camera, p)) {
            self.effects.heap(&self.targets, &stack, core, camera.eye.y);
        }
    }

    fn streak(&mut self, camera: &Camera, from: Vec3, to: Vec3, width: f32, color: Vec3) {
        // 目の後ろに回る端は、目の前で切る
        let deep = |p: Vec3| (p - camera.eye).dot(camera.forward);
        let limit = NEAR * 1.01;
        let cut = |p: Vec3, other: Vec3| if deep(p) >= limit { p } else { p + (other - p) * ((limit - deep(p)) / (deep(other) - deep(p))) };
        if deep(from).max(deep(to)) < limit {
            return;
        }
        let (Some(a), Some(b)) = (self.project(camera, cut(from, to)), self.project(camera, cut(to, from))) else { return };
        let half = (width * self.view.size[1]).max(1.1);
        let rect = [a.0.min(b.0) - half, a.1.min(b.1) - half, a.0.max(b.0) + half, a.1.max(b.1) + half];
        self.effects.push(Kind::Trail, Stroke { rect, a: [a.0, a.1, a.2, half], b: [b.0, b.1, b.2, 0.0], c: ink(color, true) });
    }

    fn flash(&mut self, at: (f32, f32), size: f32, turn: f32, power: f32) {
        let [width, height, ..] = self.view.size;
        self.burst(Burst::held((width, height), at, size, turn), power);
    }

    fn blaze(&mut self, camera: &Camera, at: Vec3, way: Vec3, size: f32, turn: f32, power: f32) {
        let Some(place) = self.project(camera, at) else { return };
        let size = (size * place.2 / self.pitch()).clamp(1.5, self.view.size[1]);
        self.burst(Burst::seen(camera, place, way, size, turn), power);
    }

    fn held(&mut self, gun: &Held, shift: (f32, f32), zoom: f32, shine: &Shine, turn: u8) {
        let ([width, height, ..], sprite) = (self.view.size, &gun.sprite);
        let scale = height * zoom / sprite.unit;
        let (wide, tall) = (sprite.width as f32, sprite.height as f32);
        let label = sprite.disc.as_ref().map_or([0.0; 4], |disc| {
            let (w, h) = (disc.width as f32, disc.height as f32);
            [disc.left as f32 / wide, disc.top as f32 / tall, wide / w, tall / h]
        });
        let all = v3(shine.all.x.min(3.0), shine.all.y.min(3.0), shine.all.z.min(3.0));
        self.effects.hold(&self.ctx, gun, turn, Grip {
            place: [width * 0.5 + sprite.at.0 * scale + shift.0 * height, height * 0.5 + sprite.at.1 * scale + shift.1 * height, 1.0 / (wide * scale), 1.0 / (tall * scale)],
            label,
            tint: rgba(v3(all.x.max(0.0).cbrt(), all.y.max(0.0).cbrt(), all.z.max(0.0).cbrt()), 0.0),
            weights: shine.weights().map(|weight| rgba(weight, 0.0)),
        });
    }
}
