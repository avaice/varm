// マップを描く。行ごとに「どの面が見えるか」の区間（sight）を求めてから塗るので、隠れる画素は塗らない
use crate::air::{self, Mist};
use crate::lanes::{Aligned, Job, Lanes};
use crate::closeup::Closeups;
use crate::dome;
use crate::light::pack;
use crate::math::{Camera, Vec3, small};
use crate::mirror::Mirror;
use crate::figure::Batch;
use crate::flare::{Kindle, LAMPS, Lamp, bulbs};
use crate::model::{Bone, Glow, Mesh, Shape};
use crate::motes::Mote;
use crate::puff::{Core, Puff};
use crate::held::{Held, Mixed, Shine};
use crate::objects::Props;
use crate::scene::Scene;
use crate::shade::Shade;
use crate::sight::{Border, FOG, FOGS, KEEP, Linear, SKY, Setup, Shapes, Sight, Soften, WALL, stretches};
use crate::simd::Cpu;
use crate::store::{SUB, Store};
use crate::surface::{DENSITY, LEVELS, Mark, PAGE_BITS};
use crate::twigs::Canopy;
use crate::work::{BAND, Workers};
use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

pub const HALF_WIDTH: f32 = 1.2572; // 横の視野の半分の tan。横は画面の比に関係なく 103 度

// 縦の視野の半分の tan
pub fn half_height(width: usize, height: usize) -> f32 {
    HALF_WIDTH * height as f32 / width.max(1) as f32
}

// 描く先の画素。ふだんは自分で持ち、Renderer::on の間だけ、借りた画面を指す
#[derive(Default)]
pub struct Canvas {
    own: Aligned,
    lent: Option<(*mut u32, usize, usize)>, // 場所、長さ、1 行の画素の数
}

// 借りている間は、ほかからは触れない
unsafe impl Send for Canvas {}
unsafe impl Sync for Canvas {}

impl Canvas {
    // 自分で持つ画素の数を決める。借りている間は、何もしない
    pub(crate) fn fit(&mut self, len: usize) {
        if self.lent.is_none() {
            self.own.resize(len);
        }
    }
}

impl core::ops::Deref for Canvas {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        match self.lent {
            Some((at, len, _)) => unsafe { core::slice::from_raw_parts(at, len) },
            None => &self.own,
        }
    }
}

impl core::ops::DerefMut for Canvas {
    fn deref_mut(&mut self) -> &mut [u32] {
        match self.lent {
            Some((at, len, _)) => unsafe { core::slice::from_raw_parts_mut(at, len) },
            None => &mut self.own,
        }
    }
}

// ゲームとオープニングが共用する描画命令。OS 版では従来の Renderer に静的に解決する。
pub trait Draw {
    // 次の begin で、手に持った物の裏に隠れて見えない所を塗らないようにする。同じ値で held を呼ぶこと
    fn covered(&mut self, _gun: &Held, _shift: (f32, f32), _zoom: f32) {}
    fn haze(&mut self, share: f32); // 次の begin で、霞の濃さに掛ける割合
    fn lamps(&mut self, lamps: Vec<Lamp>); // 次の begin から始まる絵の間だけ点く明かり
    fn clock(&mut self, seconds: f32); // 次の begin から始まる絵の時刻。風の揺れに使う
    fn begin(&mut self, scene: &Scene, camera: &Camera, zoom: f32, workers: &impl Workers);
    fn settled(&self) -> bool { true }
    fn quality(&mut self, _filter: bool, _fine: bool, _glow: bool) {}
    fn grade(&mut self, _grade: crate::post::Grade) {}
    fn mark(&mut self, face: usize, mark: Mark);
    fn size_at(&self, camera: &Camera, p: Vec3, size: f32) -> Option<f32>;
    fn fine(&mut self, _mesh: &Mesh) -> bool { true } // 一番細かい形の絵が使えるか
    fn mesh(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow);
    fn bent(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow, shape: Option<(&dyn Shape, f32)>);
    fn meshes(&mut self, camera: &Camera, workers: &impl Workers);
    // 床に映る側の目。映る床が見えていなければ None。turn で描く先を替えて、同じ物をもう一度描く
    fn mirror(&self, _camera: &Camera) -> Option<Camera> { None }
    fn turn(&mut self) {}
    fn hidden(&self, camera: &Camera, min: Vec3, max: Vec3) -> bool;
    fn shows(&self, camera: &Camera, face: usize, min: Vec3, max: Vec3) -> bool; // 面の、箱に入る所が見えているか
    fn shade(&mut self, camera: &Camera, shade: &Shade);
    fn disc(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, light: bool);
    fn shroud(&mut self, _core: &Core) {} // 煙を、begin の前に知らせておく。CPU 描画では、隠れる物を描かずに済み、煙の手前の人物の輪郭もなめらかになる
    fn puffs(&mut self, camera: &Camera, puffs: &[Puff], core: Option<&Core>); // ひと続きの、爆発の煙と炎か、煙玉の煙
    fn streak(&mut self, camera: &Camera, from: Vec3, to: Vec3, width: f32, color: Vec3);
    fn flash(&mut self, at: (f32, f32), size: f32, turn: f32, power: f32); // 手に持った銃の火
    fn blaze(&mut self, camera: &Camera, at: Vec3, way: Vec3, size: f32, turn: f32, power: f32); // ほかの人の銃の火
    fn motes(&mut self, camera: &Camera, motes: &[Mote]);
    fn held(&mut self, gun: &Held, shift: (f32, f32), zoom: f32, shine: &Shine, turn: u8);
}

