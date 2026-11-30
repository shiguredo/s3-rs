//! CRC-32 / CRC-32C / CRC-64/NVME の計算。
//!
//! AWS S3 API がチェックサムに使う 3 つの CRC を計算する。
//!
//! - CRC-32 (ISO-HDLC): 反射多項式 `0xedb88320`、初期値 `0xffffffff`、出力 XOR `0xffffffff`
//! - CRC-32C (Castagnoli): 反射多項式 `0x82f63b78`、初期値 `0xffffffff`、出力 XOR `0xffffffff`
//! - CRC-64/NVME: 反射多項式 `0x9a6c9329ac4bc9b5`、初期値 `0xffffffffffffffff`、出力 XOR `0xffffffffffffffff`
//!
//! x86_64 では CRC-32 / CRC-32C / CRC-64/NVME に PCLMULQDQ の 8 レーン折り畳みを
//! 実行時に検出して使う。CRC-32 / CRC-64/NVME は AVX2/AVX-512 の VPCLMULQDQ も選び、
//! CRC-32C はさらに SSE4.2 の `crc32` 命令と aarch64 の CRC 拡張命令を使う。
//! PCLMULQDQ を使えない環境では 16 バイト (CRC-64/NVME は 8 バイト) 単位の
//! スカラー経路へフォールバックする。どの経路も同じ値を返すことをテストで照合する。

mod crc64;
mod pclmul;
mod scalar;
mod simd;
mod table;
mod table64;

/// 32 ビット CRC の初期値。
const INIT32: u32 = 0xffff_ffff;
/// 32 ビット CRC の出力 XOR。
const XOR_OUT32: u32 = 0xffff_ffff;
/// CRC-64/NVME の初期値。
const INIT64: u64 = u64::MAX;
/// CRC-64/NVME の出力 XOR。
const XOR_OUT64: u64 = u64::MAX;

/// バイト列の CRC-32 (ISO-HDLC) を計算する。
///
/// # 例
///
/// ```
/// assert_eq!(shiguredo_s3_crc::crc32(b"123456789"), 0xcbf4_3926);
/// ```
#[inline]
pub fn crc32(bytes: &[u8]) -> u32 {
    Crc32::new().update(bytes).finalize()
}

/// 逐次計算用の CRC-32。
///
/// `update` を複数回呼んでも、連結したバイト列を一度に渡した場合と同じ値を返す。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Crc32 {
    /// 出力 XOR を適用する前の内部状態。
    state: u32,
}

impl Crc32 {
    /// 初期状態を作る。
    pub const fn new() -> Self {
        Self { state: INIT32 }
    }

    /// バイト列を内部状態へ反映し、更新後の自分自身を返す。
    #[inline]
    pub fn update(&mut self, bytes: &[u8]) -> &mut Self {
        self.state = pclmul::update_crc32(self.state, bytes);
        self
    }

    /// 内部状態に出力 XOR を適用した CRC-32 を返す。
    #[inline]
    pub const fn finalize(self) -> u32 {
        self.state ^ XOR_OUT32
    }

    /// 初期状態へ戻す。
    #[inline]
    pub fn reset(&mut self) -> &mut Self {
        self.state = INIT32;
        self
    }
}

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

/// バイト列の CRC-32C (Castagnoli) を計算する。
///
/// 初期値と出力 XOR は CRC-32C (Castagnoli) の定義どおり。
///
/// # 例
///
/// ```
/// assert_eq!(shiguredo_s3_crc::crc32c(b"123456789"), 0xe306_9283);
/// ```
#[inline]
pub fn crc32c(bytes: &[u8]) -> u32 {
    Crc32c::new().update(bytes).finalize()
}

/// 逐次計算用の CRC-32C。
///
/// `update` を複数回呼んでも、連結したバイト列を一度に渡した場合と同じ値を返す。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Crc32c {
    /// 出力 XOR を適用する前の内部状態。
    state: u32,
}

impl Crc32c {
    /// 初期状態を作る。
    pub const fn new() -> Self {
        Self { state: INIT32 }
    }

    /// バイト列を内部状態へ反映し、更新後の自分自身を返す。
    #[inline]
    pub fn update(&mut self, bytes: &[u8]) -> &mut Self {
        self.state = simd::update(self.state, bytes);
        self
    }

    /// 内部状態に出力 XOR を適用した CRC-32C を返す。
    #[inline]
    pub const fn finalize(self) -> u32 {
        self.state ^ XOR_OUT32
    }

    /// 初期状態へ戻す。
    #[inline]
    pub fn reset(&mut self) -> &mut Self {
        self.state = INIT32;
        self
    }
}

impl Default for Crc32c {
    fn default() -> Self {
        Self::new()
    }
}

/// バイト列の CRC-64/NVME を計算する。
///
/// 初期値と出力 XOR は CRC-64/NVME の定義どおり。
///
/// # 例
///
/// ```
/// assert_eq!(
///     shiguredo_s3_crc::crc64nvme(b"123456789"),
///     0xae8b_1486_0a79_9888
/// );
/// ```
#[inline]
pub fn crc64nvme(bytes: &[u8]) -> u64 {
    Crc64Nvme::new().update(bytes).finalize()
}

/// 逐次計算用の CRC-64/NVME。
///
/// `update` を複数回呼んでも、連結したバイト列を一度に渡した場合と同じ値を返す。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Crc64Nvme {
    /// 出力 XOR を適用する前の内部状態。
    state: u64,
}

impl Crc64Nvme {
    /// 初期状態を作る。
    pub const fn new() -> Self {
        Self { state: INIT64 }
    }

    /// バイト列を内部状態へ反映し、更新後の自分自身を返す。
    #[inline]
    pub fn update(&mut self, bytes: &[u8]) -> &mut Self {
        self.state = pclmul::update_crc64(self.state, bytes);
        self
    }

    /// 内部状態に出力 XOR を適用した CRC-64/NVME を返す。
    #[inline]
    pub const fn finalize(self) -> u64 {
        self.state ^ XOR_OUT64
    }

    /// 初期状態へ戻す。
    #[inline]
    pub fn reset(&mut self) -> &mut Self {
        self.state = INIT64;
        self
    }
}

impl Default for Crc64Nvme {
    fn default() -> Self {
        Self::new()
    }
}
