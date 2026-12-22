// 動いている CPU に合う命令を選ぶ所と、色を混ぜる計算
use crate::lanes::{Job, Lanes};

// 使える命令の種類
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    #[cfg_attr(any(target_arch = "x86_64", target_arch = "aarch64", target_feature = "simd128"), allow(dead_code))]
    Plain,
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    Sse2,
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    Ssse3,
    #[cfg(target_arch = "aarch64")]
    Neon,
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    Wasm,
}

#[derive(Clone, Copy, Debug)]
pub struct Cpu(Kind);

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "sse2")]
fn sse2<J: Job>(job: J) -> J::Out {
    job.run::<crate::lanes::Sse<false>>()
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "ssse3")]
fn ssse3<J: Job>(job: J) -> J::Out {
    job.run::<crate::lanes::Sse<true>>()
}

impl Cpu {
    #[allow(unreachable_code)]
    pub fn detect() -> Cpu {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            #[cfg(target_arch = "x86")]
            use core::arch::x86::__cpuid;
            #[cfg(target_arch = "x86_64")]
            use core::arch::x86_64::__cpuid;
            #[allow(unused_unsafe)] // 新しいコンパイラでは unsafe が要らない
            let found = unsafe { __cpuid(1) };
            return Cpu(if found.ecx & 1 << 9 != 0 { Kind::Ssse3 } else if found.edx & 1 << 26 != 0 { Kind::Sse2 } else { Kind::Plain });
        }
        #[cfg(target_arch = "aarch64")]
        return Cpu(Kind::Neon);
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        return Cpu(Kind::Wasm);
        Cpu(Kind::Plain)
    }

    // この CPU で動く種類の全部
    #[cfg(test)]
    pub fn every() -> alloc::vec::Vec<Cpu> {
        #[allow(unused_mut)]
        let mut all = alloc::vec![Cpu(Kind::Plain), Cpu::detect()];
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if Cpu::detect().0 == Kind::Ssse3 {
            all.push(Cpu(Kind::Sse2));
        }
        all
    }

    #[inline]
    pub fn run<J: Job>(self, job: J) -> J::Out {
        match self.0 {
            Kind::Plain => job.run::<crate::lanes::Plain>(),
            // その命令があることは、detect で確かめてある
            #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
            Kind::Sse2 => unsafe { sse2(job) },
            #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
            Kind::Ssse3 => unsafe { ssse3(job) },
            #[cfg(target_arch = "aarch64")]
            Kind::Neon => job.run::<crate::lanes::Neon>(),
            #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
            Kind::Wasm => job.run::<crate::lanes::Wasm>(),
        }
    }

    // 横に scale 倍にする。画素の間は、隣との間の色でつなぐ。左端の隣は、自分と同じ色にする
    pub fn widen(self, line: &[u32], scale: usize, out: &mut [u32]) {
        match scale {
            2 => widen::<2>(line, out),
            3 => widen::<3>(line, out),
            4 => widen::<4>(line, out),
            5 => widen::<5>(line, out),
            6 => widen::<6>(line, out),
            7 => widen::<7>(line, out),
            8 => widen::<8>(line, out),
            _ => out.copy_from_slice(line),
        }
    }

    // 横に scale 倍にする。画素をそのまま並べる
    pub fn repeat(self, line: &[u32], scale: usize, out: &mut [u32]) {
        match scale {
            2 => repeat::<2>(line, out),
            3 => repeat::<3>(line, out),
            4 => repeat::<4>(line, out),
            5 => repeat::<5>(line, out),
            6 => repeat::<6>(line, out),
            7 => repeat::<7>(line, out),
            8 => repeat::<8>(line, out),
            _ => out.copy_from_slice(line),
        }
    }

    // 同じ長さの行 a と b を混ぜる。part は b の割合（1〜16）
    pub fn blend(self, a: &[u32], b: &[u32], part: usize, out: &mut [u32]) {
        self.run(Blend { a, b, part, out });
    }
}

struct Blend<'a> {
    a: &'a [u32],
    b: &'a [u32],
    part: usize,
    out: &'a mut [u32],
}

impl Job for Blend<'_> {
    type Out = ();
    #[inline(always)]
    fn run<L: Lanes>(self) {
        blend(self.a, self.b, self.part, self.out);
    }
}