impl Draw for Renderer {
    fn covered(&mut self, gun: &Held, shift: (f32, f32), zoom: f32) { Renderer::covered(self, gun, shift, zoom) }
    fn haze(&mut self, share: f32) { self.mist.share = Some(share) }
    fn lamps(&mut self, lamps: Vec<Lamp>) { Renderer::lamps(self, lamps) }
    fn clock(&mut self, seconds: f32) { self.clock = seconds }
    fn begin(&mut self, scene: &Scene, camera: &Camera, zoom: f32, workers: &impl Workers) {
        self.half = half_height(self.width, self.height) / zoom;
        self.draw(scene, camera, workers);
    }
    fn settled(&self) -> bool { Renderer::settled(self) }
    fn mark(&mut self, face: usize, mark: Mark) { Renderer::mark(self, face, mark) }
    fn size_at(&self, camera: &Camera, p: Vec3, size: f32) -> Option<f32> { Renderer::size_at(self, camera, p, size) }
    fn fine(&mut self, mesh: &Mesh) -> bool { Renderer::fine(self, mesh) }
    fn mesh(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow) { Renderer::mesh(self, camera, mesh, bone, colors, glow) }
    fn bent(&mut self, camera: &Camera, mesh: &Mesh, bone: &Bone, colors: &[Vec3], glow: &Glow, shape: Option<(&dyn Shape, f32)>) { Renderer::bent(self, camera, mesh, bone, colors, glow, shape) }
    fn meshes(&mut self, camera: &Camera, workers: &impl Workers) { Renderer::meshes(self, camera, workers) }
    fn mirror(&self, camera: &Camera) -> Option<Camera> { Renderer::mirror(self, camera) }
    fn turn(&mut self) { Renderer::turn(self) }
    fn hidden(&self, camera: &Camera, min: Vec3, max: Vec3) -> bool { Renderer::hidden(self, camera, min, max) }
    fn shows(&self, camera: &Camera, face: usize, min: Vec3, max: Vec3) -> bool { Renderer::shows(self, camera, face, min, max) }
    fn shade(&mut self, camera: &Camera, shade: &Shade) { Renderer::shade(self, camera, shade) }
    fn disc(&mut self, camera: &Camera, at: Vec3, radius: f32, color: Vec3, cover: f32, light: bool) { Renderer::disc(self, camera, at, radius, color, cover, light) }
    fn shroud(&mut self, core: &Core) { Renderer::shroud(self, core) }
    fn puffs(&mut self, camera: &Camera, puffs: &[Puff], core: Option<&Core>) { Renderer::puffs(self, camera, puffs, core) }
    fn streak(&mut self, camera: &Camera, from: Vec3, to: Vec3, width: f32, color: Vec3) { Renderer::streak(self, camera, from, to, width, color) }
    fn flash(&mut self, at: (f32, f32), size: f32, turn: f32, power: f32) { Renderer::flash(self, at, size, turn, power) }
    fn blaze(&mut self, camera: &Camera, at: Vec3, way: Vec3, size: f32, turn: f32, power: f32) { Renderer::blaze(self, camera, at, way, size, turn, power) }
    fn motes(&mut self, camera: &Camera, motes: &[Mote]) { Renderer::motes(self, camera, motes) }
    fn held(&mut self, gun: &Held, shift: (f32, f32), zoom: f32, shine: &Shine, turn: u8) { Renderer::held(self, gun, shift, zoom, shine, turn) }
}

pub struct Renderer {
    pub width: usize,
    pub height: usize,
    pub cpu: Cpu,
    pub filter: bool, // 模様を、周りの 4 点を混ぜて塗る。外すと一番近い 1 点で塗る
    pub sharp: bool,  // 人物の輪郭をなめらかにする
    pub all: bool, // 見える面の一覧を使わずに、全部の面を調べる
    pub half: f32, // 縦の視野の半分の tan
    pub texels: usize, // 1 枚の間に作る、面の絵の画素の数の目安
    pub pixels: Canvas, // 色は light::encode した値で、上の 8 ビットは、霞を掛けるのに使う奥行きの番号（air::code）。1 行は stride() 画素
    pub(crate) sight: Sight,
    pub(crate) shapes: Shapes,
    pub(crate) store: Store,
    pub(crate) mirror: Mirror, // 床に映る側
    pub(crate) mist: Mist, // 空気に散る光
    pub(crate) lamps: Vec<Lamp>, // この絵の間だけ点く明かり
    coming: Vec<Lamp>, // 次の絵で点く明かり
    pub(crate) airy: bool, // 人物の後に、煙や火を重ねる
    pub(crate) props: Option<Box<Props>>, // 使っている間だけ None
    pub(crate) fogs: Vec<Core>, // 次の絵に出る、向こうの見えない煙
    pub clock: f32, // 絵の時刻（秒）
    pub(crate) canopy: Canopy, // 今の絵で見える枝先
    pub(crate) leaves: Option<Arc<air::Air>>, // それがまだ描かれていなければ、枝先の絵の持ち主
    pub(crate) batch: Batch,
    pub(crate) held: Vec<Mixed>, // 手に持った物の、今の明るさで混ぜた絵。新しい順
    pub(crate) closeups: Closeups, // 目の前の人物に使う、細かい模様
    pub(crate) past: Option<(Camera, f32)>, // 前の絵の、目と視野
    rush: u32, // 面の絵を急いで作る、残りの枚数
}

