//! 実行時の CPU 検出による CRC-32C の SIMD 実装。
//!
//! 128 ビットの状態を複数レーンに分けて折り畳む。折り畳みの距離ごとに
//! 定数対 `(x^(D+32) mod P の 33 ビット反射, x^(D-33) mod P の 32 ビット反射)` を使う。
//!
//! 8 レーンの最終結合は、レーン j に `F^(7-j)` を適用して XOR する。
//! AVX-512 と AVX2 では `F^k` の定数をレーン別に持つベクターで一括適用し、
//! 128 ビットの折り畳みを 7 回繰り返す代わりに、AVX-512 は 4 命令、AVX2 は 8 命令で済ませる。
//! x86_64 では次の順に選ぶ。
//!
//! - AVX-512 + VPCLMULQDQ + PCLMULQDQ: 8 レーン (D = 1024)。256 バイト未満は `crc32` 命令
//! - AVX2 + VPCLMULQDQ + PCLMULQDQ: 8 レーン (D = 1024)。64〜255 バイトは
//!   4 レーン (D = 512)、64 バイト未満は `crc32` 命令
//! - PCLMULQDQ + SSE4.2: 8 レーン (D = 1024)。64 バイト以上 256 バイト未満は
//!   4 レーン (D = 512)、64 バイト未満は `crc32` 命令
//! - SSE4.2 だけ: `crc32` 命令を 8 バイトずつ使う
//! - その他: スカラー
//!
//! aarch64 では CRC 拡張命令を使う。x86_64 の各カーネルはこのファイルの
//! 単体試験でスカラー実装と照合し、公開 API は `tests/test_crc32.rs` などの
//! 統合試験と `pbt/` で照合する (実行環境が持つ経路のみ)。

use std::sync::OnceLock;

use crate::scalar;

/// 選んだ実装。
#[derive(Debug, Clone, Copy)]
enum Level {
    /// AVX-512 の VPCLMULQDQ、PCLMULQDQ と SSE4.2。
    #[cfg(target_arch = "x86_64")]
    Avx512,
    /// AVX2 の VPCLMULQDQ、PCLMULQDQ と SSE4.2。
    #[cfg(target_arch = "x86_64")]
    Avx2,
    /// SSE4.2 と PCLMULQDQ (8 レーン)。
    #[cfg(target_arch = "x86_64")]
    Sse,
    /// SSE4.2 の `crc32` 命令だけ。
    #[cfg(target_arch = "x86_64")]
    Sse42,
    /// aarch64 の CRC 拡張命令。
    #[cfg(target_arch = "aarch64")]
    ArmCrc,
    /// 依存クレートを使わないスカラー実装。
    Scalar,
}

/// 検出結果のキャッシュ。
static LEVEL: OnceLock<Level> = OnceLock::new();

/// 実行時に使う実装を返す。
fn level() -> Level {
    *LEVEL.get_or_init(detect)
}

/// CPU の特徴から実装を選ぶ。
fn detect() -> Level {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch;
        let vpclmul = arch::is_x86_feature_detected!("vpclmulqdq");
        let pclmul = arch::is_x86_feature_detected!("pclmulqdq");
        if vpclmul
            && pclmul
            && arch::is_x86_feature_detected!("avx512f")
            && arch::is_x86_feature_detected!("sse4.2")
        {
            return Level::Avx512;
        }
        if vpclmul
            && pclmul
            && arch::is_x86_feature_detected!("avx2")
            && arch::is_x86_feature_detected!("sse4.2")
        {
            return Level::Avx2;
        }
        if pclmul && arch::is_x86_feature_detected!("sse4.2") {
            return Level::Sse;
        }
        if arch::is_x86_feature_detected!("sse4.2") {
            return Level::Sse42;
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("crc") {
            return Level::ArmCrc;
        }
    }
    Level::Scalar
}

