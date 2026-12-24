//! テーブルの作成、取得、一覧、削除、名前変更、metadata location
//!
//! 仕様: `api/API_s3Buckets_CreateTable.md`、`GetTable.md`、`ListTables.md`、
//! `DeleteTable.md`、`RenameTable.md`、`GetTableMetadataLocation.md`、
//! `UpdateTableMetadataLocation.md`。
//!
//! CreateTable の `metadata` は Iceberg のスキーマ、パーティション仕様、
//! 書き込み順序を表す。パス上の namespace は 1 個の文字列で、
//! レスポンスの `namespace` は配列である。

use std::collections::HashMap;
use std::time::SystemTime;

use crate::client::Client;
use crate::error::Error;
use crate::json;
use crate::signing::build_signed_request;
use crate::types::{
    CreateTableOutput, DeleteTableOutput, EncryptionConfiguration, GetTableMetadataLocationOutput,
    GetTableOutput, ListTablesOutput, ManagedTableInformation, OpenTableFormat, RenameTableOutput,
    ReplicationInformation, SchemaV2FieldValue, StorageClassConfiguration, TableMetadata,
    TableSummary, TableType, UpdateTableMetadataLocationOutput,
};
use crate::{S3TablesRequest, S3TablesResponse};

use super::{
    required, sorted_tags, validate_bounded, validate_encryption, validate_namespace_name,
    validate_page_size, validate_table_name, validate_tags,
};

/// CreateTable の Fluent Builder
pub struct CreateTableFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
    format: Option<OpenTableFormat>,
    metadata: Option<TableMetadata>,
    encryption_configuration: Option<EncryptionConfiguration>,
    storage_class_configuration: Option<StorageClassConfiguration>,
    tags: Option<HashMap<String, String>>,
}

impl<'a> CreateTableFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
            name: None,
            format: None,
            metadata: None,
            encryption_configuration: None,
            storage_class_configuration: None,
            tags: None,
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

    /// テーブルフォーマットを指定する
    pub fn format(mut self, format: OpenTableFormat) -> Self {
        self.format = Some(format);
        self
    }

    /// テーブルフォーマットを `Option` で指定する
    pub fn set_format(mut self, format: Option<OpenTableFormat>) -> Self {
        self.format = format;
        self
    }

    /// Iceberg の metadata を指定する
    ///
    /// `TableMetadata::Unknown` は指定できない。
    pub fn metadata(mut self, metadata: TableMetadata) -> Self {
        self.metadata = Some(metadata);
        self
    }

    /// Iceberg の metadata を `Option` で指定する
    pub fn set_metadata(mut self, metadata: Option<TableMetadata>) -> Self {
        self.metadata = metadata;
        self
    }

    /// 設定済みの Iceberg の metadata を返す
    pub fn get_metadata(&self) -> &Option<TableMetadata> {
        &self.metadata
    }

    /// テーブルの暗号化を指定する
    pub fn encryption_configuration(mut self, config: EncryptionConfiguration) -> Self {
        self.encryption_configuration = Some(config);
        self
    }

    /// 暗号化設定を `Option` で指定する
    pub fn set_encryption_configuration(mut self, config: Option<EncryptionConfiguration>) -> Self {
        self.encryption_configuration = config;
        self
    }

    /// テーブルのストレージクラスを指定する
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
    /// `format`、`name`、`namespace`、`table_bucket_arn` は必須である。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        let namespace = required(self.namespace.as_deref(), "namespace")?;
        let name = required(self.name.as_deref(), "name")?;
        let format = self
            .format
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("format is required".to_string()))?;
        validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
        validate_namespace_name(namespace)?;
        validate_table_name(name)?;
        if let Some(encryption) = &self.encryption_configuration {
            validate_encryption(encryption)?;
        }
        if let Some(tags) = &self.tags {
            validate_tags(tags)?;
        }
        if let Some(metadata) = &self.metadata {
            validate_table_metadata(metadata)?;
        }

        let encryption = self.encryption_configuration.as_ref();
        let metadata = self.metadata.as_ref();
        let storage = self.storage_class_configuration.as_ref();
        let tags = self.tags.as_ref().filter(|tags| !tags.is_empty());
        let format_name = format.as_str();
        let body = nojson::object(|formatter| {
            if let Some(encryption) = encryption {
                formatter.member(
                    "encryptionConfiguration",
                    nojson::object(|formatter| {
                        if let Some(key) = &encryption.kms_key_arn {
                            formatter.member("kmsKeyArn", key)?;
                        }
                        formatter.member("sseAlgorithm", encryption.sse_algorithm.as_str())
                    }),
                )?;
            }
            formatter.member("format", format_name)?;
            if let Some(metadata) = metadata {
                formatter.member("metadata", metadata)?;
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
            &["tables".to_string(), arn.to_string(), namespace.to_string()],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<CreateTableOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(CreateTableOutput {
            table_arn: json::req_string(value, "tableARN")?,
            version_token: json::req_string(value, "versionToken")?,
        })
    }
}

/// GetTable の Fluent Builder
///
/// `table_arn` か、`table_bucket_arn` と `namespace` と `name` の組が必要である。
pub struct GetTableFluentBuilder<'a> {
    client: &'a Client,
    name: Option<String>,
    namespace: Option<String>,
    table_arn: Option<String>,
    table_bucket_arn: Option<String>,
}

