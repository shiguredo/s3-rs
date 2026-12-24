//! テーブルバケットとテーブルの暗号化設定の取得、設定、削除
//!
//! 仕様: `api/API_s3Buckets_PutTableBucketEncryption.md`、
//! `GetTableBucketEncryption.md`、`DeleteTableBucketEncryption.md`、
//! `GetTableEncryption.md`。暗号化設定は `encryptionConfiguration` 1 フィールドで
//! 送受信する。SSE-KMS のときは KMS キーの ARN が必要で、`aws:kms` 以外では
//! 指定できない。

use std::time::SystemTime;

use crate::client::Client;
use crate::error::Error;
use crate::json;
use crate::signing::build_signed_request;
use crate::types::{
    DeleteTableBucketEncryptionOutput, EncryptionConfiguration, GetTableBucketEncryptionOutput,
    GetTableEncryptionOutput, PutTableBucketEncryptionOutput, SseAlgorithm,
};
use crate::{S3TablesRequest, S3TablesResponse};

use super::required;
use super::table::table_path;
use super::validate_bounded;
use super::validate_encryption;

/// テーブルバケットの ARN を検証する
///
/// 仕様の Pattern は `(arn:aws[-a-z0-9]*:[a-z0-9]+:[-a-z0-9]*:[0-9]{12}:bucket/[a-z0-9_-]{3,63})`。
/// 既存の操作と同じく、ここでは長さだけを見る。
fn validate_table_bucket_arn(arn: &str) -> Result<(), Error> {
    validate_bounded(arn, 1, 2048, "table_bucket_arn")
}

/// 暗号化設定を JSON オブジェクトに書く
///
/// キー順は既存の `CreateTableBucket` と `CreateTable` に合わせ、`kmsKeyArn` を
/// `sseAlgorithm` より先に出す。
fn write_encryption(
    formatter: &mut nojson::JsonObjectFormatter<'_, '_, '_>,
    encryption: &EncryptionConfiguration,
) -> std::fmt::Result {
    if let Some(key) = &encryption.kms_key_arn {
        formatter.member("kmsKeyArn", key)?;
    }
    formatter.member("sseAlgorithm", encryption.sse_algorithm.as_str())?;
    Ok(())
}

/// 暗号化設定のレスポンスボディを作る
fn encryption_body(encryption: &EncryptionConfiguration) -> Vec<u8> {
    nojson::object(|formatter| {
        formatter.member(
            "encryptionConfiguration",
            nojson::object(|formatter| write_encryption(formatter, encryption)),
        )
    })
    .to_string()
    .into_bytes()
}

/// JSON オブジェクトから暗号化設定を読む
///
/// `sseAlgorithm` は必須で、未知の値は `SseAlgorithm::Unknown` に残す。
fn parse_encryption(value: nojson::RawJsonValue<'_, '_>) -> Result<EncryptionConfiguration, Error> {
    Ok(EncryptionConfiguration {
        sse_algorithm: json::req_enum(value, "sseAlgorithm", SseAlgorithm::from_api_str)?,
        kms_key_arn: json::opt_string(value, "kmsKeyArn")?,
    })
}

/// PutTableBucketEncryption の Fluent Builder
pub struct PutTableBucketEncryptionFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    encryption_configuration: Option<EncryptionConfiguration>,
}

impl<'a> PutTableBucketEncryptionFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            encryption_configuration: None,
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

    /// 適用する暗号化設定を指定する
    pub fn encryption_configuration(mut self, config: EncryptionConfiguration) -> Self {
        self.encryption_configuration = Some(config);
        self
    }

    /// 暗号化設定を `Option` で指定する
    pub fn set_encryption_configuration(mut self, config: Option<EncryptionConfiguration>) -> Self {
        self.encryption_configuration = config;
        self
    }

    /// 設定済みの暗号化設定を返す
    pub fn get_encryption_configuration(&self) -> &Option<EncryptionConfiguration> {
        &self.encryption_configuration
    }

    /// 署名済みリクエストを作る
    ///
    /// 暗号化設定は必須である。`aws:kms` では `kms_key_arn` が必要で、
    /// `AES256` では指定できない。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_table_bucket_arn(arn)?;
        let encryption = self.encryption_configuration.as_ref().ok_or_else(|| {
            Error::InvalidInput("encryption_configuration is required".to_string())
        })?;
        validate_encryption(encryption)?;
        let body = encryption_body(encryption);
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &[
                "buckets".to_string(),
                arn.to_string(),
                "encryption".to_string(),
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
    ) -> Result<PutTableBucketEncryptionOutput, Error> {
        json::success_empty(response)?;
        Ok(PutTableBucketEncryptionOutput {})
    }
}

/// GetTableBucketEncryption の Fluent Builder
pub struct GetTableBucketEncryptionFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
}

impl<'a> GetTableBucketEncryptionFluentBuilder<'a> {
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
                "encryption".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableBucketEncryptionOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        let encryption_configuration = match json::opt_value(value, "encryptionConfiguration")? {
            Some(member) => Some(parse_encryption(member)?),
            None => None,
        };
        Ok(GetTableBucketEncryptionOutput {
            encryption_configuration,
        })
    }
}

/// DeleteTableBucketEncryption の Fluent Builder
pub struct DeleteTableBucketEncryptionFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
}

impl<'a> DeleteTableBucketEncryptionFluentBuilder<'a> {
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
            "DELETE",
            &[
                "buckets".to_string(),
                arn.to_string(),
                "encryption".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 204 でボディが空である。
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<DeleteTableBucketEncryptionOutput, Error> {
        json::success_empty(response)?;
        Ok(DeleteTableBucketEncryptionOutput {})
    }
}

/// GetTableEncryption の Fluent Builder
pub struct GetTableEncryptionFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
}

impl<'a> GetTableEncryptionFluentBuilder<'a> {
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
                "encryption".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<GetTableEncryptionOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        let encryption_configuration = match json::opt_value(value, "encryptionConfiguration")? {
            Some(member) => Some(parse_encryption(member)?),
            None => None,
        };
        Ok(GetTableEncryptionOutput {
            encryption_configuration,
        })
    }
}
