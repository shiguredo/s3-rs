//! namespace の作成、取得、一覧、削除
//!
//! 仕様: `api/API_s3Buckets_CreateNamespace.md`、`GetNamespace.md`、
//! `ListNamespaces.md`、`DeleteNamespace.md`。
//! namespace は 1 階層だけである。作成時のボディは文字列配列で、要素数は 1。

use std::time::SystemTime;

use crate::client::Client;
use crate::error::Error;
use crate::json;
use crate::signing::build_signed_request;
use crate::types::{
    CreateNamespaceOutput, DeleteNamespaceOutput, GetNamespaceOutput, ListNamespacesOutput,
    NamespaceSummary,
};
use crate::{S3TablesRequest, S3TablesResponse};

use super::{
    required, validate_bounded, validate_namespace_list, validate_namespace_name,
    validate_page_size,
};

/// CreateNamespace の Fluent Builder
pub struct CreateNamespaceFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<Vec<String>>,
}

impl<'a> CreateNamespaceFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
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

    /// namespace 名を 1 つ追加する
    ///
    /// API は配列だが要素数は 1 に固定されている。2 回呼ぶと `build_request` が失敗する。
    /// 置き換えるときは `set_namespace` を使う。
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace
            .get_or_insert_with(Vec::new)
            .push(namespace.into());
        self
    }

    /// namespace 配列を置き換える
    pub fn set_namespace(mut self, namespace: Option<Vec<String>>) -> Self {
        self.namespace = namespace;
        self
    }

    /// 設定済みの namespace を返す
    pub fn get_namespace(&self) -> &Option<Vec<String>> {
        &self.namespace
    }

    /// 署名済みリクエストを作る
    ///
    /// namespace の要素数が 1 でないときは `Error::InvalidInput` を返す。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
        let namespace = self.namespace.clone().unwrap_or_default();
        validate_namespace_list(&namespace)?;
        let body = nojson::object(|formatter| formatter.member("namespace", &namespace))
            .to_string()
            .into_bytes();
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &["namespaces".to_string(), arn.to_string()],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<CreateNamespaceOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(CreateNamespaceOutput {
            table_bucket_arn: json::req_string(value, "tableBucketARN")?,
            namespace: json::req_string_array(value, "namespace")?,
        })
    }
}

/// GetNamespace の Fluent Builder
pub struct GetNamespaceFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
}

impl<'a> GetNamespaceFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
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

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        let namespace = required(self.namespace.as_deref(), "namespace")?;
        validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
        validate_namespace_name(namespace)?;
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &[
                "namespaces".to_string(),
                arn.to_string(),
                namespace.to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<GetNamespaceOutput, Error> {
        let json = json::success_object(response)?;
        let summary = parse_namespace(json.value())?;
        Ok(GetNamespaceOutput {
            created_at: summary.created_at,
            created_by: summary.created_by,
            namespace: summary.namespace,
            namespace_id: summary.namespace_id,
            owner_account_id: summary.owner_account_id,
            table_bucket_id: summary.table_bucket_id,
        })
    }
}

/// ListNamespaces の Fluent Builder
pub struct ListNamespacesFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    prefix: Option<String>,
    continuation_token: Option<String>,
    max_namespaces: Option<i32>,
}

impl<'a> ListNamespacesFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            prefix: None,
            continuation_token: None,
            max_namespaces: None,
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
    pub fn max_namespaces(mut self, max_namespaces: i32) -> Self {
        self.max_namespaces = Some(max_namespaces);
        self
    }

    /// 最大件数を `Option` で指定する
    pub fn set_max_namespaces(mut self, max_namespaces: Option<i32>) -> Self {
        self.max_namespaces = max_namespaces;
        self
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
        let mut query = Vec::new();
        if let Some(prefix) = &self.prefix {
            validate_bounded(prefix, 1, 255, "prefix")?;
            query.push(("prefix".to_string(), prefix.clone()));
        }
        if let Some(token) = &self.continuation_token {
            validate_bounded(token, 1, 2048, "continuation_token")?;
            query.push(("continuationToken".to_string(), token.clone()));
        }
        if let Some(max_namespaces) = self.max_namespaces {
            validate_page_size(max_namespaces, "max_namespaces")?;
            query.push(("maxNamespaces".to_string(), max_namespaces.to_string()));
        }
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &["namespaces".to_string(), arn.to_string()],
            &query,
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<ListNamespacesOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(ListNamespacesOutput {
            namespaces: json::req_array(value, "namespaces", parse_namespace)?,
            continuation_token: json::opt_string(value, "continuationToken")?,
        })
    }
}

/// DeleteNamespace の Fluent Builder
pub struct DeleteNamespaceFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
}

impl<'a> DeleteNamespaceFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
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

    /// 削除する namespace 名を指定する
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    /// namespace 名を `Option` で指定する
    pub fn set_namespace(mut self, namespace: Option<String>) -> Self {
        self.namespace = namespace;
        self
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        let namespace = required(self.namespace.as_deref(), "namespace")?;
        validate_bounded(arn, 1, 2048, "table_bucket_arn")?;
        validate_namespace_name(namespace)?;
        build_signed_request(
            &self.client.config_ref(),
            "DELETE",
            &[
                "namespaces".to_string(),
                arn.to_string(),
                namespace.to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<DeleteNamespaceOutput, Error> {
        json::success_empty(response)?;
        Ok(DeleteNamespaceOutput {})
    }
}

fn parse_namespace(value: nojson::RawJsonValue<'_, '_>) -> Result<NamespaceSummary, Error> {
    Ok(NamespaceSummary {
        namespace: json::req_string_array(value, "namespace")?,
        created_at: json::req_timestamp(value, "createdAt")?,
        created_by: json::req_string(value, "createdBy")?,
        owner_account_id: json::req_string(value, "ownerAccountId")?,
        namespace_id: json::opt_string(value, "namespaceId")?,
        table_bucket_id: json::opt_string(value, "tableBucketId")?,
    })
}