impl<'a> GetTableFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            name: None,
            namespace: None,
            table_arn: None,
            table_bucket_arn: None,
        }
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

    /// テーブルの ARN を指定する
    pub fn table_arn(mut self, arn: impl Into<String>) -> Self {
        self.table_arn = Some(arn.into());
        self
    }

    /// テーブルの ARN を `Option` で指定する
    pub fn set_table_arn(mut self, arn: Option<String>) -> Self {
        self.table_arn = arn;
        self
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

    /// 署名済みリクエストを作る
    ///
    /// 識別子が足りないときは `Error::InvalidInput` を返す。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let by_arn = self.table_arn.is_some();
        let by_name =
            self.table_bucket_arn.is_some() && self.namespace.is_some() && self.name.is_some();
        if !by_arn && !by_name {
            return Err(Error::InvalidInput(
                "table_arn, or table_bucket_arn with namespace and name, is required".to_string(),
            ));
        }
        let mut query = Vec::new();
        if let Some(name) = &self.name {
            validate_table_name(name)?;
            query.push(("name".to_string(), name.clone()));
        }
        if let Some(namespace) = &self.namespace {
            validate_namespace_name(namespace)?;
            query.push(("namespace".to_string(), namespace.clone()));
        }
        if let Some(arn) = &self.table_arn {
            validate_bounded(arn, 1, 2048, "table_arn")?;
            query.push(("tableArn".to_string(), arn.clone()));
        }
        if let Some(arn) = &self.table_bucket_arn {
            validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
            query.push(("tableBucketARN".to_string(), arn.clone()));
        }
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &["get-table".to_string()],
            &query,
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<GetTableOutput, Error> {
        let json = json::success_object(response)?;
        parse_table(json.value())
    }
}

/// ListTables の Fluent Builder
pub struct ListTablesFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    prefix: Option<String>,
    continuation_token: Option<String>,
    max_tables: Option<i32>,
}

