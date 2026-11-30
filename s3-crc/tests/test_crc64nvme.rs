//! CRC-64/NVME の公開 API の試験。

#[path = "helpers/helpers.rs"]
mod helpers;

use crc_fast::{CrcAlgorithm, checksum};
use helpers::{data, reflected};
use shiguredo_s3_crc::{Crc64Nvme, crc64nvme};

/// CRC-64/NVME の参照値。
fn reference(bytes: &[u8]) -> u64 {
    reflected(0x9a6c_9329_ac4b_c9b5, 64, bytes)
}

#[test]
fn known_vectors() {
    assert_eq!(crc64nvme(b""), 0x0000_0000_0000_0000);
    assert_eq!(crc64nvme(b"123456789"), 0xae8b_1486_0a79_9888);
    assert_eq!(crc64nvme(&[0u8; 32]), 0xcf34_7343_4d4e_cf3b);
    assert_eq!(crc64nvme(&[0xffu8; 32]), 0xa0a0_6974_c34d_63c4);
    assert_eq!(
        crc64nvme(&(0u8..32).collect::<Vec<_>>()),
        0xb9d9_d4a8_492c_bd7f
    );
    assert_eq!(
        crc64nvme(&(0u8..32).rev().collect::<Vec<_>>()),
        0x1711_5a71_2025_f5af
    );
}

#[test]
fn nvme_spec_vectors() {
    // NVMe 仕様の 4096 バイトの例。仕様は CRC 値をバイト列で示すため、
    // 数値としてはバイト順を反転した値になる。
    let zeros = vec![0u8; 4096];
    assert_eq!(crc64nvme(&zeros), 0x6482_d367_eb22_b64e);

    let ff = vec![0xffu8; 4096];
    assert_eq!(crc64nvme(&ff), 0xc0dd_ba73_02ec_a3ac);

    let increasing: Vec<u8> = (0..4096).map(|i| i as u8).collect();
    assert_eq!(crc64nvme(&increasing), 0x3e72_9f5f_6750_449c);

    let decreasing: Vec<u8> = (0..4096).map(|i| (4095 - i) as u8).collect();
    assert_eq!(crc64nvme(&decreasing), 0x9a2d_f64b_8e9e_517e);
}

#[test]
fn matches_bitwise_reference_at_every_length() {
    for len in 0..=1024 {
        let buffer = data(len + 32, len as u64 + 9);
        for offset in 0..16 {
            let bytes = &buffer[offset..offset + len];
            assert_eq!(
                crc64nvme(bytes),
                reference(bytes),
                "長さ {len}、オフセット {offset} で一致するはず"
            );
        }
    }
}

#[test]
fn streaming_matches_one_shot_at_every_split() {
    for len in (0..=512).chain([1024, 4096, 65_536]) {
        let bytes = data(len, len as u64 + 29);
        let expected = crc64nvme(&bytes);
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
            let mut crc = Crc64Nvme::new();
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
        let bytes = data(len, len as u64 + 31);
        assert_eq!(
            crc64nvme(&bytes),
            checksum(CrcAlgorithm::Crc64Nvme, &bytes),
            "長さ {len} で crc-fast と一致するはず"
        );
    }
}

#[test]
fn reset_and_default_restore_initial_state() {
    let mut crc = Crc64Nvme::new();
    crc.update(b"123456789");
    crc.reset();
    assert_eq!(crc.finalize(), 0);
    let mut crc = Crc64Nvme::default();
    crc.update(b"123456789");
    assert_eq!(crc.finalize(), 0xae8b_1486_0a79_9888);
    assert_eq!(
        Crc64Nvme::new().update(b"123456789").finalize(),
        0xae8b_1486_0a79_9888
    );
}
