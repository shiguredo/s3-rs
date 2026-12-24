# S3 Tables のメンテナンス設定とレコード有効期限 API を追加する

- Priority: Medium
- Created: 2026-12-23
- Completed: 2026-12-23
- Branch: feature/add-s3tables-maintenance
- Polished: {YYYY-MM-DD}

## 目的

`shiguredo_s3tables` はテーブルバケットとテーブルの管理 API のうち、メンテナンス (Iceberg のコンパクション、スナップショット管理、未参照ファイル削除) とレコード有効期限を扱えない。これらを設定できないと、ストレージコストとデータ保持期間を API から制御できず、aws-sdk-rust からの移行先として API 表面が不足する。本 issue ではメンテナンス 5 操作とジョブ状態 1 操作、レコード有効期限 2 操作、ジョブ状態 1 操作を追加する。

## 現状

- `s3tables/src/types.rs` にメンテナンス系の型はない。
- `s3tables/src/api/table.rs` と `table_bucket.rs` にメンテナンス系の操作はない。
- `s3tables/src/client.rs` の `Client` にメンテナンス系とレコード有効期限系のメソッドはない。
- `s3tables/src/json.rs` は `HashMap` をキー付きで読む補助関数を持たない。map のキーが列挙値になるレスポンスは今回が初めてである。

## 設計方針

- 新規モジュール `s3tables/src/api/maintenance.rs` と `s3tables/src/api/record_expiration.rs` を追加する。
- 操作、メソッド、パス、成功ステータスは次のとおり。

| 操作 | メソッドとパス | 成功 |
|---|---|---|
| GetTableBucketMaintenanceConfiguration | `GET /buckets/{tableBucketARN}/maintenance` | 200 JSON |
| PutTableBucketMaintenanceConfiguration | `PUT /buckets/{tableBucketARN}/maintenance/{type}` | 204 空ボディ |
| GetTableMaintenanceConfiguration | `GET /tables/{tableBucketARN}/{namespace}/{name}/maintenance` | 200 JSON |
| PutTableMaintenanceConfiguration | `PUT /tables/{tableBucketARN}/{namespace}/{name}/maintenance/{type}` | 204 空ボディ |
| GetTableMaintenanceJobStatus | `GET /tables/{tableBucketARN}/{namespace}/{name}/maintenance-job-status` | 200 JSON |
| GetTableRecordExpirationConfiguration | `GET /table-record-expiration?tableArn={tableArn}` | 200 JSON |
| PutTableRecordExpirationConfiguration | `PUT /table-record-expiration?tableArn={tableArn}` | 204 空ボディ |
| GetTableRecordExpirationJobStatus | `GET /table-record-expiration-job-status?tableArn={tableArn}` | 200 JSON |

- `Put*` の `type` パスパラメータは列挙値である。値をそのままパスセグメントに載せる。
- 列挙値は既存の `enums.rs` の方針に合わせ、未知の値を `Unknown(String)` に残す。
  - `TableBucketMaintenanceType`: `icebergUnreferencedFileRemoval`
  - `TableMaintenanceType`: `icebergCompaction`、`icebergSnapshotManagement`
  - `TableMaintenanceJobType`: `icebergCompaction`、`icebergSnapshotManagement`、`icebergUnreferencedFileRemoval`
  - `MaintenanceStatus`: `enabled`、`disabled`
  - `JobStatus`: `Not_Yet_Run`、`Successful`、`Failed`、`Disabled` (ワイヤ上の値は `Not_Yet_Run` である。アンダースコアを落とさないこと)
  - `TableRecordExpirationStatus`: `enabled`、`disabled`
  - `TableRecordExpirationJobStatus`: `NotYetRun`、`Successful`、`Failed`、`Disabled` (メンテナンスの `JobStatus` と表記が異なる)
  - `IcebergCompactionStrategy`: `auto`、`binpack`、`sort`、`z-order` (仕様の権限説明には `zorder` と書かれているが、Valid Values は `z-order` である)