/// 内部状態 `state` に `bytes` を反映する。
#[inline]
pub(crate) fn update(state: u32, bytes: &[u8]) -> u32 {
    if bytes.is_empty() {
        return state;
    }
    // SAFETY: `level()` は各カーネルが要求する CPU 特徴を検出してから返す。
    match level() {
        #[cfg(target_arch = "x86_64")]
        Level::Avx512 => unsafe { x86::avx512(state, bytes) },
        #[cfg(target_arch = "x86_64")]
        Level::Avx2 => unsafe { x86::avx2(state, bytes) },
        #[cfg(target_arch = "x86_64")]
        Level::Sse => unsafe { x86::sse8(state, bytes) },
        #[cfg(target_arch = "x86_64")]
        Level::Sse42 => unsafe { x86::hardware(state, bytes) },
        #[cfg(target_arch = "aarch64")]
        Level::ArmCrc => unsafe { aarch64::hardware(state, bytes) },
        Level::Scalar => scalar::update_crc32c(state, bytes),
    }
}

#[cfg(target_arch = "x86_64")]
mod x86 {
    //! x86_64 の SIMD カーネル。

    use std::arch::x86_64::*;

    /// 8 レーン (1024 ビット) の折り畳み定数。
    pub(super) const FOLD1024: (i64, i64) = (0x6992_cea2, 0x0d3b_6092);
    /// `F^k` (k = 1..7) の 128 ビット折り畳み定数。
    ///
    /// 配列の添字は `k - 1`。`F^k` は 16 バイトブロック k 個分の前進を表す。
    /// 下位は `x^(128k+32) mod P` の 33 ビット反射、上位は
    /// `x^(128k-33) mod P` の 32 ビット反射。k = 0 は恒等写像なので定数を持たない。
    pub(super) const FOLD_POWERS: [(i64, i64); 7] = [
        (0xf20c_0dfe, 0x493c_7d27),
        (0x1_384a_a63a, 0xba4f_c28e),
        (0x1c29_1d04, 0xddc0_152b),
        (0x740e_ef02, 0x9e4a_ddf8),
        (0x083a_6eec, 0x39d3_b296),
        (0x1_c173_3996, 0x0715_ce53),
        (0x2ad9_1c30, 0x47db_8317),
    ];
    /// 4 レーン (512 ビット) の折り畳み定数 (`F^4`)。
    pub(super) const FOLD512: (i64, i64) = FOLD_POWERS[3];
    /// 1 レーン (128 ビット) の折り畳み定数 (`F`)。
    ///
    /// 下位は `x^160 mod P` の 33 ビット反射、上位は `x^95 mod P` の 32 ビット反射。
    pub(super) const FOLD128: (i64, i64) = FOLD_POWERS[0];

    /// 16 バイトを読み込んでスライスを進める。
    #[inline]
    fn get128(bytes: &mut &[u8]) -> __m128i {
        let (head, rest) = bytes.split_at(16);
        *bytes = rest;
        // SAFETY: `head` は 16 バイト以上あり、`_mm_loadu_si128` は整列を要求しない。
        unsafe { _mm_loadu_si128(head.as_ptr() as *const __m128i) }
    }

    /// 32 バイトを読み込んでスライスを進める。
    ///
    /// 呼び出し側が 32 バイト以上の残りを確認している。
    #[inline]
    #[target_feature(enable = "avx2")]
    unsafe fn get256(bytes: &mut &[u8]) -> __m256i {
        let (head, rest) = bytes.split_at(32);
        *bytes = rest;
        // SAFETY: `head` は 32 バイト以上あり、`_mm256_loadu_si256` は整列を要求しない。
        unsafe { _mm256_loadu_si256(head.as_ptr() as *const __m256i) }
    }

    /// 64 バイトを読み込んでスライスを進める。
    ///
    /// 呼び出し側が 64 バイト以上の残りを確認している。
    #[inline]
    #[target_feature(enable = "avx512f")]
    unsafe fn get512(bytes: &mut &[u8]) -> __m512i {
        let (head, rest) = bytes.split_at(64);
        *bytes = rest;
        // SAFETY: `head` は 64 バイト以上あり、`_mm512_loadu_si512` は整列を要求しない。
        unsafe { _mm512_loadu_si512(head.as_ptr() as *const _) }
    }

    /// 128 ビットの状態を 1 ブロック分 (128 ビット) 折り畳む。
    #[inline]
    #[target_feature(enable = "pclmulqdq")]
    unsafe fn fold128(a: __m128i, b: __m128i, keys: __m128i) -> __m128i {
        let low = _mm_clmulepi64_si128(a, keys, 0x00);
        let high = _mm_clmulepi64_si128(a, keys, 0x11);
        _mm_xor_si128(_mm_xor_si128(b, low), high)
    }

