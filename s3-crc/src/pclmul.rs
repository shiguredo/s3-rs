//! x86_64 の PCLMULQDQ を使う CRC-32 / CRC-64/NVME の 8 レーン折り畳み。
//!
//! 128 ビットのレーンを 8 本使い、128 バイトずつ折り畳む。各レーンの
//! 折り畳み定数は `x^(32k) mod P` (CRC-32) または `x^(64k) mod P`
//! (CRC-64/NVME) の反射表現で、多項式から導出できる。8 レーンを結合した
//! 後は 16 バイトをスカラー経路で縮約し、端数もスカラー経路で処理する。
//!
//! AVX2 / AVX-512 では、同じ 8 レーンを 256 / 512 ビットのレジスターに
//! 2 / 4 レーンずつ入れて折り畳む。レーンの重みと定数は SSE 経路と同じ。
//!
//! 8 レーン折り畳みのキー列は、レーン間の距離に応じた多項式剰余から
//! 生成する。値はコンパイル時に確定する。各カーネルはスカラー経路との
//! 差分試験で確認する。

#[cfg(target_arch = "x86_64")]
use std::sync::OnceLock;

#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::{
    __m128i, __m256i, __m512i, _mm_and_si128, _mm_clmulepi64_si128, _mm_cvtsi32_si128,
    _mm_cvtsi64_si128, _mm_loadu_si128, _mm_set_epi64x, _mm_setzero_si128, _mm_slli_si128,
    _mm_srli_si128, _mm_storeu_si128, _mm_xor_si128, _mm256_broadcastsi128_si256,
    _mm256_castsi256_si128, _mm256_clmulepi64_epi128, _mm256_extracti128_si256, _mm256_loadu_si256,
    _mm256_xor_si256, _mm256_zextsi128_si256, _mm512_broadcast_i32x4, _mm512_castsi512_si128,
    _mm512_clmulepi64_epi128, _mm512_extracti32x4_epi32, _mm512_loadu_si512, _mm512_xor_si512,
    _mm512_zextsi128_si512,
};

/// 64 ビット値の下位 `bits` ビットを反転する。
#[cfg(target_arch = "x86_64")]
const fn bit_reverse(mut value: u64, bits: u32) -> u64 {
    let mut result = 0u64;
    let mut index = 0;
    while index < bits {
        result = (result << 1) | (value & 1);
        value >>= 1;
        index += 1;
    }
    result
}

/// CRC-32 の折り畳みキーを多項式剰余から計算する。
#[cfg(target_arch = "x86_64")]
const fn crc32_key(exponent: u32) -> u64 {
    if exponent < 32 {
        return 0;
    }
    let mut value = 0x8000_0000u64;
    let mut index = 0;
    while index < exponent - 31 {
        value <<= 1;
        if value & 0x1_0000_0000 != 0 {
            value ^= 0x1_04c1_1db7;
        }
        index += 1;
    }
    bit_reverse(value, 64) >> 31
}

/// CRC-64/NVME の折り畳みキーを多項式剰余から計算する。
#[cfg(target_arch = "x86_64")]
const fn crc64_key(exponent: u32) -> u64 {
    if exponent <= 64 {
        return 0;
    }
    let mut value = 0x8000_0000_0000_0000u64;
    let mut index = 0;
    while index < exponent - 64 {
        let msb = value >> 63;
        value <<= 1;
        if msb != 0 {
            value ^= 0xad93_d235_94c9_3659;
        }
        index += 1;
    }
    bit_reverse(value, 64)
}

/// CRC-32 の Barrett 縮約用 mu を計算する。
#[cfg(target_arch = "x86_64")]
const fn crc32_mu() -> u64 {
    let mut numerator = 0x1_0000_0000u64;
    let mut quotient = 0u64;
    let mut index = 0;
    while index < 33 {
        quotient <<= 1;
        if numerator & 0x1_0000_0000 != 0 {
            quotient |= 1;
            numerator ^= 0x1_04c1_1db7;
        }
        numerator <<= 1;
        index += 1;
    }
    bit_reverse(quotient, 64) >> 31
}

/// CRC-32 の PCLMULQDQ 用反射多項式を計算する。
#[cfg(target_arch = "x86_64")]
const fn crc32_poly_simd() -> u64 {
    (bit_reverse(0x04c1_1db7, 32) << 1) | 1
}

