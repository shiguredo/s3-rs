//! CreateTable の Iceberg metadata の型を定義するモジュール
//!
//! 仕様: `api/API_s3Buckets_TableMetadata.md`、`IcebergMetadata.md`、
//! `IcebergSchema.md`、`IcebergSchemaV2.md`、`IcebergPartitionSpec.md`、
//! `IcebergPartitionField.md`、`IcebergSortOrder.md`、`IcebergSortField.md`、
//! `SchemaField.md`、`SchemaV2Field.md`。
//!
//! すべて `CreateTable` のリクエストだけで使う。JSON のメンバー名は camelCase と
//! kebab-case が混在するため、機械的な変換をせず仕様のとおりに書く。
//! 未知の列挙値は `Unknown` に残す。

use std::collections::HashMap;

use nojson::{DisplayJson, JsonFormatter};

use crate::error::Error;

use super::enums::{IcebergNullOrder, IcebergSortDirection, SchemaV2FieldType};

/// CreateTable の `metadata`
///
/// 仕様: `api/API_s3Buckets_TableMetadata.md`。Union なので
/// `Iceberg` と `Unknown` のどちらかである。リクエストでは `Iceberg` だけを送る。
#[derive(Debug, Clone, PartialEq, Eq)]
// aws-sdk-rust も `TableMetadata::Iceberg(IcebergMetadata)` として Box を使わない。
// 利用者のコードの互換性を保つため、同じ形にする。
#[allow(clippy::large_enum_variant)]
pub enum TableMetadata {
    /// Iceberg テーブルの metadata
    Iceberg(IcebergMetadata),
    /// ドキュメントに無いメンバー。リクエストには使えない
    Unknown,
}

impl DisplayJson for TableMetadata {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| match self {
            Self::Iceberg(iceberg) => f.member("iceberg", iceberg),
            // Unknown は送らない。`build_request` で弾く
            Self::Unknown => Ok(()),
        })
    }
}

/// Iceberg テーブルの metadata
///
/// 仕様: `api/API_s3Buckets_IcebergMetadata.md`。すべてのメンバーは任意である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergMetadata {
    /// プリミティブ型だけのスキーマ
    pub schema: Option<IcebergSchema>,
    /// ネストと複合型を含むスキーマ
    pub schema_v2: Option<IcebergSchemaV2>,
    /// パーティション仕様
    pub partition_spec: Option<IcebergPartitionSpec>,
    /// 書き込み順序
    pub write_order: Option<IcebergSortOrder>,
    /// カスタム設定プロパティ
    pub properties: Option<HashMap<String, String>>,
}

impl IcebergMetadata {
    /// ビルダーを返す
    pub fn builder() -> IcebergMetadataBuilder {
        IcebergMetadataBuilder::default()
    }
}

impl DisplayJson for IcebergMetadata {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            if let Some(schema) = &self.schema {
                f.member("schema", schema)?;
            }
            if let Some(schema_v2) = &self.schema_v2 {
                f.member("schemaV2", schema_v2)?;
            }
            if let Some(partition_spec) = &self.partition_spec {
                f.member("partitionSpec", partition_spec)?;
            }
            if let Some(write_order) = &self.write_order {
                f.member("writeOrder", write_order)?;
            }
            if let Some(properties) = &self.properties {
                // 同じ設定なら JSON と署名が同じになるように、キーを昇順に並べる
                let mut pairs: Vec<(&String, &String)> = properties.iter().collect();
                pairs.sort_by(|left, right| left.0.cmp(right.0));
                f.member(
                    "properties",
                    nojson::object(|f| {
                        for (key, value) in &pairs {
                            f.member(key, value)?;
                        }
                        Ok(())
                    }),
                )?;
            }
            Ok(())
        })
    }
}

/// `IcebergMetadata` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergMetadataBuilder {
    schema: Option<IcebergSchema>,
    schema_v2: Option<IcebergSchemaV2>,
    partition_spec: Option<IcebergPartitionSpec>,
    write_order: Option<IcebergSortOrder>,
    properties: Option<HashMap<String, String>>,
}

impl IcebergMetadataBuilder {
    /// スキーマを指定する
    pub fn schema(mut self, schema: IcebergSchema) -> Self {
        self.schema = Some(schema);
        self
    }

    /// スキーマを `Option` で指定する
    pub fn set_schema(mut self, schema: Option<IcebergSchema>) -> Self {
        self.schema = schema;
        self
    }

