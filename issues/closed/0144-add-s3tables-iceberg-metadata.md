# S3 Tables の CreateTable で Iceberg metadata を扱えるようにする

- Priority: Medium
- Created: 2026-12-23
- Completed: 2026-12-23
- Branch: feature/add-s3tables-iceberg-metadata
- Polished: {YYYY-MM-DD}

## 目的

`shiguredo_s3tables` の `CreateTableFluentBuilder` は `metadata` を受け取れず、Iceberg のスキーマ、パーティション仕様、書き込み順序を指定してテーブルを作成できない。スキーマを指定できないと、テーブル作成後に別途 Iceberg 側でスキーマを設定する必要があり、aws-sdk-rust からの移行先として API 表面が不足する。本 issue では `CreateTable` の `metadata` と関連する Iceberg の型を実装する。

## 現状

- `s3tables/src/api/table.rs` の `CreateTableFluentBuilder` は `format`、`name`、`namespace`、`table_bucket_arn`、任意の `encryption_configuration`、`storage_class_configuration`、`tags` だけを持つ。
- `CreateTable` のリクエストボディは `encryptionConfiguration`、`format`、`name`、`storageClassConfiguration`、`tags` を出力しており、`metadata` は出力していない。
- `s3tables/src/lib.rs` のモジュール doc と `s3tables/README.md` に「Iceberg スキーマ (`metadata`) はまだ扱わない」と書かれている。
- `s3tables/src/types/model.rs` に Iceberg の型はない。

## 設計方針

- `CreateTable` のリクエストボディに `metadata` を追加する。出力順は仕様のリクエスト構文に合わせ、`encryptionConfiguration`、`format`、`metadata`、`name`、`storageClassConfiguration`、`tags` の順にする。
- `TableMetadata` は union なので Rust の enum にする。`Iceberg(IcebergMetadata)` と `Unknown` を持つ。リクエストでは `Iceberg` だけを送る。
- 型は `types/iceberg.rs` を新設して追加する。数値 ID のフィールドは仕様上 Optional なものを `Option<i32>` にする。
  - `IcebergMetadata { schema: Option<IcebergSchema>, schema_v2: Option<IcebergSchemaV2>, partition_spec: Option<IcebergPartitionSpec>, write_order: Option<IcebergSortOrder>, properties: Option<HashMap<String, String>> }`
  - `IcebergSchema { fields: Vec<SchemaField> }`
  - `IcebergSchemaV2 { r#type: String, fields: Vec<SchemaV2Field>, identifier_field_ids: Option<Vec<i32>>, schema_id: Option<i32> }`
  - `SchemaField { name: String, r#type: String, id: Option<i32>, required: bool }`
  - `SchemaV2Field { id: i32, name: String, required: bool, r#type: SchemaV2FieldType, doc: Option<String> }`
  - `IcebergPartitionSpec { fields: Vec<IcebergPartitionField>, spec_id: Option<i32> }`
  - `IcebergPartitionField { name: String, source_id: i32, transform: String, field_id: Option<i32> }`
  - `IcebergSortOrder { order_id: i32, fields: Vec<IcebergSortField> }`
  - `IcebergSortField { source_id: i32, transform: String, direction: IcebergSortDirection, null_order: IcebergNullOrder }`
- `IcebergSchemaV2` の `type` は常に `struct` である。列挙値として `IcebergSchemaV2Type` (`struct` と `Unknown(String)`) を用意するか、文字列で受けて `build_request` で `struct` だけを許可する。既存の列挙値の方針に合わせて列挙値にする。
- `SchemaV2FieldType` はプリミティブ型の文字列と複合型の JSON オブジェクトの両方を表す必要がある。このクレートは `serde_json` に依存せず `nojson` だけを使うため、次の 2 形態を持つ型にする。
  - `Primitive(String)`: `boolean`、`int`、`long`、`float`、`double`、`string`、`binary`、`date`、`timestamp`、`timestamptz` などの文字列
  - `Json(String)`: `struct`、`list`、`map` を表す任意の JSON。`build_request` で `nojson` により JSON として解釈できることを検証し、検証後にそのまま埋め込む
- `IcebergSortDirection` は `asc`、`desc`、`Unknown(String)`、`IcebergNullOrder` は `nulls-first`、`nulls-last`、`Unknown(String)` とする。
- JSON のフィールド名は camelCase と kebab-case が混在している。camelCase は `iceberg`、`schema`、`schemaV2`、`partitionSpec`、`writeOrder`、`properties`、kebab-case は `schema-id`、`identifier-field-ids`、`spec-id`、`source-id`、`field-id`、`order-id`、`null-order` である。機械的な変換をせず、仕様のとおりに書く。
- 必須フィールドは Builder で検証し、`Error::InvalidInput` にする。`properties` はキーを昇順に並べて出力し、署名を決定的にする。
- `SchemaField.required` は仕様上 Optional で既定値 `false` だが、aws-sdk-s3tables 1.86.0 は `bool` として常に送る。互換性を優先して `bool` にする。
- `IcebergSchemaV2` の `identifier_field_ids` と `SchemaField.id` の整合性、`source-id` がスキーマのフィールド ID を参照する制約は、クライアント側では検証しない。仕様にクライアント側検証の要求はなく、`SchemaField.id` はサーバーが自動割り当てする。
- `Client` と `CreateTableFluentBuilder` に `metadata` の設定メソッド、`set_metadata`、`get_metadata` を追加し、`types.rs` と `lib.rs` で新しい型を公開する。
- README の対応表と未実装の説明、`lib.rs` のモジュール doc を更新する。
- `CHANGES.md` は更新しない。CODEBASE.md の指示に従う。

