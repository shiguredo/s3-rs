//! テーブルバケットの作成、取得、一覧、削除
//!
//! 仕様: `api/API_s3Buckets_CreateTableBucket.md`、`GetTableBucket.md`、
//! `ListTableBuckets.md`、`DeleteTableBucket.md`。
//! パスと JSON フィールドは変わる可能性がある。

use std::collections::HashMap;
use std::time::SystemTime;

use crate::client::Client;
use crate::error::Error;
use crate::json;
use crate::signing::build_signed_request;
use crate::types::{
    CreateTableBucketOutput, DeleteTableBucketOutput, EncryptionConfiguration,
    GetTableBucketOutput, ListTableBucketsOutput, StorageClassConfiguration, TableBucketSummary,
    TableBucketType,
};
use crate::{S3TablesRequest, S3TablesResponse};

use super::{
    required, sorted_tags, validate_bounded, validate_encryption, validate_page_size,
    validate_table_bucket_name, validate_tags,
};

/// CreateTableBucket の Fluent Builder
pub struct CreateTableBucketFluentBuilder<'a> {
    client: &'a Client,
    name: Option<String>,
    encryption_configuration: Option<EncryptionConfiguration>,
    storage_class_configuration: Option<StorageClassConfiguration>,
    tags: Option<HashMap<String, String>>,
}

impl<'a> CreateTableBucketFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            name: None,
            encryption_configuration: None,
            storage_class_configuration: None,
            tags: None,
        }
    }

    /// テーブルバケット名を指定する
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// テーブルバケット名を `Option` で指定する
    pub fn set_name(mut self, name: Option<String>) -> Self {
        self.name = name;
        self
    }

    /// 設定済みのテーブルバケット名を返す
    pub fn get_name(&self) -> &Option<String> {
        &self.name
    }

    /// バケットのデフォルト暗号化を指定する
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

    /// バケットのデフォルトストレージクラスを指定する
    pub fn storage_class_configuration(mut self, config: StorageClassConfiguration) -> Self {
        self.storage_class_configuration = Some(config);
        self
    }

    /// ストレージクラスを `Option` で指定する
    pub fn set_storage_class_configuration(
        mut self,
        config: Option<StorageClassConfiguration>,
    ) -> Self {
        self.storage_class_configuration = config;
        self
    }

    /// 設定済みのストレージクラスを返す
    pub fn get_storage_class_configuration(&self) -> &Option<StorageClassConfiguration> {
        &self.storage_class_configuration
    }

    /// タグを 1 組追加する
    ///
    /// 置き換えるときは `set_tags` を使う。
    pub fn tags(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.tags
            .get_or_insert_with(HashMap::new)
            .insert(key.into(), value.into());
        self
    }

    /// タグを `Option` で指定する
    pub fn set_tags(mut self, tags: Option<HashMap<String, String>>) -> Self {
        self.tags = tags;
        self
    }

    /// 設定済みのタグを返す
    pub fn get_tags(&self) -> &Option<HashMap<String, String>> {
        &self.tags
    }

    /// 署名済みリクエストを作る
    ///
    /// `name` が制約を満たさないとき、または `aws:kms` なのに KMS キーが無いときは
    /// `Error::InvalidInput` を返す。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let name = required(self.name.as_deref(), "name")?;
        validate_table_bucket_name(name)?;
        if let Some(encryption) = &self.encryption_configuration {
            validate_encryption(encryption)?;
        }
        if let Some(tags) = &self.tags {
            validate_tags(tags)?;
        }

        let encryption = self.encryption_configuration.as_ref();
        let storage = self.storage_class_configuration.as_ref();
        let tags = self.tags.as_ref().filter(|tags| !tags.is_empty());
        let body = nojson::object(|formatter| {
            if let Some(encryption) = encryption {
                formatter.member(
                    "encryptionConfiguration",
                    nojson::object(|formatter| {
                        if let Some(arn) = &encryption.kms_key_arn {
                            formatter.member("kmsKeyArn", arn)?;
                        }
                        formatter.member("sseAlgorithm", encryption.sse_algorithm.as_str())
                    }),
                )?;
            }
            formatter.member("name", name)?;
            if let Some(storage) = storage {
                formatter.member(
                    "storageClassConfiguration",
                    nojson::object(|formatter| {
                        formatter.member("storageClass", storage.storage_class.as_str())
                    }),
                )?;
            }
            if let Some(tags) = tags {
                let pairs = sorted_tags(tags);
                formatter.member(
                    "tags",
                    nojson::object(|formatter| {
                        for (key, value) in &pairs {
                            formatter.member(key, value)?;
                        }
                        Ok(())
                    }),
                )?;
            }
            Ok(())
        })
        .to_string()
        .into_bytes();

        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &["buckets".to_string()],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 2xx でないときは `Error::Service` を返す。JSON がオブジェクトでないときは
    /// `Error::InvalidResponse` を返す。
    pub fn parse_response(response: &S3TablesResponse) -> Result<CreateTableBucketOutput, Error> {
        let json = json::success_object(response)?;
        Ok(CreateTableBucketOutput {
            arn: json::req_string(json.value(), "arn")?,
        })
    }
}

/// GetTableBucket の Fluent Builder
pub struct GetTableBucketFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
}

impl<'a> GetTableBucketFluentBuilder<'a> {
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

    /// 設定済みの ARN を返す
    pub fn get_table_bucket_arn(&self) -> &Option<String> {
        &self.table_bucket_arn
    }