    /// 256 ビットの状態を 1 ブロック分 (256 ビット) 折り畳む。
    #[inline]
    #[target_feature(enable = "avx2,vpclmulqdq")]
    unsafe fn fold256(a: __m256i, b: __m256i, keys: __m256i) -> __m256i {
        let low = _mm256_clmulepi64_epi128(a, keys, 0x00);
        let high = _mm256_clmulepi64_epi128(a, keys, 0x11);
        _mm256_xor_si256(_mm256_xor_si256(b, low), high)
    }

    /// 512 ビットの状態を 1 ブロック分 (512 ビット) 折り畳む。
    #[inline]
    #[target_feature(enable = "avx512f,vpclmulqdq")]
    unsafe fn fold512(a: __m512i, b: __m512i, keys: __m512i) -> __m512i {
        let low = _mm512_clmulepi64_epi128(a, keys, 0x00);
        let high = _mm512_clmulepi64_epi128(a, keys, 0x11);
        _mm512_xor_si512(_mm512_xor_si512(b, low), high)
    }

    /// 128 ビットの状態を 32 ビットの CRC 状態へ縮約する。
    ///
    /// 16 バイトを `crc32` 命令で処理すると、折り畳みで保たれた
    /// 多項式の剰余がそのまま CRC の内部状態になる。
    #[inline]
    #[target_feature(enable = "sse4.2,sse2")]
    unsafe fn reduce_to_u32(x: __m128i) -> u32 {
        let low = _mm_cvtsi128_si64(x) as u64;
        let high = _mm_cvtsi128_si64(_mm_srli_si128(x, 8)) as u64;
        let crc = _mm_crc32_u64(0, low) as u32;
        _mm_crc32_u64(crc as u64, high) as u32
    }

    /// SSE4.2 の `crc32` 命令だけで処理する。
    ///
    /// 8 バイト単位の命令は前の結果に依存するため、64 バイトを 8 命令ずつ
    /// 明示的に並べてループの分岐とインデックス計算を減らす。
    #[inline]
    #[target_feature(enable = "sse4.2")]
    pub(super) unsafe fn hardware(mut state: u32, bytes: &[u8]) -> u32 {
        let (blocks, rest) = bytes.as_chunks::<64>();
        let mut crc = state as u64;
        for block in blocks {
            crc = _mm_crc32_u64(
                crc,
                u64::from_le_bytes([
                    block[0], block[1], block[2], block[3], block[4], block[5], block[6], block[7],
                ]),
            );
            crc = _mm_crc32_u64(
                crc,
                u64::from_le_bytes([
                    block[8], block[9], block[10], block[11], block[12], block[13], block[14],
                    block[15],
                ]),
            );
            crc = _mm_crc32_u64(
                crc,
                u64::from_le_bytes([
                    block[16], block[17], block[18], block[19], block[20], block[21], block[22],
                    block[23],
                ]),
            );
            crc = _mm_crc32_u64(
                crc,
                u64::from_le_bytes([
                    block[24], block[25], block[26], block[27], block[28], block[29], block[30],
                    block[31],
                ]),
            );
            crc = _mm_crc32_u64(
                crc,
                u64::from_le_bytes([
                    block[32], block[33], block[34], block[35], block[36], block[37], block[38],
                    block[39],
                ]),
            );
            crc = _mm_crc32_u64(
                crc,
                u64::from_le_bytes([
                    block[40], block[41], block[42], block[43], block[44], block[45], block[46],
                    block[47],
                ]),
            );
            crc = _mm_crc32_u64(
                crc,
                u64::from_le_bytes([
                    block[48], block[49], block[50], block[51], block[52], block[53], block[54],
                    block[55],
                ]),
            );
            crc = _mm_crc32_u64(
                crc,
                u64::from_le_bytes([
                    block[56], block[57], block[58], block[59], block[60], block[61], block[62],
                    block[63],
                ]),
            );
        }
        let (chunks, rest) = rest.as_chunks::<8>();
        for chunk in chunks {
            crc = _mm_crc32_u64(crc, u64::from_le_bytes(*chunk));
        }
        state = crc as u32;
        for &byte in rest {
            state = _mm_crc32_u8(state, byte);
        }
        state
    }

