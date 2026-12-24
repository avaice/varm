// 128 ビットの中に並べた値を、まとめて計算する命令。CPU ごとの違いは、このファイルだけに置く。
// 重い計算は Job として Lanes に合わせて書き、simd::Cpu::run が、動いている CPU に合うもので動かす
#![allow(clippy::missing_safety_doc)]

pub trait Job {
    type Out;
    // 必ず #[inline(always)] を付ける（命令の種類ごとに、中身が丸ごと作られる）
    fn run<L: Lanes>(self) -> Self::Out;
}

// 値の並び V は、名前の後ろの数の幅（ビット）に分けて使う。f が付くものは f32 が 4 つ
#[allow(dead_code)]
pub trait Lanes: Copy {
    type V: Copy;
    unsafe fn load(p: *const u8) -> Self::V;
    unsafe fn store(p: *mut u8, v: Self::V);
    unsafe fn load_a(p: *const u8) -> Self::V; // 16 の倍数の場所だけ
    unsafe fn store_a(p: *mut u8, v: Self::V);
    unsafe fn stream(p: *mut u8, v: Self::V); // キャッシュを通さずに書く。16 の倍数の場所だけ
    fn fence(); // stream で書いたものを、ほかから見えるようにする
    unsafe fn load8(p: *const u8) -> Self::V; // 下の 8 バイト。上は 0
    unsafe fn store8(p: *mut u8, v: Self::V);
    unsafe fn store4(p: *mut u8, v: Self::V);

    fn zero() -> Self::V;
    fn all8(v: u8) -> Self::V;
    fn all16(v: i16) -> Self::V;
    fn all32(v: i32) -> Self::V;
    fn allf(v: f32) -> Self::V;
    fn set32(v: [i32; 4]) -> Self::V;
    fn setf(v: [f32; 4]) -> Self::V;
    fn get32(v: Self::V) -> [u32; 4];
    fn getf(v: Self::V) -> [f32; 4];
    fn low32(v: Self::V) -> u32;

    fn and(a: Self::V, b: Self::V) -> Self::V;
    fn or(a: Self::V, b: Self::V) -> Self::V;
    fn xor(a: Self::V, b: Self::V) -> Self::V;
    fn without(a: Self::V, b: Self::V) -> Self::V; // a & !b

    fn add8(a: Self::V, b: Self::V) -> Self::V;
    fn adds8(a: Self::V, b: Self::V) -> Self::V; // 255 で止まる
    fn subs8(a: Self::V, b: Self::V) -> Self::V; // 0 で止まる
    fn max8(a: Self::V, b: Self::V) -> Self::V;
    fn min8(a: Self::V, b: Self::V) -> Self::V;
    fn mean8(a: Self::V, b: Self::V) -> Self::V; // 切り上げの平均

    fn add16(a: Self::V, b: Self::V) -> Self::V;
    fn sub16(a: Self::V, b: Self::V) -> Self::V;
    fn adds16(a: Self::V, b: Self::V) -> Self::V; // 符号なし。65535 で止まる
    fn subs16(a: Self::V, b: Self::V) -> Self::V; // 符号なし。0 で止まる
    fn mul16(a: Self::V, b: Self::V) -> Self::V; // 下の 16 ビット
    fn high16(a: Self::V, b: Self::V) -> Self::V; // 符号なしの積の、上の 16 ビット
    fn highs16(a: Self::V, b: Self::V) -> Self::V; // 符号付きの積の、上の 16 ビット
    fn mulr16(a: Self::V, b: Self::V) -> Self::V; // 符号付きの積を 32768 で割って四捨五入（b が 32768 で 1 倍に当たる）
    fn min16(a: Self::V, b: Self::V) -> Self::V; // 符号付き
    fn max16(a: Self::V, b: Self::V) -> Self::V;
    fn shl16<const N: i32>(a: Self::V) -> Self::V;
    fn shr16<const N: i32>(a: Self::V) -> Self::V;
    fn sar16<const N: i32>(a: Self::V) -> Self::V;
    fn pairs16(a: Self::V, b: Self::V) -> Self::V; // となり合う 2 つの積の和（32 ビット、符号付き）

    fn add32(a: Self::V, b: Self::V) -> Self::V;
    fn sub32(a: Self::V, b: Self::V) -> Self::V;
    fn shl32<const N: i32>(a: Self::V) -> Self::V;
    fn shr32<const N: i32>(a: Self::V) -> Self::V;
    fn sar32<const N: i32>(a: Self::V) -> Self::V;
    fn more32(a: Self::V, b: Self::V) -> Self::V; // a > b の所を全部 1 に（符号付き）
    fn same32(a: Self::V, b: Self::V) -> Self::V;

    fn low8(a: Self::V, b: Self::V) -> Self::V; // 下の半分を、a, b, a, b … と 8 ビットずつ並べる
    fn up8(a: Self::V, b: Self::V) -> Self::V; // 上の半分を並べる
    fn low16(a: Self::V, b: Self::V) -> Self::V;
    fn up16(a: Self::V, b: Self::V) -> Self::V;
    fn low32s(a: Self::V, b: Self::V) -> Self::V;
    fn up32s(a: Self::V, b: Self::V) -> Self::V;
    fn low64(a: Self::V, b: Self::V) -> Self::V;
    fn up64(a: Self::V, b: Self::V) -> Self::V;
    fn slide(a: Self::V, b: Self::V) -> Self::V; // 32 ビットずつ 1 つずらす。a の最後の 1 つと、b の前の 3 つ
    fn slip(a: Self::V, b: Self::V) -> Self::V; // 逆にずらす。a の後ろの 3 つと、b の最初の 1 つ
    fn lane<const N: usize>(a: Self::V) -> Self::V; // N 番の 32 ビットを、4 つに並べる
    fn pack16(a: Self::V, b: Self::V) -> Self::V; // 符号付き 16 ビットを、0〜255 に収めて 8 ビットに
    fn pack32(a: Self::V, b: Self::V) -> Self::V; // 符号付き 32 ビットを、符号付き 16 ビットに収める

    fn addf(a: Self::V, b: Self::V) -> Self::V;
    fn subf(a: Self::V, b: Self::V) -> Self::V;
    fn mulf(a: Self::V, b: Self::V) -> Self::V;
    fn divf(a: Self::V, b: Self::V) -> Self::V;
    fn over(a: Self::V) -> Self::V; // およその逆数。誤差は 0.04% まで。割り算は、ほかの掛け算を何回分も止める
    fn minf(a: Self::V, b: Self::V) -> Self::V;
    fn maxf(a: Self::V, b: Self::V) -> Self::V;
    fn sqrtf(a: Self::V) -> Self::V;
    fn moref(a: Self::V, b: Self::V) -> Self::V; // a > b の所を全部 1 に
    fn whole(a: Self::V) -> Self::V; // f32 を i32 に（0 の側へ切り捨て）
    fn small(a: Self::V) -> Self::V; // i32 を f32 に
    fn signs(a: Self::V) -> u32; // 32 ビットごとの一番上のビットを、下から 4 つ並べる

    // 模様の上の場所 4 つの色を、それぞれ周りの 4 点を混ぜて求める。at は（横, 縦）の組を 16 ビットずつ 4 つ並べたもので、
    // 下の 7 ビットが小数。limit は左上の点の番号の上限（横, 縦）、stride は（1, 1 行の点の数）を、どちらも 4 組並べたもの。
    // above と below は左上の点と、その 1 行下。order は Self::order() を、繰り返しの前に 1 度だけ呼んで渡す。
    // ahead は、この後の行で同じ画素が読む所が、above からどれだけ離れているかを足した場所。あれば、そこを先に運び始める
    type Order: Copy;
    fn order() -> Self::Order;
    unsafe fn four(above: *const u32, below: *const u32, at: Self::V, limit: Self::V, stride: Self::V, order: Self::Order, ahead: Option<*const u32>) -> Self::V;

    // 長い計算を 2 つ並べて進めるとき、途中の値をここでそろえる。Core 2 は、待っている命令を 32 個までしか持てないので、
    // コンパイラに片方ずつまとめて並べられると、待つ間に、もう片方を進められない
    #[inline(always)]
    fn abreast(pair: [Self::V; 2]) -> [Self::V; 2] { pair }

    // 同じ場所の点を、混ぜずにそのまま読む
    #[inline(always)]
    unsafe fn near(from: *const u32, at: Self::V, limit: Self::V, stride: Self::V) -> Self::V {
        let index = Self::get32(Self::pairs16(Self::min16(Self::shr16::<7>(at), limit), stride));
        Self::set32(index.map(|i| unsafe { *from.add(i as usize) as i32 }))
    }

    // 行 from を横に伸ばした 4 画素。step は Step::new で作る
    #[inline(always)]
    unsafe fn along(from: *const u32, step: &Step) -> Self::V {
        Self::set32(unsafe { step.slowly(from) })
    }

    // mask のビットが 1 の所は a、0 の所は b
    #[inline(always)]
    fn pick(mask: Self::V, a: Self::V, b: Self::V) -> Self::V {
        Self::or(Self::and(a, mask), Self::without(b, mask))
    }

    // 詰めた色（light::encode）のまま、光を足す。大きい方を a、小さい方を b として、3 乗和の 3 乗根はおよそ、
    // b が a の 5/16 を超えた分と、11/16 を超えた分の、1/4 ずつを a に足したもの。255 のうち 3 までしかずれない
    #[inline(always)]
    fn glow(a: Self::V, b: Self::V) -> Self::V {
        let (more, less) = (Self::max8(a, b), Self::min8(a, b));
        let quarter = |v: Self::V| Self::and(Self::shr16::<2>(v), Self::all8(63));
        let part = quarter(more);
        let part = Self::adds8(part, quarter(part));
        Self::adds8(more, quarter(Self::adds8(Self::subs8(less, part), Self::subs8(less, Self::subs8(more, part)))))
    }

