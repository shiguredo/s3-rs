//! テーブルバケットとテーブルのストレージクラス設定の取得と更新
//!
//! 仕様: `api/API_s3Buckets_PutTableBucketStorageClass.md`、
//! `GetTableBucketStorageClass.md`、`GetTableStorageClass.md`。
//! テーブルバケットの設定は、そのバケットに新規作成するテーブルの既定値になる。
//! テーブルはバケットの既定値と異なるストレージクラスを持てる。

use std::time::SystemTime;

use crate::client::Client;
use crate::error::Error;
use crate::json;
use crate::signing::build_signed_request;
use crate::types::{
    GetTableBucketStorageClassOutput, GetTableStorageClassOutput, PutTableBucketStorageClassOutput,
    StorageClass, StorageClassConfiguration,
};
use crate::{S3TablesRequest, S3TablesResponse};

use super::required;
use super::table::table_path;
use super::validate_bounded;

/// テーブルバケットの ARN を検証する
///
/// 仕様の Pattern は `(arn:aws[-a-z0-9]*:[a-z0-9]+:[-a-z0-9]*:[0-9]{12}:bucket/[a-z0-9_-]{3,63})`。
/// 既存の操作と同じく、ここでは長さだけを見る。
fn validate_table_bucket_arn(arn: &str) -> Result<(), Error> {
    validate_bounded(arn, 1, 2048, "table_bucket_arn")
}

/// ストレージクラス設定のリクエストボディを作る
fn storage_class_body(configuration: &StorageClassConfiguration) -> Vec<u8> {
    nojson::object(|formatter| {
        formatter.member(
            "storageClassConfiguration",
            nojson::object(|formatter| {
                formatter.member("storageClass", configuration.storage_class.as_str())
            }),
        )
    })
    .to_string()
    .into_bytes()
}

/// JSON オブジェクトからストレージクラス設定を読む
///
/// `storageClass` は必須で、未知の値は `StorageClass::Unknown` に残す。
fn parse_storage_class(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<StorageClassConfiguration, Error> {
    Ok(StorageClassConfiguration {
        storage_class: json::req_enum(value, "storageClass", StorageClass::from_api_str)?,
    })
}

/// PutTableBucketStorageClass の Fluent Builder
pub struct PutTableBucketStorageClassFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    storage_class_configuration: Option<StorageClassConfiguration>,
}

impl<'a> PutTableBucketStorageClassFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            storage_class_configuration: None,
        }
    }

    /// テーブルバケットの ARN を指定する
    pub fn table_bucket_arn(mut self, arn: impl Into<String>) -> Self {
        self.table_bucket_arn = Some(arn.into());
        self
    }

    /// テーブルバケットの ARN を `Option` で指定する
    pub fn set_table_bucket_arn(mut self, arn: Option<String>) -> Self {
        self.table_bucket_arn = arn;
        self
    }

    /// 設定済みのテーブルバケットの ARN を返す
    pub fn get_table_bucket_arn(&self) -> &Option<String> {
        &self.table_bucket_arn
    }

    /// 適用するストレージクラス設定を指定する
    pub fn storage_class_configuration(mut self, config: StorageClassConfiguration) -> Self {
        self.storage_class_configuration = Some(config);
        self
    }

    /// ストレージクラス設定を `Option` で指定する
    pub fn set_storage_class_configuration(
        mut self,
        config: Option<StorageClassConfiguration>,
    ) -> Self {
        self.storage_class_configuration = config;
        self
    }

    /// 設定済みのストレージクラス設定を返す
    pub fn get_storage_class_configuration(&self) -> &Option<StorageClassConfiguration> {
        &self.storage_class_configuration
    }

    /// 署名済みリクエストを作る
    ///
    /// ストレージクラス設定は必須である。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_table_bucket_arn(arn)?;
        let configuration = self.storage_class_configuration.as_ref().ok_or_else(|| {
            Error::InvalidInput("storage_class_configuration is required".to_string())
        })?;
        let body = storage_class_body(configuration);
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &[
                "buckets".to_string(),
                arn.to_string(),
                "storage-class".to_string(),
            ],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 200 でボディが空である。
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<PutTableBucketStorageClassOutput, Error> {
        json::success_empty(response)?;
        Ok(PutTableBucketStorageClassOutput {})
    }
}

/// GetTableBucketStorageClass の Fluent Builder
pub struct GetTableBucketStorageClassFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
}

impl<'a> GetTableBucketStorageClassFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
        }
    }

    /// テーブルバケットの ARN を指定する
    pub fn table_bucket_arn(mut self, arn: impl Into<String>) -> Self {
        self.table_bucket_arn = Some(arn.into());
        self
    }

    /// テーブルバケットの ARN を `Option` で指定する
    pub fn set_table_bucket_arn(mut self, arn: Option<String>) -> Self {
        self.table_bucket_arn = arn;
        self
    }

    /// 設定済みのテーブルバケットの ARN を返す
    pub fn get_table_bucket_arn(&self) -> &Option<String> {
        &self.table_bucket_arn
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_table_bucket_arn(arn)?;
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &[
                "buckets".to_string(),
                arn.to_string(),
                "storage-class".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableBucketStorageClassOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        let storage_class_configuration = match json::opt_value(value, "storageClassConfiguration")?
        {
            Some(member) => Some(parse_storage_class(member)?),
            None => None,
        };
        Ok(GetTableBucketStorageClassOutput {
            storage_class_configuration,
        })
    }
}

/// GetTableStorageClass の Fluent Builder
pub struct GetTableStorageClassFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
}

impl<'a> GetTableStorageClassFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
            name: None,
        }
    }

    /// テーブルバケットの ARN を指定する
    pub fn table_bucket_arn(mut self, arn: impl Into<String>) -> Self {
        self.table_bucket_arn = Some(arn.into());
        self
    }

    /// テーブルバケットの ARN を `Option` で指定する
    pub fn set_table_bucket_arn(mut self, arn: Option<String>) -> Self {
        self.table_bucket_arn = arn;
        self
    }

    /// 設定済みのテーブルバケットの ARN を返す
    pub fn get_table_bucket_arn(&self) -> &Option<String> {
        &self.table_bucket_arn
    }

    /// namespace 名を指定する
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    /// namespace 名を `Option` で指定する
    pub fn set_namespace(mut self, namespace: Option<String>) -> Self {
        self.namespace = namespace;
        self
    }

    /// 設定済みの namespace 名を返す
    pub fn get_namespace(&self) -> &Option<String> {
        &self.namespace
    }

    /// テーブル名を指定する
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// テーブル名を `Option` で指定する
    pub fn set_name(mut self, name: Option<String>) -> Self {
        self.name = name;
        self
    }

    /// 設定済みのテーブル名を返す
    pub fn get_name(&self) -> &Option<String> {
        &self.name
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let (arn, namespace, name) = table_path(
            self.table_bucket_arn.as_deref(),
            self.namespace.as_deref(),
            self.name.as_deref(),
        )?;
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &[
                "tables".to_string(),
                arn.to_string(),
                namespace.to_string(),
                name.to_string(),
                "storage-class".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableStorageClassOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        let storage_class_configuration = match json::opt_value(value, "storageClassConfiguration")?
        {
            Some(member) => Some(parse_storage_class(member)?),
            None => None,
        };
        Ok(GetTableStorageClassOutput {
            storage_class_configuration,
        })
    }
}
