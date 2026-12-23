// 動いている CPU に合う命令を選ぶ所と、色を混ぜる計算
use crate::lanes::Job;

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

// もうすぐ読む場所を、先にキャッシュへ運び始める。命令がない CPU では何もしない
#[inline(always)]
pub(crate) fn soon<T>(at: *const T) {
    #[cfg(target_arch = "x86_64")]
    unsafe { core::arch::x86_64::_mm_prefetch::<{ core::arch::x86_64::_MM_HINT_T0 }>(at.cast()) };
    #[cfg(all(target_arch = "x86", target_feature = "sse"))]
    unsafe { core::arch::x86::_mm_prefetch::<{ core::arch::x86::_MM_HINT_T0 }>(at.cast()) };
    let _ = at;
}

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