- 型は `types/model.rs` か新規の `types/maintenance.rs` に追加する。
  - `TableBucketMaintenanceConfigurationValue { status: Option<MaintenanceStatus>, settings: Option<TableBucketMaintenanceSettings> }`
  - `TableBucketMaintenanceSettings` は union なので Rust の enum にする。`IcebergUnreferencedFileRemoval(IcebergUnreferencedFileRemovalSettings)` と `Unknown` を持つ。
  - `TableMaintenanceConfigurationValue { status: Option<MaintenanceStatus>, settings: Option<TableMaintenanceSettings> }`
  - `TableMaintenanceSettings` は union なので Rust の enum にする。`IcebergCompaction(IcebergCompactionSettings)`、`IcebergSnapshotManagement(IcebergSnapshotManagementSettings)`、`Unknown` を持つ。
  - `IcebergUnreferencedFileRemovalSettings { non_current_days: Option<i32>, unreferenced_days: Option<i32> }`
  - `IcebergCompactionSettings { strategy: Option<IcebergCompactionStrategy>, target_file_size_mb: Option<i32> }`
  - `IcebergSnapshotManagementSettings { max_snapshot_age_hours: Option<i32>, min_snapshots_to_keep: Option<i32> }`
  - `TableMaintenanceJobStatusValue { status: JobStatus, last_run_timestamp: Option<SystemTime>, failure_message: Option<String> }`
  - `TableRecordExpirationConfigurationValue { status: Option<TableRecordExpirationStatus>, settings: Option<TableRecordExpirationSettings> }`
  - `TableRecordExpirationSettings { days: Option<i32> }`
  - `TableRecordExpirationJobMetrics { deleted_data_files: Option<i64>, deleted_records: Option<i64>, removed_files_size: Option<i64> }`
- 数値の範囲は仕様にある 1 以上 i32 の最大値以下である。builder の `build_request` で `Error::InvalidInput` にする。`deleted_data_files` などのメトリクスは読み取り専用なので検証しない。
- 出力型は aws-sdk-s3tables 1.86.0 の形に合わせる。
  - `GetTableBucketMaintenanceConfigurationOutput { table_bucket_arn: String, configuration: HashMap<TableBucketMaintenanceType, TableBucketMaintenanceConfigurationValue> }`
  - `GetTableMaintenanceConfigurationOutput { table_arn: String, configuration: HashMap<TableMaintenanceType, TableMaintenanceConfigurationValue> }`
  - `GetTableMaintenanceJobStatusOutput { table_arn: String, status: HashMap<TableMaintenanceJobType, TableMaintenanceJobStatusValue> }`
  - `GetTableRecordExpirationConfigurationOutput { configuration: Option<TableRecordExpirationConfigurationValue> }`
  - `GetTableRecordExpirationJobStatusOutput { status: TableRecordExpirationJobStatus, last_run_timestamp: Option<SystemTime>, failure_message: Option<String>, metrics: Option<TableRecordExpirationJobMetrics> }`
  - `Put*Output {}` は空の構造体にする。
- リクエストボディは `Put*` が `{"value":{...}}` の 1 フィールドである。union の設定は `{"settings":{"icebergCompaction":{...}}}` のようにメンバー名 1 個だけを出す。
- レスポンスの map は、キーが未知の列挙値でも `Unknown` として保持し、値を読む。
- `Client` に 8 メソッドを追加し、`api.rs`、`types.rs`、`lib.rs` で公開する。
- README の対応表と未実装の説明、`lib.rs` のモジュール doc を更新する。
- `CHANGES.md` は更新しない。CODEBASE.md の指示に従う。

## 変更対象ファイル

- `s3tables/src/api/maintenance.rs` (新規)
- `s3tables/src/api/record_expiration.rs` (新規)
- `s3tables/src/api.rs` (モジュール宣言と再エクスポート)
- `s3tables/src/client.rs` (8 メソッド)
- `s3tables/src/json.rs` (列挙キーの map、timestamp、数値の読み取り)
- `s3tables/src/types/enums.rs` (列挙値)
- `s3tables/src/types/model.rs` (設定値と union)
- `s3tables/src/types/output.rs` (出力型)
- `s3tables/src/types.rs` (再エクスポート)
- `s3tables/src/lib.rs` (公開とモジュール doc)
- `s3tables/README.md` (対応表と未実装の説明)
- `s3tables/tests/test_api.rs` (テスト)

## テスト方針