// 目が離れた所へ飛んだとき（場面の切り替わりや、死んで味方の目に移ったとき）は、何枚かの間だけ面の絵を急いで作る。
// 1 枚は少し長くかかるが、全部の景色が替わる瞬間なので目立たず、ぼやけた景色が長く見えるよりよい
const LEAP: f32 = 2.0; // 1 枚の間にこれより遠くへ動いたら、飛んだとみなす（m）
const RUSH: (u32, usize) = (6, 350_000); // 続ける枚数と、その間に 1 枚で作る画素の数

impl Renderer {
    // limit は、面の絵に使うメモリの目安（byte）
    pub fn new(scene: &Scene, width: usize, height: usize, limit: usize) -> Renderer {
        let cpu = Cpu::detect();
        let mut renderer = Renderer {
            width: 0,
            height: 0,
            cpu,
            filter: true,
            sharp: true,
            all: false,
            half: 0.0,
            texels: 50_000,
            pixels: Canvas::default(),
            sight: Sight::new(scene.faces.len()),
            shapes: Shapes::new(scene),
            store: Store::new(scene, limit, cpu),
            mirror: Mirror::new(scene),
            mist: Mist::default(),
            lamps: Vec::new(),
            coming: Vec::new(),
            airy: false,
            props: Some(Box::new(Props::new())),
            fogs: Vec::new(),
            clock: 0.0,
            canopy: Canopy::default(),
            leaves: None,
            batch: Batch::default(),
            held: Vec::new(),
            closeups: Closeups::new(limit),
            past: None,
            rush: 0,
        };
        renderer.resize(width, height);
        renderer
    }

    // width は 4 の倍数
    pub fn resize(&mut self, width: usize, height: usize) {
        assert!(width % 4 == 0 && width < u16::MAX as usize);
        (self.width, self.height) = (width, height);
        self.half = half_height(width, height);
        self.sight.resize(width, height);
        self.mirror.resize(width, height); // 自分の画素は、描くときに作る
    }

    // 画面の中心から見た 1 画素あたりの傾き
    pub(crate) fn pitch(&self) -> f32 {
        self.half * 2.0 / self.height as f32
    }

    // pixels の 1 行の画素の数
    pub fn stride(&self) -> usize {
        self.pixels.lent.map_or(self.width, |(_, _, stride)| stride)
    }

    // out（1 行 stride 画素）に直接描けるか。SIMD の命令のため、行の始まりが 16 の倍数の場所になければならない
    pub fn fits(&self, out: &[u32], stride: usize) -> bool {
        out.as_ptr() as usize % 16 == 0 && stride % 4 == 0 && stride >= self.width && out.len() >= stride * (self.height - 1) + self.width
    }

    // work の間、自分の画素の代わりに out に直接描く。画素を 2 か所に持たずに済む分、速い。fits でなければならない
    pub fn on<R>(&mut self, out: &mut [u32], stride: usize, work: impl FnOnce(&mut Renderer) -> R) -> R {
        assert!(self.fits(out, stride));
        self.pixels.lent = Some((out.as_mut_ptr(), out.len(), stride));
        let result = work(self);
        self.pixels.lent = None;
        result
    }

    // 画素ごとの、見えている面の番号
    pub fn owners(&self) -> Vec<u16> {
        self.sight.rows.iter().flat_map(|row| stretches(row)).flat_map(|(from, to, face)| core::iter::repeat_n(face as u16, to - from)).collect()
    }

    pub fn memory(&self) -> usize {
        self.store.memory()
    }

    // 見えている所が、全部できあがっているか
    pub fn settled(&self) -> bool {
        self.store.settled() && self.closeups.settled() && !self.sight.skipped && !self.mirror.sight.skipped
    }

    // 次の絵の間だけ点く明かり。draw の前に呼ぶ
    pub fn lamps(&mut self, mut lamps: Vec<Lamp>) {
        lamps.truncate(LAMPS);
        self.coming = lamps;
    }

    // 面に弾痕を付ける
    pub fn mark(&mut self, face: usize, mark: Mark) {
        self.store.mark(face, mark);
    }

    // 見える面の区間を求める
    fn look(&mut self, scene: &Scene, camera: &Camera) {
        // 見える面の一覧があれば、その中の面だけ調べる
        let listed = scene.visible(camera.eye).filter(|_| !self.all);
        self.sight.half = self.half;
        self.sight.look(scene, &self.shapes, camera, listed);
    }