impl<'a> ListTablesFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
            prefix: None,
            continuation_token: None,
            max_tables: None,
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

    /// namespace で絞り込む
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    /// namespace を `Option` で指定する
    pub fn set_namespace(mut self, namespace: Option<String>) -> Self {
        self.namespace = namespace;
        self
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

    /// 1 ページの最大件数を指定する (1 以上 1000 以下)
    pub fn max_tables(mut self, max_tables: i32) -> Self {
        self.max_tables = Some(max_tables);
        self
    }

    /// 最大件数を `Option` で指定する
    pub fn set_max_tables(mut self, max_tables: Option<i32>) -> Self {
        self.max_tables = max_tables;
        self
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
        let mut query = Vec::new();
        if let Some(namespace) = &self.namespace {
            validate_namespace_name(namespace)?;
            query.push(("namespace".to_string(), namespace.clone()));
        }
        if let Some(prefix) = &self.prefix {
            validate_bounded(prefix, 1, 255, "prefix")?;
            query.push(("prefix".to_string(), prefix.clone()));
        }
        if let Some(token) = &self.continuation_token {
            validate_bounded(token, 1, 2048, "continuation_token")?;
            query.push(("continuationToken".to_string(), token.clone()));
        }
        if let Some(max_tables) = self.max_tables {
            validate_page_size(max_tables, "max_tables")?;
            query.push(("maxTables".to_string(), max_tables.to_string()));
        }
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &["tables".to_string(), arn.to_string()],
            &query,
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<ListTablesOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(ListTablesOutput {
            tables: json::req_array(value, "tables", parse_table_summary)?,
            continuation_token: json::opt_string(value, "continuationToken")?,
        })
    }
}

/// DeleteTable の Fluent Builder
pub struct DeleteTableFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
    version_token: Option<String>,
}

impl<'a> DeleteTableFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
            name: None,
            version_token: None,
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

    /// 削除対象の version token を指定する
    pub fn version_token(mut self, token: impl Into<String>) -> Self {
        self.version_token = Some(token.into());
        self
    }

    /// version token を `Option` で指定する
    pub fn set_version_token(mut self, token: Option<String>) -> Self {
        self.version_token = token;
        self
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let (arn, namespace, name) = table_path(
            self.table_bucket_arn.as_deref(),
            self.namespace.as_deref(),
            self.name.as_deref(),
        )?;
        let mut query = Vec::new();
        if let Some(token) = &self.version_token {
            validate_bounded(token, 1, 2048, "version_token")?;
            query.push(("versionToken".to_string(), token.clone()));
        }
        build_signed_request(
            &self.client.config_ref(),
            "DELETE",
            &[
                "tables".to_string(),
                arn.to_string(),
                namespace.to_string(),
                name.to_string(),
            ],
            &query,
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<DeleteTableOutput, Error> {
        json::success_empty(response)?;
        Ok(DeleteTableOutput {})
    }
}

/// RenameTable の Fluent Builder
pub struct RenameTableFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
    new_name: Option<String>,
    new_namespace_name: Option<String>,
    version_token: Option<String>,
}

impl<'a> RenameTableFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
            name: None,
            new_name: None,
            new_namespace_name: None,
            version_token: None,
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

    /// 現在の namespace 名を指定する
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    /// 現在の namespace 名を `Option` で指定する
    pub fn set_namespace(mut self, namespace: Option<String>) -> Self {
        self.namespace = namespace;
        self
    }

    /// 現在のテーブル名を指定する
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// 現在のテーブル名を `Option` で指定する
    pub fn set_name(mut self, name: Option<String>) -> Self {
        self.name = name;
        self
    }

    /// 新しいテーブル名を指定する
    pub fn new_name(mut self, name: impl Into<String>) -> Self {
        self.new_name = Some(name.into());
        self
    }

    /// 新しいテーブル名を `Option` で指定する
    pub fn set_new_name(mut self, name: Option<String>) -> Self {
        self.new_name = name;
        self
    }

    /// 移動先の namespace 名を指定する
    pub fn new_namespace_name(mut self, namespace: impl Into<String>) -> Self {
        self.new_namespace_name = Some(namespace.into());
        self
    }

    /// 移動先の namespace 名を `Option` で指定する
    pub fn set_new_namespace_name(mut self, namespace: Option<String>) -> Self {
        self.new_namespace_name = namespace;
        self
    }

    /// version token を指定する
    pub fn version_token(mut self, token: impl Into<String>) -> Self {
        self.version_token = Some(token.into());
        self
    }

    /// version token を `Option` で指定する
    pub fn set_version_token(mut self, token: Option<String>) -> Self {
        self.version_token = token;
        self
    }

    /// 署名済みリクエストを作る
    ///
    /// `new_name` と `new_namespace_name` の少なくとも一方が必要である。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let (arn, namespace, name) = table_path(
            self.table_bucket_arn.as_deref(),
            self.namespace.as_deref(),
            self.name.as_deref(),
        )?;
        if self.new_name.is_none() && self.new_namespace_name.is_none() {
            return Err(Error::InvalidInput(
                "new_name or new_namespace_name is required".to_string(),
            ));
        }
        if let Some(new_name) = &self.new_name {
            validate_table_name(new_name)?;
        }
        if let Some(new_namespace) = &self.new_namespace_name {
            validate_namespace_name(new_namespace)?;
        }
        if let Some(token) = &self.version_token {
            validate_bounded(token, 1, 2048, "version_token")?;
        }
        let new_name = self.new_name.as_deref();
        let new_namespace = self.new_namespace_name.as_deref();
        let version_token = self.version_token.as_deref();
        let body = nojson::object(|formatter| {
            if let Some(new_name) = new_name {
                formatter.member("newName", new_name)?;
            }
            if let Some(new_namespace) = new_namespace {
                formatter.member("newNamespaceName", new_namespace)?;
            }
            if let Some(version_token) = version_token {
                formatter.member("versionToken", version_token)?;
            }
            Ok(())
        })
        .to_string()
        .into_bytes();
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &[
                "tables".to_string(),
                arn.to_string(),
                namespace.to_string(),
                name.to_string(),
                "rename".to_string(),
            ],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<RenameTableOutput, Error> {
        json::success_empty(response)?;
        Ok(RenameTableOutput {})
    }
}

