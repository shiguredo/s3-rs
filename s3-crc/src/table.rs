//! CRC-32 / CRC-32C の表。
//!
//! 反射多項式 `0xedb88320` (CRC-32) と `0x82f63b78` (CRC-32C) を使う。
//! `TABLE_*` は 1 バイト分の更新表で、`SLICE_*` は 16 バイトをまとめて
//! 処理するためのスライシング表である。どちらも実行時の初期化をせず、
//! コンパイル時に定数として生成する。

/// CRC-32 (ISO-HDLC) の反射多項式。
pub(crate) const POLY_CRC32: u32 = 0xedb8_8320;

/// CRC-32C (Castagnoli) の反射多項式。
pub(crate) const POLY_CRC32C: u32 = 0x82f6_3b78;

/// 状態 `state` に 1 ビット分の処理を適用する。
const fn bit(poly: u32, state: u32) -> u32 {
    if state & 1 != 0 {
        (state >> 1) ^ poly
    } else {
        state >> 1
    }
}

/// 状態 `state` に `byte` を 1 バイト分反映する。
pub(crate) const fn step(poly: u32, state: u32, byte: u8) -> u32 {
    let mut crc = state ^ byte as u32;
    let mut i = 0;
    while i < 8 {
        crc = bit(poly, crc);
        i += 1;
    }
    crc
}

/// 1 バイト分の更新表を作る。
const fn make_table(poly: u32) -> [u32; 256] {
    let mut table = [0; 256];
    let mut byte = 0;
    while byte < 256 {
        table[byte] = step(poly, 0, byte as u8);
        byte += 1;
    }
    table
}

/// 16 バイトをまとめて処理する表を作る。
///
/// `SLICE[k][b]` は、バイト `b` を処理した後にゼロを `k` バイト分続けた値。
/// 先頭のバイトほど後ろのバイトを多く含むため、16 バイト処理では
/// `SLICE[15]` から `SLICE[0]` の順に使う。
const fn make_slice(poly: u32) -> [[u32; 256]; 16] {
    let mut tables = [[0; 256]; 16];
    let mut byte = 0;
    while byte < 256 {
        tables[0][byte] = step(poly, 0, byte as u8);
        byte += 1;
    }
    let mut level = 1;
    while level < 16 {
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

/// CRC-32 の 1 バイト分の更新表。
pub(crate) const TABLE_CRC32: [u32; 256] = make_table(POLY_CRC32);

/// CRC-32 のスライシング表。
pub(crate) const SLICE_CRC32: [[u32; 256]; 16] = make_slice(POLY_CRC32);

/// CRC-32C の 1 バイト分の更新表。
pub(crate) const TABLE_CRC32C: [u32; 256] = make_table(POLY_CRC32C);

/// CRC-32C のスライシング表。
pub(crate) const SLICE_CRC32C: [[u32; 256]; 16] = make_slice(POLY_CRC32C);
