//! S3 Tables の管理 API をまとめるモジュール
//!
//! 各操作は Fluent Builder で署名済みリクエストを作り、レスポンス JSON をパースする。

mod encryption;
mod maintenance;
mod namespace;
mod policy;
mod replication;
mod storage_class;
mod table;
mod table_bucket;
mod tags;

use std::collections::HashMap;

use crate::error::Error;
use crate::types::{EncryptionConfiguration, SseAlgorithm};

pub use encryption::{
    DeleteTableBucketEncryptionFluentBuilder, GetTableBucketEncryptionFluentBuilder,
    GetTableEncryptionFluentBuilder, PutTableBucketEncryptionFluentBuilder,
};
pub use maintenance::{
    GetTableBucketMaintenanceConfigurationFluentBuilder,
    GetTableMaintenanceConfigurationFluentBuilder, GetTableMaintenanceJobStatusFluentBuilder,
    GetTableRecordExpirationConfigurationFluentBuilder,
    GetTableRecordExpirationJobStatusFluentBuilder,
    PutTableBucketMaintenanceConfigurationFluentBuilder,
    PutTableMaintenanceConfigurationFluentBuilder,
    PutTableRecordExpirationConfigurationFluentBuilder,
};
pub use namespace::{
    CreateNamespaceFluentBuilder, DeleteNamespaceFluentBuilder, GetNamespaceFluentBuilder,
    ListNamespacesFluentBuilder,
};
pub use policy::{
    DeleteTableBucketPolicyFluentBuilder, DeleteTablePolicyFluentBuilder,
    GetTableBucketPolicyFluentBuilder, GetTablePolicyFluentBuilder,
    PutTableBucketPolicyFluentBuilder, PutTablePolicyFluentBuilder,
};
pub use replication::{
    DeleteTableBucketReplicationFluentBuilder, DeleteTableReplicationFluentBuilder,
    GetTableBucketReplicationFluentBuilder, GetTableReplicationFluentBuilder,
    GetTableReplicationStatusFluentBuilder, PutTableBucketReplicationFluentBuilder,
    PutTableReplicationFluentBuilder,
};
pub use storage_class::{
    GetTableBucketStorageClassFluentBuilder, GetTableStorageClassFluentBuilder,
    PutTableBucketStorageClassFluentBuilder,
};
pub use table::{
    CreateTableFluentBuilder, DeleteTableFluentBuilder, GetTableFluentBuilder,
    GetTableMetadataLocationFluentBuilder, ListTablesFluentBuilder, RenameTableFluentBuilder,
    UpdateTableMetadataLocationFluentBuilder,
};
pub use table_bucket::{
    CreateTableBucketFluentBuilder, DeleteTableBucketFluentBuilder, GetTableBucketFluentBuilder,
    ListTableBucketsFluentBuilder,
};
pub use tags::{
    ListTagsForResourceFluentBuilder, TagResourceFluentBuilder, UntagResourceFluentBuilder,
};

/// 必須の文字列を取り出す
///
/// `None` または空文字列のときは `Error::InvalidInput` を返す。
pub(crate) fn required<'a>(value: Option<&'a str>, name: &str) -> Result<&'a str, Error> {
    let value = value.ok_or_else(|| Error::InvalidInput(format!("{name} is required")))?;
    if value.is_empty() {
        return Err(Error::InvalidInput(format!("{name} must not be empty")));
    }
    Ok(value)
}

/// テーブルバケット名を検証する
///
/// 仕様: `api/API_s3Buckets_CreateTableBucket.md` の `name`。
/// 長さは 3 以上 63 以下、パターンは `[0-9a-z-]*`。
/// ユーザガイドには追加の命名規則があり、サービス側で拒否されることがある。
pub(crate) fn validate_table_bucket_name(name: &str) -> Result<(), Error> {
    if !(3..=63).contains(&name.len())
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(Error::InvalidInput(
            "table bucket name must be 3 to 63 characters of [0-9a-z-]".to_string(),
        ));
    }
    Ok(())
}

/// namespace 名を検証する
///
/// 仕様: `api/API_s3Buckets_CreateNamespace.md` の `namespace`。
/// 長さは 1 以上 255 以下、パターンは `[0-9a-z_]*`。
pub(crate) fn validate_namespace_name(name: &str) -> Result<(), Error> {
    validate_ascii_name(name, 1, 255, b'_', "namespace")
}