    pub fn draw(&mut self, scene: &Scene, camera: &Camera, workers: &impl Workers) {
        self.store.begin();
        self.closeups.begin();
        self.lamps = core::mem::take(&mut self.coming);
        self.airy = !(self.lamps.is_empty() && self.fogs.is_empty());
        self.batch.clear();
        // 目が動いている間は、小さな物が見えるようになるのが何枚か遅れてもよい
        let past = self.past.replace((*camera, self.half));
        let hurry = past != Some((*camera, self.half));
        self.sight.hurry = hurry;
        let leapt = past.is_none_or(|(old, _)| (old.eye - camera.eye).length() > LEAP || old.forward.dot(camera.forward) < 0.3);
        self.rush = if leapt { RUSH.0 } else { self.rush.saturating_sub(1) };
        let (width, height, pitch) = (self.width, self.height, self.pitch());
        self.sight.screens.clear();
        self.sight.screens.extend(self.fogs.drain(..).filter_map(|core| core.screen(camera, width, height, pitch)).take(FOGS));
        self.look(scene, camera);
        self.sight.shut.clear();
        self.sprout(scene, camera);
        let half = (self.half * width as f32 / height as f32, self.half);
        self.mist.begin(scene, camera, half);
        let bulbs = bulbs(&self.lamps, camera, half, (width, height));
        let floor = self.mirror.choose(&self.sight, camera);
        self.pixels.fit(self.width * self.height);
        let stride = self.stride();
        let mut pixels = core::mem::take(&mut self.pixels);
        let mut late = core::mem::take(&mut self.mirror.late);
        late.clear();
        late.resize(self.height, false);
        workers.each(pixels.chunks_mut(stride * BAND).zip(late.chunks_mut(BAND)).enumerate().collect(), |(band, (pixels, late))| {
            let (sight, lit) = (&self.sight, bulbs.iter().any(|bulb| bulb.reaches(band)));
            self.cpu.run(Paint { sight, store: &self.store, mirror: floor.map(|_| &self.mirror), scene, camera, smooth: self.filter, turned: false, blend: !lit, top: band * BAND, stride, pixels, late });
            if lit {
                self.cpu.run(Kindle { scene, sight, bulbs: &bulbs, band, stride, pixels });
                self.cpu.run(Soften { sight, top: band * BAND, stride, pixels, late });
            }
        });
        // 帯の境目のふちは、上下の帯がそろってから混ぜる
        for y in (BAND..self.height).step_by(BAND).filter(|y| !late[y - 1] && !late[*y]) {
            let (above, below) = pixels.split_at_mut(y * stride);
            self.cpu.run(Border { sight: &self.sight, y, above: &mut above[(y - 1) * stride..], below });
        }
        self.pixels = pixels;
        self.mirror.late = late;
        match floor {
            Some(floor) => self.reflect(scene, camera, floor, hurry, workers),
            None => self.mirror.sight.skipped = false,
        }
        let texels = if self.rushing() { self.texels.max(RUSH.1) } else { self.texels };
        self.store.fill(scene, texels, self.cpu, workers);
    }

    // 今描いた絵で、面の絵を急いで作ったか。1 枚が長くかかっても、描く大きさは変えなくてよい
    pub fn rushing(&self) -> bool {
        self.rush > 0
    }

}

// 絵は描かずに、どこが見えるかだけを調べる。光を焼く前のマップで使う
pub struct Scout {
    sight: Sight,
    shapes: Shapes,
}

impl Scout {
    // half は、縦の視野の半分の tan
    pub fn new(scene: &Scene, width: usize, height: usize, half: f32) -> Scout {
        let mut sight = Sight::new(scene.faces.len());
        sight.resize(width, height);
        sight.half = half;
        Scout { sight, shapes: Shapes::new(scene) }
    }

    // camera から見えている面の印を、bits（面 1 つが 1 ビット）に足す。
    // 見えている所は、面の番号と、面の上の位置（m）にして、間引いて spot に渡す
    pub fn seen(&mut self, scene: &Scene, camera: &Camera, bits: &mut [u32], mut spot: impl FnMut(usize, f32, f32)) {
        const GAP: usize = 6; // 調べる画素と行の間隔
        self.sight.look(scene, &self.shapes, camera, None);
        self.sight.spot(bits);
        for y in (0..self.sight.height).step_by(GAP) {
            for (from, to, face) in stretches(&self.sight.rows[y]).filter(|(from, to, face)| from < to && *face < FOG as usize) {
                let setup = &self.sight.setups[face];
                let [w, s, t] = [setup.w, setup.s, setup.t].map(|line| line.row(y));
                for x in (from..to).step_by(GAP).chain([to - 1]) {
                    let at = |(first, step): (f32, f32)| first + step * x as f32;
                    spot(face, at(s) / at(w), at(t) / at(w));
                }
            }
        }
    }
}

// 1 つの帯（BAND 行）を塗る
pub(crate) struct Paint<'a> {
    pub sight: &'a Sight,
    pub store: &'a Store,
    pub mirror: Option<&'a Mirror>, // 床に景色が映るとき
    pub scene: &'a Scene,
    pub camera: &'a Camera,
    pub smooth: bool,
    pub turned: bool, // 床に映る側か
    pub blend: bool, // 面のふちをなめらかにする。明かりが当たる帯では、当てた後にする
    pub top: usize,
    pub stride: usize,
    pub pixels: &'a mut [u32],
    // 行ごとの、景色の映る床が見えるか。その床の画素には、奥行きの番号の代わりに、つやの強さを入れておく。
    // そういう行のふちは、景色を足した後（Renderer::polish）でなめらかにする。床に映る側では使わない
    pub late: &'a mut [bool],
}

const COLOR: i32 = 0xFF_FFFF; // 画素のうち、色のビット

impl Job for Paint<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        if self.smooth { self.rows::<L, true>() } else { self.rows::<L, false>() }
    }
}

