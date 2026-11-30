# shiguredo_s3_crc

[![crates.io](https://img.shields.io/crates/v/shiguredo_s3_crc.svg)](https://crates.io/crates/shiguredo_s3_crc)
[![docs.rs](https://docs.rs/shiguredo_s3_crc/badge.svg)](https://docs.rs/shiguredo_s3_crc)
[![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)
[![GitHub Actions](https://github.com/shiguredo/s3-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/shiguredo/s3-rs/actions/workflows/ci.yml)
[![Discord](https://img.shields.io/badge/Discord-%235865F2.svg?logo=discord&logoColor=white)](https://discord.gg/shiguredo)

## About Shiguredo's open source software

We will not respond to PRs or issues that have not been discussed on Discord. Also, Discord is only available in Japanese.

Please read <https://github.com/shiguredo/oss> before use.

## 時雨堂のオープンソースソフトウェアについて

利用前に <https://github.com/shiguredo/oss> をお読みください。

## 概要

依存 0 の CRC-32 / CRC-32C / CRC-64/NVME の計算ライブラリです。

Amazon S3 の Flexible Checksums で使われる CRC 値を提供します。

## 特徴

- CRC-32 (ISO-HDLC)、CRC-32C (Castagnoli)、CRC-64/NVME に対応
- 一度に計算する `crc32` / `crc32c` / `crc64nvme` を提供
- 分割して計算できる `Crc32` / `Crc32c` / `Crc64Nvme` を提供
- x86_64 では PCLMULQDQ の 8 レーン折り畳みを使う
- AVX2 / AVX-512 の VPCLMULQDQ を実行時に検出して使う
- CRC-32C では SSE4.2 の `crc32` 命令も使う
- aarch64 では CRC 拡張命令を使う
- SIMD を使えない環境ではスカラー経路へフォールバックする
- 依存 0

## 依存ライブラリ

依存はありません。

## 使い方

```toml
[dependencies]
shiguredo_s3_crc = "<version>"
```

### 一度に計算する

```rust
use shiguredo_s3_crc::{crc32, crc32c, crc64nvme};

assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
assert_eq!(crc32c(b"123456789"), 0xe306_9283);
assert_eq!(crc64nvme(b"123456789"), 0xae8b_1486_0a79_9888);
```

### 分割して計算する

`update` を複数回呼んでも、連結したバイト列を一度に渡した場合と同じ値を返します。

```rust
use shiguredo_s3_crc::Crc32c;

let mut crc = Crc32c::new();
crc.update(b"1234");
crc.update(b"56789");
assert_eq!(crc.finalize(), 0xe306_9283);
```

### アルゴリズム

| アルゴリズム | 反射多項式 | 初期値 | 出力 XOR |
|---|---|---|---|
| CRC-32 (ISO-HDLC) | `0xedb88320` | `0xffffffff` | `0xffffffff` |
| CRC-32C (Castagnoli) | `0x82f63b78` | `0xffffffff` | `0xffffffff` |
| CRC-64/NVME | `0x9a6c9329ac4bc9b5` | `0xffffffffffffffff` | `0xffffffffffffffff` |

## ライセンス

Apache License 2.0

```text
Copyright 2026 Shiguredo Inc.

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

    http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
```