- 8 操作それぞれのメソッド、URI、ボディ、成功レスポンスの解釈をテストする。
- union の設定を送るときにメンバーが 1 個だけ出力されることを確認する。
- `z-order` と `Not_Yet_Run` と `NotYetRun` の表記を、それぞれの型で正しく扱えることを確認する。未知の列挙値が `Unknown` になることも確認する。
- map のキーが未知の値でも、`Unknown` として読み落とさないことを確認する。
- 数値が 0 のときと i32 の最大値を超えるとき (入力型が i32 なので範囲外は指定できない。0 のときだけ) に `Error::InvalidInput` になることを確認する。
- モックやスタブは使わない。S3 Tables を実装する S3 互換サーバーが手元にないため、実サーバーに対する統合テストは行わない。これは既存の s3tables のテスト方針と同じである。

## 完了条件

- 8 操作が `Client` から Fluent Builder で呼び出せ、署名済みリクエストを構築できる
- メンテナンス設定、ジョブ状態、レコード有効期限設定、レコード有効期限ジョブ状態を解釈できる
- union の設定と未知の列挙値のテストがある
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通る
- README と `lib.rs` の未対応リストが現状に合っている

## AWS S3 API Reference

- GetTableBucketMaintenanceConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableBucketMaintenanceConfiguration.html

> Gets details about a maintenance configuration for a given table bucket.

- PutTableBucketMaintenanceConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_PutTableBucketMaintenanceConfiguration.html

> Creates a new maintenance configuration or replaces an existing maintenance configuration for a table bucket.

- GetTableMaintenanceConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableMaintenanceConfiguration.html

> Gets details about the maintenance configuration of a table.

- PutTableMaintenanceConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_PutTableMaintenanceConfiguration.html

> Creates a new maintenance configuration or replaces an existing maintenance configuration for a table.

- GetTableMaintenanceJobStatus: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableMaintenanceJobStatus.html

> Gets the status of a maintenance job for a table.

- GetTableRecordExpirationConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableRecordExpirationConfiguration.html

> Retrieves the expiration configuration settings for records in a table, and the status of the configuration. If the status of the configuration is `enabled`, records expire and are automatically removed from the table after the specified number of days.

- PutTableRecordExpirationConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_PutTableRecordExpirationConfiguration.html

> Creates or updates the expiration configuration settings for records in a table, including the status of the configuration. If you enable record expiration for a table, records expire and are automatically removed from the table after the number of days that you specify.

- GetTableRecordExpirationJobStatus: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_GetTableRecordExpirationJobStatus.html

> Retrieves the status, metrics, and details of the latest record expiration job for a table. This includes when the job ran, and whether it succeeded or failed. If the job ran successfully, this also includes statistics about the records that were removed.

## 解決方法

- `s3tables/src/api/maintenance.rs` に 8 操作の Fluent Builder を追加した
  - GetTableBucketMaintenanceConfiguration / PutTableBucketMaintenanceConfiguration
  - GetTableMaintenanceConfiguration / PutTableMaintenanceConfiguration / GetTableMaintenanceJobStatus
  - GetTableRecordExpirationConfiguration / PutTableRecordExpirationConfiguration / GetTableRecordExpirationJobStatus
- `s3tables/src/types/maintenance.rs` にメンテナンス設定、union、ジョブ状態、レコード有効期限設定、メトリクスの型とビルダーを追加した
- `types/enums.rs` に `TableBucketMaintenanceType`、`TableMaintenanceType`、`TableMaintenanceJobType`、`MaintenanceStatus`、`JobStatus`、`TableRecordExpirationStatus`、`TableRecordExpirationJobStatus`、`IcebergCompactionStrategy` を追加した。`JobStatus` は `Not_Yet_Run`、`TableRecordExpirationJobStatus` は `NotYetRun` とワイヤ上の表記が異なるため、それぞれ別の型として扱う
- `json.rs` に列挙値のキーを持つ map を読む `req_map`、union のメンバーを調べる `object_members`、整数を読む `opt_i32` と `opt_i64` を追加した
- 設定値の数値は 1 以上 `i32` の最大値以下で検証し、union の `Unknown` はリクエストに使えないため `Error::InvalidInput` にした
- レスポンスの map はキーが未知でも `Unknown` として読み、union も未知のメンバーだけのときは `Unknown` にする
- 出力型、`Client` の 8 メソッド、README と `lib.rs` の未対応リストを更新した
- `s3tables/tests/test_api.rs` にパス、クエリ、ボディ、成功レスポンス、未知の列挙値、union、数値の制約違反のテストを追加した
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通ることを確認した
