//! CRC-32C (Castagnoli) の公開 API の試験。

use crc_fast::{CrcAlgorithm, checksum};
use shiguredo_s3_crc::{Crc32c, crc32c};

/// CRC-32C の反射多項式。
const POLY: u32 = 0x82f6_3b78;

/// ビット単位の定義による参照実装。
///
/// 表を使わず、1 ビットずつ定義どおりに計算する。
fn reference(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ POLY
            } else {
                crc >> 1
            };
        }
    }
    crc ^ 0xffff_ffff
}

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

#[test]
fn known_vectors() {
    // RFC 3720 の CRC-32C 試験ベクトルと、一般的な文字列の既知値。
    assert_eq!(crc32c(b""), 0x0000_0000);
    assert_eq!(crc32c(b"123456789"), 0xe306_9283);
    assert_eq!(crc32c(&[0u8; 32]), 0x8a91_36aa);
    assert_eq!(crc32c(&[0xffu8; 32]), 0x62a8_ab43);
    assert_eq!(crc32c(&(0u8..32).collect::<Vec<_>>()), 0x46dd_794e);
    assert_eq!(crc32c(&(0u8..32).rev().collect::<Vec<_>>()), 0x113f_db5c);
}

#[test]
fn matches_bitwise_reference_at_every_length() {
    // 0 から 1024 バイトまで、アラインメントも変えながら全長を照合する。
    for len in 0..=1024 {
        let buffer = data(len + 32, len as u64 + 7);
        for offset in 0..16 {
            let bytes = &buffer[offset..offset + len];
            assert_eq!(
                crc32c(bytes),
                reference(bytes),
                "長さ {len}、オフセット {offset} で一致するはず"
            );
        }
    }
}

#[test]
fn streaming_matches_one_shot_at_every_split() {
    // 分割位置を変えても、連結したバイト列を一度に計算した値と一致する。
    for len in (0..=512).chain([1024, 4096, 65_536]) {
        let bytes = data(len, len as u64 + 11);
        let expected = crc32c(&bytes);
        for split in [
            0,
            1,
            2,
            7,
            8,
            15,
            16,
            31,
            32,
            63,
            64,
            65,
            len / 2,
            len.saturating_sub(1),
            len,
        ] {
            if split > len {
                continue;
            }
            let mut crc = Crc32c::new();
            crc.update(&bytes[..split]);
            crc.update(&bytes[split..]);
            assert_eq!(
                crc.finalize(),
                expected,
                "長さ {len}、分割位置 {split} で一致するはず"
            );
        }
    }
}

/// crc-fast との互換性を確認する
#[test]
fn matches_crc_fast() {
    for len in [
        0, 1, 7, 8, 15, 16, 17, 31, 32, 63, 64, 255, 256, 1024, 65_536,
    ] {
        let bytes = data(len, len as u64 + 17);
        assert_eq!(
            crc32c(&bytes),
            checksum(CrcAlgorithm::Crc32Iscsi, &bytes) as u32,
            "長さ {len} で crc-fast と一致するはず"
        );
    }
}

#[test]
fn reset_and_default_restore_initial_state() {
    let mut crc = Crc32c::new();
    crc.update(b"123456789");
    crc.reset();
    assert_eq!(crc.finalize(), 0);
    let mut crc = Crc32c::default();
    crc.update(b"123456789");
    assert_eq!(crc.finalize(), 0xe306_9283);
    assert_eq!(Crc32c::new().update(b"123456789").finalize(), 0xe306_9283);
}

#[test]
fn large_input_matches_reference() {
    // レーンをまたぐ長い入力を、参照実装と照合する。
    for len in [65_536, 1 << 20] {
        let bytes = data(len, len as u64 + 3);
        assert_eq!(
            crc32c(&bytes),
            reference(&bytes),
            "長さ {len} で一致するはず"
        );
    }
}
