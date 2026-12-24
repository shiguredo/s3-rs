# S3 Tables の暗号化設定とストレージクラス設定 API を追加する

- Priority: Medium
- Created: 2026-12-23
- Completed: 2026-12-23
- Branch: feature/add-s3tables-encryption-storage-class
- Polished: {YYYY-MM-DD}

## 目的

`shiguredo_s3tables` は `CreateTableBucket` と `CreateTable` の入力で暗号化設定とストレージクラス設定を受け取れるが、作成後の設定の取得・変更・削除を行う API がない。テーブルバケットの既定暗号化を後から変更したり、テーブル単位の暗号化とストレージクラスを確認したりできず、aws-sdk-rust からの移行先として API 表面が不足する。本 issue では暗号化 4 操作とストレージクラス 3 操作を追加する。

## 現状

- `s3tables/src/types/model.rs` に `EncryptionConfiguration` と `StorageClassConfiguration` はあるが、レスポンスの解釈には使われていない。
- `s3tables/src/json.rs` に `EncryptionConfiguration` を読む補助関数はなく、`table.rs` は `CreateTable` のリクエストを組み立てるだけで暗号化のレスポンスを読まない。
- `s3tables/src/api/table_bucket.rs` はテーブルバケットの作成・取得・一覧・削除だけを実装している。
- `s3tables/src/client.rs` の `Client` に暗号化とストレージクラスのメソッドはない。

## 設計方針

- 新規モジュール `s3tables/src/api/encryption.rs` と `s3tables/src/api/storage_class.rs` を追加する。どちらも既存の builder と同じ形式にする。
- 操作、パス、成功ステータスは次のとおり。

| 操作 | メソッドとパス | 成功 |
|---|---|---|
| PutTableBucketEncryption | `PUT /buckets/{tableBucketARN}/encryption` | 200 空ボディ |
| GetTableBucketEncryption | `GET /buckets/{tableBucketARN}/encryption` | 200 JSON |
| DeleteTableBucketEncryption | `DELETE /buckets/{tableBucketARN}/encryption` | 204 空ボディ |
| GetTableEncryption | `GET /tables/{tableBucketARN}/{namespace}/{name}/encryption` | 200 JSON |
| PutTableBucketStorageClass | `PUT /buckets/{tableBucketARN}/storage-class` | 200 空ボディ |
| GetTableBucketStorageClass | `GET /buckets/{tableBucketARN}/storage-class` | 200 JSON |
| GetTableStorageClass | `GET /tables/{tableBucketARN}/{namespace}/{name}/storage-class` | 200 JSON |

- リクエストボディは `{"encryptionConfiguration": {...}}` と `{"storageClassConfiguration": {...}}` の 1 フィールドだけである。キー順は JSON オブジェクトなので 1 フィールドで問題にならない。
- 入力の検証は既存の `validate_encryption` をそのまま使う。`aws:kms` のとき `kmsKeyArn` が必須で、`AES256` のときは指定できない。ストレージクラスは `StorageClassConfiguration` の必須フィールドをビルダーで検証する。
- `GetTableBucketEncryption` などのレスポンスは `EncryptionConfiguration` と `StorageClassConfiguration` を読む。`json.rs` に `opt_encryption_configuration` と `opt_storage_class_configuration` を追加する。
- 出力型は aws-sdk-s3tables 1.86.0 の形に合わせる。
  - `GetTableBucketEncryptionOutput { encryption_configuration: Option<EncryptionConfiguration> }`
  - `GetTableEncryptionOutput { encryption_configuration: Option<EncryptionConfiguration> }`
  - `GetTableBucketStorageClassOutput { storage_class_configuration: Option<StorageClassConfiguration> }`
  - `GetTableStorageClassOutput { storage_class_configuration: Option<StorageClassConfiguration> }`
  - `PutTableBucketEncryptionOutput {}`、`DeleteTableBucketEncryptionOutput {}`、`PutTableBucketStorageClassOutput {}`