impl Paint<'_> {
    #[inline(always)]
    fn rows<L: Lanes, const SMOOTH: bool>(self) {
        let Paint { sight, store, mirror, scene, camera, turned, blend, top, stride, pixels, late, .. } = self;
        let (pitch, width, height) = (sight.pitch(), sight.width as f32, sight.height as f32);
        let mut brush = Brush::<L, SMOOTH>::new(store);
        let domes = store.dome().then(|| domes(camera, pitch, width, height));
        for (i, y) in (top..sight.height.min(top + BAND)).enumerate() {
            let line = &mut pixels[i * stride..][..sight.width];
            let row = &sight.rows[y][..];
            let mut glossy = false;
            let mut cuts = None; // この行での、空の絵の面の区切り
            for (from, to, face) in stretches(row) {
                if face == WALL as usize {
                    // 画面では、この後ろに隠れる所。床に映る側では、ぼかすときに混ざるので消しておく
                    if turned {
                        line[from..to].fill(0);
                    }
                    continue;
                }
                if (FOG as usize..WALL as usize).contains(&face) {
                    // 煙を重ねるとき、下の色は使わない。手前の物のふちに混ざる分だけ、近い色にしておく
                    line[from..to].fill(sight.screens[face - FOG as usize].color);
                    continue;
                }
                if face == SKY as usize && domes.is_none() {
                    let across = camera.up * ((height * 0.5 - y as f32) * pitch) + camera.forward;
                    background(line, from, to, scene, |x| camera.right * ((x as f32 - width * 0.5) * pitch) + across);
                    continue;
                }
                let floor = mirror.is_some_and(|mirror| mirror.shows(face));
                glossy |= floor;
                let veil = if floor { Veil::Gloss } else if face == SKY as usize { Veil::Sky } else { Veil::Depth };
                let mut at = from;
                while at < to {
                    let (setup, face, end) = match &domes {
                        Some(domes) if face == SKY as usize => {
                            let cuts = cuts.get_or_insert_with(|| sides(camera, pitch, width, height, y));
                            let (end, side) = cuts.iter().find(|(end, _)| *end > at).copied().unwrap_or((to, 0));
                            (&domes[side], store.faces + side, end.min(to))
                        }
                        _ => (&sight.setups[face], face, to),
                    };
                    unsafe { brush.texture(setup, face, line, y, (at, end), veil) };
                    at = end;
                }
            }
            if glossy {
                late[i] = true;
            }
            if blend {
                sight.soften::<L>(top, i, stride, pixels, late);
            }
        }
    }
}

// 画素の上の 8 ビットに入れるもの
#[derive(Clone, Copy, PartialEq)]
enum Veil {
    Depth, // 面の奥行きの番号
    Sky,
    Gloss, // ページにある、つやの強さ
}

const LEAVES: usize = 64; // 帯ごとに覚えておくページの数
const AHEAD: usize = 4; // 模様は、この行数だけ先で読む所を、先に運び始める
const SHIFT: u32 = PAGE_BITS + SUB; // 面の絵の上の位置から、ページの番号を取り出すときにずらす数

// 塗るのに使うページ 1 枚
struct Leaf<L: Lanes> {
    spot: u32,  // 段と、その中の縦横の番号
    face: u32,  // 面の番号。まだ作っていなくて粗い段で代わりをしていれば、その差の 65536 倍を足したもの
    up: u32,    // 粗い段との差
    lacking: usize, // 粗い段で代わりをしているときの、本当のページの番号（Store::lacked）
    corner: (i32, i32), // 左上の、up を掛けた後の位置
    above: *const u32,
    below: *const u32,
    wide: i32,   // 1 行の画素の数
    start: L::V, // corner を、sample の at の形にしたもの
    limit: L::V,
    stride: L::V,
}

// 1 つの帯を塗る筆
struct Brush<'a, L: Lanes, const SMOOTH: bool> {
    store: &'a Store,
    order: L::Order,
    leaves: [Leaf<L>; LEAVES],
}

// 面の絵の上の位置と、1 画素ごとに進む量（小数は SUB ビット）
#[derive(Clone, Copy)]
struct Walk {
    u: i32,
    v: i32,
    du: i32,
    dv: i32,
    code: u32, // 奥行きの番号（air::codes）
    more: u32,
    ahead: u32, // AHEAD 行先までに進む画素の数（下の 16 ビットが横、上が縦）
}

impl<'a, L: Lanes, const SMOOTH: bool> Brush<'a, L, SMOOTH> {
    #[inline(always)]
    fn new(store: &'a Store) -> Self {
        let none = core::ptr::null();
        let leaves = core::array::from_fn(|_| Leaf { spot: !0, face: !0, up: 0, lacking: 0, corner: (0, 0), above: none, below: none, wide: 0, start: L::zero(), limit: L::zero(), stride: L::zero() });
        Brush { store, order: L::order(), leaves }
    }