## 変更対象ファイル

- `s3tables/src/types/iceberg.rs` (新規)
- `s3tables/src/types/enums.rs` (`IcebergSortDirection`、`IcebergNullOrder`、`IcebergSchemaV2Type`)
- `s3tables/src/types.rs` (再エクスポート)
- `s3tables/src/api/table.rs` (`metadata` の builder と JSON 出力、検証)
- `s3tables/src/lib.rs` (公開とモジュール doc)
- `s3tables/README.md` (対応表と未実装の説明)
- `s3tables/tests/test_api.rs` (テスト)

## テスト方針

- `metadata` を指定した `CreateTable` のボディが仕様の JSON 名 (kebab-case を含む) で出力されることをテストする。
- `schema` と `schemaV2` の両方、`partitionSpec`、`writeOrder`、`properties` を含む完全なボディを 1 つテストする。
- `SchemaV2FieldType::Primitive` と `SchemaV2FieldType::Json` の両方を送れることを確認する。`Json` に不正な JSON を渡したとき `Error::InvalidInput` になることを確認する。
- 必須フィールド (スキーマの `fields`、パーティションの `fields`、ソート順の `orderId` など) を欠いたときに `Error::InvalidInput` になることを確認する。
- モックやスタブは使わない。S3 Tables を実装する S3 互換サーバーが手元にないため、実サーバーに対する統合テストは行わない。これは既存の s3tables のテスト方針と同じである。

## 完了条件

- `CreateTable` に `metadata` を指定でき、仕様の JSON を出力できる
- Iceberg の関連型が公開されている
- 不正入力のテストと完全なボディのテストがある
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通る
- README と `lib.rs` の未対応リストが現状に合っている

## AWS S3 API Reference

- CreateTable: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_CreateTable.html

> If you use this operation with the optional `metadata` request parameter you must have the `s3tables:PutTableData` permission.

> The metadata for the table. Type: TableMetadata object. This object is a Union. Only one member of this object can be specified or returned. Required: No

- TableMetadata: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_TableMetadata.html

> This data type is a UNION, so only one of the following members can be specified when used or returned.

- IcebergMetadata: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_IcebergMetadata.html

> Contains details about the metadata of an Iceberg table.

- IcebergSchema / IcebergSchemaV2: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_IcebergSchema.html

> Contains details about the schema of an Iceberg table.

- IcebergPartitionSpec: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_IcebergPartitionSpec.html

> Contains details about the partition specification of an Iceberg table.

- IcebergSortOrder: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_IcebergSortOrder.html

> Contains details about the sort order of an Iceberg table.

## 解決方法

- `s3tables/src/types/iceberg.rs` を新設し、`TableMetadata`、`IcebergMetadata`、`IcebergSchema`、`IcebergSchemaV2`、`IcebergPartitionSpec`、`IcebergPartitionField`、`IcebergSortOrder`、`IcebergSortField`、`SchemaField`、`SchemaV2Field` と、それぞれのビルダーを追加した。必須フィールドの欠落はビルダーの `build` で `Error::InvalidInput` にする
- `SchemaV2Field.r#type` は `SchemaV2FieldValue` (`Primitive(String)` と `Json(String)`) で表し、`Json` は `build_request` で `nojson` により JSON として解釈できることを確認してから埋め込む
- `IcebergSchemaV2.r#type` は aws-sdk-rust の型名に合わせて `SchemaV2FieldType` (`Struct` と `Unknown(String)`) にした。aws-sdk-rust は `SchemaV2Field.r#type` を `aws_smithy_types::Document` として生成するため、このクレートでは `SchemaV2FieldValue` を用意して区別した
- JSON のメンバー名は camelCase (`schemaV2`、`partitionSpec`、`writeOrder`) と kebab-case (`schema-id`、`identifier-field-ids`、`spec-id`、`source-id`、`field-id`、`order-id`、`null-order`) を仕様のとおりに出力する。出力順は aws-sdk-rust のシリアライザに合わせた
- `properties` はキーを昇順に並べて出力し、署名を決定的にした
- `TableMetadata::Unknown` はリクエストに使えないため `Error::InvalidInput` にする。`TableMetadata` は aws-sdk-rust と同じく `Box` を使わない形を保つため、`clippy::large_enum_variant` を許可した
- `CreateTableFluentBuilder` に `metadata`、`set_metadata`、`get_metadata` を追加し、リクエストボディの `format` と `name` の間に `metadata` を出力する
- 新しい型を `types.rs` と `lib.rs` で公開し、README と `lib.rs` の未対応リストを更新した
- `s3tables/tests/test_api.rs` に完全な metadata のボディ、プリミティブ型と `required` の既定値、未知のユニオンメンバー、壊れた JSON、必須フィールド欠落のテストを追加した
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通ることを確認した
