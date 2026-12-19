// 重い計算。32 ビットの x86 で SSE2 があればその命令を使い、なければ普通の計算をする。
// 64 ビットでは、64 ビットの整数に 2 画素を並べて計算する（QEMU では、SSE の命令よりずっと速い）
use crate::surface::Level;

// 模様の上の位置と、1 画素ごとに進む量（16.16 の固定小数）
#[derive(Clone, Copy)]
pub struct Walk {
    pub u: i32,
    pub v: i32,
    pub du: i32,
    pub dv: i32,
}

#[derive(Clone, Copy)]
pub struct Cpu {
    #[cfg_attr(not(target_arch = "x86"), allow(dead_code))]
    sse2: bool,
}

impl Cpu {
    pub fn detect() -> Cpu {
        #[cfg(target_arch = "x86")]
        let sse2 = core::arch::x86::__cpuid(1).edx & 1 << 26 != 0;
        #[cfg(not(target_arch = "x86"))]
        let sse2 = false;
        Cpu { sse2 }
    }

    // 周りの 4 点を混ぜながら、模様を線に写す。
    // 安全のため、位置は始まりから終わりまで [0, 幅 - 1) × [0, 高さ - 1) に入っていること
    pub unsafe fn sample(self, line: &mut [u32], level: &Level, walk: Walk) {
        #[cfg(target_arch = "x86")]
        if self.sse2 {
            return unsafe { x86::sample(line, level, walk) };
        }
        let Walk { mut u, mut v, du, dv } = walk;
        for pixel in line {
            let i = (v >> 16) as usize * level.width + (u >> 16) as usize;
            debug_assert!(i + level.width + 1 < level.pixels.len());
            *pixel = unsafe { four(level.pixels.as_ptr().add(i), level.width, (u >> 8 & 255) as u32, (v >> 8 & 255) as u32) };
            u += du;
            v += dv;
        }
    }

    // 一番近い 1 点を、模様から線に写す。位置の条件は sample と同じ
    pub unsafe fn nearest(self, line: &mut [u32], level: &Level, walk: Walk) {
        let Walk { u, v, du, dv } = walk;
        let (mut u, mut v) = (u + 0x8000, v + 0x8000);
        for pixel in line {
            let i = (v >> 16) as usize * level.width + (u >> 16) as usize;
            debug_assert!(i < level.pixels.len());
            *pixel = unsafe { *level.pixels.get_unchecked(i) };
            u += du;
            v += dv;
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
            _ => panic!("scale {scale}"),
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
            _ => panic!("scale {scale}"),
        }
    }

    // 同じ長さの行 a と b を混ぜる。part は b の割合（1〜16）
    pub fn blend(self, a: &[u32], b: &[u32], part: usize, out: &mut [u32]) {
        #[cfg(target_arch = "x86")]
        if self.sse2 {
            return unsafe { x86::blend(a, b, part, out) };
        }
        blend(a, b, part, out);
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

// p から右と下に並ぶ 4 画素を混ぜる。fx と fy は右と下の割合（0〜255）
#[cfg(target_pointer_width = "64")]
#[inline(always)]
unsafe fn four(p: *const u32, width: usize, fx: u32, fy: u32) -> u32 {
    const RB: u64 = 0x00FF_00FF_00FF_00FF;
    // 左右の 2 画素を 1 つの整数に並べ、上下を先に混ぜる
    let (top, bottom) = unsafe { (p.cast::<u64>().read_unaligned(), p.add(width).cast::<u64>().read_unaligned()) };
    let (fx, fy) = (fx as u64, fy as u64);
    let rb = ((top & RB) * (256 - fy) + (bottom & RB) * fy) >> 8 & RB;
    let g = ((top >> 8 & RB) * (256 - fy) + (bottom >> 8 & RB) * fy) >> 8 & RB;
    let rb = ((rb & 0xFFFF_FFFF) * (256 - fx) + (rb >> 32) * fx) >> 8 & 0x00FF_00FF;
    let g = ((g & 0xFFFF_FFFF) * (256 - fx) + (g >> 32) * fx) & 0x0000_FF00;
    (rb | g) as u32
}

#[cfg(not(target_pointer_width = "64"))]
#[inline(always)]
unsafe fn four(p: *const u32, width: usize, fx: u32, fy: u32) -> u32 {
    let (a, b, c, d) = unsafe { (*p, *p.add(1), *p.add(width), *p.add(width + 1)) };
    mix(mix(a, b, fx), mix(c, d, fx), fy)
}

#[inline(always)]
fn mean(a: u32, b: u32) -> u32 {
    (a | b) - ((a ^ b) >> 1 & 0x7F7F_7F7F)
}

#[cfg(target_arch = "x86")]
mod x86 {
    use super::{Level, Walk};
    use core::arch::x86::*;

    #[target_feature(enable = "sse2")]
    pub unsafe fn sample(line: &mut [u32], level: &Level, walk: Walk) {
        let Walk { mut u, mut v, du, dv } = walk;
        let zero = _mm_setzero_si128();
        let one = _mm_set1_epi16(256);
        for pixel in line {
            let i = (v >> 16) as usize * level.width + (u >> 16) as usize;
            debug_assert!(i + level.width + 1 < level.pixels.len());
            unsafe {
                let p = level.pixels.as_ptr().add(i);
                let top = _mm_unpacklo_epi8(_mm_loadl_epi64(p.cast()), zero);
                let bottom = _mm_unpacklo_epi8(_mm_loadl_epi64(p.add(level.width).cast()), zero);
                let spread = |f: i32| _mm_shuffle_epi32::<0>(_mm_shufflelo_epi16::<0>(_mm_cvtsi32_si128(f)));
                let fy = spread(v >> 8 & 255);
                let rows = _mm_srli_epi16::<8>(_mm_add_epi16(_mm_mullo_epi16(top, _mm_sub_epi16(one, fy)), _mm_mullo_epi16(bottom, fy)));
                let fx = spread(u >> 8 & 255);
                let left = _mm_mullo_epi16(rows, _mm_sub_epi16(one, fx));
                let right = _mm_mullo_epi16(_mm_srli_si128::<8>(rows), fx);
                let color = _mm_srli_epi16::<8>(_mm_add_epi16(left, right));
                *pixel = _mm_cvtsi128_si32(_mm_packus_epi16(color, zero)) as u32;
            }
            u += du;
            v += dv;
        }
    }

    #[target_feature(enable = "sse2")]
    pub unsafe fn blend(a: &[u32], b: &[u32], part: usize, out: &mut [u32]) {
        super::blend(a, b, part, out);
    }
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

    #[test]
    fn sample_blends_four_texels() {
        let level = Level { width: 2, height: 2, pixels: vec![0, 0xFF_00_00, 0, 0xFF_00_00] };
        let mut line = [0; 2];
        unsafe { Cpu::detect().sample(&mut line, &level, Walk { u: 0, v: 0x8000, du: 0x8000, dv: 0 }) };
        assert_eq!(line, [0, 0x7F_00_00]);
    }

    #[test]
    fn nearest_takes_the_closest_texel() {
        let level = Level { width: 2, height: 2, pixels: vec![1, 2, 3, 4] };
        let mut line = [0; 3];
        unsafe { Cpu::detect().nearest(&mut line, &level, Walk { u: 0, v: 0x7FFF, du: 0x7FFF, dv: 0 }) };
        assert_eq!(line, [1, 1, 2]);
    }
}