    // 1 区間を塗る。奥行きの割り算は何画素かごとで、間は直線でつなぐ。
    // 右端の先は、次の区間が塗り直すので、4 の倍数の所まではみ出してよい。line は 16 の倍数の場所から始まり、長さは 4 の倍数
    #[inline(always)]
    unsafe fn texture(&mut self, setup: &Setup, face: usize, line: &mut [u32], y: usize, (from, to): (usize, usize), veil: Veil) {
        debug_assert!(from < to && to <= line.len() && line.len() % 4 == 0);
        let line = line.as_mut_ptr();
        let all = L::allf;
        let row = |l: Linear| (all(l.row(y).0), all(l.x), all(l.y));
        let ((w, dw, wy), (s, ds, sy), (t, dt, ty)) = (row(setup.w), row(setup.s), row(setup.t));
        // 1/z で割った、面の上の位置
        let place = |x: L::V| {
            let z = L::divf(all(1.0), L::addf(w, L::mulf(dw, x)));
            (z, L::mulf(L::addf(s, L::mulf(ds, x)), z), L::mulf(L::addf(t, L::mulf(dt, x)), z))
        };
        // 奥行きの割り算をする間隔。奥行きの変わり方が緩い区間では、広くしても 1/2 点までしかずれない
        let (at, by) = setup.w.row(y);
        let near = (at + by * small(from)).min(at + by * small(to - 1));
        let step = if by.abs() * 2048.0 <= near { 64 } else if by.abs() * 512.0 <= near { 32 } else { 16 };
        let (start, wide) = (from & !(step - 1), step as f32);
        let mut ends = L::setf([1.0, 2.0, 3.0, 4.0].map(|i| start as f32 + wide * i));
        let last = all((to - 1) as f32); // 区間の中で終える（はみ出すと、奥行きが壊れることがある）
        let mut before_x = all(from as f32);
        let (before_z, mut before_s, mut before_t) = place(before_x);
        // 奥行きの番号。空とつやでは、どこでも同じ値
        let (own, same) = (L::all32(if veil == Veil::Depth { !0 } else { 0 }), L::all32(if veil == Veil::Sky { air::code(air::SKY) as i32 } else { 0 }));
        let coded = |z: L::V| L::or(L::and(air::codes::<L>(z), own), same);
        let keep = L::all32(if veil == Veil::Gloss { !0 } else { COLOR });
        let mut before_code = coded(before_z);
        let sheet = &self.store.sheets[face];
        let (size_u, size_v) = (all(sheet.last.0), all(sheet.last.1));
        let low = L::all32(0xFFFF);
        let round = L::all32(if SMOOTH { 1 << (SUB - 8) } else { 1 << (SUB - 1) }); // 四捨五入の分。混ぜないときは半画素
        let (phase, turn_at) = (all((y % 4) as f32), L::all32(125 << 23));
        // 左端は、4 の倍数の所から塗って、はみ出した分を元に戻す
        let back = from % 4;
        let first = unsafe { line.add(from - back) };
        let kept = unsafe { L::load_a(first.cast()) };
        let mut lead = L::setf([back as f32, 0.0, 0.0, 0.0]);
        let (mut x, mut stop, mut behind) = (from - back, start + step, back as u32);
        'span: loop {
            // 区切り 4 つ分をまとめて計算する
            let at = L::minf(ends, last);
            let (z, ps, pt) = place(at);
            // 1 画素で模様がどれだけ進むかで、段を選ぶ
            let slope = |d: L::V, p: L::V, dw: L::V| L::mulf(L::subf(d, L::mulf(p, dw)), z);
            let square = |a: L::V, b: L::V| L::addf(L::mulf(a, a), L::mulf(b, b));
            let across = square(slope(ds, ps, dw), slope(dt, pt, dw));
            let (down_s, down_t) = (slope(sy, ps, wy), slope(ty, pt, wy));
            let down = square(down_s, down_t);
            let long = L::maxf(across, down);
            let short = L::maxf(L::minf(across, down), L::mulf(long, all(0.04)));
            let area = L::mulf(L::mulf(short, long), all(DENSITY * DENSITY * DENSITY * DENSITY)); // 画素の面積の 2 乗
            // log2(area) / 4 を四捨五入
            let level = L::sar32::<25>(L::sub32(area, turn_at));
            let level = L::min16(L::max16(level, L::zero()), L::all32(LEVELS as i32 - 1));
            // 段ごとの細かさでの位置を、固定小数にする
            let part = L::shl32::<23>(L::sub32(L::all32(127), level));
            let scale = L::mulf(part, all(DENSITY * (1 << SUB) as f32));
            let (limit_u, limit_v) = (L::mulf(size_u, part), L::mulf(size_v, part));
            let fixed = |p: L::V, limit: L::V| L::minf(L::maxf(L::mulf(p, scale), L::zero()), limit);
            let (u0, v0) = (fixed(L::slide(before_s, ps), limit_u), fixed(L::slide(before_t, pt), limit_v));
            let (u1, v1) = (fixed(ps, limit_u), fixed(pt, limit_v));
            let turn = L::divf(all(1.0), L::maxf(L::subf(at, L::slide(before_x, at)), all(1.0)));
            let (du, dv) = (L::mulf(L::subf(u1, u0), turn), L::mulf(L::subf(v1, v0), turn));
            // 始めと終わりで同じページにいるか
            let page = |v: L::V| L::sar32::<{ SHIFT as i32 }>(L::whole(v));
            let (column, line_v) = (page(u0), page(v0));
            let stays = L::signs(L::and(L::same32(column, page(u1)), L::same32(line_v, page(v1))));
            let spots = L::get32(L::or(L::or(column, L::shl32::<14>(line_v)), L::shl32::<28>(level)));
            // sample の at の形（16 ビットずつ、下の 7 ビットが小数）にする
            let pair = |u: L::V, v: L::V| L::or(L::and(L::shr32::<{ SUB as i32 - 7 }>(u), low), L::without(L::shl32::<{ 23 - SUB as i32 }>(v), low));
            let lead_in = |p: L::V, d: L::V| L::add32(L::whole(L::subf(p, L::mulf(d, lead))), round);
            let starts = L::get32(pair(lead_in(u0, du), lead_in(v0, dv)));
            let (iu, iv) = (L::whole(du), L::whole(dv));
            let ones = L::get32(pair(iu, iv));
            let fours = L::get32(pair(L::shl32::<2>(iu), L::shl32::<2>(iv)));
            // 4 画素の組ごとに 1 か所しか頼まないので、行ごとに 1 画素ずつ横へずらし、縦に進む模様でも、もれがないようにする
            let ahead = |down: L::V, across: L::V| L::whole(L::mulf(L::addf(L::mulf(L::mulf(down, scale), all(AHEAD as f32)), L::mulf(across, phase)), all(1.0 / (1 << SUB) as f32)));
            let aheads = L::get32(L::or(L::and(ahead(down_s, du), low), L::shl32::<16>(ahead(down_t, dv))));
            // 番号の差は、符号付きの 32 ビットからあふれるので、4 分の 1 にして計算する
            let code = coded(z);
            let first_code = L::slide(before_code, code);
            let gap = L::sub32(L::shr32::<2>(code), L::shr32::<2>(first_code));
            let mores = L::get32(L::shl32::<2>(L::whole(L::mulf(L::small(gap), turn))));
            let codes = L::get32(first_code);
            for i in 0..4 {
                let end = stop.min(to);
                let leaf = &self.leaves[slot(spots[i], face)];
                unsafe {
                    if leaf.spot == spots[i] && leaf.face == face as u32 && stays >> i & 1 != 0 {
                        let code = codes[i].wrapping_sub(mores[i].wrapping_mul(behind));
                        self.sample(leaf, line.add(x), line.add(end), L::sub16(L::all32(starts[i] as i32), leaf.start), L::all32(ones[i] as i32), L::all32(fours[i] as i32), (code, mores[i], keep), aheads[i]);
                    } else {
                        let whole = |v: L::V| L::get32(L::whole(v))[i] as i32;
                        self.stretch(face, spots[i] >> 28, line, (x.max(from), end), Walk { u: whole(u0), v: whole(v0), du: whole(du), dv: whole(dv), code: codes[i], more: mores[i], ahead: aheads[i] }, keep);
                    }
                }
                (x, behind) = (end, 0);
                stop += step;
                if x == to {
                    break 'span;
                }
            }
            (before_x, before_s, before_t, before_code) = (at, ps, pt, code);
            ends = L::addf(ends, all(wide * 4.0));
            lead = L::zero();
        }
        if back != 0 {
            unsafe {
                let mask = L::load_a(KEEP[back].0.as_ptr().cast());
                L::store_a(first.cast(), L::pick(mask, kept, L::load_a(first.cast())));
            }
        }
    }

    // x から end までを、ページの境目で区切りながら塗る。ページがまだなければ、粗い段で代わりをする
    #[inline(always)]
    unsafe fn stretch(&mut self, face: usize, level: u32, line: *mut u32, (mut x, end): (usize, usize), mut walk: Walk, keep: L::V) {
        const SIZE: i32 = 1 << SHIFT;
        let size = self.store.sheets[face].size;
        loop {
            // 計算の誤差で、面の端をわずかに越えることがある
            (walk.u, walk.v) = (walk.u.clamp(0, size.0 >> level), walk.v.clamp(0, size.1 >> level));
            let left = (end - x) as i32;
            let spot = level << 28 | ((walk.v >> SHIFT) as u32) << 14 | (walk.u >> SHIFT) as u32;
            // 今のページの中にいる画素の数
            let steps = |at: i32, step: i32| {
                if (at ^ at.wrapping_add(step.wrapping_mul(left - 1))) as u32 >> SHIFT == 0 {
                    return left;
                }
                let inside = at & SIZE - 1;
                ((if step > 0 { SIZE - 1 - inside } else { inside }) as u32 / step.unsigned_abs().max(1)) as i32 + 1
            };
            let count = left.min(steps(walk.u, walk.du)).min(steps(walk.v, walk.dv));
            let slot = slot(spot, face);
            if self.leaves[slot].spot != spot || self.leaves[slot].face & 0xFFFF != face as u32 {
                self.leaves[slot] = self.leaf(spot, face);
            }
            let leaf = &self.leaves[slot];
            let up = leaf.up;
            if up > 0 {
                self.store.lacked(leaf.lacking, count as usize);
            }
            let inside = Walk { u: (walk.u >> up) - leaf.corner.0, v: (walk.v >> up) - leaf.corner.1, du: walk.du >> up, dv: walk.dv >> up, ..walk };
            let back = x % 4;
            let round = if SMOOTH { 1 << (SUB - 8) } else { 1 << (SUB - 1) };
            let pair = |u: i32, v: i32| L::all32((v >> (SUB - 7)) << 16 | (u >> (SUB - 7)) & 0xFFFF);
            let before = |at: i32, step: i32| at.wrapping_sub(step.wrapping_mul(back as i32)).wrapping_add(round);
            let start = pair(before(inside.u, inside.du), before(inside.v, inside.dv));
            let code = walk.code.wrapping_sub(walk.more.wrapping_mul(back as u32));
            unsafe {
                let first = line.add(x - back);
                let kept = L::load_a(first.cast());
                self.sample(leaf, first, line.add(x + count as usize), start, pair(inside.du, inside.dv), pair(inside.du.wrapping_mul(4), inside.dv.wrapping_mul(4)), (code, walk.more, keep), walk.ahead);
                let mask = L::load_a(KEEP[back].0.as_ptr().cast());
                L::store_a(first.cast(), L::pick(mask, kept, L::load_a(first.cast())));
            }
            x += count as usize;
            if x >= end {
                return;
            }
            walk.u = walk.u.wrapping_add(walk.du.wrapping_mul(count));
            walk.v = walk.v.wrapping_add(walk.dv.wrapping_mul(count));
            walk.code = walk.code.wrapping_add(walk.more.wrapping_mul(count as u32));
        }
    }

    // ページを探す
    #[inline(never)]
    fn leaf(&self, spot: u32, face: usize) -> Leaf<L> {
        let (level, column, row) = (spot >> 28, (spot & 0x3FFF) as i32, (spot >> 14 & 0x3FFF) as i32);
        let (page, up, lacking) = self.store.find(&self.store.sheets[face], level as usize, column as usize, row as usize);
        let (width, height) = (page.width as i32 + 2, page.height as i32 + 2);
        assert!(page.pixels().len() >= (width * height) as usize);
        // ページの画素 0 は、余分の 1 画素。その分と、点の真ん中の半画素をずらす
        const HALF: i32 = 1 << (SUB - 1);
        let corner = (((column >> up) << SHIFT) - HALF, ((row >> up) << SHIFT) - HALF);
        Leaf {
            spot,
            face: face as u32 | up << 16,
            up,
            lacking,
            corner,
            above: page.pixels().as_ptr(),
            below: page.pixels()[width as usize..].as_ptr(),
            wide: width,
            start: L::all32((corner.1 >> (SUB - 7)) << 16 | (corner.0 >> (SUB - 7)) & 0xFFFF),
            limit: L::all32((height - 2) << 16 | (width - 2)),
            stride: L::all32(width << 16 | 1),
        }
    }

    // 1 ページの中を、to から end まで塗る。位置はページの中に収めるので、at がどんな値でも外は読まない。
    // 上の 8 ビットには、奥行きの番号 code（1 画素ごとに more 増える）を入れる。ページの画素のうち、keep のビットは残す
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    unsafe fn sample(&self, leaf: &Leaf<L>, mut to: *mut u32, end: *mut u32, at: L::V, one: L::V, four: L::V, (code, more, keep): (u32, u32, L::V), ahead: u32) {
        // 0, 1, 2, 3 画素先
        let mut at = L::add16(at, L::add16(L::low32s(L::zero(), one), L::low64(L::zero(), L::add16(one, one))));
        let more = L::all32(more as i32);
        let mut code = L::add32(L::all32(code as i32), L::add32(L::low32s(L::zero(), more), L::low64(L::zero(), L::add32(more, more))));
        let more = L::shl32::<2>(more);
        let color = L::all32(COLOR);
        let (above, below, limit, stride, order) = (leaf.above, leaf.below, leaf.limit, leaf.stride, self.order);
        let ahead = above.wrapping_offset(((ahead as i32 >> 16) * leaf.wide + ahead as i16 as i32) as isize);
        loop {
            unsafe {
                let colors = if SMOOTH { L::four(above, below, at, limit, stride, order, Some(ahead)) } else { L::near(above, at, limit, stride) };
                L::store_a(to.cast(), L::or(L::and(colors, keep), L::without(code, color)));
                to = to.add(4);
            }
            at = L::add16(at, four);
            code = L::add32(code, more);
            if to >= end {
                return;
            }
        }
    }
}

