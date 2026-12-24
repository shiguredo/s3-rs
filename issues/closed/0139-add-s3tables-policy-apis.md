# S3 Tables のテーブルバケットポリシーとテーブルポリシー API を追加する

- Priority: Medium
- Created: 2026-12-23
- Completed: 2026-12-23
- Branch: feature/add-s3tables-policy
- Polished: {YYYY-MM-DD}

## 目的

`shiguredo_s3tables` はテーブルバケット、namespace、テーブル、metadata location の 15 操作だけを実装しており、S3 Tables のリソースベースポリシーを扱えない。ポリシーを設定できないと、テーブルバケットとテーブルに対するアクセス制御を API から行えず、aws-sdk-rust からの移行先として API 表面が不足する。本 issue ではテーブルバケットポリシーとテーブルポリシーの取得・設定・削除の 6 操作を追加する。

## 現状

- `s3tables/src/api.rs` は `namespace`、`table`、`table_bucket` の 3 モジュールだけを公開している。
- `s3tables/src/client.rs` の `Client` にポリシー系のメソッドはない。
- `s3tables/src/types/output.rs` にポリシー系の出力型はない。
- 署名とパス構築は `s3tables/src/signing.rs` の `build_signed_request` が担当し、ARN を含むパスセグメントを送信用 URI では 1 回だけ、Canonical URI では 2 回エンコードする。既存の `CreateNamespaceFluentBuilder` と同じ方法でパスを組み立てられる。
- `s3tables/src/json.rs` の `success_object`、`success_empty`、`req_string` で JSON の読み取りと空ボディの成功を扱える。

## 設計方針

- 新規モジュール `s3tables/src/api/policy.rs` に 6 操作の Fluent Builder を実装する。既存の builder と同じく値の設定メソッド、`set_*`、`get_*`、`build_request`、`parse_response` を提供する。
- テーブルバケットポリシーは `table_bucket_arn` だけを受け取る。テーブルポリシーは `table_bucket_arn`、`namespace`、`name` を受け取る。
- 操作、パス、成功ステータスは次のとおり。

| 操作 | メソッドとパス | 成功 |
|---|---|---|
| GetTableBucketPolicy | `GET /buckets/{tableBucketARN}/policy` | 200 JSON |
| PutTableBucketPolicy | `PUT /buckets/{tableBucketARN}/policy` | 200 空ボディ |
| DeleteTableBucketPolicy | `DELETE /buckets/{tableBucketARN}/policy` | 204 空ボディ |
| GetTablePolicy | `GET /tables/{tableBucketARN}/{namespace}/{name}/policy` | 200 JSON |
| PutTablePolicy | `PUT /tables/{tableBucketARN}/{namespace}/{name}/policy` | 200 空ボディ |
| DeleteTablePolicy | `DELETE /tables/{tableBucketARN}/{namespace}/{name}/policy` | 204 空ボディ |

- リクエストの `resourcePolicy` は必須で、長さは 1 以上 20480 以下である。既存の `validate_bounded` で検証する。ポリシー JSON としての妥当性検証は行わず、サービス側の判定に委ねる。
- `tableBucketARN` は長さ 1 以上 2048 以下として `validate_bounded` で検証する。`namespace` と `name` は既存の `validate_namespace_name` と `validate_table_name` を使う。
- 出力型は aws-sdk-s3tables 1.86.0 の形に合わせる。
  - `GetTableBucketPolicyOutput { resource_policy: String }`
  - `GetTablePolicyOutput { resource_policy: String }`
  - `PutTableBucketPolicyOutput {}`、`DeleteTableBucketPolicyOutput {}`、`PutTablePolicyOutput {}`、`DeleteTablePolicyOutput {}`
- `Client` に 6 メソッドを追加し、`api.rs` で builder を再エクスポートする。`types.rs` と `lib.rs` で出力型を公開する。
- README の対応表に 6 操作を追加し、未実装の説明からポリシーを除く。`lib.rs` のモジュール doc にある未対応リストも更新する。
- `CHANGES.md` は更新しない。CODEBASE.md の「この指示がなくなるまでは変更履歴を CHANGES.md に残さないこと」に従う。

## 変更対象ファイル

- `s3tables/src/api/policy.rs` (新規)
- `s3tables/src/api.rs` (モジュール宣言と再エクスポート)
- `s3tables/src/client.rs` (6 メソッド)
- `s3tables/src/types/output.rs` (出力型)
- `s3tables/src/types.rs` (再エクスポート)
- `s3tables/src/lib.rs` (公開とモジュール doc)
- `s3tables/README.md` (対応表と未実装の説明)
- `s3tables/tests/test_api.rs` (テスト)

## テスト方針

- `s3tables/tests/test_api.rs` に 6 操作それぞれのメソッド、URI、ボディ、成功レスポンスの解釈を確認するテストを追加する。URI は ARN を含むセグメントが送信用 URI で 1 回だけエンコードされることを、既存の `get_table_bucket_encodes_arn_once_on_the_wire` と同じ方法で確認する。
- `resourcePolicy` が空文字列と 20481 文字のとき `Error::InvalidInput` になることを確認する。
- GET の `resourcePolicy` の解釈と、PUT と DELETE の空ボディ成功の解釈を確認する。
- モックやスタブは使わない。S3 Tables を実装する S3 互換サーバーが手元にないため、実サーバーに対する統合テストは行わない。これは既存の s3tables のテスト方針と同じである。

## 完了条件

- 6 操作が `Client` から Fluent Builder で呼び出せ、署名済みリクエストを構築できる
- 6 操作の出力型が公開され、レスポンスを解釈できる
- 不正入力のテストと成功レスポンスのテストがある
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通る
- README と `lib.rs` の未対応リストが現状に合っている

## AWS S3 API Reference

- GetTableBucketPolicy: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableBucketPolicy.html

> Gets details about a table bucket policy.

- PutTableBucketPolicy: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_PutTableBucketPolicy.html

> Creates a new table bucket policy or replaces an existing table bucket policy for a table bucket.

- DeleteTableBucketPolicy: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_DeleteTableBucketPolicy.html

> Deletes a table bucket policy.

- GetTablePolicy: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTablePolicy.html

> Gets details about a table policy.

- PutTablePolicy: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_PutTablePolicy.html

> Creates a new table policy or replaces an existing table policy for a table.

- DeleteTablePolicy: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_DeleteTablePolicy.html

> Deletes a table policy.

## 解決方法

- `s3tables/src/api/policy.rs` に 6 操作の Fluent Builder を追加した。`table_path` は `table.rs` から `pub(crate)` にして再利用した
- テーブルバケットポリシーは `table_bucket_arn` だけを、テーブルポリシーは `table_bucket_arn`、`namespace`、`name` を受け取る
- `resourcePolicy` を 1 以上 20480 文字以下で検証し、空文字列や長すぎる値は `Error::InvalidInput` にした
- `GetTableBucketPolicyOutput` と `GetTablePolicyOutput` に `resource_policy` を追加し、PUT と DELETE の出力型は空の構造体にした
- `Client` に 6 メソッドを追加し、`api.rs`、`types.rs`、`lib.rs` で公開した。README と `lib.rs` の未対応リストを更新した
- `s3tables/tests/test_api.rs` にパス、ボディ、成功レスポンス、不正入力のテストを追加した
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通ることを確認した