    // 4 画素の a と b を混ぜる。part は画素ごとの b の割合（16 ビット × 8、0〜256。2 画素ずつ part0 と part1）
    #[inline(always)]
    fn mix(a: Self::V, b: Self::V, part0: Self::V, part1: Self::V) -> Self::V {
        let zero = Self::zero();
        let blend = |a: Self::V, b: Self::V, part: Self::V| {
            // a + (b - a) * part / 256。途中であふれても、下の 16 ビットは合う
            let step = Self::mul16(Self::sub16(b, a), part);
            Self::shr16::<8>(Self::add16(Self::shl16::<8>(a), step))
        };
        let low = blend(Self::low8(a, zero), Self::low8(b, zero), part0);
        let high = blend(Self::up8(a, zero), Self::up8(b, zero), part1);
        Self::pack16(low, high)
    }
}

// 行を横に伸ばすときの、4 画素分の読み方
#[repr(C, align(16))]
pub struct Step {
    order: [[u8; 16]; 2], // 2 画素ずつの、混ぜる 2 点の同じ色を、となり合わせに並べる順
    part: [[u8; 16]; 2],  // その 2 点の割合（足して 64）
    from: [u16; 2],       // 読み始める画素。ここから 4 画素の中に、混ぜる点が全部入る
}

impl Step {
    // 幅 width（4 以上）の行を、幅 wide 以上に伸ばすときの、4 画素ごとの読み方
    pub fn new(width: usize, wide: usize) -> alloc::vec::Vec<Step> {
        debug_assert!(width >= 4 && width <= wide);
        // 画素 x の真ん中に当たる、元の行の上の位置（64 倍）
        let spot = |x: usize| (((2 * x + 1) * width * 32 + wide / 2) / wide).saturating_sub(32).min((width - 1) * 64);
        (0..wide.div_ceil(4)).map(|four| {
            let mut step = Step { order: [[0; 16]; 2], part: [[0; 16]; 2], from: [0; 2] };
            for half in 0..2 {
                let spots = [0, 1].map(|i| spot((four * 4 + half * 2 + i).min(wide - 1)));
                let from = (spots[0] / 64).min(width - 4);
                step.from[half] = from as u16;
                for i in 0..16 {
                    let (at, part) = (spots[i / 8] / 64, spots[i / 8] % 64);
                    let point = (at + i % 2).min(width - 1) - from;
                    step.order[half][i] = (point * 4 + i / 2 % 4) as u8;
                    step.part[half][i] = if i % 2 == 0 { 64 - part } else { part } as u8;
                }
            }
            step
        }).collect()
    }

    // 並べ替えの命令がない CPU のための、1 画素ずつの計算
    #[inline(always)]
    unsafe fn slowly(&self, from: *const u32) -> [i32; 4] {
        core::array::from_fn(|i| {
            let (order, part) = (&self.order[i / 2], self.part[i / 2][i % 2 * 8 + 1] as u32);
            let read = |k: usize| unsafe { *from.add(self.from[i / 2] as usize + order[i % 2 * 8 + k] as usize / 4) };
            crate::simd::mix(read(0), read(1), part * 4) as i32
        })
    }
}