/// CRC-64/NVME の Barrett 縮約用 mu を計算する。
#[cfg(target_arch = "x86_64")]
const fn crc64_mu() -> u64 {
    let mut numerator_high = 1u64;
    let mut numerator_low = 0u64;
    let mut quotient = 0u64;
    let mut index = 0;
    while index < 64 {
        quotient <<= 1;
        if numerator_high != 0 {
            quotient |= 1;
            numerator_low ^= 0xad93_d235_94c9_3659;
        }
        numerator_high = numerator_low >> 63;
        numerator_low <<= 1;
        index += 1;
    }
    bit_reverse(quotient, 64)
}

/// CRC-64/NVME の PCLMULQDQ 用反射多項式を計算する。
#[cfg(target_arch = "x86_64")]
const fn crc64_poly_simd() -> u64 {
    (bit_reverse(0xad93_d235_94c9_3659, 64) << 1) | 1
}

/// CRC-32 の 128 ビット折り畳みキー。
#[cfg(target_arch = "x86_64")]
const FOLD_KEYS_CRC32: (u64, u64) = (crc32_key(1056), crc32_key(992));

/// CRC-32 の最終縮約キー。
#[cfg(target_arch = "x86_64")]
const FINAL_KEYS_CRC32: (u64, u64) = (crc32_key(64), crc32_key(96));

/// CRC-32 の Barrett 縮約用キー。
#[cfg(target_arch = "x86_64")]
const MU_POLY_CRC32: (u64, u64) = (crc32_mu(), crc32_poly_simd());

/// CRC-32 の 8 レーン結合キー。
///
/// 先頭のレーンほど長い距離の重みを持ち、各要素は (高い重み, 低い重み) の順に並ぶ。
#[cfg(target_arch = "x86_64")]
const LANE_KEYS_CRC32: [(u64, u64); 7] = [
    (crc32_key(928), crc32_key(864)),
    (crc32_key(800), crc32_key(736)),
    (crc32_key(672), crc32_key(608)),
    (crc32_key(544), crc32_key(480)),
    (crc32_key(416), crc32_key(352)),
    (crc32_key(288), crc32_key(224)),
    (crc32_key(160), crc32_key(96)),
];

/// CRC-64/NVME の 128 ビット折り畳みキー。
#[cfg(target_arch = "x86_64")]
const FOLD_KEYS_CRC64NVME: (u64, u64) = (crc64_key(1088), crc64_key(1024));

/// CRC-64/NVME の最終縮約キー。
#[cfg(target_arch = "x86_64")]
const FINAL_KEYS_CRC64NVME: (u64, u64) = (crc64_key(64), crc64_key(128));

/// CRC-64/NVME の Barrett 縮約用キー。
#[cfg(target_arch = "x86_64")]
const MU_POLY_CRC64NVME: (u64, u64) = (crc64_mu(), crc64_poly_simd());

/// CRC-64/NVME の 8 レーン結合キー。
///
/// 先頭のレーンほど長い距離の重みを持ち、各要素は (高い重み, 低い重み) の順に並ぶ。
#[cfg(target_arch = "x86_64")]
const LANE_KEYS_CRC64NVME: [(u64, u64); 7] = [
    (crc64_key(960), crc64_key(896)),
    (crc64_key(832), crc64_key(768)),
    (crc64_key(704), crc64_key(640)),
    (crc64_key(576), crc64_key(512)),
    (crc64_key(448), crc64_key(384)),
    (crc64_key(320), crc64_key(256)),
    (crc64_key(192), crc64_key(128)),
];

/// x86_64 で使うカーネルの種類。
#[cfg(target_arch = "x86_64")]
#[derive(Clone, Copy)]
enum Level {
    /// AVX-512 の VPCLMULQDQ。
    Avx512,
    /// AVX2 の VPCLMULQDQ。
    Avx2,
    /// SSE の PCLMULQDQ。
    Sse,
    /// スカラー経路。
    Scalar,
}

#[cfg(target_arch = "x86_64")]
static LEVEL: OnceLock<Level> = OnceLock::new();

#[cfg(target_arch = "x86_64")]
fn level() -> Level {
    *LEVEL.get_or_init(detect)
}