    /// 設定済みのスキーマを返す
    pub fn get_schema(&self) -> &Option<IcebergSchema> {
        &self.schema
    }

    /// 複合型を含むスキーマを指定する
    pub fn schema_v2(mut self, schema: IcebergSchemaV2) -> Self {
        self.schema_v2 = Some(schema);
        self
    }

    /// 複合型を含むスキーマを `Option` で指定する
    pub fn set_schema_v2(mut self, schema: Option<IcebergSchemaV2>) -> Self {
        self.schema_v2 = schema;
        self
    }

    /// 設定済みの複合型を含むスキーマを返す
    pub fn get_schema_v2(&self) -> &Option<IcebergSchemaV2> {
        &self.schema_v2
    }

    /// パーティション仕様を指定する
    pub fn partition_spec(mut self, spec: IcebergPartitionSpec) -> Self {
        self.partition_spec = Some(spec);
        self
    }

    /// パーティション仕様を `Option` で指定する
    pub fn set_partition_spec(mut self, spec: Option<IcebergPartitionSpec>) -> Self {
        self.partition_spec = spec;
        self
    }

    /// 設定済みのパーティション仕様を返す
    pub fn get_partition_spec(&self) -> &Option<IcebergPartitionSpec> {
        &self.partition_spec
    }

    /// 書き込み順序を指定する
    pub fn write_order(mut self, order: IcebergSortOrder) -> Self {
        self.write_order = Some(order);
        self
    }

    /// 書き込み順序を `Option` で指定する
    pub fn set_write_order(mut self, order: Option<IcebergSortOrder>) -> Self {
        self.write_order = order;
        self
    }

    /// 設定済みの書き込み順序を返す
    pub fn get_write_order(&self) -> &Option<IcebergSortOrder> {
        &self.write_order
    }

    /// プロパティを 1 組追加する
    ///
    /// 置き換えるときは `set_properties` を使う。
    pub fn properties(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.properties
            .get_or_insert_with(HashMap::new)
            .insert(key.into(), value.into());
        self
    }

    /// プロパティを `Option` で指定する
    pub fn set_properties(mut self, properties: Option<HashMap<String, String>>) -> Self {
        self.properties = properties;
        self
    }

    /// 設定済みのプロパティを返す
    pub fn get_properties(&self) -> &Option<HashMap<String, String>> {
        &self.properties
    }

    /// 設定を構築する
    ///
    /// すべてのメンバーが任意なので失敗しない。
    pub fn build(self) -> Result<IcebergMetadata, Error> {
        Ok(IcebergMetadata {
            schema: self.schema,
            schema_v2: self.schema_v2,
            partition_spec: self.partition_spec,
            write_order: self.write_order,
            properties: self.properties,
        })
    }
}

/// プリミティブ型だけの Iceberg スキーマ
///
/// 仕様: `api/API_s3Buckets_IcebergSchema.md`。`fields` は必須である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergSchema {
    /// スキーマのフィールド
    pub fields: Vec<SchemaField>,
}

impl IcebergSchema {
    /// ビルダーを返す
    pub fn builder() -> IcebergSchemaBuilder {
        IcebergSchemaBuilder::default()
    }
}

impl DisplayJson for IcebergSchema {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member(
                "fields",
                nojson::json(|f| {
                    f.array(|array| {
                        for field in &self.fields {
                            array.element(field)?;
                        }
                        Ok(())
                    })
                }),
            )
        })
    }
}

/// `IcebergSchema` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergSchemaBuilder {
    fields: Option<Vec<SchemaField>>,
}

impl IcebergSchemaBuilder {
    /// フィールドを 1 個追加する
    pub fn fields(mut self, field: SchemaField) -> Self {
        self.fields.get_or_insert_with(Vec::new).push(field);
        self
    }

    /// フィールドの配列を置き換える
    pub fn set_fields(mut self, fields: Option<Vec<SchemaField>>) -> Self {
        self.fields = fields;
        self
    }

    /// 設定済みのフィールドの配列を返す
    pub fn get_fields(&self) -> &Option<Vec<SchemaField>> {
        &self.fields
    }

    /// 設定を構築する
    ///
    /// `fields` が無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<IcebergSchema, Error> {
        let fields = self
            .fields
            .ok_or_else(|| Error::InvalidInput("fields is required".to_string()))?;
        Ok(IcebergSchema { fields })
    }
}

