# S3 Tables のレプリケーション API を追加する

- Priority: Medium
- Created: 2026-12-23
- Completed: 2026-12-23
- Branch: feature/add-s3tables-replication
- Polished: {YYYY-MM-DD}

## 目的

`shiguredo_s3tables` は `CreateTableBucket` の入力でレプリケーション設定を受け取れる型を持っているが、レプリケーション設定の取得・作成・削除と、テーブル単位のレプリケーション、レプリケーション状態の取得を行う API がない。障害復旧とリージョン間複製を API から制御できず、aws-sdk-rust からの移行先として API 表面が不足する。本 issue ではテーブルバケット 3 操作とテーブル 4 操作の計 7 操作を追加する。

## 現状

- `s3tables/src/types/model.rs` に `ReplicationInformation` があり、`CreateTableBucket` の入力で `ReplicationInformation` を使っている。ただし `ReplicationInformation` は `GetTable` のレスポンス用の型であり、レプリケーション設定の型ではない。
- `s3tables/src/api/table_bucket.rs` と `table.rs` にレプリケーション設定の操作はない。
- `s3tables/src/client.rs` の `Client` にレプリケーション系のメソッドはない。
- `s3tables/src/signing.rs` の `build_signed_request` はクエリパラメータを受け取れるため、`tableBucketARN` と `tableArn` と `versionToken` をクエリで送れる。

## 設計方針

- 新規モジュール `s3tables/src/api/replication.rs` に 7 操作の Fluent Builder を実装する。
- 操作、メソッド、パス、成功ステータスは次のとおり。`versionToken` はクエリで送る。

| 操作 | メソッドとパス | 成功 |
|---|---|---|
| GetTableBucketReplication | `GET /table-bucket-replication?tableBucketARN=...` | 200 JSON |
| PutTableBucketReplication | `PUT /table-bucket-replication?tableBucketARN=...&versionToken=...` | 200 JSON |
| DeleteTableBucketReplication | `DELETE /table-bucket-replication?tableBucketARN=...&versionToken=...` | 204 空ボディ |
| GetTableReplication | `GET /table-replication?tableArn=...` | 200 JSON |
| PutTableReplication | `PUT /table-replication?tableArn=...&versionToken=...` | 200 JSON |
| DeleteTableReplication | `DELETE /table-replication?tableArn=...&versionToken=...` | 204 空ボディ |
| GetTableReplicationStatus | `GET /replication-status?tableArn=...` | 200 JSON |

- `tableBucketARN` と `tableArn` は必須で、長さ 1 以上 2048 以下として `validate_bounded` で検証する。`versionToken` は指定されたときだけクエリに載せ、長さ 1 以上 2048 以下として検証する。仕様ではバケット側の `Put` と `Delete` に Required の明記がないが、aws-sdk-rust は `Option<String>` として扱うため同じにする。テーブル側の `Delete` は Required: Yes だが、型は共通化して `Option` とし、`build_request` で必須にする。
- リクエストボディは `{"configuration":{...}}` の 1 フィールドである。
- 型は `types/model.rs` に追加する。
  - `TableBucketReplicationConfiguration { role: String, rules: Vec<TableBucketReplicationRule> }`
  - `TableBucketReplicationRule { destinations: Vec<ReplicationDestination> }`
  - `TableReplicationConfiguration { role: String, rules: Vec<TableReplicationRule> }`
  - `TableReplicationRule { destinations: Vec<ReplicationDestination> }`
  - `ReplicationDestination { destination_table_bucket_arn: String }`
  - `ReplicationDestinationStatusModel { replication_status: ReplicationStatus, destination_table_bucket_arn: String, destination_table_arn: Option<String>, last_successful_replicated_update: Option<LastSuccessfulReplicatedUpdate>, failure_message: Option<String> }`
  - `LastSuccessfulReplicatedUpdate { metadata_location: String, timestamp: SystemTime }`
- 列挙値は既存の `enums.rs` の方針に合わせ、未知の値を `Unknown(String)` に残す。
  - `ReplicationStatus`: `pending`、`completed`、`failed`
- `role` は IAM ロールの ARN で、長さ 20 以上 2048 以下として検証する。仕様の Pattern は `arn:.+:iam::[0-9]{12}:role/.+` である。形式検証までは行わない。
- `destinations` は 1 個以上 5 個以下として検証する。`rules` は要素数 1 個固定として検証する。
- JSON のフィールド名は大文字小文字が混在している。設定側は `destinationTableBucketARN` で、状態側は `destinationTableBucketArn` と `destinationTableArn` である。機械的な変換をせず、仕様のとおりに書く。
- 出力型は aws-sdk-s3tables 1.86.0 の形に合わせる。
  - `GetTableBucketReplicationOutput { version_token: String, configuration: Option<TableBucketReplicationConfiguration> }`
  - `PutTableBucketReplicationOutput { version_token: String, status: String }`
  - `DeleteTableBucketReplicationOutput {}`
  - `GetTableReplicationOutput { version_token: String, configuration: Option<TableReplicationConfiguration> }`
  - `PutTableReplicationOutput { version_token: String, status: String }`
  - `DeleteTableReplicationOutput {}`
  - `GetTableReplicationStatusOutput { source_table_arn: String, destinations: Vec<ReplicationDestinationStatusModel> }`