#[cfg(target_arch = "x86_64")]
fn detect() -> Level {
    use std::arch;
    let pclmul = arch::is_x86_feature_detected!("pclmulqdq");
    if pclmul
        && arch::is_x86_feature_detected!("avx512f")
        && arch::is_x86_feature_detected!("vpclmulqdq")
    {
        return Level::Avx512;
    }
    if pclmul
        && arch::is_x86_feature_detected!("avx2")
        && arch::is_x86_feature_detected!("vpclmulqdq")
    {
        return Level::Avx2;
    }
    if pclmul {
        return Level::Sse;
    }
    Level::Scalar
}

/// 内部状態 `state` に `bytes` を反映する。
#[inline]
pub(crate) fn update_crc32(state: u32, bytes: &[u8]) -> u32 {
    #[cfg(target_arch = "x86_64")]
    {
        if bytes.len() >= 128 {
            match level() {
                // SAFETY: `level()` は各カーネルが要求する CPU 特徴を検出してから返す。
                Level::Avx512 => return unsafe { update_crc32_avx512(state, bytes) },
                // SAFETY: 上と同じ。
                Level::Avx2 => return unsafe { update_crc32_avx2(state, bytes) },
                // SAFETY: 上と同じ。
                Level::Sse => return unsafe { update_crc32_sse(state, bytes) },
                Level::Scalar => {}
            }
        }
    }
    crate::scalar::update_crc32(state, bytes)
}

/// 内部状態 `state` に `bytes` を反映する。
#[inline]
pub(crate) fn update_crc64(state: u64, bytes: &[u8]) -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        if bytes.len() >= 128 {
            match level() {
                // SAFETY: `level()` は各カーネルが要求する CPU 特徴を検出してから返す。
                Level::Avx512 => return unsafe { update_crc64_avx512(state, bytes) },
                // SAFETY: 上と同じ。
                Level::Avx2 => return unsafe { update_crc64_avx2(state, bytes) },
                // SAFETY: 上と同じ。
                Level::Sse => return unsafe { update_crc64_sse(state, bytes) },
                Level::Scalar => {}
            }
        }
    }
    crate::crc64::update(state, bytes)
}