// x86。FAST は SSSE3 の命令を使うか
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[derive(Clone, Copy)]
pub struct Sse<const FAST: bool>;

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod x86 {
    use super::{Lanes, Sse, Step};
    #[cfg(target_arch = "x86")]
    use core::arch::x86::*;
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::*;

    macro_rules! plain {
        ($($name:ident($($arg:ident),*) = $body:expr;)*) => {
            $(#[inline(always)] fn $name($($arg: __m128i),*) -> __m128i { unsafe { $body } })*
        };
    }

    // 下の 64 ビットを取り出す。_mm_cvtsi128_si64 だと、_mm_madd_epi16 の答えの下の 32 ビットだけを使うときに、
    // 上の 32 ビットを消す命令をコンパイラが省いてしまう（LLVM 22 の不具合）ので、中身を見せない
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn halves(v: __m128i) -> u64 {
        let out: u64;
        unsafe { core::arch::asm!("movq {}, {}", out(reg) out, in(xmm_reg) v, options(pure, nomem, nostack, preserves_flags)) };
        out
    }

    // _mm_packus_epi16 だと、命令が自分でする「0〜255 に収める」計算を、コンパイラが前に重ねて入れてしまう
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn squeeze(mut a: __m128i, b: __m128i) -> __m128i {
        unsafe { core::arch::asm!("packuswb {}, {}", inout(xmm_reg) a, in(xmm_reg) b, options(pure, nomem, nostack, preserves_flags)) };
        a
    }
    #[cfg(target_arch = "x86")]
    #[inline(always)]
    fn squeeze(a: __m128i, b: __m128i) -> __m128i { unsafe { _mm_packus_epi16(a, b) } }

    // v のまま。ただしコンパイラには別の値に見せて、半分ずつ書く 2 つの命令を、遅い 1 つにまとめさせない
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn apart(mut v: __m128i) -> __m128i {
        unsafe { core::arch::asm!("/* {} */", inout(xmm_reg) v, options(pure, nomem, nostack, preserves_flags)) };
        v
    }
    #[cfg(target_arch = "x86")]
    #[inline(always)]
    fn apart(v: __m128i) -> __m128i { v }

    #[inline(always)]
    fn f(v: __m128i) -> __m128 { unsafe { _mm_castsi128_ps(v) } }
    #[inline(always)]
    fn i(v: __m128) -> __m128i { unsafe { _mm_castps_si128(v) } }

    // four で使う、となりどうしの同じ色を並べる順
    #[repr(C, align(16))]
    struct Next([u8; 16]);
    static NEXT: Next = Next([0, 4, 1, 5, 2, 6, 3, 7, 8, 12, 9, 13, 10, 14, 11, 15]);

    impl<const FAST: bool> Lanes for Sse<FAST> {
        type V = __m128i;
        #[inline(always)]
        unsafe fn load(p: *const u8) -> __m128i { unsafe { _mm_loadu_si128(p.cast()) } }
        #[inline(always)]
        unsafe fn store(p: *mut u8, v: __m128i) {
            // 半分ずつの方が、Core 2 では _mm_storeu_si128 より速い
            unsafe {
                _mm_storel_epi64(p.cast(), v);
                _mm_storeh_pd(p.add(8).cast(), _mm_castsi128_pd(apart(v)));
            }
        }
        #[inline(always)]
        unsafe fn load_a(p: *const u8) -> __m128i { unsafe { _mm_load_si128(p.cast()) } }
        #[inline(always)]
        unsafe fn store_a(p: *mut u8, v: __m128i) { unsafe { _mm_store_si128(p.cast(), v) } }
        #[inline(always)]
        unsafe fn stream(p: *mut u8, v: __m128i) { unsafe { _mm_stream_si128(p.cast(), v) } }
        #[inline(always)]
        fn fence() { unsafe { _mm_sfence() } }
        #[inline(always)]
        unsafe fn load8(p: *const u8) -> __m128i { unsafe { _mm_loadl_epi64(p.cast()) } }
        #[inline(always)]
        unsafe fn store8(p: *mut u8, v: __m128i) { unsafe { _mm_storel_epi64(p.cast(), v) } }
        #[inline(always)]
        unsafe fn store4(p: *mut u8, v: __m128i) { unsafe { p.cast::<i32>().write_unaligned(_mm_cvtsi128_si32(v)) } }

        #[inline(always)]
        fn zero() -> __m128i { unsafe { _mm_setzero_si128() } }
        #[inline(always)]
        fn all8(v: u8) -> __m128i { unsafe { _mm_set1_epi8(v as i8) } }
        #[inline(always)]
        fn all16(v: i16) -> __m128i { unsafe { _mm_set1_epi16(v) } }
        #[inline(always)]
        fn all32(v: i32) -> __m128i { unsafe { _mm_set1_epi32(v) } }
        #[inline(always)]
        fn allf(v: f32) -> __m128i { unsafe { i(_mm_set1_ps(v)) } }
        #[inline(always)]
        fn set32(v: [i32; 4]) -> __m128i { unsafe { _mm_loadu_si128(v.as_ptr().cast()) } }
        #[inline(always)]
        fn setf(v: [f32; 4]) -> __m128i { unsafe { _mm_loadu_si128(v.as_ptr().cast()) } }
        #[inline(always)]
        fn get32(v: __m128i) -> [u32; 4] {
            #[cfg(target_arch = "x86_64")]
            unsafe {
                let (a, b) = (_mm_cvtsi128_si64(v) as u64, _mm_cvtsi128_si64(_mm_unpackhi_epi64(v, v)) as u64);
                [a as u32, (a >> 32) as u32, b as u32, (b >> 32) as u32]
            }
            #[cfg(target_arch = "x86")]
            unsafe {
                let mut out = [0u32; 4];
                _mm_storeu_si128(out.as_mut_ptr().cast(), v);
                out
            }
        }
        #[inline(always)]
        fn getf(v: __m128i) -> [f32; 4] {
            let mut out = [0f32; 4];
            unsafe { _mm_storeu_ps(out.as_mut_ptr(), f(v)) };
            out
        }
        #[inline(always)]
        fn low32(v: __m128i) -> u32 { unsafe { _mm_cvtsi128_si32(v) as u32 } }

        plain! {
            and(a, b) = _mm_and_si128(a, b);
            or(a, b) = _mm_or_si128(a, b);
            xor(a, b) = _mm_xor_si128(a, b);
            without(a, b) = _mm_andnot_si128(b, a);
            add8(a, b) = _mm_add_epi8(a, b);
            adds8(a, b) = _mm_adds_epu8(a, b);
            subs8(a, b) = _mm_subs_epu8(a, b);
            max8(a, b) = _mm_max_epu8(a, b);
            min8(a, b) = _mm_min_epu8(a, b);
            mean8(a, b) = _mm_avg_epu8(a, b);
            add16(a, b) = _mm_add_epi16(a, b);
            sub16(a, b) = _mm_sub_epi16(a, b);
            adds16(a, b) = _mm_adds_epu16(a, b);
            subs16(a, b) = _mm_subs_epu16(a, b);
            mul16(a, b) = _mm_mullo_epi16(a, b);
            high16(a, b) = _mm_mulhi_epu16(a, b);
            highs16(a, b) = _mm_mulhi_epi16(a, b);
            mulr16(a, b) = if FAST { _mm_mulhrs_epi16(a, b) } else {
                let low = _mm_srli_epi16::<1>(_mm_add_epi16(_mm_srli_epi16::<14>(_mm_mullo_epi16(a, b)), _mm_set1_epi16(1)));
                _mm_add_epi16(_mm_slli_epi16::<1>(_mm_mulhi_epi16(a, b)), low)
            };
            min16(a, b) = _mm_min_epi16(a, b);
            max16(a, b) = _mm_max_epi16(a, b);
            pairs16(a, b) = _mm_madd_epi16(a, b);
            add32(a, b) = _mm_add_epi32(a, b);
            sub32(a, b) = _mm_sub_epi32(a, b);
            more32(a, b) = _mm_cmpgt_epi32(a, b);
            same32(a, b) = _mm_cmpeq_epi32(a, b);
            low8(a, b) = _mm_unpacklo_epi8(a, b);
            up8(a, b) = _mm_unpackhi_epi8(a, b);
            low16(a, b) = _mm_unpacklo_epi16(a, b);
            up16(a, b) = _mm_unpackhi_epi16(a, b);
            low32s(a, b) = _mm_unpacklo_epi32(a, b);
            up32s(a, b) = _mm_unpackhi_epi32(a, b);
            low64(a, b) = _mm_unpacklo_epi64(a, b);
            up64(a, b) = _mm_unpackhi_epi64(a, b);
            slide(a, b) = if FAST { _mm_alignr_epi8::<12>(b, a) } else { _mm_or_si128(_mm_srli_si128::<12>(a), _mm_slli_si128::<4>(b)) };
            slip(a, b) = if FAST { _mm_alignr_epi8::<4>(b, a) } else { _mm_or_si128(_mm_srli_si128::<4>(a), _mm_slli_si128::<12>(b)) };
            pack32(a, b) = _mm_packs_epi32(a, b);
            addf(a, b) = i(_mm_add_ps(f(a), f(b)));
            subf(a, b) = i(_mm_sub_ps(f(a), f(b)));
            mulf(a, b) = i(_mm_mul_ps(f(a), f(b)));
            divf(a, b) = i(_mm_div_ps(f(a), f(b)));
            over(a) = i(_mm_rcp_ps(f(a)));
            minf(a, b) = i(_mm_min_ps(f(a), f(b)));
            maxf(a, b) = i(_mm_max_ps(f(a), f(b)));
            sqrtf(a) = i(_mm_sqrt_ps(f(a)));
            moref(a, b) = i(_mm_cmpgt_ps(f(a), f(b)));
            whole(a) = _mm_cvttps_epi32(f(a));
            small(a) = i(_mm_cvtepi32_ps(a));
        }
        #[inline(always)]
        fn pack16(a: __m128i, b: __m128i) -> __m128i { squeeze(a, b) }
        #[inline(always)]
        fn shl16<const N: i32>(a: __m128i) -> __m128i { unsafe { _mm_slli_epi16::<N>(a) } }
        #[inline(always)]
        fn shr16<const N: i32>(a: __m128i) -> __m128i { unsafe { _mm_srli_epi16::<N>(a) } }
        #[inline(always)]
        fn sar16<const N: i32>(a: __m128i) -> __m128i { unsafe { _mm_srai_epi16::<N>(a) } }
        #[inline(always)]
        fn shl32<const N: i32>(a: __m128i) -> __m128i { unsafe { _mm_slli_epi32::<N>(a) } }
        #[inline(always)]
        fn shr32<const N: i32>(a: __m128i) -> __m128i { unsafe { _mm_srli_epi32::<N>(a) } }
        #[inline(always)]
        fn sar32<const N: i32>(a: __m128i) -> __m128i { unsafe { _mm_srai_epi32::<N>(a) } }
        #[inline(always)]
        fn lane<const N: usize>(a: __m128i) -> __m128i {
            unsafe {
                match N {
                    0 => _mm_shuffle_epi32::<0x00>(a),
                    1 => _mm_shuffle_epi32::<0x55>(a),
                    2 => _mm_shuffle_epi32::<0xAA>(a),
                    _ => _mm_shuffle_epi32::<0xFF>(a),
                }
            }
        }
        #[inline(always)]
        fn signs(a: __m128i) -> u32 { unsafe { _mm_movemask_ps(f(a)) as u32 } }

        #[cfg(target_arch = "x86_64")]
        #[inline(always)]
        fn abreast([mut a, mut b]: [__m128i; 2]) -> [__m128i; 2] {
            // 中身は空。2 つの値を両方使うことにして、並べ替えを止める
            unsafe { core::arch::asm!("/* {} {} */", inout(xmm_reg) a, inout(xmm_reg) b, options(pure, nomem, nostack, preserves_flags)) };
            [a, b]
        }

        #[inline(always)]
        unsafe fn along(from: *const u32, step: &Step) -> __m128i {
            unsafe {
                if !FAST {
                    return Self::set32(step.slowly(from));
                }
                let half = |i: usize| {
                    let four = _mm_loadu_si128(from.add(step.from[i] as usize).cast());
                    let pairs = _mm_shuffle_epi8(four, _mm_load_si128(step.order[i].as_ptr().cast()));
                    let sum = _mm_maddubs_epi16(pairs, _mm_load_si128(step.part[i].as_ptr().cast()));
                    _mm_srli_epi16::<6>(_mm_add_epi16(sum, _mm_set1_epi16(32)))
                };
                squeeze(half(0), half(1))
            }
        }

        type Order = __m128i;
        #[inline(always)]
        fn order() -> __m128i {
            // 中身が決まっていると、コンパイラが 1 つの並べ替えを 2 つの命令に直してしまうので、読むまで分からないことにする
            unsafe { core::ptr::read_volatile(NEXT.0.as_ptr().cast()) }
        }
        #[inline(always)]
        unsafe fn four(above: *const u32, below: *const u32, at: __m128i, limit: __m128i, stride: __m128i, order: __m128i, ahead: Option<*const u32>) -> __m128i {
            unsafe {
                let place = _mm_min_epi16(_mm_srli_epi16::<7>(at), limit);
                // 点の番号の 4 倍（byte 数）
                #[cfg(target_arch = "x86_64")]
                let index = {
                    let index = _mm_madd_epi16(place, _mm_slli_epi16::<2>(stride));
                    let (low, high) = (halves(index), halves(_mm_unpackhi_epi64(index, index)));
                    [low as u32 as usize, (low >> 32) as usize, high as u32 as usize, (high >> 32) as usize]
                };
                #[cfg(target_arch = "x86")]
                let index = {
                    let index = _mm_madd_epi16(place, stride);
                    [_mm_extract_epi16::<0>(index), _mm_extract_epi16::<2>(index), _mm_extract_epi16::<4>(index), _mm_extract_epi16::<6>(index)].map(|i| i as usize * 4)
                };
                if let Some(ahead) = ahead {
                    crate::simd::soon(ahead.wrapping_byte_add(index[0]));
                }
                // 割合は 1〜127。0 だと、左の 128 が符号付きの 8 ビットに入らない
                let part = _mm_or_si128(_mm_and_si128(at, _mm_set1_epi16(127)), _mm_set1_epi16(1));
                if FAST {
                    let two = |from: *const u32, i: usize, k: usize| {
                        let low = _mm_castsi128_pd(_mm_loadl_epi64(from.byte_add(i).cast()));
                        _mm_shuffle_epi8(_mm_castpd_si128(_mm_loadh_pd(low, from.byte_add(k).cast())), order)
                    };
                    // 16 ビットの下に 128 - 割合、上に割合。横と縦が、交互に並ぶ
                    let part = _mm_add_epi16(_mm_mullo_epi16(part, _mm_set1_epi16(255)), _mm_set1_epi16(128));
                    // sides は、2 画素の割合を（横, 横, 縦, 縦）の順に並べたもの
                    let pair = |i: usize, k: usize, sides: __m128i| {
                        let across = _mm_shuffle_epi32::<0xA0>(sides);
                        let top = _mm_maddubs_epi16(two(above, i, k), across);
                        let bottom = _mm_maddubs_epi16(two(below, i, k), across);
                        // 縦の割合は、下に残っている 128 - 割合の分だけ大きいが、多くても 1/256 で、見えない
                        let step = _mm_mulhrs_epi16(_mm_sub_epi16(bottom, top), _mm_shuffle_epi32::<0xF5>(sides));
                        _mm_srli_epi16::<7>(_mm_add_epi16(top, step))
                    };
                    squeeze(pair(index[0], index[1], _mm_unpacklo_epi16(part, part)), pair(index[2], index[3], _mm_unpackhi_epi16(part, part)))
                } else {
                    let zero = _mm_setzero_si128();
                    let rest = _mm_sub_epi16(_mm_set1_epi16(128), part);
                    let read = |from: *const u32, i: usize| _mm_unpacklo_epi8(_mm_loadl_epi64(from.byte_add(i).cast()), zero);
                    // sides は（128 - 横, 横, 128 - 縦, 縦）を下の半分に置いたもの
                    let one = |i: usize, sides: __m128i| {
                        let ups = _mm_shufflelo_epi16::<0xAA>(sides);
                        let downs = _mm_shufflelo_epi16::<0xFF>(sides);
                        let (ups, downs) = (_mm_unpacklo_epi64(ups, ups), _mm_unpacklo_epi64(downs, downs));
                        let rows = _mm_add_epi16(_mm_mullo_epi16(read(above, i), ups), _mm_mullo_epi16(read(below, i), downs));
                        // 左の 2 点と右の 2 点に、割合を掛ける
                        let sides = _mm_shuffle_epi32::<0x50>(_mm_shufflelo_epi16::<0x50>(sides));
                        _mm_mullo_epi16(_mm_srli_epi16::<7>(rows), sides)
                    };
                    let both = |a: __m128i, b: __m128i| _mm_srli_epi16::<7>(_mm_add_epi16(_mm_unpacklo_epi64(a, b), _mm_unpackhi_epi64(a, b)));
                    let (low, high) = (_mm_unpacklo_epi16(rest, part), _mm_unpackhi_epi16(rest, part));
                    let first = both(one(index[0], low), one(index[1], _mm_unpackhi_epi64(low, low)));
                    let second = both(one(index[2], high), one(index[3], _mm_unpackhi_epi64(high, high)));
                    squeeze(first, second)
                }
            }
        }
    }
}

// Apple Silicon などの 64 ビットの ARM
#[cfg(target_arch = "aarch64")]
#[derive(Clone, Copy)]
pub struct Neon;

#[cfg(target_arch = "aarch64")]
mod arm {
    use super::{Lanes, Neon, Step};
    use core::arch::aarch64::*;

    type V = uint8x16_t;

    macro_rules! plain {
        ($($name:ident($($arg:ident),*) = $body:expr;)*) => {
            $(#[inline(always)] fn $name($($arg: V),*) -> V { unsafe { $body } })*
        };
    }

    #[inline(always)]
    fn h(v: V) -> uint16x8_t { unsafe { vreinterpretq_u16_u8(v) } }
    #[inline(always)]
    fn hs(v: V) -> int16x8_t { unsafe { vreinterpretq_s16_u8(v) } }
    #[inline(always)]
    fn w(v: V) -> uint32x4_t { unsafe { vreinterpretq_u32_u8(v) } }
    #[inline(always)]
    fn ws(v: V) -> int32x4_t { unsafe { vreinterpretq_s32_u8(v) } }
    #[inline(always)]
    fn d(v: V) -> uint64x2_t { unsafe { vreinterpretq_u64_u8(v) } }
    #[inline(always)]
    fn f(v: V) -> float32x4_t { unsafe { vreinterpretq_f32_u8(v) } }
    #[inline(always)]
    fn bh(v: uint16x8_t) -> V { unsafe { vreinterpretq_u8_u16(v) } }
    #[inline(always)]
    fn bhs(v: int16x8_t) -> V { unsafe { vreinterpretq_u8_s16(v) } }
    #[inline(always)]
    fn bw(v: uint32x4_t) -> V { unsafe { vreinterpretq_u8_u32(v) } }
    #[inline(always)]
    fn bws(v: int32x4_t) -> V { unsafe { vreinterpretq_u8_s32(v) } }
    #[inline(always)]
    fn bd(v: uint64x2_t) -> V { unsafe { vreinterpretq_u8_u64(v) } }
    #[inline(always)]
    fn bf(v: float32x4_t) -> V { unsafe { vreinterpretq_u8_f32(v) } }

    impl Lanes for Neon {
        type V = V;
        #[inline(always)]
        unsafe fn load(p: *const u8) -> V { unsafe { vld1q_u8(p) } }
        #[inline(always)]
        unsafe fn store(p: *mut u8, v: V) { unsafe { vst1q_u8(p, v) } }
        #[inline(always)]
        unsafe fn load_a(p: *const u8) -> V { unsafe { vld1q_u8(p) } }
        #[inline(always)]
        unsafe fn store_a(p: *mut u8, v: V) { unsafe { vst1q_u8(p, v) } }
        #[inline(always)]
        unsafe fn stream(p: *mut u8, v: V) { unsafe { vst1q_u8(p, v) } }
        #[inline(always)]
        fn fence() {}
        #[inline(always)]
        unsafe fn load8(p: *const u8) -> V { unsafe { vcombine_u8(vld1_u8(p), vdup_n_u8(0)) } }
        #[inline(always)]
        unsafe fn store8(p: *mut u8, v: V) { unsafe { vst1_u8(p, vget_low_u8(v)) } }
        #[inline(always)]
        unsafe fn store4(p: *mut u8, v: V) { unsafe { p.cast::<u32>().write_unaligned(vgetq_lane_u32::<0>(w(v))) } }

        #[inline(always)]
        fn zero() -> V { unsafe { vdupq_n_u8(0) } }
        #[inline(always)]
        fn all8(v: u8) -> V { unsafe { vdupq_n_u8(v) } }
        #[inline(always)]
        fn all16(v: i16) -> V { unsafe { bhs(vdupq_n_s16(v)) } }
        #[inline(always)]
        fn all32(v: i32) -> V { unsafe { bws(vdupq_n_s32(v)) } }
        #[inline(always)]
        fn allf(v: f32) -> V { unsafe { bf(vdupq_n_f32(v)) } }
        #[inline(always)]
        fn set32(v: [i32; 4]) -> V { unsafe { bws(vld1q_s32(v.as_ptr())) } }
        #[inline(always)]
        fn setf(v: [f32; 4]) -> V { unsafe { bf(vld1q_f32(v.as_ptr())) } }
        #[inline(always)]
        fn get32(v: V) -> [u32; 4] {
            let mut out = [0; 4];
            unsafe { vst1q_u32(out.as_mut_ptr(), w(v)) };
            out
        }
        #[inline(always)]
        fn getf(v: V) -> [f32; 4] {
            let mut out = [0.0; 4];
            unsafe { vst1q_f32(out.as_mut_ptr(), f(v)) };
            out
        }
        #[inline(always)]
        fn low32(v: V) -> u32 { unsafe { vgetq_lane_u32::<0>(w(v)) } }

        plain! {
            and(a, b) = vandq_u8(a, b);
            or(a, b) = vorrq_u8(a, b);
            xor(a, b) = veorq_u8(a, b);
            without(a, b) = vbicq_u8(a, b);
            add8(a, b) = vaddq_u8(a, b);
            adds8(a, b) = vqaddq_u8(a, b);
            subs8(a, b) = vqsubq_u8(a, b);
            max8(a, b) = vmaxq_u8(a, b);
            min8(a, b) = vminq_u8(a, b);
            mean8(a, b) = vrhaddq_u8(a, b);
            add16(a, b) = bh(vaddq_u16(h(a), h(b)));
            sub16(a, b) = bh(vsubq_u16(h(a), h(b)));
            adds16(a, b) = bh(vqaddq_u16(h(a), h(b)));
            subs16(a, b) = bh(vqsubq_u16(h(a), h(b)));
            mul16(a, b) = bh(vmulq_u16(h(a), h(b)));
            high16(a, b) = bh(vuzp2q_u16(vreinterpretq_u16_u32(vmull_u16(vget_low_u16(h(a)), vget_low_u16(h(b)))), vreinterpretq_u16_u32(vmull_high_u16(h(a), h(b)))));
            highs16(a, b) = bhs(vuzp2q_s16(vreinterpretq_s16_s32(vmull_s16(vget_low_s16(hs(a)), vget_low_s16(hs(b)))), vreinterpretq_s16_s32(vmull_high_s16(hs(a), hs(b)))));
            mulr16(a, b) = bhs(vqrdmulhq_s16(hs(a), hs(b)));
            min16(a, b) = bhs(vminq_s16(hs(a), hs(b)));
            max16(a, b) = bhs(vmaxq_s16(hs(a), hs(b)));
            pairs16(a, b) = bws(vpaddq_s32(vmull_s16(vget_low_s16(hs(a)), vget_low_s16(hs(b))), vmull_high_s16(hs(a), hs(b))));
            add32(a, b) = bw(vaddq_u32(w(a), w(b)));
            sub32(a, b) = bw(vsubq_u32(w(a), w(b)));
            more32(a, b) = bw(vcgtq_s32(ws(a), ws(b)));
            same32(a, b) = bw(vceqq_u32(w(a), w(b)));
            low8(a, b) = vzip1q_u8(a, b);
            up8(a, b) = vzip2q_u8(a, b);
            low16(a, b) = bh(vzip1q_u16(h(a), h(b)));
            up16(a, b) = bh(vzip2q_u16(h(a), h(b)));
            low32s(a, b) = bw(vzip1q_u32(w(a), w(b)));
            up32s(a, b) = bw(vzip2q_u32(w(a), w(b)));
            low64(a, b) = bd(vzip1q_u64(d(a), d(b)));
            up64(a, b) = bd(vzip2q_u64(d(a), d(b)));
            slide(a, b) = vextq_u8::<12>(a, b);
            slip(a, b) = vextq_u8::<4>(a, b);
            pack16(a, b) = vcombine_u8(vqmovun_s16(hs(a)), vqmovun_s16(hs(b)));
            pack32(a, b) = bhs(vcombine_s16(vqmovn_s32(ws(a)), vqmovn_s32(ws(b))));
            addf(a, b) = bf(vaddq_f32(f(a), f(b)));
            subf(a, b) = bf(vsubq_f32(f(a), f(b)));
            mulf(a, b) = bf(vmulq_f32(f(a), f(b)));
            divf(a, b) = bf(vdivq_f32(f(a), f(b)));
            over(a) = { let guess = vrecpeq_f32(f(a)); bf(vmulq_f32(guess, vrecpsq_f32(f(a), guess))) };
            minf(a, b) = bf(vminq_f32(f(a), f(b)));
            maxf(a, b) = bf(vmaxq_f32(f(a), f(b)));
            sqrtf(a) = bf(vsqrtq_f32(f(a)));
            moref(a, b) = bw(vcgtq_f32(f(a), f(b)));
            whole(a) = bws(vcvtq_s32_f32(f(a)));
            small(a) = bf(vcvtq_f32_s32(ws(a)));
        }
        #[inline(always)]
        fn shl16<const N: i32>(a: V) -> V { unsafe { bh(vshlq_u16(h(a), vdupq_n_s16(N as i16))) } }
        #[inline(always)]
        fn shr16<const N: i32>(a: V) -> V { unsafe { bh(vshlq_u16(h(a), vdupq_n_s16(-N as i16))) } }
        #[inline(always)]
        fn sar16<const N: i32>(a: V) -> V { unsafe { bhs(vshlq_s16(hs(a), vdupq_n_s16(-N as i16))) } }
        #[inline(always)]
        fn shl32<const N: i32>(a: V) -> V { unsafe { bw(vshlq_u32(w(a), vdupq_n_s32(N))) } }
        #[inline(always)]
        fn shr32<const N: i32>(a: V) -> V { unsafe { bw(vshlq_u32(w(a), vdupq_n_s32(-N))) } }
        #[inline(always)]
        fn sar32<const N: i32>(a: V) -> V { unsafe { bws(vshlq_s32(ws(a), vdupq_n_s32(-N))) } }
        #[inline(always)]
        fn lane<const N: usize>(a: V) -> V {
            unsafe {
                bw(match N {
                    0 => vdupq_laneq_u32::<0>(w(a)),
                    1 => vdupq_laneq_u32::<1>(w(a)),
                    2 => vdupq_laneq_u32::<2>(w(a)),
                    _ => vdupq_laneq_u32::<3>(w(a)),
                })
            }
        }
        #[inline(always)]
        fn signs(a: V) -> u32 {
            const BITS: [u32; 4] = [1, 2, 4, 8];
            unsafe { vaddvq_u32(vandq_u32(vcltzq_s32(ws(a)), vld1q_u32(BITS.as_ptr()))) }
        }

        #[inline(always)]
        unsafe fn along(from: *const u32, step: &Step) -> V {
            let half = |i: usize| unsafe {
                let pairs = vqtbl1q_u8(vld1q_u8(from.add(step.from[i] as usize).cast()), vld1q_u8(step.order[i].as_ptr()));
                let part = vld1q_u8(step.part[i].as_ptr());
                vrshrn_n_u16::<6>(vpaddq_u16(vmull_u8(vget_low_u8(pairs), vget_low_u8(part)), vmull_high_u8(pairs, part)))
            };
            unsafe { vcombine_u8(half(0), half(1)) }
        }

        type Order = ();
        #[inline(always)]
        fn order() {}
        #[inline(always)]
        unsafe fn four(above: *const u32, below: *const u32, at: V, limit: V, stride: V, _: (), _: Option<*const u32>) -> V {
            let index = Self::get32(Self::pairs16(Self::min16(Self::shr16::<7>(at), limit), stride));
            let part = Self::or(Self::and(at, Self::all16(127)), Self::all16(1));
            let mut parts = [0u16; 8];
            unsafe { vst1q_u16(parts.as_mut_ptr(), h(part)) };
            let one = |i: usize| unsafe {
                let read = |from: *const u32| {
                    let two = vmovl_u8(vld1_u8(from.add(index[i] as usize).cast()));
                    vmla_n_u16(vmul_n_u16(vget_low_u16(two), 128 - parts[i * 2]), vget_high_u16(two), parts[i * 2])
                };
                let (top, bottom) = (vreinterpret_s16_u16(read(above)), vreinterpret_s16_u16(read(below)));
                let step = vqrdmulh_n_s16(vsub_s16(bottom, top), (parts[i * 2 + 1] << 8) as i16);
                vshr_n_u16::<7>(vreinterpret_u16_s16(vadd_s16(top, step)))
            };
            unsafe { vcombine_u8(vmovn_u16(vcombine_u16(one(0), one(1))), vmovn_u16(vcombine_u16(one(2), one(3)))) }
        }
    }
}

// ブラウザ
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
#[derive(Clone, Copy)]
pub struct Wasm;

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod web {
    use super::{Lanes, Step, Wasm};
    use core::arch::wasm32::*;

    macro_rules! plain {
        ($($name:ident($($arg:ident),*) = $body:expr;)*) => {
            $(#[inline(always)] fn $name($($arg: v128),*) -> v128 { $body })*
        };
    }

    impl Lanes for Wasm {
        type V = v128;
        #[inline(always)]
        unsafe fn load(p: *const u8) -> v128 { unsafe { v128_load(p.cast()) } }
        #[inline(always)]
        unsafe fn store(p: *mut u8, v: v128) { unsafe { v128_store(p.cast(), v) } }
        #[inline(always)]
        unsafe fn load_a(p: *const u8) -> v128 { unsafe { v128_load(p.cast()) } }
        #[inline(always)]
        unsafe fn store_a(p: *mut u8, v: v128) { unsafe { v128_store(p.cast(), v) } }
        #[inline(always)]
        unsafe fn stream(p: *mut u8, v: v128) { unsafe { v128_store(p.cast(), v) } }
        #[inline(always)]
        fn fence() {}
        #[inline(always)]
        unsafe fn load8(p: *const u8) -> v128 { unsafe { v128_load64_zero(p.cast()) } }
        #[inline(always)]
        unsafe fn store8(p: *mut u8, v: v128) { unsafe { v128_store64_lane::<0>(v, p.cast()) } }
        #[inline(always)]
        unsafe fn store4(p: *mut u8, v: v128) { unsafe { v128_store32_lane::<0>(v, p.cast()) } }

        #[inline(always)]
        fn zero() -> v128 { u32x4_splat(0) }
        #[inline(always)]
        fn all8(v: u8) -> v128 { u8x16_splat(v) }
        #[inline(always)]
        fn all16(v: i16) -> v128 { i16x8_splat(v) }
        #[inline(always)]
        fn all32(v: i32) -> v128 { i32x4_splat(v) }
        #[inline(always)]
        fn allf(v: f32) -> v128 { f32x4_splat(v) }
        #[inline(always)]
        fn set32(v: [i32; 4]) -> v128 { i32x4(v[0], v[1], v[2], v[3]) }
        #[inline(always)]
        fn setf(v: [f32; 4]) -> v128 { f32x4(v[0], v[1], v[2], v[3]) }
        #[inline(always)]
        fn get32(v: v128) -> [u32; 4] { [u32x4_extract_lane::<0>(v), u32x4_extract_lane::<1>(v), u32x4_extract_lane::<2>(v), u32x4_extract_lane::<3>(v)] }
        #[inline(always)]
        fn getf(v: v128) -> [f32; 4] { [f32x4_extract_lane::<0>(v), f32x4_extract_lane::<1>(v), f32x4_extract_lane::<2>(v), f32x4_extract_lane::<3>(v)] }
        #[inline(always)]
        fn low32(v: v128) -> u32 { u32x4_extract_lane::<0>(v) }

        plain! {
            and(a, b) = v128_and(a, b);
            or(a, b) = v128_or(a, b);
            xor(a, b) = v128_xor(a, b);
            without(a, b) = v128_andnot(a, b);
            add8(a, b) = u8x16_add(a, b);
            adds8(a, b) = u8x16_add_sat(a, b);
            subs8(a, b) = u8x16_sub_sat(a, b);
            max8(a, b) = u8x16_max(a, b);
            min8(a, b) = u8x16_min(a, b);
            mean8(a, b) = u8x16_avgr(a, b);
            add16(a, b) = i16x8_add(a, b);
            sub16(a, b) = i16x8_sub(a, b);
            adds16(a, b) = u16x8_add_sat(a, b);
            subs16(a, b) = u16x8_sub_sat(a, b);
            mul16(a, b) = i16x8_mul(a, b);
            high16(a, b) = i16x8_shuffle::<1, 3, 5, 7, 9, 11, 13, 15>(u32x4_extmul_low_u16x8(a, b), u32x4_extmul_high_u16x8(a, b));
            highs16(a, b) = i16x8_shuffle::<1, 3, 5, 7, 9, 11, 13, 15>(i32x4_extmul_low_i16x8(a, b), i32x4_extmul_high_i16x8(a, b));
            mulr16(a, b) = i16x8_q15mulr_sat(a, b);
            min16(a, b) = i16x8_min(a, b);
            max16(a, b) = i16x8_max(a, b);
            pairs16(a, b) = i32x4_dot_i16x8(a, b);
            add32(a, b) = i32x4_add(a, b);
            sub32(a, b) = i32x4_sub(a, b);
            more32(a, b) = i32x4_gt(a, b);
            same32(a, b) = i32x4_eq(a, b);
            low8(a, b) = i8x16_shuffle::<0, 16, 1, 17, 2, 18, 3, 19, 4, 20, 5, 21, 6, 22, 7, 23>(a, b);
            up8(a, b) = i8x16_shuffle::<8, 24, 9, 25, 10, 26, 11, 27, 12, 28, 13, 29, 14, 30, 15, 31>(a, b);
            low16(a, b) = i16x8_shuffle::<0, 8, 1, 9, 2, 10, 3, 11>(a, b);
            up16(a, b) = i16x8_shuffle::<4, 12, 5, 13, 6, 14, 7, 15>(a, b);
            low32s(a, b) = i32x4_shuffle::<0, 4, 1, 5>(a, b);
            up32s(a, b) = i32x4_shuffle::<2, 6, 3, 7>(a, b);
            low64(a, b) = i64x2_shuffle::<0, 2>(a, b);
            up64(a, b) = i64x2_shuffle::<1, 3>(a, b);
            slide(a, b) = i32x4_shuffle::<3, 4, 5, 6>(a, b);
            slip(a, b) = i32x4_shuffle::<1, 2, 3, 4>(a, b);
            pack16(a, b) = u8x16_narrow_i16x8(a, b);
            pack32(a, b) = i16x8_narrow_i32x4(a, b);
            addf(a, b) = f32x4_add(a, b);
            subf(a, b) = f32x4_sub(a, b);
            mulf(a, b) = f32x4_mul(a, b);
            divf(a, b) = f32x4_div(a, b);
            over(a) = f32x4_div(f32x4_splat(1.0), a);
            minf(a, b) = f32x4_pmin(a, b);
            maxf(a, b) = f32x4_pmax(a, b);
            sqrtf(a) = f32x4_sqrt(a);
            moref(a, b) = f32x4_gt(a, b);
            whole(a) = i32x4_trunc_sat_f32x4(a);
            small(a) = f32x4_convert_i32x4(a);
        }
        #[inline(always)]
        fn shl16<const N: i32>(a: v128) -> v128 { i16x8_shl(a, N as u32) }
        #[inline(always)]
        fn shr16<const N: i32>(a: v128) -> v128 { u16x8_shr(a, N as u32) }
        #[inline(always)]
        fn sar16<const N: i32>(a: v128) -> v128 { i16x8_shr(a, N as u32) }
        #[inline(always)]
        fn shl32<const N: i32>(a: v128) -> v128 { i32x4_shl(a, N as u32) }
        #[inline(always)]
        fn shr32<const N: i32>(a: v128) -> v128 { u32x4_shr(a, N as u32) }
        #[inline(always)]
        fn sar32<const N: i32>(a: v128) -> v128 { i32x4_shr(a, N as u32) }
        #[inline(always)]
        fn lane<const N: usize>(a: v128) -> v128 {
            match N {
                0 => i32x4_shuffle::<0, 0, 0, 0>(a, a),
                1 => i32x4_shuffle::<1, 1, 1, 1>(a, a),
                2 => i32x4_shuffle::<2, 2, 2, 2>(a, a),
                _ => i32x4_shuffle::<3, 3, 3, 3>(a, a),
            }
        }
        #[inline(always)]
        fn signs(a: v128) -> u32 { i32x4_bitmask(a) as u32 }

        #[inline(always)]
        unsafe fn along(from: *const u32, step: &Step) -> v128 {
            let half = |i: usize| {
                let read = |p: *const u8| unsafe { v128_load(p.cast()) };
                let pairs = i8x16_swizzle(read(unsafe { from.add(step.from[i] as usize) }.cast()), read(step.order[i].as_ptr()));
                let part = read(step.part[i].as_ptr());
                let (low, high) = (u16x8_extmul_low_u8x16(pairs, part), u16x8_extmul_high_u8x16(pairs, part));
                let sum = i16x8_add(i16x8_shuffle::<0, 2, 4, 6, 8, 10, 12, 14>(low, high), i16x8_shuffle::<1, 3, 5, 7, 9, 11, 13, 15>(low, high));
                u16x8_shr(i16x8_add(sum, i16x8_splat(32)), 6)
            };
            u8x16_narrow_i16x8(half(0), half(1))
        }

        type Order = ();
        #[inline(always)]
        fn order() {}
        #[inline(always)]
        unsafe fn four(above: *const u32, below: *const u32, at: v128, limit: v128, stride: v128, _: (), _: Option<*const u32>) -> v128 {
            let index = Self::get32(Self::pairs16(Self::min16(Self::shr16::<7>(at), limit), stride));
            let part = Self::or(Self::and(at, Self::all16(127)), Self::all16(1));
            let rest = i16x8_sub(i16x8_splat(128), part);
            // 左の 4 つに 128 - 横、右の 4 つに横
            let across = [
                i16x8_shuffle::<0, 0, 0, 0, 8, 8, 8, 8>(rest, part), i16x8_shuffle::<2, 2, 2, 2, 10, 10, 10, 10>(rest, part),
                i16x8_shuffle::<4, 4, 4, 4, 12, 12, 12, 12>(rest, part), i16x8_shuffle::<6, 6, 6, 6, 14, 14, 14, 14>(rest, part),
            ];
            let down = i16x8_shl(part, 8);
            let read = |from: *const u32, i: usize| i16x8_mul(unsafe { u16x8_load_extend_u8x8(from.add(index[i] as usize).cast()) }, across[i]);
            let two = |from: *const u32, i: usize| {
                let (a, b) = (read(from, i), read(from, i + 1));
                i16x8_add(Self::low64(a, b), Self::up64(a, b))
            };
            let pair = |i: usize, down: v128| {
                let (top, bottom) = (two(above, i), two(below, i));
                u16x8_shr(i16x8_add(top, i16x8_q15mulr_sat(i16x8_sub(bottom, top), down)), 7)
            };
            u8x16_narrow_i16x8(
                pair(0, i16x8_shuffle::<1, 1, 1, 1, 3, 3, 3, 3>(down, down)),
                pair(2, i16x8_shuffle::<5, 5, 5, 5, 7, 7, 7, 7>(down, down)),
            )
        }
    }
}

// どの CPU でも動く、並べた値を 1 つずつ計算するもの
#[derive(Clone, Copy)]
pub struct Plain;

#[derive(Clone, Copy)]
#[repr(C, align(16))]
pub struct Bytes([u8; 16]);

mod scalar {
    use super::{Bytes, Lanes, Plain};
    use core::array::from_fn;

    #[inline(always)]
    fn u16s(v: Bytes) -> [u16; 8] { from_fn(|i| u16::from_ne_bytes([v.0[i * 2], v.0[i * 2 + 1]])) }
    #[inline(always)]
    fn u32s(v: Bytes) -> [u32; 4] { from_fn(|i| u32::from_ne_bytes([v.0[i * 4], v.0[i * 4 + 1], v.0[i * 4 + 2], v.0[i * 4 + 3]])) }
    #[inline(always)]
    fn f32s(v: Bytes) -> [f32; 4] { u32s(v).map(f32::from_bits) }
    #[inline(always)]
    fn from16(v: [u16; 8]) -> Bytes { Bytes(from_fn(|i| v[i / 2].to_ne_bytes()[i % 2])) }
    #[inline(always)]
    fn from32(v: [u32; 4]) -> Bytes { Bytes(from_fn(|i| v[i / 4].to_ne_bytes()[i % 4])) }
    #[inline(always)]
    fn fromf(v: [f32; 4]) -> Bytes { from32(v.map(f32::to_bits)) }
    #[inline(always)]
    fn each8(a: Bytes, b: Bytes, f: impl Fn(u8, u8) -> u8) -> Bytes { Bytes(from_fn(|i| f(a.0[i], b.0[i]))) }
    #[inline(always)]
    fn each16(a: Bytes, b: Bytes, f: impl Fn(u16, u16) -> u16) -> Bytes {
        let (a, b) = (u16s(a), u16s(b));
        from16(from_fn(|i| f(a[i], b[i])))
    }
    #[inline(always)]
    fn each32(a: Bytes, b: Bytes, f: impl Fn(u32, u32) -> u32) -> Bytes {
        let (a, b) = (u32s(a), u32s(b));
        from32(from_fn(|i| f(a[i], b[i])))
    }
    #[inline(always)]
    fn eachf(a: Bytes, b: Bytes, f: impl Fn(f32, f32) -> f32) -> Bytes {
        let (a, b) = (f32s(a), f32s(b));
        fromf(from_fn(|i| f(a[i], b[i])))
    }
    #[inline(always)]
    fn full(on: bool) -> u32 { if on { u32::MAX } else { 0 } }

    impl Lanes for Plain {
        type V = Bytes;
        #[inline(always)]
        unsafe fn load(p: *const u8) -> Bytes { unsafe { Bytes(p.cast::<[u8; 16]>().read_unaligned()) } }
        #[inline(always)]
        unsafe fn store(p: *mut u8, v: Bytes) { unsafe { p.cast::<[u8; 16]>().write_unaligned(v.0) } }
        #[inline(always)]
        unsafe fn load_a(p: *const u8) -> Bytes { unsafe { Self::load(p) } }
        #[inline(always)]
        unsafe fn store_a(p: *mut u8, v: Bytes) { unsafe { Self::store(p, v) } }
        #[inline(always)]
        unsafe fn stream(p: *mut u8, v: Bytes) { unsafe { Self::store(p, v) } }
        #[inline(always)]
        fn fence() {}
        #[inline(always)]
        unsafe fn load8(p: *const u8) -> Bytes {
            let low = unsafe { p.cast::<[u8; 8]>().read_unaligned() };
            Bytes(from_fn(|i| if i < 8 { low[i] } else { 0 }))
        }
        #[inline(always)]
        unsafe fn store8(p: *mut u8, v: Bytes) { unsafe { p.cast::<[u8; 8]>().write_unaligned(from_fn(|i| v.0[i])) } }
        #[inline(always)]
        unsafe fn store4(p: *mut u8, v: Bytes) { unsafe { p.cast::<[u8; 4]>().write_unaligned(from_fn(|i| v.0[i])) } }

        #[inline(always)]
        fn zero() -> Bytes { Bytes([0; 16]) }
        #[inline(always)]
        fn all8(v: u8) -> Bytes { Bytes([v; 16]) }
        #[inline(always)]
        fn all16(v: i16) -> Bytes { from16([v as u16; 8]) }
        #[inline(always)]
        fn all32(v: i32) -> Bytes { from32([v as u32; 4]) }
        #[inline(always)]
        fn allf(v: f32) -> Bytes { fromf([v; 4]) }
        #[inline(always)]
        fn set32(v: [i32; 4]) -> Bytes { from32(v.map(|v| v as u32)) }
        #[inline(always)]
        fn setf(v: [f32; 4]) -> Bytes { fromf(v) }
        #[inline(always)]
        fn get32(v: Bytes) -> [u32; 4] { u32s(v) }
        #[inline(always)]
        fn getf(v: Bytes) -> [f32; 4] { f32s(v) }
        #[inline(always)]
        fn low32(v: Bytes) -> u32 { u32s(v)[0] }

        #[inline(always)]
        fn and(a: Bytes, b: Bytes) -> Bytes { each32(a, b, |a, b| a & b) }
        #[inline(always)]
        fn or(a: Bytes, b: Bytes) -> Bytes { each32(a, b, |a, b| a | b) }
        #[inline(always)]
        fn xor(a: Bytes, b: Bytes) -> Bytes { each32(a, b, |a, b| a ^ b) }
        #[inline(always)]
        fn without(a: Bytes, b: Bytes) -> Bytes { each32(a, b, |a, b| a & !b) }
        #[inline(always)]
        fn add8(a: Bytes, b: Bytes) -> Bytes { each8(a, b, u8::wrapping_add) }
        #[inline(always)]
        fn adds8(a: Bytes, b: Bytes) -> Bytes { each8(a, b, u8::saturating_add) }
        #[inline(always)]
        fn subs8(a: Bytes, b: Bytes) -> Bytes { each8(a, b, u8::saturating_sub) }
        #[inline(always)]
        fn max8(a: Bytes, b: Bytes) -> Bytes { each8(a, b, u8::max) }
        #[inline(always)]
        fn min8(a: Bytes, b: Bytes) -> Bytes { each8(a, b, u8::min) }
        #[inline(always)]
        fn mean8(a: Bytes, b: Bytes) -> Bytes { each8(a, b, |a, b| ((a as u16 + b as u16 + 1) / 2) as u8) }
        #[inline(always)]
        fn add16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, u16::wrapping_add) }
        #[inline(always)]
        fn sub16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, u16::wrapping_sub) }
        #[inline(always)]
        fn adds16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, u16::saturating_add) }
        #[inline(always)]
        fn subs16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, u16::saturating_sub) }
        #[inline(always)]
        fn mul16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, u16::wrapping_mul) }
        #[inline(always)]
        fn high16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, |a, b| ((a as u32 * b as u32) >> 16) as u16) }
        #[inline(always)]
        fn highs16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, |a, b| ((a as i16 as i32 * b as i16 as i32) >> 16) as u16) }
        #[inline(always)]
        fn mulr16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, |a, b| (a as i16 as i32 * b as i16 as i32 + 0x4000 >> 15) as u16) }
        #[inline(always)]
        fn min16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, |a, b| (a as i16).min(b as i16) as u16) }
        #[inline(always)]
        fn max16(a: Bytes, b: Bytes) -> Bytes { each16(a, b, |a, b| (a as i16).max(b as i16) as u16) }
        #[inline(always)]
        fn shl16<const N: i32>(a: Bytes) -> Bytes { from16(u16s(a).map(|v| v << N)) }
        #[inline(always)]
        fn shr16<const N: i32>(a: Bytes) -> Bytes { from16(u16s(a).map(|v| v >> N)) }
        #[inline(always)]
        fn sar16<const N: i32>(a: Bytes) -> Bytes { from16(u16s(a).map(|v| (v as i16 >> N) as u16)) }
        #[inline(always)]
        fn pairs16(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (u16s(a).map(|v| v as i16 as i32), u16s(b).map(|v| v as i16 as i32));
            from32(from_fn(|i| (a[i * 2] * b[i * 2]).wrapping_add(a[i * 2 + 1] * b[i * 2 + 1]) as u32))
        }
        #[inline(always)]
        fn add32(a: Bytes, b: Bytes) -> Bytes { each32(a, b, u32::wrapping_add) }
        #[inline(always)]
        fn sub32(a: Bytes, b: Bytes) -> Bytes { each32(a, b, u32::wrapping_sub) }
        #[inline(always)]
        fn shl32<const N: i32>(a: Bytes) -> Bytes { from32(u32s(a).map(|v| v << N)) }
        #[inline(always)]
        fn shr32<const N: i32>(a: Bytes) -> Bytes { from32(u32s(a).map(|v| v >> N)) }
        #[inline(always)]
        fn sar32<const N: i32>(a: Bytes) -> Bytes { from32(u32s(a).map(|v| (v as i32 >> N) as u32)) }
        #[inline(always)]
        fn more32(a: Bytes, b: Bytes) -> Bytes { each32(a, b, |a, b| full(a as i32 > b as i32)) }
        #[inline(always)]
        fn same32(a: Bytes, b: Bytes) -> Bytes { each32(a, b, |a, b| full(a == b)) }

        #[inline(always)]
        fn low8(a: Bytes, b: Bytes) -> Bytes { Bytes(from_fn(|i| if i % 2 == 0 { a.0[i / 2] } else { b.0[i / 2] })) }
        #[inline(always)]
        fn up8(a: Bytes, b: Bytes) -> Bytes { Bytes(from_fn(|i| if i % 2 == 0 { a.0[8 + i / 2] } else { b.0[8 + i / 2] })) }
        #[inline(always)]
        fn low16(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (u16s(a), u16s(b));
            from16(from_fn(|i| if i % 2 == 0 { a[i / 2] } else { b[i / 2] }))
        }
        #[inline(always)]
        fn up16(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (u16s(a), u16s(b));
            from16(from_fn(|i| if i % 2 == 0 { a[4 + i / 2] } else { b[4 + i / 2] }))
        }
        #[inline(always)]
        fn low32s(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (u32s(a), u32s(b));
            from32([a[0], b[0], a[1], b[1]])
        }
        #[inline(always)]
        fn up32s(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (u32s(a), u32s(b));
            from32([a[2], b[2], a[3], b[3]])
        }
        #[inline(always)]
        fn low64(a: Bytes, b: Bytes) -> Bytes { Bytes(from_fn(|i| if i < 8 { a.0[i] } else { b.0[i - 8] })) }
        #[inline(always)]
        fn up64(a: Bytes, b: Bytes) -> Bytes { Bytes(from_fn(|i| if i < 8 { a.0[8 + i] } else { b.0[i] })) }
        #[inline(always)]
        fn slide(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (u32s(a), u32s(b));
            from32([a[3], b[0], b[1], b[2]])
        }
        #[inline(always)]
        fn slip(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (u32s(a), u32s(b));
            from32([a[1], a[2], a[3], b[0]])
        }
        #[inline(always)]
        fn lane<const N: usize>(a: Bytes) -> Bytes { from32([u32s(a)[N]; 4]) }
        #[inline(always)]
        fn pack16(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (u16s(a), u16s(b));
            Bytes(from_fn(|i| (if i < 8 { a[i] } else { b[i - 8] } as i16).clamp(0, 255) as u8))
        }
        #[inline(always)]
        fn pack32(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (u32s(a), u32s(b));
            from16(from_fn(|i| (if i < 4 { a[i] } else { b[i - 4] } as i32).clamp(-32768, 32767) as u16))
        }

        #[inline(always)]
        fn addf(a: Bytes, b: Bytes) -> Bytes { eachf(a, b, |a, b| a + b) }
        #[inline(always)]
        fn subf(a: Bytes, b: Bytes) -> Bytes { eachf(a, b, |a, b| a - b) }
        #[inline(always)]
        fn mulf(a: Bytes, b: Bytes) -> Bytes { eachf(a, b, |a, b| a * b) }
        #[inline(always)]
        fn divf(a: Bytes, b: Bytes) -> Bytes { eachf(a, b, |a, b| a / b) }
        #[inline(always)]
        fn over(a: Bytes) -> Bytes { eachf(a, a, |a, _| 1.0 / a) }
        #[inline(always)]
        fn minf(a: Bytes, b: Bytes) -> Bytes { eachf(a, b, |a, b| if a < b { a } else { b }) }
        #[inline(always)]
        fn maxf(a: Bytes, b: Bytes) -> Bytes { eachf(a, b, |a, b| if a > b { a } else { b }) }
        #[inline(always)]
        fn sqrtf(a: Bytes) -> Bytes { fromf(f32s(a).map(libm::sqrtf)) }
        #[inline(always)]
        fn moref(a: Bytes, b: Bytes) -> Bytes {
            let (a, b) = (f32s(a), f32s(b));
            from32(from_fn(|i| full(a[i] > b[i])))
        }
        #[inline(always)]
        fn whole(a: Bytes) -> Bytes { from32(f32s(a).map(|v| v as i32 as u32)) }
        #[inline(always)]
        fn small(a: Bytes) -> Bytes { fromf(u32s(a).map(|v| v as i32 as f32)) }
        #[inline(always)]
        fn signs(a: Bytes) -> u32 { u32s(a).iter().enumerate().map(|(i, v)| (v >> 31) << i).sum() }

        type Order = ();
        #[inline(always)]
        fn order() {}
        #[inline(always)]
        unsafe fn four(above: *const u32, below: *const u32, at: Bytes, limit: Bytes, stride: Bytes, _: (), _: Option<*const u32>) -> Bytes {
            let index = Self::get32(Self::pairs16(Self::min16(Self::shr16::<7>(at), limit), stride));
            let part = u16s(at).map(|v| (v & 127 | 1) as i32);
            from32(from_fn(|i| {
                let (x, y) = (part[i * 2], part[i * 2 + 1]);
                let read = |from: *const u32, k: usize| unsafe { (*from.add(index[i] as usize + k)).to_le_bytes() };
                let texels = [read(above, 0), read(above, 1), read(below, 0), read(below, 1)];
                u32::from_le_bytes(from_fn(|c| {
                    let [a, b, c, d] = texels.map(|texel| texel[c] as i32);
                    let (top, bottom) = (a * (128 - x) + b * x, c * (128 - x) + d * x);
                    ((top + ((bottom - top) * y + 64 >> 7)) >> 7) as u8
                }))
            }))
        }
    }
}

