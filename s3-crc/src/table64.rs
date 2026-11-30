//! CRC-64/NVME の表。
//!
//! 反射多項式 `0x9a6c9329ac4bc9b5` を使う。`TABLE_CRC64NVME` は 1 バイト分の
//! 更新表で、`SLICE_CRC64NVME` は 8 バイトをまとめて処理するための
//! スライシング表である。どちらも実行時の初期化をせず、コンパイル時に
//! 定数として生成する。

/// CRC-64/NVME の反射多項式。
pub(crate) const POLY_CRC64NVME: u64 = 0x9a6c_9329_ac4b_c9b5;

/// 状態 `state` に 1 ビット分の処理を適用する。
const fn bit(poly: u64, state: u64) -> u64 {
    if state & 1 != 0 {
        (state >> 1) ^ poly
    } else {
        state >> 1
    }
}

/// 状態 `state` に `byte` を 1 バイト分反映する。
pub(crate) const fn step(poly: u64, state: u64, byte: u8) -> u64 {
    let mut crc = state ^ byte as u64;
    let mut i = 0;
    while i < 8 {
        crc = bit(poly, crc);
        i += 1;
    }
    crc
}

/// 1 バイト分の更新表を作る。
const fn make_table(poly: u64) -> [u64; 256] {
    let mut table = [0; 256];
    let mut byte = 0;
    while byte < 256 {
        table[byte] = step(poly, 0, byte as u8);
        byte += 1;
    }
    table
}

/// 8 バイトをまとめて処理する表を作る。
///
/// `SLICE[k][b]` は、バイト `b` を処理した後にゼロを `k` バイト分続けた値。
/// 先頭のバイトほど後ろのバイトを多く含むため、8 バイト処理では
/// `SLICE[7]` から `SLICE[0]` の順に使う。
const fn make_slice(poly: u64) -> [[u64; 256]; 8] {
    let mut tables = [[0; 256]; 8];
    let mut byte = 0;
    while byte < 256 {
        tables[0][byte] = step(poly, 0, byte as u8);
        byte += 1;
    }
    let mut level = 1;
    while level < 8 {
        let mut byte = 0;
        while byte < 256 {
            let previous = tables[level - 1][byte];
            tables[level][byte] = (previous >> 8) ^ tables[0][(previous & 0xff) as usize];
            byte += 1;
        }
        level += 1;
    }
    tables
}

/// CRC-64/NVME の 1 バイト分の更新表。
pub(crate) const TABLE_CRC64NVME: [u64; 256] = make_table(POLY_CRC64NVME);

/// CRC-64/NVME のスライシング表。
pub(crate) const SLICE_CRC64NVME: [[u64; 256]; 8] = make_slice(POLY_CRC64NVME);