#[cfg(target_arch = "x86_64")]
#[inline]
fn get128(bytes: &mut &[u8]) -> __m128i {
    let (head, rest) = bytes.split_at(16);
    *bytes = rest;
    // SAFETY: `head` は 16 バイトあり、`_mm_loadu_si128` は整列を要求しない。
    unsafe { _mm_loadu_si128(head.as_ptr().cast::<__m128i>()) }
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn get256(bytes: &mut &[u8]) -> __m256i {
    let (head, rest) = bytes.split_at(32);
    *bytes = rest;
    unsafe { _mm256_loadu_si256(head.as_ptr().cast::<__m256i>()) }
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx512f")]
unsafe fn get512(bytes: &mut &[u8]) -> __m512i {
    let (head, rest) = bytes.split_at(64);
    *bytes = rest;
    unsafe { _mm512_loadu_si512(head.as_ptr().cast::<__m512i>()) }
}

/// CRC-32 の折り畳み定数を作る。
#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn coeff32(high: u64, low: u64) -> __m128i {
    _mm_set_epi64x(high as i64, low as i64)
}

/// CRC-64 の折り畳み定数を作る。
#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn coeff64(high: u64, low: u64) -> __m128i {
    _mm_set_epi64x(low as i64, high as i64)
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn fold32(state: __m128i, coeff: __m128i, data: __m128i) -> __m128i {
    let high = _mm_clmulepi64_si128(state, coeff, 0x10);
    let low = _mm_clmulepi64_si128(state, coeff, 0x01);
    _mm_xor_si128(_mm_xor_si128(high, low), data)
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn fold64(state: __m128i, coeff: __m128i, data: __m128i) -> __m128i {
    let high = _mm_clmulepi64_si128(state, coeff, 0x00);
    let low = _mm_clmulepi64_si128(state, coeff, 0x11);
    _mm_xor_si128(_mm_xor_si128(high, low), data)
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx2,vpclmulqdq")]
unsafe fn fold256_32(state: __m256i, coeff: __m256i, data: __m256i) -> __m256i {
    let high = _mm256_clmulepi64_epi128(state, coeff, 0x10);
    let low = _mm256_clmulepi64_epi128(state, coeff, 0x01);
    _mm256_xor_si256(_mm256_xor_si256(high, low), data)
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx2,vpclmulqdq")]
unsafe fn fold256_64(state: __m256i, coeff: __m256i, data: __m256i) -> __m256i {
    let high = _mm256_clmulepi64_epi128(state, coeff, 0x00);
    let low = _mm256_clmulepi64_epi128(state, coeff, 0x11);
    _mm256_xor_si256(_mm256_xor_si256(high, low), data)
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx512f,vpclmulqdq")]
unsafe fn fold512_32(state: __m512i, coeff: __m512i, data: __m512i) -> __m512i {
    let high = _mm512_clmulepi64_epi128(state, coeff, 0x10);
    let low = _mm512_clmulepi64_epi128(state, coeff, 0x01);
    _mm512_xor_si512(_mm512_xor_si512(high, low), data)
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx512f,vpclmulqdq")]
unsafe fn fold512_64(state: __m512i, coeff: __m512i, data: __m512i) -> __m512i {
    let high = _mm512_clmulepi64_epi128(state, coeff, 0x00);
    let low = _mm512_clmulepi64_epi128(state, coeff, 0x11);
    _mm512_xor_si512(_mm512_xor_si512(high, low), data)
}

#[cfg(target_arch = "x86_64")]
#[inline]
fn extract_lane(vector: __m128i, index: usize) -> u64 {
    let mut lanes = [0u64; 2];
    // SAFETY: `lanes` は 16 バイトあり、`_mm_storeu_si128` は整列を要求しない。
    unsafe { _mm_storeu_si128(lanes.as_mut_ptr().cast::<__m128i>(), vector) };
    lanes[index]
}

/// 32 ビット CRC の 16 バイトを 8 バイトへ折り畳み、Barrett 縮約する。
#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn final32(state: __m128i) -> u32 {
    let low = _mm_set_epi64x(0, FINAL_KEYS_CRC32.1 as i64);
    let high = _mm_set_epi64x(FINAL_KEYS_CRC32.0 as i64, 0);
    let folded = _mm_clmulepi64_si128(state, low, 0x00);
    let shifted = _mm_srli_si128(state, 8);
    let mut state = _mm_xor_si128(folded, shifted);
    let mask = _mm_set_epi64x(
        0xffff_ffff_ffff_ffffu64 as i64,
        0xffff_ffff_0000_0000u64 as i64,
    );
    let masked = _mm_and_si128(state, mask);
    let shifted = _mm_slli_si128(state, 12);
    let folded = _mm_clmulepi64_si128(shifted, high, 0x11);
    state = _mm_xor_si128(folded, masked);

    let mu_poly = _mm_set_epi64x(MU_POLY_CRC32.1 as i64, MU_POLY_CRC32.0 as i64);
    let first = _mm_clmulepi64_si128(state, mu_poly, 0x00);
    let second = _mm_clmulepi64_si128(first, mu_poly, 0x10);
    let reduced = _mm_xor_si128(state, second);
    extract_lane(reduced, 1) as u32
}

/// 64 ビット CRC の 16 バイトを 8 バイトへ折り畳み、Barrett 縮約する。
#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn final64(state: __m128i) -> u64 {
    let coeff = _mm_set_epi64x(FINAL_KEYS_CRC64NVME.1 as i64, FINAL_KEYS_CRC64NVME.0 as i64);
    let folded = _mm_clmulepi64_si128(coeff, state, 0x01);
    let shifted = _mm_srli_si128(state, 8);
    let state = _mm_xor_si128(folded, shifted);

    let mu_poly = _mm_set_epi64x(MU_POLY_CRC64NVME.1 as i64, MU_POLY_CRC64NVME.0 as i64);
    let first = _mm_clmulepi64_si128(state, mu_poly, 0x00);
    let second = _mm_clmulepi64_si128(first, mu_poly, 0x10);
    let first_shifted = _mm_slli_si128(first, 8);
    let reduced = _mm_xor_si128(_mm_xor_si128(second, first_shifted), state);
    extract_lane(reduced, 1)
}

/// 32 ビット CRC の 8 レーンを結合し、端数を処理する。
#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn finish32(lanes: [__m128i; 8], rest: &[u8]) -> u32 {
    let mut reduced = lanes[7];
    for (index, &(high, low)) in LANE_KEYS_CRC32.iter().enumerate() {
        let coeff = unsafe { coeff32(high, low) };
        reduced = unsafe { fold32(lanes[index], coeff, reduced) };
    }
    crate::scalar::update_crc32(unsafe { final32(reduced) }, rest)
}

/// 64 ビット CRC の 8 レーンを結合し、端数を処理する。
#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn finish64(lanes: [__m128i; 8], rest: &[u8]) -> u64 {
    let mut reduced = lanes[7];
    for (index, &(high, low)) in LANE_KEYS_CRC64NVME.iter().enumerate() {
        let coeff = unsafe { coeff64(high, low) };
        reduced = unsafe { fold64(lanes[index], coeff, reduced) };
    }
    crate::crc64::update(unsafe { final64(reduced) }, rest)
}

/// PCLMULQDQ (SSE) で CRC-32 を計算する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn update_crc32_sse(state: u32, bytes: &[u8]) -> u32 {
    debug_assert!(bytes.len() >= 128);
    let mut rest = bytes;
    let mut lanes = [_mm_setzero_si128(); 8];
    for lane in &mut lanes {
        *lane = get128(&mut rest);
    }
    lanes[0] = _mm_xor_si128(lanes[0], _mm_cvtsi32_si128(state as i32));

    let coeff = unsafe { coeff32(FOLD_KEYS_CRC32.0, FOLD_KEYS_CRC32.1) };
    while rest.len() >= 128 {
        for lane in &mut lanes {
            *lane = unsafe { fold32(*lane, coeff, get128(&mut rest)) };
        }
    }
    unsafe { finish32(lanes, rest) }
}

/// PCLMULQDQ (SSE) で CRC-64/NVME を計算する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn update_crc64_sse(state: u64, bytes: &[u8]) -> u64 {
    debug_assert!(bytes.len() >= 128);
    let mut rest = bytes;
    let mut lanes = [_mm_setzero_si128(); 8];
    for lane in &mut lanes {
        *lane = get128(&mut rest);
    }
    lanes[0] = _mm_xor_si128(lanes[0], _mm_cvtsi64_si128(state as i64));

    let coeff = unsafe { coeff64(FOLD_KEYS_CRC64NVME.0, FOLD_KEYS_CRC64NVME.1) };
    while rest.len() >= 128 {
        for lane in &mut lanes {
            *lane = unsafe { fold64(*lane, coeff, get128(&mut rest)) };
        }
    }
    unsafe { finish64(lanes, rest) }
}

