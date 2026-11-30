//! 依存クレートを使わない CRC-64/NVME のスカラー実装。
//!
//! 8 バイトをまとめてスライシング表で処理し、端数は 1 バイトずつ処理する。
//! x86_64 では PCLMULQDQ を使う SIMD 経路を優先し、この経路はそのフォールバックと
//! 差分試験の基準になる。

use crate::table64::{SLICE_CRC64NVME, TABLE_CRC64NVME};

/// スカラー経路で内部状態 `state` に `bytes` を反映する。
pub(crate) fn update(mut state: u64, mut bytes: &[u8]) -> u64 {
    // 8 バイトずつ、1 つの 64 ビット語にまとめて表を引く。
    let (chunks, rest) = bytes.as_chunks::<8>();
    for chunk in chunks {
        let w = u64::from_le_bytes(*chunk) ^ state;
        state = SLICE_CRC64NVME[7][(w & 0xff) as usize]
            ^ SLICE_CRC64NVME[6][((w >> 8) & 0xff) as usize]
            ^ SLICE_CRC64NVME[5][((w >> 16) & 0xff) as usize]
            ^ SLICE_CRC64NVME[4][((w >> 24) & 0xff) as usize]
            ^ SLICE_CRC64NVME[3][((w >> 32) & 0xff) as usize]
            ^ SLICE_CRC64NVME[2][((w >> 40) & 0xff) as usize]
            ^ SLICE_CRC64NVME[1][((w >> 48) & 0xff) as usize]
            ^ SLICE_CRC64NVME[0][((w >> 56) & 0xff) as usize];
    }
    bytes = rest;

    // 端数は 1 バイトずつ処理する。
    for &byte in bytes {
        state = (state >> 8) ^ TABLE_CRC64NVME[((state ^ byte as u64) & 0xff) as usize];
    }
    state
}

#[cfg(test)]
mod tests {
    use super::update;
    use crate::table64::{POLY_CRC64NVME, TABLE_CRC64NVME, step};

    /// 1 バイトずつ表を引く参照実装。
    fn byte_at_a_time(mut state: u64, bytes: &[u8]) -> u64 {
        for &byte in bytes {
            state = (state >> 8) ^ TABLE_CRC64NVME[((state ^ byte as u64) & 0xff) as usize];
        }
        state
    }

    /// ビット単位の定義そのもの。
    fn bit_at_a_time(mut state: u64, bytes: &[u8]) -> u64 {
        for &byte in bytes {
            state = step(POLY_CRC64NVME, state, byte);
        }
        state
    }

    #[test]
    fn slicing_matches_byte_and_bit_definitions() {
        // 0 から 200 バイトまで、初期値も変えながら全長を照合する。
        for len in 0..200 {
            let bytes: Vec<u8> = (0..len)
                .map(|i| (i as u8).wrapping_mul(41).wrapping_add(7))
                .collect();
            for state in [0, 1, u64::MAX, 0x1234_5678_9abc_def0, 0x8000_0000_0000_0000] {
                let actual = update(state, &bytes);
                assert_eq!(
                    actual,
                    byte_at_a_time(state, &bytes),
                    "長さ {len}、状態 {state:#x} で一致するはず"
                );
                assert_eq!(
                    actual,
                    bit_at_a_time(state, &bytes),
                    "長さ {len}、状態 {state:#x} で一致するはず"
                );
            }
        }
    }
}