    /// 4 レーンの PCLMULQDQ 経路 (64 バイト以上。端数は `crc32` 命令)。
    #[target_feature(enable = "pclmulqdq,sse4.2,sse2")]
    pub(super) unsafe fn sse(state: u32, mut bytes: &[u8]) -> u32 {
        if bytes.len() < 64 {
            return unsafe { hardware(state, bytes) };
        }

        let mut x3 = get128(&mut bytes);
        let mut x2 = get128(&mut bytes);
        let mut x1 = get128(&mut bytes);
        let mut x0 = get128(&mut bytes);
        x3 = _mm_xor_si128(x3, _mm_cvtsi32_si128(state as i32));

        let keys = _mm_set_epi64x(FOLD512.1, FOLD512.0);
        while bytes.len() >= 64 {
            x3 = unsafe { fold128(x3, get128(&mut bytes), keys) };
            x2 = unsafe { fold128(x2, get128(&mut bytes), keys) };
            x1 = unsafe { fold128(x1, get128(&mut bytes), keys) };
            x0 = unsafe { fold128(x0, get128(&mut bytes), keys) };
        }

        // レーンの先頭から順に 1 ブロックずつ結合する。
        let keys = _mm_set_epi64x(FOLD128.1, FOLD128.0);
        let mut x = unsafe { fold128(x3, x2, keys) };
        x = unsafe { fold128(x, x1, keys) };
        x = unsafe { fold128(x, x0, keys) };

        unsafe { hardware(reduce_to_u32(x), bytes) }
    }

    /// 8 レーンの PCLMULQDQ 経路。
    #[target_feature(enable = "pclmulqdq,sse4.2,sse2")]
    pub(super) unsafe fn sse8(state: u32, mut bytes: &[u8]) -> u32 {
        if bytes.len() < 256 {
            return unsafe { sse(state, bytes) };
        }

        let mut x7 = get128(&mut bytes);
        let mut x6 = get128(&mut bytes);
        let mut x5 = get128(&mut bytes);
        let mut x4 = get128(&mut bytes);
        let mut x3 = get128(&mut bytes);
        let mut x2 = get128(&mut bytes);
        let mut x1 = get128(&mut bytes);
        let mut x0 = get128(&mut bytes);
        x7 = _mm_xor_si128(x7, _mm_cvtsi32_si128(state as i32));

        let keys = _mm_set_epi64x(FOLD1024.1, FOLD1024.0);
        while bytes.len() >= 128 {
            x7 = unsafe { fold128(x7, get128(&mut bytes), keys) };
            x6 = unsafe { fold128(x6, get128(&mut bytes), keys) };
            x5 = unsafe { fold128(x5, get128(&mut bytes), keys) };
            x4 = unsafe { fold128(x4, get128(&mut bytes), keys) };
            x3 = unsafe { fold128(x3, get128(&mut bytes), keys) };
            x2 = unsafe { fold128(x2, get128(&mut bytes), keys) };
            x1 = unsafe { fold128(x1, get128(&mut bytes), keys) };
            x0 = unsafe { fold128(x0, get128(&mut bytes), keys) };
        }

        let keys = _mm_set_epi64x(FOLD128.1, FOLD128.0);
        let mut x = unsafe { fold128(x7, x6, keys) };
        x = unsafe { fold128(x, x5, keys) };
        x = unsafe { fold128(x, x4, keys) };
        x = unsafe { fold128(x, x3, keys) };
        x = unsafe { fold128(x, x2, keys) };
        x = unsafe { fold128(x, x1, keys) };
        x = unsafe { fold128(x, x0, keys) };

        let state = unsafe { reduce_to_u32(x) };
        unsafe { sse(state, bytes) }
    }

