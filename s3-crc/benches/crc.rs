//! CRC-32 / CRC-32C / CRC-64/NVME のスループットを測るベンチマーク。
//!
//! 独立実装である `crc-fast` を比較対象として、同じ入力で
//! `shiguredo_s3_crc` のスループットを測る。`crc-fast` は互換性確認と
//! 性能比較のためだけに dev-dependency へ入れ、ライブラリ本体の依存には
//! 含めない。実装コードは共有しない。

use std::hint::black_box;

use crc_fast::{CrcAlgorithm, checksum};
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use shiguredo_s3_crc::{crc32, crc32c, crc64nvme};

/// 計測する入力長 (バイト)。小さな入力の固定費から大きな入力の
/// スループットまでを 16 B から 1 MiB で測る。
const SIZES: &[usize] = &[16, 64, 256, 512, 1024, 4096, 65_536, 1 << 20];

/// 決定的なベンチ入力を返す。
fn data(len: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect()
}

/// CRC-32 の比較ベンチマーク。
fn crc32_bench(c: &mut Criterion) {
    let mut group = c.benchmark_group("crc32");
    for &size in SIZES {
        let bytes = data(size);
        group.throughput(Throughput::Bytes(size as u64));
        group.bench_with_input(BenchmarkId::new("shiguredo", size), &bytes, |b, bytes| {
            b.iter(|| crc32(black_box(bytes)));
        });
        group.bench_with_input(BenchmarkId::new("crc-fast", size), &bytes, |b, bytes| {
            b.iter(|| checksum(CrcAlgorithm::Crc32IsoHdlc, black_box(bytes)) as u32);
        });
    }
    group.finish();
}

/// CRC-32C の比較ベンチマーク。
fn crc32c_bench(c: &mut Criterion) {
    let mut group = c.benchmark_group("crc32c");
    for &size in SIZES {
        let bytes = data(size);
        group.throughput(Throughput::Bytes(size as u64));
        group.bench_with_input(BenchmarkId::new("shiguredo", size), &bytes, |b, bytes| {
            b.iter(|| crc32c(black_box(bytes)));
        });
        group.bench_with_input(BenchmarkId::new("crc-fast", size), &bytes, |b, bytes| {
            b.iter(|| checksum(CrcAlgorithm::Crc32Iscsi, black_box(bytes)) as u32);
        });
    }
    group.finish();
}

/// CRC-64/NVME の比較ベンチマーク。
fn crc64nvme_bench(c: &mut Criterion) {
    let mut group = c.benchmark_group("crc64nvme");
    for &size in SIZES {
        let bytes = data(size);
        group.throughput(Throughput::Bytes(size as u64));
        group.bench_with_input(BenchmarkId::new("shiguredo", size), &bytes, |b, bytes| {
            b.iter(|| crc64nvme(black_box(bytes)));
        });
        group.bench_with_input(BenchmarkId::new("crc-fast", size), &bytes, |b, bytes| {
            b.iter(|| checksum(CrcAlgorithm::Crc64Nvme, black_box(bytes)));
        });
    }
    group.finish();
}

criterion_group!(benches, crc32_bench, crc32c_bench, crc64nvme_bench);
criterion_main!(benches);