/// プリミティブ型だけのスキーマのフィールド
///
/// 仕様: `api/API_s3Buckets_SchemaField.md`。`required` の既定値は `false` で、
/// aws-sdk-rust は常に値を送るため Rust では `bool` にする。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaField {
    /// フィールド ID。未指定なら S3 Tables が自動割り当てする
    pub id: Option<i32>,
    /// フィールド名
    pub name: String,
    /// Iceberg のプリミティブ型
    pub r#type: String,
    /// null を許さないかどうか。既定値は `false`
    pub required: bool,
}

impl SchemaField {
    /// ビルダーを返す
    pub fn builder() -> SchemaFieldBuilder {
        SchemaFieldBuilder::default()
    }
}

impl DisplayJson for SchemaField {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            if let Some(id) = self.id {
                f.member("id", id)?;
            }
            f.member("name", &self.name)?;
            f.member("type", &self.r#type)?;
            f.member("required", self.required)
        })
    }
}

/// `SchemaField` のビルダー
#[derive(Debug, Clone, Default)]
pub struct SchemaFieldBuilder {
    id: Option<i32>,
    name: Option<String>,
    r#type: Option<String>,
    required: Option<bool>,
}

impl SchemaFieldBuilder {
    /// フィールド ID を指定する
    pub fn id(mut self, id: i32) -> Self {
        self.id = Some(id);
        self
    }

    /// フィールド ID を `Option` で指定する
    pub fn set_id(mut self, id: Option<i32>) -> Self {
        self.id = id;
        self
    }

    /// 設定済みのフィールド ID を返す
    pub fn get_id(&self) -> &Option<i32> {
        &self.id
    }

    /// フィールド名を指定する
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// フィールド名を `Option` で指定する
    pub fn set_name(mut self, name: Option<String>) -> Self {
        self.name = name;
        self
    }

    /// 設定済みのフィールド名を返す
    pub fn get_name(&self) -> &Option<String> {
        &self.name
    }

    /// Iceberg のプリミティブ型を指定する
    pub fn r#type(mut self, value: impl Into<String>) -> Self {
        self.r#type = Some(value.into());
        self
    }

    /// Iceberg のプリミティブ型を `Option` で指定する
    pub fn set_type(mut self, value: Option<String>) -> Self {
        self.r#type = value;
        self
    }

    /// 設定済みの Iceberg のプリミティブ型を返す
    pub fn get_type(&self) -> &Option<String> {
        &self.r#type
    }

    /// null を許さないかどうかを指定する
    pub fn required(mut self, required: bool) -> Self {
        self.required = Some(required);
        self
    }

    /// null を許さないかどうかを `Option` で指定する
    pub fn set_required(mut self, required: Option<bool>) -> Self {
        self.required = required;
        self
    }

    /// 設定済みの null を許さないかどうかを返す
    pub fn get_required(&self) -> &Option<bool> {
        &self.required
    }

    /// 設定を構築する
    ///
    /// `name` と `type` が無いときは `Error::InvalidInput` を返す。
    /// `required` が無いときは `false` にする。
    pub fn build(self) -> Result<SchemaField, Error> {
        let name = self
            .name
            .ok_or_else(|| Error::InvalidInput("name is required".to_string()))?;
        let r#type = self
            .r#type
            .ok_or_else(|| Error::InvalidInput("type is required".to_string()))?;
        Ok(SchemaField {
            id: self.id,
            name,
            r#type,
            required: self.required.unwrap_or(false),
        })
    }
}

/// 複合型を含む Iceberg スキーマ (schema v2)
///
/// 仕様: `api/API_s3Buckets_IcebergSchemaV2.md`。`type` は `struct` でなければならず、
/// `fields` は必須である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergSchemaV2 {
    /// トップレベルの型。有効値は `struct` だけ
    pub r#type: SchemaV2FieldType,
    /// スキーマのフィールド
    pub fields: Vec<SchemaV2Field>,
    /// スキーマのオプション ID
    pub schema_id: Option<i32>,
    /// 行を一意に識別するフィールド ID
    pub identifier_field_ids: Option<Vec<i32>>,
}

impl IcebergSchemaV2 {
    /// ビルダーを返す
    pub fn builder() -> IcebergSchemaV2Builder {
        IcebergSchemaV2Builder::default()
    }
}