/// VPCLMULQDQ (AVX2) で CRC-32 を計算する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,vpclmulqdq,pclmulqdq,sse2")]
unsafe fn update_crc32_avx2(state: u32, bytes: &[u8]) -> u32 {
    debug_assert!(bytes.len() >= 128);
    let mut rest = bytes;
    let mut v0 = unsafe { get256(&mut rest) };
    let mut v1 = unsafe { get256(&mut rest) };
    let mut v2 = unsafe { get256(&mut rest) };
    let mut v3 = unsafe { get256(&mut rest) };
    v0 = _mm256_xor_si256(v0, _mm256_zextsi128_si256(_mm_cvtsi32_si128(state as i32)));

    let coeff128 = unsafe { coeff32(FOLD_KEYS_CRC32.0, FOLD_KEYS_CRC32.1) };
    let coeff = _mm256_broadcastsi128_si256(coeff128);
    while rest.len() >= 128 {
        v0 = unsafe { fold256_32(v0, coeff, get256(&mut rest)) };
        v1 = unsafe { fold256_32(v1, coeff, get256(&mut rest)) };
        v2 = unsafe { fold256_32(v2, coeff, get256(&mut rest)) };
        v3 = unsafe { fold256_32(v3, coeff, get256(&mut rest)) };
    }

    let lanes = [
        _mm256_castsi256_si128(v0),
        _mm256_extracti128_si256(v0, 1),
        _mm256_castsi256_si128(v1),
        _mm256_extracti128_si256(v1, 1),
        _mm256_castsi256_si128(v2),
        _mm256_extracti128_si256(v2, 1),
        _mm256_castsi256_si128(v3),
        _mm256_extracti128_si256(v3, 1),
    ];
    unsafe { finish32(lanes, rest) }
}