// 16 の倍数の場所から始まる、画素などの並び。長さは 4 の倍数に切り上げる
#[derive(Default)]
pub struct Aligned(alloc::vec::Vec<Quad>);

#[derive(Clone, Copy, Default)]
#[repr(C, align(16))]
struct Quad([u32; 4]);

impl Aligned {
    // 短くしても、メモリは返さない。描く大きさは遊んでいる間に何度も変わる
    pub fn resize(&mut self, len: usize) {
        self.0.resize(len.div_ceil(4), Quad::default());
    }
}

impl core::ops::Deref for Aligned {
    type Target = [u32];
    fn deref(&self) -> &[u32] { unsafe { core::slice::from_raw_parts(self.0.as_ptr().cast(), self.0.len() * 4) } }
}

impl core::ops::DerefMut for Aligned {
    fn deref_mut(&mut self) -> &mut [u32] { unsafe { core::slice::from_raw_parts_mut(self.0.as_mut_ptr().cast(), self.0.len() * 4) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simd::Cpu;

    // どの CPU の命令でも、1 つずつ計算したものと同じ答えになる
    struct Ops([[u8; 16]; 3]);

    impl Job for Ops {
        type Out = alloc::vec::Vec<(&'static str, [u8; 16])>;
        #[inline(always)]
        fn run<L: Lanes>(self) -> Self::Out {
            let [a, b, c] = self.0.map(|v| unsafe { L::load(v.as_ptr()) });
            let mut out = alloc::vec::Vec::new();
            macro_rules! two {
                ($($name:ident)*) => { $(out.push((stringify!($name), L::$name(a, b)));)* };
            }
            two!(and or xor without add8 adds8 subs8 max8 min8 mean8 add16 sub16 adds16 subs16 mul16 high16 highs16 mulr16 min16 max16 pairs16);
            two!(add32 sub32 more32 same32 low8 up8 low16 up16 low32s up32s low64 up64 slide slip pack16 pack32);
            out.push(("shl16", L::shl16::<3>(a)));
            out.push(("shr16", L::shr16::<3>(a)));
            out.push(("sar16", L::sar16::<3>(a)));
            out.push(("shl32", L::shl32::<5>(a)));
            out.push(("shr32", L::shr32::<5>(a)));
            out.push(("sar32", L::sar32::<5>(a)));
            out.push(("pick", L::pick(c, a, b)));
            out.push(("lane", L::xor(L::xor(L::lane::<0>(a), L::lane::<1>(b)), L::xor(L::lane::<2>(c), L::lane::<3>(a)))));
            // 小数は、桁の収まる値にしてから
            let (x, y) = (L::mulf(L::small(L::sar32::<16>(a)), L::allf(0.25)), L::mulf(L::small(L::sar32::<16>(b)), L::allf(0.5)));
            for (name, v) in [("addf", L::addf(x, y)), ("subf", L::subf(x, y)), ("mulf", L::mulf(x, y)), ("minf", L::minf(x, y)), ("maxf", L::maxf(x, y)), ("moref", L::moref(x, y)), ("whole", L::whole(x))] {
                out.push((name, v));
            }
            out.push(("signs", L::all32(L::signs(a) as i32)));
            out.push(("low32", L::all32(L::low32(b) as i32)));
            out.push(("get32", L::set32(L::get32(c).map(|v| v as i32))));
            let bits = L::all16(0x7F);
            out.push(("mix", L::mix(a, b, L::and(c, bits), L::and(b, bits))));
            out.push(("glow", L::glow(a, b)));
            out.into_iter().map(|(name, v)| {
                let mut bytes = [0u8; 16];
                unsafe { L::store(bytes.as_mut_ptr(), v) };
                (name, bytes)
            }).collect()
        }
    }

    #[test]
    fn every_cpu_gives_the_same_answers() {
        let mut seed = 0x1234_5678u32;
        for _ in 0..400 {
            let values = [(); 3].map(|_| [(); 16].map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as u8
            }));
            let plain = Ops(values).run::<Plain>();
            for cpu in Cpu::every() {
                for (one, other) in plain.iter().zip(cpu.run(Ops(values))) {
                    assert_eq!(*one, other, "{cpu:?} {values:?}");
                }
            }
        }
    }

    struct Over([f32; 4]);

    impl Job for Over {
        type Out = [f32; 4];
        #[inline(always)]
        fn run<L: Lanes>(self) -> [f32; 4] { L::getf(L::mulf(L::over(L::setf(self.0)), L::setf(self.0))) }
    }

    #[test]
    fn over_is_close_on_every_cpu() {
        for cpu in Cpu::every() {
            for step in 0..4000 {
                let v = libm::powf(1.007, step as f32 - 2000.0);
                let found = cpu.run(Over([v, v * 1.3, v * 1.7, v * 1.99]));
                assert!(found.iter().all(|one| (one - 1.0).abs() < 4e-4), "{cpu:?} {v} {found:?}");
            }
        }
    }

    struct Glows(u8, u8);

    impl Job for Glows {
        type Out = u8;
        #[inline(always)]
        fn run<L: Lanes>(self) -> u8 { L::low32(L::glow(L::all8(self.0), L::all8(self.1))) as u8 }
    }

    #[test]
    fn glow_adds_light() {
        for a in 0..=255u8 {
            assert_eq!(Glows(a, 0).run::<Plain>(), a);
            for b in 0..=a {
                let exact = libm::cbrtf((a as f32).powi(3) + (b as f32).powi(3)).min(255.0);
                let found = Glows(a, b).run::<Plain>();
                assert!((found as f32 - exact).abs() < 3.0, "{a} {b}: {found} {exact}");
                assert_eq!(found, Glows(b, a).run::<Plain>());
            }
        }
    }

    struct Four<'a>(&'a [u32], [[i16; 2]; 4]);