    /// 8 レーンの VPCLMULQDQ (AVX2) 経路。
    #[target_feature(enable = "avx2,vpclmulqdq,pclmulqdq,sse4.2,sse2")]
    pub(super) unsafe fn avx2(state: u32, mut bytes: &[u8]) -> u32 {
        if bytes.len() < 64 {
            return unsafe { hardware(state, bytes) };
        }
        if bytes.len() < 256 {
            // AVX2 だけの CPU は `crc32` のレイテンシが大きく、64〜255 バイトの
            // 直列なハードウェア経路より 4 レーンの PCLMULQDQ 経路が速い。
            return unsafe { sse(state, bytes) };
        }

        let mut v3 = unsafe { get256(&mut bytes) };
        let mut v2 = unsafe { get256(&mut bytes) };
        let mut v1 = unsafe { get256(&mut bytes) };
        let mut v0 = unsafe { get256(&mut bytes) };
        v3 = _mm256_xor_si256(v3, _mm256_zextsi128_si256(_mm_cvtsi32_si128(state as i32)));

        let keys = _mm256_set_epi64x(FOLD1024.1, FOLD1024.0, FOLD1024.1, FOLD1024.0);
        while bytes.len() >= 128 {
            v3 = unsafe { fold256(v3, get256(&mut bytes), keys) };
            v2 = unsafe { fold256(v2, get256(&mut bytes), keys) };
            v1 = unsafe { fold256(v1, get256(&mut bytes), keys) };
            v0 = unsafe { fold256(v0, get256(&mut bytes), keys) };
        }

        // 8 レーンを一度に重み付けする。各 128 ビットレーンには
        // F^(7-j) を適用し、最後に全レーンを XOR する。
        let keys3 = _mm256_set_epi64x(
            FOLD_POWERS[5].1,
            FOLD_POWERS[5].0,
            FOLD_POWERS[6].1,
            FOLD_POWERS[6].0,
        );
        let keys2 = _mm256_set_epi64x(
            FOLD_POWERS[3].1,
            FOLD_POWERS[3].0,
            FOLD_POWERS[4].1,
            FOLD_POWERS[4].0,
        );
        let keys1 = _mm256_set_epi64x(
            FOLD_POWERS[1].1,
            FOLD_POWERS[1].0,
            FOLD_POWERS[2].1,
            FOLD_POWERS[2].0,
        );
        let keys0 = _mm256_set_epi64x(0, 0, FOLD_POWERS[0].1, FOLD_POWERS[0].0);
        let y3 = _mm256_xor_si256(
            _mm256_clmulepi64_epi128(v3, keys3, 0x00),
            _mm256_clmulepi64_epi128(v3, keys3, 0x11),
        );
        let y2 = _mm256_xor_si256(
            _mm256_clmulepi64_epi128(v2, keys2, 0x00),
            _mm256_clmulepi64_epi128(v2, keys2, 0x11),
        );
        let y1 = _mm256_xor_si256(
            _mm256_clmulepi64_epi128(v1, keys1, 0x00),
            _mm256_clmulepi64_epi128(v1, keys1, 0x11),
        );
        let y0 = _mm256_xor_si256(
            _mm256_clmulepi64_epi128(v0, keys0, 0x00),
            _mm256_clmulepi64_epi128(v0, keys0, 0x11),
        );
        let mut x = _mm256_castsi256_si128(y3);
        x = _mm_xor_si128(x, _mm256_extracti128_si256(y3, 1));
        x = _mm_xor_si128(x, _mm256_castsi256_si128(y2));
        x = _mm_xor_si128(x, _mm256_extracti128_si256(y2, 1));
        x = _mm_xor_si128(x, _mm256_castsi256_si128(y1));
        x = _mm_xor_si128(x, _mm256_extracti128_si256(y1, 1));
        x = _mm_xor_si128(x, _mm256_castsi256_si128(y0));
        // 最後のレーン (F^0) は折り畳まずにそのまま加える。
        x = _mm_xor_si128(x, _mm256_extracti128_si256(v0, 1));

        let state = unsafe { reduce_to_u32(x) };
        unsafe { sse(state, bytes) }
    }