/// GetTableMetadataLocation の Fluent Builder
pub struct GetTableMetadataLocationFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
}

impl<'a> GetTableMetadataLocationFluentBuilder<'a> {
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
                "metadata-location".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableMetadataLocationOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTableMetadataLocationOutput {
            version_token: json::req_string(value, "versionToken")?,
            metadata_location: json::opt_string(value, "metadataLocation")?,
            warehouse_location: json::req_string(value, "warehouseLocation")?,
        })
    }
}

/// UpdateTableMetadataLocation の Fluent Builder
pub struct UpdateTableMetadataLocationFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
    metadata_location: Option<String>,
    version_token: Option<String>,
}

impl<'a> UpdateTableMetadataLocationFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
            name: None,
            metadata_location: None,
            version_token: None,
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

    /// 新しいメタデータファイルの位置を指定する
    pub fn metadata_location(mut self, location: impl Into<String>) -> Self {
        self.metadata_location = Some(location.into());
        self
    }

    /// メタデータファイルの位置を `Option` で指定する
    pub fn set_metadata_location(mut self, location: Option<String>) -> Self {
        self.metadata_location = location;
        self
    }

    /// 更新前の version token を指定する
    pub fn version_token(mut self, token: impl Into<String>) -> Self {
        self.version_token = Some(token.into());
        self
    }

    /// version token を `Option` で指定する
    pub fn set_version_token(mut self, token: Option<String>) -> Self {
        self.version_token = token;
        self
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let (arn, namespace, name) = table_path(
            self.table_bucket_arn.as_deref(),
            self.namespace.as_deref(),
            self.name.as_deref(),
        )?;
        let metadata_location = required(self.metadata_location.as_deref(), "metadata_location")?;
        let version_token = required(self.version_token.as_deref(), "version_token")?;
        validate_bounded(metadata_location, 1, 2048, "metadata_location")?;
        validate_bounded(version_token, 1, 2048, "version_token")?;
        let body = nojson::object(|formatter| {
            formatter.member("metadataLocation", metadata_location)?;
            formatter.member("versionToken", version_token)
        })
        .to_string()
        .into_bytes();
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &[
                "tables".to_string(),
                arn.to_string(),
                namespace.to_string(),
                name.to_string(),
                "metadata-location".to_string(),
            ],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<UpdateTableMetadataLocationOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(UpdateTableMetadataLocationOutput {
            name: json::req_string(value, "name")?,
            table_arn: json::req_string(value, "tableARN")?,
            namespace: json::req_string_array(value, "namespace")?,
            version_token: json::req_string(value, "versionToken")?,
            metadata_location: json::req_string(value, "metadataLocation")?,
        })
    }
}