impl DisplayJson for IcebergSchemaV2 {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member("type", self.r#type.as_str())?;
            f.member(
                "fields",
                nojson::json(|f| {
                    f.array(|array| {
                        for field in &self.fields {
                            array.element(field)?;
                        }
                        Ok(())
                    })
                }),
            )?;
            if let Some(schema_id) = self.schema_id {
                f.member("schema-id", schema_id)?;
            }
            if let Some(ids) = &self.identifier_field_ids {
                f.member(
                    "identifier-field-ids",
                    nojson::json(|f| {
                        f.array(|array| {
                            for id in ids {
                                array.element(*id)?;
                            }
                            Ok(())
                        })
                    }),
                )?;
            }
            Ok(())
        })
    }
}

/// `IcebergSchemaV2` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergSchemaV2Builder {
    r#type: Option<SchemaV2FieldType>,
    fields: Option<Vec<SchemaV2Field>>,
    schema_id: Option<i32>,
    identifier_field_ids: Option<Vec<i32>>,
}

impl IcebergSchemaV2Builder {
    /// トップレベルの型を指定する
    pub fn r#type(mut self, value: SchemaV2FieldType) -> Self {
        self.r#type = Some(value);
        self
    }

    /// トップレベルの型を `Option` で指定する
    pub fn set_type(mut self, value: Option<SchemaV2FieldType>) -> Self {
        self.r#type = value;
        self
    }

    /// 設定済みのトップレベルの型を返す
    pub fn get_type(&self) -> &Option<SchemaV2FieldType> {
        &self.r#type
    }

    /// フィールドを 1 個追加する
    pub fn fields(mut self, field: SchemaV2Field) -> Self {
        self.fields.get_or_insert_with(Vec::new).push(field);
        self
    }

    /// フィールドの配列を置き換える
    pub fn set_fields(mut self, fields: Option<Vec<SchemaV2Field>>) -> Self {
        self.fields = fields;
        self
    }

    /// 設定済みのフィールドの配列を返す
    pub fn get_fields(&self) -> &Option<Vec<SchemaV2Field>> {
        &self.fields
    }

    /// スキーマのオプション ID を指定する
    pub fn schema_id(mut self, id: i32) -> Self {
        self.schema_id = Some(id);
        self
    }

    /// スキーマのオプション ID を `Option` で指定する
    pub fn set_schema_id(mut self, id: Option<i32>) -> Self {
        self.schema_id = id;
        self
    }

    /// 設定済みのスキーマのオプション ID を返す
    pub fn get_schema_id(&self) -> &Option<i32> {
        &self.schema_id
    }

    /// 行を一意に識別するフィールド ID を 1 個追加する
    pub fn identifier_field_ids(mut self, id: i32) -> Self {
        self.identifier_field_ids
            .get_or_insert_with(Vec::new)
            .push(id);
        self
    }

    /// 行を一意に識別するフィールド ID の配列を置き換える
    pub fn set_identifier_field_ids(mut self, ids: Option<Vec<i32>>) -> Self {
        self.identifier_field_ids = ids;
        self
    }

    /// 設定済みの行を一意に識別するフィールド ID の配列を返す
    pub fn get_identifier_field_ids(&self) -> &Option<Vec<i32>> {
        &self.identifier_field_ids
    }

    /// 設定を構築する
    ///
    /// `type` と `fields` が無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<IcebergSchemaV2, Error> {
        let r#type = self
            .r#type
            .ok_or_else(|| Error::InvalidInput("type is required".to_string()))?;
        let fields = self
            .fields
            .ok_or_else(|| Error::InvalidInput("fields is required".to_string()))?;
        Ok(IcebergSchemaV2 {
            r#type,
            fields,
            schema_id: self.schema_id,
            identifier_field_ids: self.identifier_field_ids,
        })
    }
}

/// 複合型を含むスキーマのフィールド
///
/// 仕様: `api/API_s3Buckets_SchemaV2Field.md`。
/// `type` はプリミティブ型の文字列か、`struct`、`list`、`map` を表す JSON オブジェクトである。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaV2Field {
    /// フィールドの一意な ID
    pub id: i32,
    /// フィールド名
    pub name: String,
    /// null を許さないかどうか
    pub required: bool,
    /// フィールドのデータ型
    pub r#type: SchemaV2FieldValue,
    /// フィールドのオプションの説明
    pub doc: Option<String>,
}

impl SchemaV2Field {
    /// ビルダーを返す
    pub fn builder() -> SchemaV2FieldBuilder {
        SchemaV2FieldBuilder::default()
    }
}

