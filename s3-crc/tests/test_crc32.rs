//! CRC-32 (ISO-HDLC) の公開 API の試験。

#[path = "helpers/helpers.rs"]
mod helpers;

use crc_fast::{CrcAlgorithm, checksum};
use helpers::{data, reflected};
use shiguredo_s3_crc::{Crc32, crc32};

/// CRC-32 (ISO-HDLC) の参照値。
fn reference(bytes: &[u8]) -> u32 {
    reflected(0xedb8_8320, 32, bytes) as u32
}

#[test]
fn known_vectors() {
    assert_eq!(crc32(b""), 0x0000_0000);
    assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    assert_eq!(crc32(&[0u8; 32]), 0x190a_55ad);
    assert_eq!(crc32(&[0xffu8; 32]), 0xff6c_ab0b);
    assert_eq!(crc32(&(0u8..32).collect::<Vec<_>>()), 0x9126_7e8a);
    assert_eq!(crc32(&(0u8..32).rev().collect::<Vec<_>>()), 0x9ab0_ef72);
}

#[test]
fn matches_bitwise_reference_at_every_length() {
    for len in 0..=1024 {
        let buffer = data(len + 32, len as u64 + 5);
        for offset in 0..16 {
            let bytes = &buffer[offset..offset + len];
            assert_eq!(
                crc32(bytes),
                reference(bytes),
                "長さ {len}、オフセット {offset} で一致するはず"
            );
        }
    }
}

#[test]
fn streaming_matches_one_shot_at_every_split() {
    for len in (0..=512).chain([1024, 4096, 65_536]) {
        let bytes = data(len, len as u64 + 17);
        let expected = crc32(&bytes);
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
            let mut crc = Crc32::new();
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
        let bytes = data(len, len as u64 + 23);
        assert_eq!(
            crc32(&bytes),
            checksum(CrcAlgorithm::Crc32IsoHdlc, &bytes) as u32,
            "長さ {len} で crc-fast と一致するはず"
        );
    }
}

#[test]
fn reset_and_default_restore_initial_state() {
    let mut crc = Crc32::new();
    crc.update(b"123456789");
    crc.reset();
    assert_eq!(crc.finalize(), 0);
    let mut crc = Crc32::default();
    crc.update(b"123456789");
    assert_eq!(crc.finalize(), 0xcbf4_3926);
    assert_eq!(Crc32::new().update(b"123456789").finalize(), 0xcbf4_3926);
}