    /// 8 レーンの VPCLMULQDQ (AVX-512) 経路。
    #[target_feature(enable = "avx512f,vpclmulqdq,pclmulqdq,sse4.2,sse2")]
    pub(super) unsafe fn avx512(state: u32, mut bytes: &[u8]) -> u32 {
        if bytes.len() < 256 {
            return unsafe { hardware(state, bytes) };
        }

        let mut v1 = unsafe { get512(&mut bytes) };
        let mut v0 = unsafe { get512(&mut bytes) };
        v1 = _mm512_xor_si512(v1, _mm512_zextsi128_si512(_mm_cvtsi32_si128(state as i32)));

        let keys = _mm512_set_epi64(
            FOLD1024.1, FOLD1024.0, FOLD1024.1, FOLD1024.0, FOLD1024.1, FOLD1024.0, FOLD1024.1,
            FOLD1024.0,
        );
        // 128 バイト対を 4 組 (512 バイト)、続いて 2 組 (256 バイト) の順に
        // 処理し、ループの分岐と長さの再計算を減らす。
        while bytes.len() >= 512 {
            v1 = unsafe { fold512(v1, get512(&mut bytes), keys) };
            v0 = unsafe { fold512(v0, get512(&mut bytes), keys) };
            v1 = unsafe { fold512(v1, get512(&mut bytes), keys) };
            v0 = unsafe { fold512(v0, get512(&mut bytes), keys) };
            v1 = unsafe { fold512(v1, get512(&mut bytes), keys) };
            v0 = unsafe { fold512(v0, get512(&mut bytes), keys) };
            v1 = unsafe { fold512(v1, get512(&mut bytes), keys) };
            v0 = unsafe { fold512(v0, get512(&mut bytes), keys) };
        }
        while bytes.len() >= 256 {
            v1 = unsafe { fold512(v1, get512(&mut bytes), keys) };
            v0 = unsafe { fold512(v0, get512(&mut bytes), keys) };
            v1 = unsafe { fold512(v1, get512(&mut bytes), keys) };
            v0 = unsafe { fold512(v0, get512(&mut bytes), keys) };
        }
        if bytes.len() >= 128 {
            v1 = unsafe { fold512(v1, get512(&mut bytes), keys) };
            v0 = unsafe { fold512(v0, get512(&mut bytes), keys) };
        }

        // 8 レーンを一度に重み付けする。レーン j (j = 0..7) には F^(7-j) を
        // 適用する。128 ビットの折り畳みは各 512 ビットレーンで独立に
        // 実行できるため、2 回の clmul で 4 レーン分をまとめて処理できる。
        let keys1 = _mm512_set_epi64(
            FOLD_POWERS[3].1,
            FOLD_POWERS[3].0,
            FOLD_POWERS[4].1,
            FOLD_POWERS[4].0,
            FOLD_POWERS[5].1,
            FOLD_POWERS[5].0,
            FOLD_POWERS[6].1,
            FOLD_POWERS[6].0,
        );
        let keys0 = _mm512_set_epi64(
            0,
            0,
            FOLD_POWERS[0].1,
            FOLD_POWERS[0].0,
            FOLD_POWERS[1].1,
            FOLD_POWERS[1].0,
            FOLD_POWERS[2].1,
            FOLD_POWERS[2].0,
        );
        let y1 = _mm512_xor_si512(
            _mm512_clmulepi64_epi128(v1, keys1, 0x00),
            _mm512_clmulepi64_epi128(v1, keys1, 0x11),
        );
        let y0 = _mm512_xor_si512(
            _mm512_clmulepi64_epi128(v0, keys0, 0x00),
            _mm512_clmulepi64_epi128(v0, keys0, 0x11),
        );
        let mut x = _mm512_castsi512_si128(y1);
        x = _mm_xor_si128(x, _mm512_extracti32x4_epi32::<1>(y1));
        x = _mm_xor_si128(x, _mm512_extracti32x4_epi32::<2>(y1));
        x = _mm_xor_si128(x, _mm512_extracti32x4_epi32::<3>(y1));
        x = _mm_xor_si128(x, _mm512_castsi512_si128(y0));
        x = _mm_xor_si128(x, _mm512_extracti32x4_epi32::<1>(y0));
        x = _mm_xor_si128(x, _mm512_extracti32x4_epi32::<2>(y0));
        // 最後のレーン (F^0) は折り畳まずにそのまま加える。
        x = _mm_xor_si128(x, _mm512_extracti32x4_epi32::<3>(v0));

        let state = unsafe { reduce_to_u32(x) };
        unsafe { sse(state, bytes) }
    }

    /// このモジュールが使う CPU 特徴を確認する (テスト用)。
    #[cfg(test)]
    pub(super) fn supports_avx512() -> bool {
        std::arch::is_x86_feature_detected!("avx512f")
            && std::arch::is_x86_feature_detected!("vpclmulqdq")
            && std::arch::is_x86_feature_detected!("pclmulqdq")
            && std::arch::is_x86_feature_detected!("sse4.2")
    }
}

#[cfg(target_arch = "aarch64")]
mod aarch64 {
    //! aarch64 の CRC 拡張命令を使う経路。

    use std::arch::aarch64::*;