    /// 署名済みリクエストを作る
    ///
    /// ARN が空のときは `Error::InvalidInput` を返す。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &["buckets".to_string(), arn.to_string()],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<GetTableBucketOutput, Error> {
        let json = json::success_object(response)?;
        let summary = parse_table_bucket(json.value())?;
        Ok(GetTableBucketOutput {
            arn: summary.arn,
            created_at: summary.created_at,
            name: summary.name,
            owner_account_id: summary.owner_account_id,
            table_bucket_id: summary.table_bucket_id,
            r#type: summary.r#type,
        })
    }
}

/// ListTableBuckets の Fluent Builder
pub struct ListTableBucketsFluentBuilder<'a> {
    client: &'a Client,
    prefix: Option<String>,
    continuation_token: Option<String>,
    max_buckets: Option<i32>,
    bucket_type: Option<TableBucketType>,
}

impl<'a> ListTableBucketsFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            prefix: None,
            continuation_token: None,
            max_buckets: None,
            bucket_type: None,
        }
    }

    /// 名前のプレフィックスで絞り込む
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }

    /// プレフィックスを `Option` で指定する
    pub fn set_prefix(mut self, prefix: Option<String>) -> Self {
        self.prefix = prefix;
        self
    }

    /// 設定済みのプレフィックスを返す
    pub fn get_prefix(&self) -> &Option<String> {
        &self.prefix
    }

    /// ページングの継続トークンを指定する
    pub fn continuation_token(mut self, token: impl Into<String>) -> Self {
        self.continuation_token = Some(token.into());
        self
    }

    /// 継続トークンを `Option` で指定する
    pub fn set_continuation_token(mut self, token: Option<String>) -> Self {
        self.continuation_token = token;
        self
    }

    /// 設定済みの継続トークンを返す
    pub fn get_continuation_token(&self) -> &Option<String> {
        &self.continuation_token
    }

    /// 1 ページの最大件数を指定する (1 以上 1000 以下)
    pub fn max_buckets(mut self, max_buckets: i32) -> Self {
        self.max_buckets = Some(max_buckets);
        self
    }

    /// 最大件数を `Option` で指定する
    pub fn set_max_buckets(mut self, max_buckets: Option<i32>) -> Self {
        self.max_buckets = max_buckets;
        self
    }

    /// 設定済みの最大件数を返す
    pub fn get_max_buckets(&self) -> &Option<i32> {
        &self.max_buckets
    }

    /// テーブルバケットの種別で絞り込む
    ///
    /// クエリ名は `type` である。
    pub fn r#type(mut self, bucket_type: TableBucketType) -> Self {
        self.bucket_type = Some(bucket_type);
        self
    }

    /// 種別を `Option` で指定する
    pub fn set_type(mut self, bucket_type: Option<TableBucketType>) -> Self {
        self.bucket_type = bucket_type;
        self
    }

    /// 設定済みの種別を返す
    pub fn get_type(&self) -> &Option<TableBucketType> {
        &self.bucket_type
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let mut query = Vec::new();
        if let Some(prefix) = &self.prefix {
            validate_bounded(prefix, 1, 63, "prefix")?;
            query.push(("prefix".to_string(), prefix.clone()));
        }
        if let Some(token) = &self.continuation_token {
            validate_bounded(token, 1, 2048, "continuation_token")?;
            query.push(("continuationToken".to_string(), token.clone()));
        }
        if let Some(max_buckets) = self.max_buckets {
            validate_page_size(max_buckets, "max_buckets")?;
            query.push(("maxBuckets".to_string(), max_buckets.to_string()));
        }
        if let Some(bucket_type) = &self.bucket_type {
            query.push(("type".to_string(), bucket_type.as_str().to_string()));
        }
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &["buckets".to_string()],
            &query,
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<ListTableBucketsOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(ListTableBucketsOutput {
            table_buckets: json::req_array(value, "tableBuckets", parse_table_bucket)?,
            continuation_token: json::opt_string(value, "continuationToken")?,
        })
    }
}

/// DeleteTableBucket の Fluent Builder
pub struct DeleteTableBucketFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
}

impl<'a> DeleteTableBucketFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
        }
    }

    /// 削除するテーブルバケットの ARN を指定する
    pub fn table_bucket_arn(mut self, arn: impl Into<String>) -> Self {
        self.table_bucket_arn = Some(arn.into());
        self
    }

    /// ARN を `Option` で指定する
    pub fn set_table_bucket_arn(mut self, arn: Option<String>) -> Self {
        self.table_bucket_arn = arn;
        self
    }

    /// 設定済みの ARN を返す
    pub fn get_table_bucket_arn(&self) -> &Option<String> {
        &self.table_bucket_arn
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
        build_signed_request(
            &self.client.config_ref(),
            "DELETE",
            &["buckets".to_string(), arn.to_string()],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時のボディは空である。
    pub fn parse_response(response: &S3TablesResponse) -> Result<DeleteTableBucketOutput, Error> {
        json::success_empty(response)?;
        Ok(DeleteTableBucketOutput {})
    }
}

fn parse_table_bucket(value: nojson::RawJsonValue<'_, '_>) -> Result<TableBucketSummary, Error> {
    Ok(TableBucketSummary {
        arn: json::req_string(value, "arn")?,
        created_at: json::req_timestamp(value, "createdAt")?,
        name: json::req_string(value, "name")?,
        owner_account_id: json::req_string(value, "ownerAccountId")?,
        table_bucket_id: json::opt_string(value, "tableBucketId")?,
        r#type: json::opt_enum(value, "type", TableBucketType::from_api_str)?,
    })
}
