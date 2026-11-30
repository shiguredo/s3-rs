# shiguredo_tokio_s3

[![crates.io](https://img.shields.io/crates/v/shiguredo_tokio_s3.svg)](https://crates.io/crates/shiguredo_tokio_s3)
[![docs.rs](https://docs.rs/shiguredo_tokio_s3/badge.svg)](https://docs.rs/shiguredo_tokio_s3)
[![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)
[![GitHub Actions](https://github.com/shiguredo/s3-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/shiguredo/s3-rs/actions/workflows/ci.yml)
[![Discord](https://img.shields.io/badge/Discord-%235865F2.svg?logo=discord&logoColor=white)](https://discord.gg/shiguredo)

## About Shiguredo's open source software

We will not respond to PRs or issues that have not been discussed on Discord. Also, Discord is only available in Japanese.

Please read <https://github.com/shiguredo/oss> before use.

## 時雨堂のオープンソースソフトウェアについて

利用前に <https://github.com/shiguredo/oss> をお読みください。

## 概要

Tokio ベースの Amazon S3 クライアントです。`shiguredo_s3` の Sans I/O な
リクエスト構築とレスポンス解析を、Tokio の TCP / TLS で駆動します。

> [!IMPORTANT]
> `shiguredo_s3` の型は re-export しません。利用者は `shiguredo_s3` と
> `shiguredo_tokio_s3` の両方を直接使ってください。

## 特徴

- Tokio による非同期 I/O
- rustls と rustls-platform-verifier による TLS
- `(host, port, https)` 単位の接続プール
- idle 接続のタイムアウトと切断済み接続の破棄
- 429 / 5xx / 接続エラー / タイムアウトの指数バックオフ再試行
- 接続タイムアウトとリクエストタイムアウト
- バッファ済みボディの送受信
- `PutObject` の aws-chunked ストリーミング送信
- `UploadPart` の aws-chunked ストリーミング送信
- `GetObject` のストリーミング受信
- `AsyncRead` からの高水準マルチパートアップロード
- マルチパート API での SSE / ACL / メタデータ / ストレージクラス / チェックサム指定
- カスタム CA による TLS 検証
- テスト環境向けの証明書検証無効化

## 依存ライブラリ

- `shiguredo_s3`: Sans I/O のリクエスト構築とレスポンス解析
- `tokio`: 非同期 I/O とタイマー
- `rustls` / `tokio-rustls`: TLS
- `rustls-platform-verifier`: OS の証明書ストアを使った証明書検証
- `rustls-pemfile`: カスタム CA の PEM パース
- `shiguredo_http11`: HTTP/1.1 のエンコードとデコード

開発時には統合テスト用に `shiguredo_container` を使います。

## 使い方

```toml
[dependencies]
shiguredo_s3 = "<version>"
shiguredo_tokio_s3 = "<version>"
```

### クライアントの作成

`shiguredo_s3::Config` を作り、それを `shiguredo_tokio_s3::Config` に渡します。

```rust
use shiguredo_s3::{Config as S3Config, Credentials};
use shiguredo_tokio_s3::{Client, Config};

let s3_config = S3Config::builder()
    .region("ap-northeast-1")
    .credentials_provider(Credentials::new(
        "access-key",
        "secret-key",
        None,
        None,
        "static",
    ))
    .build()?;

let config = Config::builder()
    .s3(s3_config)
    .connect_timeout(std::time::Duration::from_secs(10))
    .request_timeout(std::time::Duration::from_secs(300))
    .build()?;

let client = Client::from_conf(config)?;
```

### GetObject

```rust
use std::time::SystemTime;

let request = client
    .core()
    .get_object()
    .bucket("examplebucket")
    .key("example.txt")
    .build_request(SystemTime::now())?;
let response = client.execute(request).await?;
let output = shiguredo_s3::api::GetObjectFluentBuilder::parse_response(&response)?;
println!("{}", String::from_utf8_lossy(&output.body));
```

### PutObject

```rust
use std::time::SystemTime;

let request = client
    .core()
    .put_object()
    .bucket("examplebucket")
    .key("example.txt")
    .body(b"hello".to_vec())
    .build_request(SystemTime::now())?;
let response = client.execute(request).await?;
assert!(response.is_success());
```

### ストリーミング

`PutObject` のボディをストリーミングで送る場合は、`PutObjectFluentBuilder::stream`
と `Client::execute_streaming` を使います。

```rust
use std::time::SystemTime;

let mut file = tokio::fs::File::open("large.bin").await?;
let content_length = file.metadata().await?.len();
let request = client
    .core()
    .put_object()
    .bucket("examplebucket")
    .key("large.bin")
    .stream(content_length)
    .build_request(SystemTime::now())?;
let response = client.execute_streaming(request, &mut file).await?;
assert!(response.is_success());
```

`GetObject` のボディをストリーミングで受け取る場合は `get_object_stream` を使います。

```rust
use std::time::SystemTime;

let request = client
    .core()
    .get_object()
    .bucket("examplebucket")
    .key("large.bin")
    .build_request(SystemTime::now())?;
let mut response = client.get_object_stream(request).await?;
let mut file = tokio::fs::File::create("large.bin").await?;
tokio::io::copy(&mut response.body, &mut file).await?;
```

レスポンスの接続は `GetObjectStream` を最後まで読むとプールへ返却します。
途中で破棄した場合は接続を破棄します。

### マルチパートアップロード

`Client::upload_multipart` は `AsyncRead` からデータを読み込み、パート分割、
並列送信、完了、失敗時の中断までを実行します。

```rust
use shiguredo_s3::{ChecksumAlgorithm, ServerSideEncryption};
use shiguredo_tokio_s3::multipart::MultipartUploadOptions;

let mut file = tokio::fs::File::open("large.bin").await?;
let content_length = file.metadata().await?.len();
let options = MultipartUploadOptions::new()
    .part_size(16 * 1024 * 1024)
    .concurrency(12)
    .content_type("application/octet-stream")
    .metadata("foo", "bar")
    .server_side_encryption(ServerSideEncryption::AwsKms)
    .ssekms_key_id("kms-key-id")
    .checksum_algorithm(ChecksumAlgorithm::Crc32);
let output = client
    .upload_multipart(
        "examplebucket",
        "large.bin",
        &mut file,
        content_length,
        &options,
    )
    .await?;
```

各パートはアップロード前にメモリへ読み込むため、最大で
`concurrency * part_size` 程度のメモリを使います。SSE、ACL、メタデータ、
ストレージクラス、チェックサムは `MultipartUploadOptions` で指定できます。

### UploadPart のストリーミング

低レベルの `UploadPart` もストリーミングに対応しています。

```rust
use std::time::SystemTime;

let request = client
    .core()
    .upload_part()
    .bucket("examplebucket")
    .key("large.bin")
    .upload_id("upload-id")
    .part_number(1)
    .stream(content_length)
    .build_request(SystemTime::now())?;
let response = client.execute_streaming(request, &mut reader).await?;
```

### TLS

通常は OS の証明書ストアを使ってサーバー証明書を検証します。独自 CA を
使う場合は PEM 形式のルート証明書を設定できます。

```rust
use shiguredo_tokio_s3::{Config, TlsConfig};

let ca_pem = std::fs::read("ca.pem")?;
let config = Config::builder()
    .s3(s3_config)
    .tls(TlsConfig::new().root_certificates_pem(ca_pem))
    .build()?;
```

カスタム CA を設定した場合は OS の証明書ストアではなく、指定した証明書を
ルートとして検証します。クライアント証明書を使う mTLS は未対応です。

テスト環境で自己署名証明書を使う場合だけ、証明書検証を無効化できます。

```rust
use shiguredo_tokio_s3::{Config, TlsConfig};

let config = Config::builder()
    .s3(s3_config)
    .tls(TlsConfig::new().ignore_cert_check(true))
    .build()?;
```

証明書検証の無効化はテスト環境でのみ使ってください。

## 設定

| 設定 | デフォルト | 説明 |
|---|---|---|
| `connect_timeout` | 10 秒 | TCP 接続と TLS ハンドシェイクのタイムアウト |
| `request_timeout` | 300 秒 | 1 リクエスト全体のタイムアウト |
| `idle_timeout` | 60 秒 | idle 接続をプールに保持する時間 |
| `max_attempts` | 3 | 最大試行回数 |
| `initial_backoff` | 100 ms | 最初の再試行待機時間 |
| `max_backoff` | 5 秒 | 再試行待機時間の上限 |
| `tls` | 証明書検証を有効 | TLS の設定 |

`max_attempts` は 1 以上、`initial_backoff` と `max_backoff` は 0 より大きい値、
`max_backoff` は `initial_backoff` 以上である必要があります。

## 接続プール

接続は `(host, port, https)` ごとにプールします。レスポンスに
`Connection: close` が含まれる場合と、`idle_timeout` を超えた接続は
プールへ返却しません。切断済みの接続は再試行で回復します。

## 現在の制限

- リクエストはバッファ済みボディと `PutObject` / `UploadPart` のストリーミングに対応する
- レスポンスはバッファ済みと `GetObject` のストリーミングに対応する
- バッファ済みリクエストは 429 / 5xx / 接続エラー / タイムアウトを再試行する
- クライアント証明書を使う mTLS は未対応
- HTTP/2 は未対応

## 統合テスト

RustFS と kikyo-local の統合テストは、通常は `shiguredo_container` で
コンテナを起動して実行します。

```sh
cargo test -p shiguredo_tokio_s3 --test rustfs
cargo test -p shiguredo_tokio_s3 --test kikyo
```

`S3_TEST_ENDPOINT` を設定すると、コンテナを起動せずに外部の S3 サーバーへ
接続します。テスト間の状態干渉を避けるため、この場合は単一スレッドで実行します。

```sh
S3_TEST_ENDPOINT=http://127.0.0.1:9000 \
  cargo test -p shiguredo_tokio_s3 --test rustfs -- --test-threads=1
```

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
