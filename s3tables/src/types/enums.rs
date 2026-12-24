//! S3 Tables API の列挙値を定義するモジュール
//!
//! 値は s3-md の `api/API_s3Buckets_*.md` に記載された Valid Values に合わせる。
//! 未知の値は `Unknown` に残す。サービスが値を増やす可能性がある。

use std::str::FromStr;

use crate::error::Error;

/// テーブルバケットのサーバー側暗号化アルゴリズム
///
/// 仕様: `api/API_s3Buckets_EncryptionConfiguration.md` の `sseAlgorithm`。
/// 有効値は `AES256` と `aws:kms`。将来増える可能性がある。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SseAlgorithm {
    /// Amazon S3 が管理するキー (`AES256`)
    Aes256,
    /// AWS KMS が管理するキー (`aws:kms`)
    AwsKms,
    /// ドキュメントに無い値
    Unknown(String),
}

impl SseAlgorithm {
    /// API の文字列を返す
    pub fn as_str(&self) -> &str {
        match self {
            Self::Aes256 => "AES256",
            Self::AwsKms => "aws:kms",
            Self::Unknown(value) => value,
        }
    }

    /// API の文字列から作る。未知の値は `Unknown` にする
    pub fn from_api_str(value: &str) -> Self {
        match value {
            "AES256" => Self::Aes256,
            "aws:kms" => Self::AwsKms,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// 既知の値だけを列挙する
    pub const fn values() -> &'static [&'static str] {
        &["AES256", "aws:kms"]
    }

    /// 既知の値だけを受け付ける
    ///
    /// 未知の値は `Error::InvalidInput` を返す。
    pub fn try_parse(value: &str) -> Result<Self, Error> {
        match Self::from_api_str(value) {
            Self::Unknown(_) => Err(Error::InvalidInput(format!(
                "unknown sse algorithm: {value}"
            ))),
            known => Ok(known),
        }
    }
}

impl From<&str> for SseAlgorithm {
    fn from(value: &str) -> Self {
        Self::from_api_str(value)
    }
}

impl FromStr for SseAlgorithm {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(value))
    }
}

/// テーブルとテーブルバケットのストレージクラス
///
/// 仕様: `api/API_s3Buckets_StorageClassConfiguration.md` の `storageClass`。
/// 有効値は `STANDARD` と `INTELLIGENT_TIERING`。将来増える可能性がある。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StorageClass {
    /// 標準ストレージクラス
    Standard,
    /// Intelligent-Tiering
    IntelligentTiering,
    /// ドキュメントに無い値
    Unknown(String),
}

impl StorageClass {
    /// API の文字列を返す
    pub fn as_str(&self) -> &str {
        match self {
            Self::Standard => "STANDARD",
            Self::IntelligentTiering => "INTELLIGENT_TIERING",
            Self::Unknown(value) => value,
        }
    }

    /// API の文字列から作る。未知の値は `Unknown` にする
    pub fn from_api_str(value: &str) -> Self {
        match value {
            "STANDARD" => Self::Standard,
            "INTELLIGENT_TIERING" => Self::IntelligentTiering,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// 既知の値だけを列挙する
    pub const fn values() -> &'static [&'static str] {
        &["INTELLIGENT_TIERING", "STANDARD"]
    }

    /// 既知の値だけを受け付ける
    ///
    /// 未知の値は `Error::InvalidInput` を返す。
    pub fn try_parse(value: &str) -> Result<Self, Error> {
        match Self::from_api_str(value) {
            Self::Unknown(_) => Err(Error::InvalidInput(format!(
                "unknown storage class: {value}"
            ))),
            known => Ok(known),
        }
    }
}

impl From<&str> for StorageClass {
    fn from(value: &str) -> Self {
        Self::from_api_str(value)
    }
}

impl FromStr for StorageClass {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(value))
    }
}

/// テーブルバケットの種別
///
/// 仕様: `api/API_s3Buckets_ListTableBuckets.md` の `type`。
/// 有効値は `customer` と `aws`。将来増える可能性がある。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TableBucketType {
    /// 利用者が作ったテーブルバケット
    Customer,
    /// AWS が作ったテーブルバケット
    Aws,
    /// ドキュメントに無い値
    Unknown(String),
}