impl DisplayJson for SchemaV2Field {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member("id", self.id)?;
            f.member("name", &self.name)?;
            f.member("type", &self.r#type)?;
            f.member("required", self.required)?;
            if let Some(doc) = &self.doc {
                f.member("doc", doc)?;
            }
            Ok(())
        })
    }
}

/// スキーマ v2 のフィールドのデータ型
///
/// aws-sdk-rust はこの型を `aws_smithy_types::Document` として生成する。
/// このクレートは `serde_json` に依存しないため、プリミティブ型の文字列と
/// 複合型を表す JSON の 2 形態をこの列挙値で表す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaV2FieldValue {
    /// `boolean`、`int`、`string` などのプリミティブ型
    Primitive(String),
    /// `struct`、`list`、`map` など複合型を表す JSON
    Json(String),
}

impl SchemaV2FieldValue {
    /// プリミティブ型を作る
    pub fn primitive(value: impl Into<String>) -> Self {
        Self::Primitive(value.into())
    }

    /// 複合型を表す JSON を作る
    ///
    /// JSON として解釈できるかどうかは `CreateTable` の `build_request` で検証する。
    pub fn json(value: impl Into<String>) -> Self {
        Self::Json(value.into())
    }
}

impl DisplayJson for SchemaV2FieldValue {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        match self {
            Self::Primitive(value) => f.string(value),
            // 検証済みの JSON をそのまま埋め込む
            Self::Json(text) => write!(f.inner_mut(), "{text}"),
        }
    }
}

/// `SchemaV2Field` のビルダー
#[derive(Debug, Clone, Default)]
pub struct SchemaV2FieldBuilder {
    id: Option<i32>,
    name: Option<String>,
    required: Option<bool>,
    r#type: Option<SchemaV2FieldValue>,
    doc: Option<String>,
}

impl SchemaV2FieldBuilder {
    /// フィールドの一意な ID を指定する
    pub fn id(mut self, id: i32) -> Self {
        self.id = Some(id);
        self
    }

    /// フィールドの一意な ID を `Option` で指定する
    pub fn set_id(mut self, id: Option<i32>) -> Self {
        self.id = id;
        self
    }

    /// 設定済みのフィールドの一意な ID を返す
    pub fn get_id(&self) -> &Option<i32> {
        &self.id
    }

    /// フィールド名を指定する
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// フィールド名を `Option` で指定する
    pub fn set_name(mut self, name: Option<String>) -> Self {
        self.name = name;
        self
    }

    /// 設定済みのフィールド名を返す
    pub fn get_name(&self) -> &Option<String> {
        &self.name
    }

    /// null を許さないかどうかを指定する
    pub fn required(mut self, required: bool) -> Self {
        self.required = Some(required);
        self
    }

    /// null を許さないかどうかを `Option` で指定する
    pub fn set_required(mut self, required: Option<bool>) -> Self {
        self.required = required;
        self
    }

    /// 設定済みの null を許さないかどうかを返す
    pub fn get_required(&self) -> &Option<bool> {
        &self.required
    }

    /// フィールドのデータ型を指定する
    pub fn r#type(mut self, value: SchemaV2FieldValue) -> Self {
        self.r#type = Some(value);
        self
    }

    /// フィールドのデータ型を `Option` で指定する
    pub fn set_type(mut self, value: Option<SchemaV2FieldValue>) -> Self {
        self.r#type = value;
        self
    }

    /// 設定済みのフィールドのデータ型を返す
    pub fn get_type(&self) -> &Option<SchemaV2FieldValue> {
        &self.r#type
    }

    /// フィールドのオプションの説明を指定する
    pub fn doc(mut self, doc: impl Into<String>) -> Self {
        self.doc = Some(doc.into());
        self
    }

    /// フィールドのオプションの説明を `Option` で指定する
    pub fn set_doc(mut self, doc: Option<String>) -> Self {
        self.doc = doc;
        self
    }

    /// 設定済みのフィールドのオプションの説明を返す
    pub fn get_doc(&self) -> &Option<String> {
        &self.doc
    }

    /// 設定を構築する
    ///
    /// `id`、`name`、`type`、`required` が無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<SchemaV2Field, Error> {
        let id = self
            .id
            .ok_or_else(|| Error::InvalidInput("id is required".to_string()))?;
        let name = self
            .name
            .ok_or_else(|| Error::InvalidInput("name is required".to_string()))?;
        let r#type = self
            .r#type
            .ok_or_else(|| Error::InvalidInput("type is required".to_string()))?;
        let required = self
            .required
            .ok_or_else(|| Error::InvalidInput("required is required".to_string()))?;
        Ok(SchemaV2Field {
            id,
            name,
            required,
            r#type,
            doc: self.doc,
        })
    }
}