/// VPCLMULQDQ (AVX2) で CRC-64/NVME を計算する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,vpclmulqdq,pclmulqdq,sse2")]
unsafe fn update_crc64_avx2(state: u64, bytes: &[u8]) -> u64 {
    debug_assert!(bytes.len() >= 128);
    let mut rest = bytes;
    let mut v0 = unsafe { get256(&mut rest) };
    let mut v1 = unsafe { get256(&mut rest) };
    let mut v2 = unsafe { get256(&mut rest) };
    let mut v3 = unsafe { get256(&mut rest) };
    v0 = _mm256_xor_si256(v0, _mm256_zextsi128_si256(_mm_cvtsi64_si128(state as i64)));

    let coeff128 = unsafe { coeff64(FOLD_KEYS_CRC64NVME.0, FOLD_KEYS_CRC64NVME.1) };
    let coeff = _mm256_broadcastsi128_si256(coeff128);
    while rest.len() >= 128 {
        v0 = unsafe { fold256_64(v0, coeff, get256(&mut rest)) };
        v1 = unsafe { fold256_64(v1, coeff, get256(&mut rest)) };
        v2 = unsafe { fold256_64(v2, coeff, get256(&mut rest)) };
        v3 = unsafe { fold256_64(v3, coeff, get256(&mut rest)) };
    }

    let lanes = [
        _mm256_castsi256_si128(v0),
        _mm256_extracti128_si256(v0, 1),
        _mm256_castsi256_si128(v1),
        _mm256_extracti128_si256(v1, 1),
        _mm256_castsi256_si128(v2),
        _mm256_extracti128_si256(v2, 1),
        _mm256_castsi256_si128(v3),
        _mm256_extracti128_si256(v3, 1),
    ];
    unsafe { finish64(lanes, rest) }
}

/// VPCLMULQDQ (AVX-512) で CRC-32 を計算する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f,vpclmulqdq,pclmulqdq,sse2")]
unsafe fn update_crc32_avx512(state: u32, bytes: &[u8]) -> u32 {
    debug_assert!(bytes.len() >= 128);
    let mut rest = bytes;
    let mut v0 = unsafe { get512(&mut rest) };
    let mut v1 = unsafe { get512(&mut rest) };
    v0 = _mm512_xor_si512(v0, _mm512_zextsi128_si512(_mm_cvtsi32_si128(state as i32)));

    let coeff128 = unsafe { coeff32(FOLD_KEYS_CRC32.0, FOLD_KEYS_CRC32.1) };
    let coeff = _mm512_broadcast_i32x4(coeff128);
    while rest.len() >= 128 {
        v0 = unsafe { fold512_32(v0, coeff, get512(&mut rest)) };
        v1 = unsafe { fold512_32(v1, coeff, get512(&mut rest)) };
    }

    let lanes = [
        _mm512_castsi512_si128(v0),
        _mm512_extracti32x4_epi32::<1>(v0),
        _mm512_extracti32x4_epi32::<2>(v0),
        _mm512_extracti32x4_epi32::<3>(v0),
        _mm512_castsi512_si128(v1),
        _mm512_extracti32x4_epi32::<1>(v1),
        _mm512_extracti32x4_epi32::<2>(v1),
        _mm512_extracti32x4_epi32::<3>(v1),
    ];
    unsafe { finish32(lanes, rest) }
}