/// テーブル名を検証する
///
/// 仕様: `api/API_s3Buckets_CreateTable.md` の `name`。
/// 長さは 1 以上 255 以下、パターンは `[0-9a-z_]*`。
pub(crate) fn validate_table_name(name: &str) -> Result<(), Error> {
    validate_ascii_name(name, 1, 255, b'_', "table name")
}

/// namespace 配列が要素 1 個であることを検証する
///
/// 仕様: `api/API_s3Buckets_CreateNamespace.md`。
/// `Array Members: Fixed number of 1 item`。
pub(crate) fn validate_namespace_list(namespace: &[String]) -> Result<(), Error> {
    if namespace.len() != 1 {
        return Err(Error::InvalidInput(
            "namespace must contain exactly one element".to_string(),
        ));
    }
    validate_namespace_name(&namespace[0])
}

/// ページサイズを検証する
///
/// 仕様: List 系 API の `maxBuckets` / `maxNamespaces` / `maxTables`。
/// 範囲は 1 以上 1000 以下。
pub(crate) fn validate_page_size(value: i32, name: &str) -> Result<(), Error> {
    if !(1..=1000).contains(&value) {
        return Err(Error::InvalidInput(format!(
            "{name} must be between 1 and 1000"
        )));
    }
    Ok(())
}

/// 文字列の長さを Unicode スカラー値の個数で検証する
pub(crate) fn validate_bounded(
    value: &str,
    min: usize,
    max: usize,
    name: &str,
) -> Result<(), Error> {
    let length = value.chars().count();
    if length < min || length > max {
        return Err(Error::InvalidInput(format!(
            "{name} length must be between {min} and {max}"
        )));
    }
    Ok(())
}

/// 暗号化設定を検証する
///
/// `aws:kms` のときは `kmsKeyArn` が必須で、`AES256` のときは指定できない。
pub(crate) fn validate_encryption(config: &EncryptionConfiguration) -> Result<(), Error> {
    match &config.sse_algorithm {
        SseAlgorithm::AwsKms => {
            let arn = config.kms_key_arn.as_deref().ok_or_else(|| {
                Error::InvalidInput(
                    "kms_key_arn is required when sse_algorithm is aws:kms".to_string(),
                )
            })?;
            validate_bounded(arn, 1, 2048, "kms_key_arn")
        }
        SseAlgorithm::Aes256 => {
            if config.kms_key_arn.is_some() {
                return Err(Error::InvalidInput(
                    "kms_key_arn is only valid when sse_algorithm is aws:kms".to_string(),
                ));
            }
            Ok(())
        }
        SseAlgorithm::Unknown(_) => {
            if let Some(arn) = &config.kms_key_arn {
                validate_bounded(arn, 1, 2048, "kms_key_arn")?;
            }
            Ok(())
        }
    }
}

/// タグのキーと値の長さを検証する
///
/// 仕様: `api/API_s3Buckets_CreateTableBucket.md` の `tags`。
/// キーは 1 以上 128 以下、値は 0 以上 256 以下。
pub(crate) fn validate_tags(tags: &HashMap<String, String>) -> Result<(), Error> {
    // 仕様: TagResource の「1 リソースあたり最大 50 タグ」
    // CreateTableBucket と CreateTable のタグにも同じ上限を適用する
    if tags.len() > 50 {
        return Err(Error::InvalidInput(
            "tags must contain at most 50 entries".to_string(),
        ));
    }
    for (key, value) in tags {
        validate_bounded(key, 1, 128, "tag key")?;
        validate_bounded(value, 0, 256, "tag value")?;
    }
    Ok(())
}

/// タグをキー名の昇順に並べる
///
/// 同じタグ集合なら JSON と署名が同じになるようにする。
pub(crate) fn sorted_tags(tags: &HashMap<String, String>) -> Vec<(&str, &str)> {
    let mut pairs = Vec::new();
    for (key, value) in tags {
        pairs.push((key.as_str(), value.as_str()));
    }
    pairs.sort_by(|left, right| left.0.cmp(right.0));
    pairs
}

fn validate_ascii_name(
    name: &str,
    min: usize,
    max: usize,
    extra: u8,
    label: &str,
) -> Result<(), Error> {
    if !(min..=max).contains(&name.len())
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == extra)
    {
        return Err(Error::InvalidInput(format!(
            "{label} must be {min} to {max} characters of [0-9a-z{}]",
            extra as char
        )));
    }
    Ok(())
}