impl TableBucketType {
    /// API の文字列を返す
    pub fn as_str(&self) -> &str {
        match self {
            Self::Customer => "customer",
            Self::Aws => "aws",
            Self::Unknown(value) => value,
        }
    }

    /// API の文字列から作る。未知の値は `Unknown` にする
    pub fn from_api_str(value: &str) -> Self {
        match value {
            "customer" => Self::Customer,
            "aws" => Self::Aws,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// 既知の値だけを列挙する
    pub const fn values() -> &'static [&'static str] {
        &["aws", "customer"]
    }

    /// 既知の値だけを受け付ける
    ///
    /// 未知の値は `Error::InvalidInput` を返す。
    pub fn try_parse(value: &str) -> Result<Self, Error> {
        match Self::from_api_str(value) {
            Self::Unknown(_) => Err(Error::InvalidInput(format!(
                "unknown table bucket type: {value}"
            ))),
            known => Ok(known),
        }
    }
}

impl From<&str> for TableBucketType {
    fn from(value: &str) -> Self {
        Self::from_api_str(value)
    }
}

impl FromStr for TableBucketType {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(value))
    }
}

/// テーブルの種別
///
/// 仕様: `api/API_s3Buckets_TableSummary.md` の `type`。
/// 有効値は `customer` と `aws`。将来増える可能性がある。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TableType {
    /// 利用者が作ったテーブル
    Customer,
    /// AWS が作ったテーブル
    Aws,
    /// ドキュメントに無い値
    Unknown(String),
}

impl TableType {
    /// API の文字列を返す
    pub fn as_str(&self) -> &str {
        match self {
            Self::Customer => "customer",
            Self::Aws => "aws",
            Self::Unknown(value) => value,
        }
    }

    /// API の文字列から作る。未知の値は `Unknown` にする
    pub fn from_api_str(value: &str) -> Self {
        match value {
            "customer" => Self::Customer,
            "aws" => Self::Aws,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// 既知の値だけを列挙する
    pub const fn values() -> &'static [&'static str] {
        &["aws", "customer"]
    }

    /// 既知の値だけを受け付ける
    ///
    /// 未知の値は `Error::InvalidInput` を返す。
    pub fn try_parse(value: &str) -> Result<Self, Error> {
        match Self::from_api_str(value) {
            Self::Unknown(_) => Err(Error::InvalidInput(format!("unknown table type: {value}"))),
            known => Ok(known),
        }
    }
}

impl From<&str> for TableType {
    fn from(value: &str) -> Self {
        Self::from_api_str(value)
    }
}

impl FromStr for TableType {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(value))
    }
}

/// テーブルのフォーマット
///
/// 仕様: `api/API_s3Buckets_CreateTable.md` の `format`。
/// 有効値は `ICEBERG`。将来増える可能性がある。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OpenTableFormat {
    /// Apache Iceberg
    Iceberg,
    /// ドキュメントに無い値
    Unknown(String),
}

impl OpenTableFormat {
    /// API の文字列を返す
    pub fn as_str(&self) -> &str {
        match self {
            Self::Iceberg => "ICEBERG",
            Self::Unknown(value) => value,
        }
    }

    /// API の文字列から作る。未知の値は `Unknown` にする
    pub fn from_api_str(value: &str) -> Self {
        match value {
            "ICEBERG" => Self::Iceberg,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// 既知の値だけを列挙する
    pub const fn values() -> &'static [&'static str] {
        &["ICEBERG"]
    }

    /// 既知の値だけを受け付ける
    ///
    /// 未知の値は `Error::InvalidInput` を返す。
    pub fn try_parse(value: &str) -> Result<Self, Error> {
        match Self::from_api_str(value) {
            Self::Unknown(_) => Err(Error::InvalidInput(format!(
                "unknown table format: {value}"
            ))),
            known => Ok(known),
        }
    }
}

impl From<&str> for OpenTableFormat {
    fn from(value: &str) -> Self {
        Self::from_api_str(value)
    }
}

impl FromStr for OpenTableFormat {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(value))
    }
}

/// Iceberg schema v2 のトップレベルの型
///
/// 仕様: `api/API_s3Buckets_IcebergSchemaV2.md` の `type`。
/// 有効値は `struct` だけである。将来増える可能性がある。
/// aws-sdk-rust の型名が `SchemaV2FieldType` なので、それに合わせる。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SchemaV2FieldType {
    /// 構造体 (`struct`)
    Struct,
    /// ドキュメントに無い値
    Unknown(String),
}