/// Iceberg のパーティション仕様
///
/// 仕様: `api/API_s3Buckets_IcebergPartitionSpec.md`。`fields` は必須で、
/// `spec-id` の既定値は 0 である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergPartitionSpec {
    /// パーティションフィールド
    pub fields: Vec<IcebergPartitionField>,
    /// パーティション仕様の ID。未指定なら 0 として扱われる
    pub spec_id: Option<i32>,
}

impl IcebergPartitionSpec {
    /// ビルダーを返す
    pub fn builder() -> IcebergPartitionSpecBuilder {
        IcebergPartitionSpecBuilder::default()
    }
}

impl DisplayJson for IcebergPartitionSpec {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member(
                "fields",
                nojson::json(|f| {
                    f.array(|array| {
                        for field in &self.fields {
                            array.element(field)?;
                        }
                        Ok(())
                    })
                }),
            )?;
            if let Some(spec_id) = self.spec_id {
                f.member("spec-id", spec_id)?;
            }
            Ok(())
        })
    }
}

/// `IcebergPartitionSpec` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergPartitionSpecBuilder {
    fields: Option<Vec<IcebergPartitionField>>,
    spec_id: Option<i32>,
}

impl IcebergPartitionSpecBuilder {
    /// パーティションフィールドを 1 個追加する
    pub fn fields(mut self, field: IcebergPartitionField) -> Self {
        self.fields.get_or_insert_with(Vec::new).push(field);
        self
    }

    /// パーティションフィールドの配列を置き換える
    pub fn set_fields(mut self, fields: Option<Vec<IcebergPartitionField>>) -> Self {
        self.fields = fields;
        self
    }

    /// 設定済みのパーティションフィールドの配列を返す
    pub fn get_fields(&self) -> &Option<Vec<IcebergPartitionField>> {
        &self.fields
    }

    /// パーティション仕様の ID を指定する
    pub fn spec_id(mut self, id: i32) -> Self {
        self.spec_id = Some(id);
        self
    }

    /// パーティション仕様の ID を `Option` で指定する
    pub fn set_spec_id(mut self, id: Option<i32>) -> Self {
        self.spec_id = id;
        self
    }

    /// 設定済みのパーティション仕様の ID を返す
    pub fn get_spec_id(&self) -> &Option<i32> {
        &self.spec_id
    }

    /// 設定を構築する
    ///
    /// `fields` が無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<IcebergPartitionSpec, Error> {
        let fields = self
            .fields
            .ok_or_else(|| Error::InvalidInput("fields is required".to_string()))?;
        Ok(IcebergPartitionSpec {
            fields,
            spec_id: self.spec_id,
        })
    }
}

/// Iceberg のパーティションフィールド
///
/// 仕様: `api/API_s3Buckets_IcebergPartitionField.md`。`name`、`source-id`、
/// `transform` は必須である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergPartitionField {
    /// パーティション化されたファイルパスに使う名前
    pub name: String,
    /// パーティション対象のソーススキーマフィールド ID
    pub source_id: i32,
    /// 適用するトランスフォーム
    pub transform: String,
    /// パーティションフィールドの ID。未指定なら S3 Tables が自動割り当てする
    pub field_id: Option<i32>,
}

impl IcebergPartitionField {
    /// ビルダーを返す
    pub fn builder() -> IcebergPartitionFieldBuilder {
        IcebergPartitionFieldBuilder::default()
    }
}

impl DisplayJson for IcebergPartitionField {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member("source-id", self.source_id)?;
            f.member("transform", &self.transform)?;
            f.member("name", &self.name)?;
            if let Some(field_id) = self.field_id {
                f.member("field-id", field_id)?;
            }
            Ok(())
        })
    }
}

/// `IcebergPartitionField` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergPartitionFieldBuilder {
    name: Option<String>,
    source_id: Option<i32>,
    transform: Option<String>,
    field_id: Option<i32>,
}

impl IcebergPartitionFieldBuilder {
    /// パーティション化されたファイルパスに使う名前を指定する
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// パーティション化されたファイルパスに使う名前を `Option` で指定する
    pub fn set_name(mut self, name: Option<String>) -> Self {
        self.name = name;
        self
    }

