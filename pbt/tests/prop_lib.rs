//! CRC-32 / CRC-32C / CRC-64/NVME の分割一致性の PBT。

use noprop::{Runner, sample_u8, sample_usize_in, seed_from_env_or_time};
use shiguredo_s3_crc::{Crc32, Crc32c, Crc64Nvme, crc32, crc32c, crc64nvme};

#[test]
fn properties() {
    let seed =
        seed_from_env_or_time("SHIGUREDO_S3_CRC_PROP_SEED").expect("シードの取得に失敗しない");
    Runner::new(seed)
        .run(512, |ctx| {
            let len = sample_usize_in(ctx, 0..=4096);
            let mut bytes = Vec::new();
            for _ in 0..len {
                bytes.push(sample_u8(ctx));
            }
            let split = sample_usize_in(ctx, 0..=len);
            let (head, tail) = bytes.split_at(split);

            // 分割して更新した結果が一度に計算した結果と一致すること
            let mut crc = Crc32::new();
            crc.update(head);
            crc.update(tail);
            assert_eq!(crc.finalize(), crc32(&bytes));

            // CRC-32C も同じ性質を持つこと
            let mut crc = Crc32c::new();
            crc.update(head);
            crc.update(tail);
            assert_eq!(crc.finalize(), crc32c(&bytes));

            // CRC-64/NVME も同じ性質を持つこと
            let mut crc = Crc64Nvme::new();
            crc.update(head);
            crc.update(tail);
            assert_eq!(crc.finalize(), crc64nvme(&bytes));

            Ok(())
        })
        .expect("PBT が通る");
}