impl SchemaV2FieldType {
    /// API の文字列を返す
    pub fn as_str(&self) -> &str {
        match self {
            Self::Struct => "struct",
            Self::Unknown(value) => value,
        }
    }

    /// API の文字列から作る。未知の値は `Unknown` にする
    pub fn from_api_str(value: &str) -> Self {
        match value {
            "struct" => Self::Struct,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// 既知の値だけを列挙する
    pub const fn values() -> &'static [&'static str] {
        &["struct"]
    }

    /// 既知の値だけを受け付ける
    ///
    /// 未知の値は `Error::InvalidInput` を返す。
    pub fn try_parse(value: &str) -> Result<Self, Error> {
        match Self::from_api_str(value) {
            Self::Unknown(_) => Err(Error::InvalidInput(format!(
                "unknown schema v2 field type: {value}"
            ))),
            known => Ok(known),
        }
    }
}

impl From<&str> for SchemaV2FieldType {
    fn from(value: &str) -> Self {
        Self::from_api_str(value)
    }
}

impl FromStr for SchemaV2FieldType {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(value))
    }
}

/// Iceberg のソート方向
///
/// 仕様: `api/API_s3Buckets_IcebergSortField.md` の `direction`。
/// 有効値は `asc` と `desc`。将来増える可能性がある。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IcebergSortDirection {
    /// 昇順
    Asc,
    /// 降順
    Desc,
    /// ドキュメントに無い値
    Unknown(String),
}

impl IcebergSortDirection {
    /// API の文字列を返す
    pub fn as_str(&self) -> &str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
            Self::Unknown(value) => value,
        }
    }

    /// API の文字列から作る。未知の値は `Unknown` にする
    pub fn from_api_str(value: &str) -> Self {
        match value {
            "asc" => Self::Asc,
            "desc" => Self::Desc,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// 既知の値だけを列挙する
    pub const fn values() -> &'static [&'static str] {
        &["asc", "desc"]
    }

    /// 既知の値だけを受け付ける
    ///
    /// 未知の値は `Error::InvalidInput` を返す。
    pub fn try_parse(value: &str) -> Result<Self, Error> {
        match Self::from_api_str(value) {
            Self::Unknown(_) => Err(Error::InvalidInput(format!(
                "unknown iceberg sort direction: {value}"
            ))),
            known => Ok(known),
        }
    }
}

impl From<&str> for IcebergSortDirection {
    fn from(value: &str) -> Self {
        Self::from_api_str(value)
    }
}

impl FromStr for IcebergSortDirection {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(value))
    }
}

/// Iceberg の null の並び順
///
/// 仕様: `api/API_s3Buckets_IcebergSortField.md` の `null-order`。
/// 有効値は `nulls-first` と `nulls-last`。将来増える可能性がある。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IcebergNullOrder {
    /// null を先頭に置く
    NullsFirst,
    /// null を末尾に置く
    NullsLast,
    /// ドキュメントに無い値
    Unknown(String),
}

impl IcebergNullOrder {
    /// API の文字列を返す
    pub fn as_str(&self) -> &str {
        match self {
            Self::NullsFirst => "nulls-first",
            Self::NullsLast => "nulls-last",
            Self::Unknown(value) => value,
        }
    }

    /// API の文字列から作る。未知の値は `Unknown` にする
    pub fn from_api_str(value: &str) -> Self {
        match value {
            "nulls-first" => Self::NullsFirst,
            "nulls-last" => Self::NullsLast,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// 既知の値だけを列挙する
    pub const fn values() -> &'static [&'static str] {
        &["nulls-first", "nulls-last"]
    }

    /// 既知の値だけを受け付ける
    ///
    /// 未知の値は `Error::InvalidInput` を返す。
    pub fn try_parse(value: &str) -> Result<Self, Error> {
        match Self::from_api_str(value) {
            Self::Unknown(_) => Err(Error::InvalidInput(format!(
                "unknown iceberg null order: {value}"
            ))),
            known => Ok(known),
        }
    }
}

impl From<&str> for IcebergNullOrder {
    fn from(value: &str) -> Self {
        Self::from_api_str(value)
    }
}

impl FromStr for IcebergNullOrder {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(value))
    }
}