- `Client` に 7 メソッドを追加し、`api.rs`、`types.rs`、`lib.rs` で公開する。
- README の対応表と未実装の説明、`lib.rs` のモジュール doc を更新する。
- `CHANGES.md` は更新しない。CODEBASE.md の指示に従う。

## 変更対象ファイル

- `s3tables/src/api/encryption.rs` (新規)
- `s3tables/src/api/storage_class.rs` (新規)
- `s3tables/src/api.rs` (モジュール宣言と再エクスポート)
- `s3tables/src/client.rs` (7 メソッド)
- `s3tables/src/json.rs` (暗号化とストレージクラスの読み取り)
- `s3tables/src/types/output.rs` (出力型)
- `s3tables/src/types.rs` (再エクスポート)
- `s3tables/src/lib.rs` (公開とモジュール doc)
- `s3tables/README.md` (対応表と未実装の説明)
- `s3tables/tests/test_api.rs` (テスト)

## テスト方針

- 7 操作それぞれのメソッド、URI、ボディ、成功レスポンスの解釈をテストする。
- `GetTableBucketEncryption` と `GetTableEncryption` で `AES256` と `aws:kms` の両方の JSON を解釈できることを確認する。未知の `sseAlgorithm` が `SseAlgorithm::Unknown` になることも確認する。
- `PutTableBucketEncryption` で `aws:kms` かつ `kmsKeyArn` なしの場合と、`AES256` かつ `kmsKeyArn` ありの場合に `Error::InvalidInput` になることを確認する。
- モックやスタブは使わない。S3 Tables を実装する S3 互換サーバーが手元にないため、実サーバーに対する統合テストは行わない。これは既存の s3tables のテスト方針と同じである。

## 完了条件

- 7 操作が `Client` から Fluent Builder で呼び出せ、署名済みリクエストを構築できる
- 暗号化設定とストレージクラス設定のレスポンスを解釈できる
- 不正入力のテストと成功レスポンスのテストがある
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通る
- README と `lib.rs` の未対応リストが現状に合っている

## AWS S3 API Reference

- PutTableBucketEncryption: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_PutTableBucketEncryption.html

> Sets the encryption configuration for a table bucket.

- GetTableBucketEncryption: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableBucketEncryption.html

> Gets the encryption configuration for a table bucket.

- DeleteTableBucketEncryption: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_DeleteTableBucketEncryption.html

> Deletes the encryption configuration for a table bucket.

- GetTableEncryption: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableEncryption.html

> Gets the encryption configuration for a table.

- PutTableBucketStorageClass: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_PutTableBucketStorageClass.html

> Sets or updates the storage class configuration for a table bucket. This configuration serves as the default storage class for all new tables created in the bucket, allowing you to optimize storage costs at the bucket level.

- GetTableBucketStorageClass: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableBucketStorageClass.html

> Retrieves the storage class configuration for a specific table. This allows you to view the storage class settings that apply to an individual table, which may differ from the table bucket's default configuration.

- GetTableStorageClass: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableStorageClass.html

> Retrieves the storage class configuration for a specific table. This allows you to view the storage class settings that apply to an individual table, which may differ from the table bucket's default configuration.

## 解決方法

- `s3tables/src/api/encryption.rs` に PutTableBucketEncryption、GetTableBucketEncryption、DeleteTableBucketEncryption、GetTableEncryption の Fluent Builder を追加した
- `s3tables/src/api/storage_class.rs` に PutTableBucketStorageClass、GetTableBucketStorageClass、GetTableStorageClass の Fluent Builder を追加した
- 入力の検証は既存の `validate_encryption` を使い、`aws:kms` で KMS キーの ARN が無い場合と `AES256` で ARN がある場合を `Error::InvalidInput` にした
- レスポンスは `encryptionConfiguration` と `storageClassConfiguration` を読み、未知の `sseAlgorithm` と `storageClass` を `Unknown` に残す
- 出力型、`Client` の 7 メソッド、README と `lib.rs` の未対応リストを更新した
- `s3tables/tests/test_api.rs` にパス、ボディ、成功レスポンス、未知の列挙値、不正入力のテストを追加した
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通ることを確認した