    /// 設定済みのパーティション化されたファイルパスに使う名前を返す
    pub fn get_name(&self) -> &Option<String> {
        &self.name
    }

    /// パーティション対象のソーススキーマフィールド ID を指定する
    pub fn source_id(mut self, id: i32) -> Self {
        self.source_id = Some(id);
        self
    }

    /// パーティション対象のソーススキーマフィールド ID を `Option` で指定する
    pub fn set_source_id(mut self, id: Option<i32>) -> Self {
        self.source_id = id;
        self
    }

    /// 設定済みのパーティション対象のソーススキーマフィールド ID を返す
    pub fn get_source_id(&self) -> &Option<i32> {
        &self.source_id
    }

    /// 適用するトランスフォームを指定する
    pub fn transform(mut self, transform: impl Into<String>) -> Self {
        self.transform = Some(transform.into());
        self
    }

    /// 適用するトランスフォームを `Option` で指定する
    pub fn set_transform(mut self, transform: Option<String>) -> Self {
        self.transform = transform;
        self
    }

    /// 設定済みの適用するトランスフォームを返す
    pub fn get_transform(&self) -> &Option<String> {
        &self.transform
    }

    /// パーティションフィールドの ID を指定する
    pub fn field_id(mut self, id: i32) -> Self {
        self.field_id = Some(id);
        self
    }

    /// パーティションフィールドの ID を `Option` で指定する
    pub fn set_field_id(mut self, id: Option<i32>) -> Self {
        self.field_id = id;
        self
    }

    /// 設定済みのパーティションフィールドの ID を返す
    pub fn get_field_id(&self) -> &Option<i32> {
        &self.field_id
    }

    /// 設定を構築する
    ///
    /// `name`、`source_id`、`transform` が無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<IcebergPartitionField, Error> {
        let name = self
            .name
            .ok_or_else(|| Error::InvalidInput("name is required".to_string()))?;
        let source_id = self
            .source_id
            .ok_or_else(|| Error::InvalidInput("source_id is required".to_string()))?;
        let transform = self
            .transform
            .ok_or_else(|| Error::InvalidInput("transform is required".to_string()))?;
        Ok(IcebergPartitionField {
            name,
            source_id,
            transform,
            field_id: self.field_id,
        })
    }
}

/// Iceberg のソート順
///
/// 仕様: `api/API_s3Buckets_IcebergSortOrder.md`。`order-id` と `fields` は必須である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergSortOrder {
    /// ソート順の ID。新規のソート順には 1 を使う
    pub order_id: i32,
    /// ソートフィールド
    pub fields: Vec<IcebergSortField>,
}

impl IcebergSortOrder {
    /// ビルダーを返す
    pub fn builder() -> IcebergSortOrderBuilder {
        IcebergSortOrderBuilder::default()
    }
}

impl DisplayJson for IcebergSortOrder {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member("order-id", self.order_id)?;
            f.member(
                "fields",
                nojson::json(|f| {
                    f.array(|array| {
                        for field in &self.fields {
                            array.element(field)?;
                        }
                        Ok(())
                    })
                }),
            )
        })
    }
}

/// `IcebergSortOrder` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergSortOrderBuilder {
    order_id: Option<i32>,
    fields: Option<Vec<IcebergSortField>>,
}

impl IcebergSortOrderBuilder {
    /// ソート順の ID を指定する
    pub fn order_id(mut self, id: i32) -> Self {
        self.order_id = Some(id);
        self
    }

    /// ソート順の ID を `Option` で指定する
    pub fn set_order_id(mut self, id: Option<i32>) -> Self {
        self.order_id = id;
        self
    }

    /// 設定済みのソート順の ID を返す
    pub fn get_order_id(&self) -> &Option<i32> {
        &self.order_id
    }

    /// ソートフィールドを 1 個追加する
    pub fn fields(mut self, field: IcebergSortField) -> Self {
        self.fields.get_or_insert_with(Vec::new).push(field);
        self
    }

    /// ソートフィールドの配列を置き換える
    pub fn set_fields(mut self, fields: Option<Vec<IcebergSortField>>) -> Self {
        self.fields = fields;
        self
    }

    /// 設定済みのソートフィールドの配列を返す
    pub fn get_fields(&self) -> &Option<Vec<IcebergSortField>> {
        &self.fields
    }

