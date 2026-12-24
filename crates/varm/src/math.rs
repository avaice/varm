use core::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 { v3(self.x + o.x, self.y + o.y, self.z + o.z) }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 { v3(self.x - o.x, self.y - o.y, self.z - o.z) }
}

impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, k: f32) -> Vec3 { v3(self.x * k, self.y * k, self.z * k) }
}

// 成分ごとの積（色に使う）
impl Mul for Vec3 {
    type Output = Vec3;
    fn mul(self, o: Vec3) -> Vec3 { v3(self.x * o.x, self.y * o.y, self.z * o.z) }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 { v3(-self.x, -self.y, -self.z) }
}

impl Vec3 {
    pub fn dot(self, o: Vec3) -> f32 { self.x * o.x + self.y * o.y + self.z * o.z }
    pub fn cross(self, o: Vec3) -> Vec3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn length(self) -> f32 { libm::sqrtf(self.dot(self)) }
    pub fn unit(self) -> Vec3 { self * (1.0 / self.length()) }
}

// v 以下で一番大きい整数。libm より速い（大きさが 2^31 より小さい値に使う）
#[inline(always)]
pub fn floor(v: f32) -> f32 {
    let whole = v as i32 as f32;
    if whole > v { whole - 1.0 } else { whole }
}

// 小さな整数（2^23 未満）を小数にする。整数から小数への変換の命令は、QEMU では遅い
#[inline(always)]
pub fn small(n: usize) -> f32 {
    f32::from_bits(0x4B00_0000 | n as u32) - 8_388_608.0
}

// v 以上で一番小さい整数
#[inline(always)]
pub fn ceil(v: f32) -> f32 {
    let whole = v as i32 as f32;
    if whole < v { whole + 1.0 } else { whole }
}

// 視点。y が上、yaw = 0 で +z を向く
#[derive(Clone, Copy, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
}

impl Camera {
    pub fn new(eye: Vec3, yaw: f32, pitch: f32) -> Camera {
        let (sy, cy) = (libm::sinf(yaw), libm::cosf(yaw));
        let (sp, cp) = (libm::sinf(pitch), libm::cosf(pitch));
        Camera { eye, right: v3(cy, 0.0, -sy), up: v3(-sy * sp, cp, -cy * sp), forward: v3(sy * cp, sp, cy * cp) }
    }

    // 鏡に映した目（render::Draw::mirror）か
    pub fn flipped(&self) -> bool {
        self.right.cross(self.up).dot(self.forward) < 0.0
    }
}