fn widen<const N: usize>(line: &[u32], out: &mut [u32]) {
    const RB: u32 = 0x00FF_00FF;
    const G: u32 = 0x0000_FF00;
    // 256 倍した色に差を足していく。赤と青はまとめて計算する（途中で桁があふれても、足し終えれば合う）
    let step = 256 / N as u32;
    let mut last = line[0];
    for (p, out) in line.iter().zip(out.as_chunks_mut::<N>().0) {
        let (mut rb, mut g) = ((last & RB) << 8, (last & G) << 8);
        let (add_rb, add_g) = ((p & RB).wrapping_sub(last & RB).wrapping_mul(step), (p & G).wrapping_sub(last & G).wrapping_mul(step));
        for out in &mut out[..N - 1] {
            (rb, g) = (rb.wrapping_add(add_rb), g.wrapping_add(add_g));
            *out = rb >> 8 & RB | g >> 8 & G;
        }
        out[N - 1] = *p;
        last = *p;
    }
}

fn repeat<const N: usize>(line: &[u32], out: &mut [u32]) {
    for (p, out) in line.iter().zip(out.as_chunks_mut::<N>().0) {
        *out = [*p; N];
    }
}

#[inline(always)]
fn blend(a: &[u32], b: &[u32], part: usize, out: &mut [u32]) {
    // 割合の 2 進数の下の桁から順に、a か b との中間を取る。下の桁の 0 は飛ばせる
    match part {
        16 => out.copy_from_slice(b),
        8 => halve::<1>(a, b, part >> 3, out),
        4 | 12 => halve::<2>(a, b, part >> 2, out),
        2 | 6 | 10 | 14 => halve::<3>(a, b, part >> 1, out),
        _ => halve::<4>(a, b, part, out),
    }
}

#[inline(always)]
fn halve<const STEPS: usize>(a: &[u32], b: &[u32], part: usize, out: &mut [u32]) {
    let pick: [u32; STEPS] = core::array::from_fn(|i| if part >> i & 1 == 1 { u32::MAX } else { 0 });
    for ((a, b), out) in a.iter().zip(b).zip(out) {
        *out = pick.iter().fold(*a, |v, pick| mean(v, a ^ (a ^ b) & pick));
    }
}

// a と b を混ぜる。f は b の割合（0〜256）
#[inline(always)]
pub fn mix(a: u32, b: u32, f: u32) -> u32 {
    const RB: u32 = 0x00FF_00FF;
    const G: u32 = 0x0000_FF00;
    let rb = ((a & RB) * (256 - f) + (b & RB) * f) >> 8 & RB;
    let g = ((a & G) * (256 - f) + (b & G) * f) >> 8 & G;
    rb | g
}

#[inline(always)]
fn mean(a: u32, b: u32) -> u32 {
    (a | b) - ((a ^ b) >> 1 & 0x7F7F_7F7F)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn widen_fills_between_pixels() {
        let line = [0x00_10_20_30, 0x00_30_40_50, 0x00_10_20_30];
        let mut out = vec![0; 6];
        Cpu::detect().widen(&line, 2, &mut out);
        assert_eq!(out, [0x102030, 0x102030, 0x203040, 0x304050, 0x203040, 0x102030]);
        let mut out = vec![0; 12];
        Cpu::detect().widen(&line, 4, &mut out);
        assert_eq!(out[4..], [0x182838, 0x203040, 0x283848, 0x304050, 0x283848, 0x203040, 0x182838, 0x102030]);
    }

    #[test]
    fn repeat_copies_each_pixel() {
        let mut out = vec![0; 6];
        Cpu::detect().repeat(&[1, 2], 3, &mut out);
        assert_eq!(out, [1, 1, 1, 2, 2, 2]);
    }

    #[test]
    fn blend_mixes_by_sixteenths() {
        for part in 1..=16 {
            let mut out = [0; 5];
            Cpu::detect().blend(&[0x00_00_FF_10; 5], &[0x00_FF_00_10; 5], part, &mut out);
            for p in out {
                assert!(((p >> 16) as i32 - 255 * part as i32 / 16).abs() <= 1, "{part}: {p:06x}");
                assert!(((p >> 8 & 255) as i32 - 255 * (16 - part as i32) / 16).abs() <= 1, "{part}: {p:06x}");
                assert_eq!(p & 255, 0x10);
            }
        }
    }
}