// ページを覚えておく場所
#[inline(always)]
fn slot(spot: u32, face: usize) -> usize {
    (spot ^ spot >> 11 ^ spot >> 28 ^ face as u32 * 37) as usize % LEAVES
}

// 空の絵の面を、目のまわりの、一辺 2m の立方体の面とみなした値
fn domes(camera: &Camera, pitch: f32, width: f32, height: f32) -> [Setup; 5] {
    const HALF: f32 = dome::SIDE as f32 / DENSITY / 2.0; // 絵の幅の半分（面の絵の上の m）
    dome::FACES.map(|[out, right, down]| {
        let along = |axis: Vec3| {
            let (x, y) = (axis.dot(camera.right) * pitch, -axis.dot(camera.up) * pitch);
            Linear { x, y, at: axis.dot(camera.forward) - (x * width + y * height) * 0.5 }
        };
        Setup { w: along(out), s: along((out + right) * HALF), t: along((out + down) * HALF) }
    })
}

// 行 y を左から見て、空の絵の面が変わる所。(右端, 面の番号) の並び
fn sides(camera: &Camera, pitch: f32, width: f32, height: f32, y: usize) -> [(usize, usize); 7] {
    let step = camera.right * pitch;
    let start = camera.forward + camera.up * ((height * 0.5 - y as f32 - 0.5) * pitch) - step * (width * 0.5 - 0.5);
    // 面が変わるのは、向きの成分のうちの 2 つが、同じ大きさになる所
    let mut ends = [width as usize; 7];
    let gap = |v: Vec3| [v.x - v.z, v.x + v.z, v.y - v.x, v.y + v.x, v.y - v.z, v.y + v.z];
    for (end, (at, by)) in ends.iter_mut().zip(gap(start).into_iter().zip(gap(step))) {
        let x = -at / by;
        if x > 0.0 && x < width {
            *end = (x as usize + 1).min(width as usize);
        }
    }
    ends.sort_unstable();
    let mut from = 0;
    ends.map(|end| {
        let middle = start + step * ((from + end) as f32 * 0.5 - 0.5);
        from = end;
        (end, dome::place(middle).0)
    })
}

// 何もない所は空。空の絵がないマップでは、滑らかな色だけを塗る。ray は、行の中の x から向きを求める
fn background(line: &mut [u32], from: usize, to: usize, scene: &Scene, ray: impl Fn(usize) -> Vec3) {
    let mut x = from;
    while x < to {
        let end = (x / 8 * 8 + 8).min(to);
        line[x..end].fill(pack(scene.sky.color(ray(x / 8 * 8 + 4).unit(), scene.sun)) | air::code(air::SKY));
        x = end;
    }
}
