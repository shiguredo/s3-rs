//! 依存クレートを使わない CRC-32 / CRC-32C のスカラー実装。
//!
//! 16 バイトをまとめてスライシング表で処理し、端数は 1 バイトずつ処理する。
//! CRC-32 と CRC-32C のスカラー経路で、SIMD を使えない環境のフォールバックと、
//! SIMD 経路との照合の基準になる。

/// スカラー経路で内部状態 `state` に `bytes` を反映する。
pub(crate) fn update(
    mut state: u32,
    mut bytes: &[u8],
    table: &[u32; 256],
    slice: &[[u32; 256]; 16],
) -> u32 {
    // 16 バイトずつ、4 つの 32 ビット語にまとめて表を引く。
    let (chunks, rest) = bytes.as_chunks::<16>();
    for chunk in chunks {
        let w0 = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) ^ state;
        let w1 = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        let w2 = u32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
        let w3 = u32::from_le_bytes([chunk[12], chunk[13], chunk[14], chunk[15]]);
        state = slice[15][(w0 & 0xff) as usize]
            ^ slice[14][((w0 >> 8) & 0xff) as usize]
            ^ slice[13][((w0 >> 16) & 0xff) as usize]
            ^ slice[12][((w0 >> 24) & 0xff) as usize]
            ^ slice[11][(w1 & 0xff) as usize]
            ^ slice[10][((w1 >> 8) & 0xff) as usize]
            ^ slice[9][((w1 >> 16) & 0xff) as usize]
            ^ slice[8][((w1 >> 24) & 0xff) as usize]
            ^ slice[7][(w2 & 0xff) as usize]
            ^ slice[6][((w2 >> 8) & 0xff) as usize]
            ^ slice[5][((w2 >> 16) & 0xff) as usize]
            ^ slice[4][((w2 >> 24) & 0xff) as usize]
            ^ slice[3][(w3 & 0xff) as usize]
            ^ slice[2][((w3 >> 8) & 0xff) as usize]
            ^ slice[1][((w3 >> 16) & 0xff) as usize]
            ^ slice[0][((w3 >> 24) & 0xff) as usize];
    }
    bytes = rest;

    // 端数は 1 バイトずつ処理する。
    for &byte in bytes {
        state = (state >> 8) ^ table[((state ^ byte as u32) & 0xff) as usize];
    }
    state
}

/// CRC-32 をスカラー経路で計算する。
pub(crate) fn update_crc32(state: u32, bytes: &[u8]) -> u32 {
    update(
        state,
        bytes,
        &crate::table::TABLE_CRC32,
        &crate::table::SLICE_CRC32,
    )
}

/// CRC-32C をスカラー経路で計算する。
pub(crate) fn update_crc32c(state: u32, bytes: &[u8]) -> u32 {
    update(
        state,
        bytes,
        &crate::table::TABLE_CRC32C,
        &crate::table::SLICE_CRC32C,
    )
}

#[cfg(test)]
mod tests {
    use super::update;
    use crate::table::{
        POLY_CRC32, POLY_CRC32C, SLICE_CRC32, SLICE_CRC32C, TABLE_CRC32, TABLE_CRC32C, step,
    };

    /// 1 バイトずつ表を引く参照実装。
    fn byte_at_a_time(mut state: u32, bytes: &[u8], table: &[u32; 256]) -> u32 {
        for &byte in bytes {
            state = (state >> 8) ^ table[((state ^ byte as u32) & 0xff) as usize];
        }
        state
    }

    /// ビット単位の定義そのもの。
    fn bit_at_a_time(mut state: u32, bytes: &[u8], poly: u32) -> u32 {
        for &byte in bytes {
            state = step(poly, state, byte);
        }
        state
    }

    #[test]
    fn slicing_matches_byte_and_bit_definitions() {
        // 0 から 200 バイトまで、初期値も変えながら全長を照合する。
        for len in 0..200 {
            let bytes: Vec<u8> = (0..len)
                .map(|i| (i as u8).wrapping_mul(37).wrapping_add(11))
                .collect();
            for state in [0, 1, 0xffff_ffff, 0x1234_5678, 0x8000_0000] {
                for (poly, table, slice) in [
                    (POLY_CRC32, &TABLE_CRC32, &SLICE_CRC32),
                    (POLY_CRC32C, &TABLE_CRC32C, &SLICE_CRC32C),
                ] {
                    let actual = update(state, &bytes, table, slice);
                    assert_eq!(
                        actual,
                        byte_at_a_time(state, &bytes, table),
                        "長さ {len}、状態 {state:#x}、多項式 {poly:#x} で一致するはず"
                    );
                    assert_eq!(
                        actual,
                        bit_at_a_time(state, &bytes, poly),
                        "長さ {len}、状態 {state:#x}、多項式 {poly:#x} で一致するはず"
                    );
                }
            }
        }
    }
}