    impl Job for Four<'_> {
        type Out = [[u32; 4]; 2];
        #[inline(always)]
        fn run<L: Lanes>(self) -> Self::Out {
            let at = L::set32(self.1.map(|[x, y]| (y as i32) << 16 | x as i32));
            let (limit, stride) = (L::all32(2 << 16 | 2), L::all32(4 << 16 | 1));
            let from = self.0.as_ptr();
            [L::get32(unsafe { L::four(from, from.add(4), at, limit, stride, L::order(), None) }), L::get32(unsafe { L::near(from, at, limit, stride) })]
        }
    }

    #[test]
    fn four_blends_the_same_on_every_cpu() {
        let texels: [u32; 16] = core::array::from_fn(|i| (i as u32).wrapping_mul(0x1F3D_5B79) ^ 0xA5C3_0F1E);
        for step in 0..128 {
            // 上限の 2 を超える場所は、2 として読む
            let at = [[step, 127 - step], [128 + step / 2, 256 + 3], [256 + 64, step * 2], [step * 3, 500]];
            let plain = Four(&texels, at).run::<Plain>();
            assert_eq!(plain[1][0], texels[0]);
            assert_eq!(plain[1][1], texels[2 * 4 + 1]);
            for cpu in Cpu::every() {
                let fast = cpu.run(Four(&texels, at));
                assert_eq!(plain[1], fast[1]);
                for (a, b) in plain[0].iter().zip(fast[0]) {
                    for shift in [0, 8, 16, 24] {
                        // SSE2 だけは、途中で 8 ビットに丸める
                        assert!(((a >> shift & 255) as i32 - (b >> shift & 255) as i32).abs() <= 1, "{cpu:?} {a:08x} {b:08x}");
                    }
                }
            }
        }
    }
}