- `GetTableReplicationStatus` の `destinations` は 1 個以上 5 個以下である。0 個のレスポンスは仕様違反として `Error::InvalidResponse` にするか、空配列を受け入れるかは実装時に aws-sdk-rust の挙動に合わせて決める。既定は要素数 0 も受け入れる。
- aws-sdk-s3tables 1.86.0 の `ReplicationDestination` には `metrics` フィールドがあるが、`shiguredo/s3-md` の `API_s3Buckets_ReplicationDestination.md` には記載がない。一次資料に無いフィールドは送らず、レスポンスでは未知のメンバーとして無視する。
- `Client` に 7 メソッドを追加し、`api.rs`、`types.rs`、`lib.rs` で公開する。
- README の対応表と未実装の説明、`lib.rs` のモジュール doc を更新する。
- `CHANGES.md` は更新しない。CODEBASE.md の指示に従う。

## 変更対象ファイル

- `s3tables/src/api/replication.rs` (新規)
- `s3tables/src/api.rs` (モジュール宣言と再エクスポート)
- `s3tables/src/client.rs` (7 メソッド)
- `s3tables/src/json.rs` (ネストしたオブジェクト、配列、timestamp の読み取り)
- `s3tables/src/types/enums.rs` (`ReplicationStatus`)
- `s3tables/src/types/model.rs` (レプリケーション設定の型)
- `s3tables/src/types/output.rs` (出力型)
- `s3tables/src/types.rs` (再エクスポート)
- `s3tables/src/lib.rs` (公開とモジュール doc)
- `s3tables/README.md` (対応表と未実装の説明)
- `s3tables/tests/test_api.rs` (テスト)

## テスト方針

- 7 操作それぞれのメソッド、URI、クエリ、ボディ、成功レスポンスの解釈をテストする。クエリはキー名の昇順に並ぶことを確認する。
- レプリケーション設定の JSON で `destinationTableBucketARN` と `destinationTableBucketArn` の表記をそれぞれの型で正しく扱えることを確認する。
- `GetTableReplicationStatus` の `replicationStatus` が未知の値でも `Unknown` として読めることを確認する。
- `versionToken` なしの `DeleteTableReplication` が `Error::InvalidInput` になることを確認する。`destinations` が 0 個または 6 個のときも `Error::InvalidInput` になることを確認する。
- モックやスタブは使わない。S3 Tables を実装する S3 互換サーバーが手元にないため、実サーバーに対する統合テストは行わない。これは既存の s3tables のテスト方針と同じである。

## 完了条件

- 7 操作が `Client` から Fluent Builder で呼び出せ、署名済みリクエストを構築できる
- レプリケーション設定と状態のレスポンスを解釈できる
- 不正入力のテストと成功レスポンスのテストがある
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通る
- README と `lib.rs` の未対応リストが現状に合っている

## AWS S3 API Reference

- GetTableBucketReplication: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableBucketReplication.html

> Retrieves the replication configuration for a table bucket.

- PutTableBucketReplication: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_PutTableBucketReplication.html

> Creates or updates the replication configuration for a table bucket.

- DeleteTableBucketReplication: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_DeleteTableBucketReplication.html

> Deletes the replication configuration for a table bucket.

- GetTableReplication: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableReplication.html

> Retrieves the replication configuration for a specific table.

- GetTableReplicationStatus: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableReplicationStatus.html

> Retrieves the replication status for a table, including the status of replication to each destination.

- PutTableReplication: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_PutTableReplication.html

> Creates or updates the replication configuration for a specific table.

- DeleteTableReplication: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_DeleteTableReplication.html

> Deletes the replication configuration for a specific table.

## 解決方法

- `s3tables/src/api/replication.rs` に 7 操作の Fluent Builder を追加した
  - GetTableBucketReplication / PutTableBucketReplication / DeleteTableBucketReplication
  - GetTableReplication / PutTableReplication / DeleteTableReplication / GetTableReplicationStatus
- `s3tables/src/types/model.rs` にレプリケーション設定、ルール、レプリケーション先、状態、直近の成功した更新の型とビルダーを追加した
- `types/enums.rs` に `ReplicationStatus` (`pending`、`completed`、`failed` と `Unknown`) を追加した
- テーブルバケットの操作は `tableBucketARN`、テーブルの操作は `tableArn` をクエリで送る。`versionToken` は指定されたときだけクエリに載せる。`DeleteTableReplication` だけは仕様上 `Required: Yes` のため、未指定を `Error::InvalidInput` にした
- `role` は 20 文字以上 2048 文字以下、`rules` は要素数 1 個、`destinations` は 1 個以上 5 個以下として検証した
- JSON のメンバー名は設定側の `destinationTableBucketARN` と状態側の `destinationTableBucketArn`、`destinationTableArn` を仕様のとおりに書き分けた。aws-sdk-rust の `ReplicationDestination.metrics` は一次資料に無いため送らず、応答では未知のメンバーとして無視する
- 出力型、`Client` の 7 メソッド、README と `lib.rs` の未対応リストを更新した。未実装として残るものはテーブルバケットのメトリクス設定、テーブル移行、Storage Lens for Tables、PutRows などである
- `s3tables/tests/test_api.rs` にパス、クエリ、ボディ、成功レスポンス、未知の列挙値、不正入力のテストを追加した
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc`、`cargo test -p pbt --test prop_s3tables` が通ることを確認した