/// VPCLMULQDQ (AVX-512) で CRC-64/NVME を計算する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f,vpclmulqdq,pclmulqdq,sse2")]
unsafe fn update_crc64_avx512(state: u64, bytes: &[u8]) -> u64 {
    debug_assert!(bytes.len() >= 128);
    let mut rest = bytes;
    let mut v0 = unsafe { get512(&mut rest) };
    let mut v1 = unsafe { get512(&mut rest) };
    v0 = _mm512_xor_si512(v0, _mm512_zextsi128_si512(_mm_cvtsi64_si128(state as i64)));

    let coeff128 = unsafe { coeff64(FOLD_KEYS_CRC64NVME.0, FOLD_KEYS_CRC64NVME.1) };
    let coeff = _mm512_broadcast_i32x4(coeff128);
    while rest.len() >= 128 {
        v0 = unsafe { fold512_64(v0, coeff, get512(&mut rest)) };
        v1 = unsafe { fold512_64(v1, coeff, get512(&mut rest)) };
    }

    let lanes = [
        _mm512_castsi512_si128(v0),
        _mm512_extracti32x4_epi32::<1>(v0),
        _mm512_extracti32x4_epi32::<2>(v0),
        _mm512_extracti32x4_epi32::<3>(v0),
        _mm512_castsi512_si128(v1),
        _mm512_extracti32x4_epi32::<1>(v1),
        _mm512_extracti32x4_epi32::<2>(v1),
        _mm512_extracti32x4_epi32::<3>(v1),
    ];
    unsafe { finish64(lanes, rest) }
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::{
        update_crc32, update_crc32_avx2, update_crc32_avx512, update_crc32_sse, update_crc64,
        update_crc64_avx2, update_crc64_avx512, update_crc64_sse,
    };
    use crate::{crc64, scalar};

    fn data(len: usize, offset: usize) -> Vec<u8> {
        (0..offset + len)
            .map(|index| (index as u8).wrapping_mul(37).wrapping_add(11))
            .collect()
    }

    fn compare32(kernel: unsafe fn(u32, &[u8]) -> u32) {
        for &len in &[128, 129, 255, 256, 257, 511, 512, 1024, 4096, 65_536] {
            let buffer = data(len, 15);
            for offset in 0..8 {
                let bytes = &buffer[offset..offset + len];
                for &state in &[0u32, 1, u32::MAX, 0x1234_5678] {
                    let actual = unsafe { kernel(state, bytes) };
                    let expected = scalar::update_crc32(state, bytes);
                    assert_eq!(
                        actual, expected,
                        "CRC-32 のカーネルが一致しない (len={len}, offset={offset}, state={state:#x})"
                    );
                }
            }
        }
    }

    fn compare64(kernel: unsafe fn(u64, &[u8]) -> u64) {
        for &len in &[128, 129, 255, 256, 257, 511, 512, 1024, 4096, 65_536] {
            let buffer = data(len, 15);
            for offset in 0..8 {
                let bytes = &buffer[offset..offset + len];
                for &state in &[0u64, 1, u64::MAX, 0x1234_5678_9abc_def0] {
                    let actual = unsafe { kernel(state, bytes) };
                    let expected = crc64::update(state, bytes);
                    assert_eq!(
                        actual, expected,
                        "CRC-64/NVME のカーネルが一致しない (len={len}, offset={offset}, state={state:#x})"
                    );
                }
            }
        }
    }

    #[test]
    fn sse_kernels_match_scalar() {
        if !std::arch::is_x86_feature_detected!("pclmulqdq") {
            return;
        }
        compare32(update_crc32_sse);
        compare64(update_crc64_sse);
    }

    #[test]
    fn avx2_kernels_match_scalar() {
        if !std::arch::is_x86_feature_detected!("avx2")
            || !std::arch::is_x86_feature_detected!("vpclmulqdq")
            || !std::arch::is_x86_feature_detected!("pclmulqdq")
        {
            return;
        }
        compare32(update_crc32_avx2);
        compare64(update_crc64_avx2);
    }

    #[test]
    fn avx512_kernels_match_scalar() {
        if !std::arch::is_x86_feature_detected!("avx512f")
            || !std::arch::is_x86_feature_detected!("vpclmulqdq")
            || !std::arch::is_x86_feature_detected!("pclmulqdq")
        {
            return;
        }
        compare32(update_crc32_avx512);
        compare64(update_crc64_avx512);
    }

    #[test]
    fn public_paths_match_scalar() {
        for &len in &[0, 1, 15, 16, 63, 64, 127, 128, 129, 255, 256, 257, 1024] {
            let buffer = data(len, 15);
            for offset in 0..8 {
                let bytes = &buffer[offset..offset + len];
                for &state in &[0u32, 1, u32::MAX, 0x1234_5678] {
                    assert_eq!(
                        update_crc32(state, bytes),
                        scalar::update_crc32(state, bytes),
                        "CRC-32 の公開経路が一致しない (len={len}, offset={offset}, state={state:#x})"
                    );
                }
                for &state in &[0u64, 1, u64::MAX, 0x1234_5678_9abc_def0] {
                    assert_eq!(
                        update_crc64(state, bytes),
                        crc64::update(state, bytes),
                        "CRC-64/NVME の公開経路が一致しない (len={len}, offset={offset}, state={state:#x})"
                    );
                }
            }
        }
    }
}