pub(crate) fn table_path<'a>(
    table_bucket_arn: Option<&'a str>,
    namespace: Option<&'a str>,
    name: Option<&'a str>,
) -> Result<(&'a str, &'a str, &'a str), Error> {
    let arn = required(table_bucket_arn, "table_bucket_arn")?;
    let namespace = required(namespace, "namespace")?;
    let name = required(name, "name")?;
    validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
    validate_namespace_name(namespace)?;
    validate_table_name(name)?;
    Ok((arn, namespace, name))
}

/// CreateTable の Iceberg metadata を検証する
///
/// `TableMetadata::Unknown` はリクエストに使えないため `Error::InvalidInput` を返す。
/// `SchemaV2FieldValue::Json` は JSON として解釈できることを確認する。
/// 複合型の内部構造は Iceberg の仕様に従う必要があるが、ここでは検証しない。
fn validate_table_metadata(metadata: &TableMetadata) -> Result<(), Error> {
    let TableMetadata::Iceberg(iceberg) = metadata else {
        return Err(Error::InvalidInput("metadata must be iceberg".to_string()));
    };
    if let Some(schema_v2) = &iceberg.schema_v2 {
        for field in &schema_v2.fields {
            if let SchemaV2FieldValue::Json(text) = &field.r#type {
                nojson::RawJson::parse(text).map_err(|error| {
                    Error::InvalidInput(format!("schema_v2 field type must be valid JSON: {error}"))
                })?;
            }
        }
    }
    Ok(())
}

fn parse_table_summary(value: nojson::RawJsonValue<'_, '_>) -> Result<TableSummary, Error> {
    Ok(TableSummary {
        namespace: json::req_string_array(value, "namespace")?,
        name: json::req_string(value, "name")?,
        r#type: json::req_enum(value, "type", TableType::from_api_str)?,
        table_arn: json::req_string(value, "tableARN")?,
        created_at: json::req_timestamp(value, "createdAt")?,
        modified_at: json::req_timestamp(value, "modifiedAt")?,
        managed_by_service: json::opt_string(value, "managedByService")?,
        namespace_id: json::opt_string(value, "namespaceId")?,
        table_bucket_id: json::opt_string(value, "tableBucketId")?,
    })
}

fn parse_table(value: nojson::RawJsonValue<'_, '_>) -> Result<GetTableOutput, Error> {
    let managed = match json::opt_value(value, "managedTableInformation")? {
        None => None,
        Some(info) => {
            let replication = match json::opt_value(info, "replicationInformation")? {
                None => None,
                Some(replication) => Some(ReplicationInformation {
                    source_table_arn: json::req_string(replication, "sourceTableARN")?,
                }),
            };
            Some(ManagedTableInformation {
                replication_information: replication,
            })
        }
    };
    Ok(GetTableOutput {
        name: json::req_string(value, "name")?,
        r#type: json::req_enum(value, "type", TableType::from_api_str)?,
        table_arn: json::req_string(value, "tableARN")?,
        namespace: json::req_string_array(value, "namespace")?,
        namespace_id: json::opt_string(value, "namespaceId")?,
        version_token: json::req_string(value, "versionToken")?,
        metadata_location: json::opt_string(value, "metadataLocation")?,
        warehouse_location: json::req_string(value, "warehouseLocation")?,
        created_at: json::req_timestamp(value, "createdAt")?,
        created_by: json::req_string(value, "createdBy")?,
        managed_by_service: json::opt_string(value, "managedByService")?,
        modified_at: json::req_timestamp(value, "modifiedAt")?,
        modified_by: json::req_string(value, "modifiedBy")?,
        owner_account_id: json::req_string(value, "ownerAccountId")?,
        format: json::req_enum(value, "format", OpenTableFormat::from_api_str)?,
        table_bucket_id: json::opt_string(value, "tableBucketId")?,
        managed_table_information: managed,
    })
}