    /// 設定を構築する
    ///
    /// `order_id` と `fields` が無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<IcebergSortOrder, Error> {
        let order_id = self
            .order_id
            .ok_or_else(|| Error::InvalidInput("order_id is required".to_string()))?;
        let fields = self
            .fields
            .ok_or_else(|| Error::InvalidInput("fields is required".to_string()))?;
        Ok(IcebergSortOrder { order_id, fields })
    }
}

/// Iceberg のソートフィールド
///
/// 仕様: `api/API_s3Buckets_IcebergSortField.md`。4 つのメンバーはすべて必須である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergSortField {
    /// ソート対象のソーススキーマフィールド ID
    pub source_id: i32,
    /// ソート前にソースフィールドへ適用するトランスフォーム
    pub transform: String,
    /// ソート方向
    pub direction: IcebergSortDirection,
    /// null の並び順
    pub null_order: IcebergNullOrder,
}

impl IcebergSortField {
    /// ビルダーを返す
    pub fn builder() -> IcebergSortFieldBuilder {
        IcebergSortFieldBuilder::default()
    }
}

impl DisplayJson for IcebergSortField {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member("source-id", self.source_id)?;
            f.member("transform", &self.transform)?;
            f.member("direction", self.direction.as_str())?;
            f.member("null-order", self.null_order.as_str())
        })
    }
}

/// `IcebergSortField` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergSortFieldBuilder {
    source_id: Option<i32>,
    transform: Option<String>,
    direction: Option<IcebergSortDirection>,
    null_order: Option<IcebergNullOrder>,
}

impl IcebergSortFieldBuilder {
    /// ソート対象のソーススキーマフィールド ID を指定する
    pub fn source_id(mut self, id: i32) -> Self {
        self.source_id = Some(id);
        self
    }

    /// ソート対象のソーススキーマフィールド ID を `Option` で指定する
    pub fn set_source_id(mut self, id: Option<i32>) -> Self {
        self.source_id = id;
        self
    }

    /// 設定済みのソート対象のソーススキーマフィールド ID を返す
    pub fn get_source_id(&self) -> &Option<i32> {
        &self.source_id
    }

    /// ソート前にソースフィールドへ適用するトランスフォームを指定する
    pub fn transform(mut self, transform: impl Into<String>) -> Self {
        self.transform = Some(transform.into());
        self
    }

    /// ソート前にソースフィールドへ適用するトランスフォームを `Option` で指定する
    pub fn set_transform(mut self, transform: Option<String>) -> Self {
        self.transform = transform;
        self
    }

    /// 設定済みのソート前にソースフィールドへ適用するトランスフォームを返す
    pub fn get_transform(&self) -> &Option<String> {
        &self.transform
    }

    /// ソート方向を指定する
    pub fn direction(mut self, direction: IcebergSortDirection) -> Self {
        self.direction = Some(direction);
        self
    }

    /// ソート方向を `Option` で指定する
    pub fn set_direction(mut self, direction: Option<IcebergSortDirection>) -> Self {
        self.direction = direction;
        self
    }

    /// 設定済みのソート方向を返す
    pub fn get_direction(&self) -> &Option<IcebergSortDirection> {
        &self.direction
    }

    /// null の並び順を指定する
    pub fn null_order(mut self, null_order: IcebergNullOrder) -> Self {
        self.null_order = Some(null_order);
        self
    }

    /// null の並び順を `Option` で指定する
    pub fn set_null_order(mut self, null_order: Option<IcebergNullOrder>) -> Self {
        self.null_order = null_order;
        self
    }

    /// 設定済みの null の並び順を返す
    pub fn get_null_order(&self) -> &Option<IcebergNullOrder> {
        &self.null_order
    }

    /// 設定を構築する
    ///
    /// 4 つのメンバーのいずれかが無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<IcebergSortField, Error> {
        let source_id = self
            .source_id
            .ok_or_else(|| Error::InvalidInput("source_id is required".to_string()))?;
        let transform = self
            .transform
            .ok_or_else(|| Error::InvalidInput("transform is required".to_string()))?;
        let direction = self
            .direction
            .ok_or_else(|| Error::InvalidInput("direction is required".to_string()))?;
        let null_order = self
            .null_order
            .ok_or_else(|| Error::InvalidInput("null_order is required".to_string()))?;
        Ok(IcebergSortField {
            source_id,
            transform,
            direction,
            null_order,
        })
    }
}