    /// CRC 拡張命令で処理する。
    #[target_feature(enable = "crc")]
    pub(super) unsafe fn hardware(mut state: u32, bytes: &[u8]) -> u32 {
        let (chunks, rest) = bytes.as_chunks::<8>();
        for chunk in chunks {
            state = __crc32cd(state, u64::from_le_bytes(*chunk));
        }
        for &byte in rest {
            state = __crc32cb(state, byte);
        }
        state
    }
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    //! SIMD 経路をスカラー経路と直接照合する。

    use super::*;
    use crate::scalar;

    /// 決定論的な擬似乱数で試験データを作る。
    fn data(len: usize, seed: u64) -> Vec<u8> {
        let mut state = seed;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect()
    }

    /// 長さとアラインメントを変えながらカーネルを照合する。
    fn compare(kernel: unsafe fn(u32, &[u8]) -> u32) {
        for len in (0..=600).chain([1024, 4096, 65_536]) {
            let buffer = data(len + 32, len as u64 + 1);
            for offset in 0..16 {
                let bytes = &buffer[offset..offset + len];
                for state in [0, 1, 0xffff_ffff, 0x1234_5678] {
                    // SAFETY: 呼び出し側が CPU の特徴を確認している。
                    let actual = unsafe { kernel(state, bytes) };
                    let expected = scalar::update_crc32c(state, bytes);
                    assert_eq!(
                        actual, expected,
                        "長さ {len}、オフセット {offset}、状態 {state:#x} で一致するはず"
                    );
                }
            }
        }
    }

    #[test]
    fn sse_kernel_matches_scalar() {
        if !std::arch::is_x86_feature_detected!("pclmulqdq")
            || !std::arch::is_x86_feature_detected!("sse4.2")
        {
            return;
        }
        compare(x86::sse);
    }

    #[test]
    fn sse8_kernel_matches_scalar() {
        if !std::arch::is_x86_feature_detected!("pclmulqdq")
            || !std::arch::is_x86_feature_detected!("sse4.2")
        {
            return;
        }
        compare(x86::sse8);
    }

    #[test]
    fn avx2_kernel_matches_scalar() {
        if !std::arch::is_x86_feature_detected!("avx2")
            || !std::arch::is_x86_feature_detected!("vpclmulqdq")
            || !std::arch::is_x86_feature_detected!("pclmulqdq")
            || !std::arch::is_x86_feature_detected!("sse4.2")
        {
            return;
        }
        compare(x86::avx2);
    }

    #[test]
    fn avx512_kernel_matches_scalar() {
        if !x86::supports_avx512() {
            return;
        }
        compare(x86::avx512);
    }

    #[test]
    fn hardware_kernel_matches_scalar() {
        if !std::arch::is_x86_feature_detected!("sse4.2") {
            return;
        }
        compare(x86::hardware);
    }

    /// 折り畳み定数を多項式から再計算して照合する。CPU に依存しない。
    #[test]
    fn fold_constants_match_polynomial() {
        // CRC-32C の通常多項式 (反射する前)。
        const P: u64 = 0x1edc_6f41;

        fn x_pow_mod(n: usize) -> u64 {
            let mut r = 1u64;
            for _ in 0..n {
                r <<= 1;
                if r & (1 << 32) != 0 {
                    r ^= P;
                }
            }
            r & 0xffff_ffff
        }

        fn rev(mut x: u64, bits: u32) -> u64 {
            let mut r = 0;
            for _ in 0..bits {
                r = (r << 1) | (x & 1);
                x >>= 1;
            }
            r
        }

        for k in 1..=7 {
            let d = 128 * k;
            assert_eq!(
                rev(x_pow_mod(d + 32), 33),
                x86::FOLD_POWERS[k - 1].0 as u64,
                "F^{k} の下位定数"
            );
            assert_eq!(
                rev(x_pow_mod(d - 33), 32),
                x86::FOLD_POWERS[k - 1].1 as u64,
                "F^{k} の上位定数"
            );
        }
        assert_eq!(rev(x_pow_mod(512 + 32), 33), x86::FOLD512.0 as u64);
        assert_eq!(rev(x_pow_mod(512 - 33), 32), x86::FOLD512.1 as u64);
        assert_eq!(rev(x_pow_mod(1024 + 32), 33), x86::FOLD1024.0 as u64);
        assert_eq!(rev(x_pow_mod(1024 - 33), 32), x86::FOLD1024.1 as u64);
    }
}
