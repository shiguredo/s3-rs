//! テーブルバケットポリシーとテーブルポリシーの取得、設定、削除
//!
//! 仕様: `api/API_s3Buckets_GetTableBucketPolicy.md` などの
//! S3 Tables のポリシー系 API である。ポリシー本体は JSON を表す文字列として
//! 受け渡しする。クライアントはポリシー JSON の内容を解釈しない。

use std::time::SystemTime;

use crate::client::Client;
use crate::error::Error;
use crate::json;
use crate::signing::build_signed_request;
use crate::types::{
    DeleteTableBucketPolicyOutput, DeleteTablePolicyOutput, GetTableBucketPolicyOutput,
    GetTablePolicyOutput, PutTableBucketPolicyOutput, PutTablePolicyOutput,
};
use crate::{S3TablesRequest, S3TablesResponse};

use super::required;
use super::table::table_path;
use super::validate_bounded;

/// ポリシー文字列の最大長
///
/// 仕様: `resourcePolicy` の Length Constraints: Minimum length of 1.
/// Maximum length of 20480。
const MAX_RESOURCE_POLICY_LENGTH: usize = 20480;

/// ポリシー文字列を検証する
///
/// 空文字列と 20480 文字を超える文字列は `Error::InvalidInput` にする。
/// JSON としての妥当性はサービス側が判定するためここでは見ない。
fn validate_resource_policy(value: &str) -> Result<(), Error> {
    validate_bounded(value, 1, MAX_RESOURCE_POLICY_LENGTH, "resource_policy")
}

/// テーブルバケットの ARN を検証する
///
/// 仕様の Pattern は `(arn:aws[-a-z0-9]*:[a-z0-9]+:[-a-z0-9]*:[0-9]{12}:bucket/[a-z0-9_-]{3,63})`。
/// 既存の操作と同じく、ここでは長さだけを見る。
fn validate_table_bucket_arn(arn: &str) -> Result<(), Error> {
    validate_bounded(arn, 1, 2048, "table_bucket_arn")
}

/// ポリシーのリクエストボディを作る
///
/// `PutTableBucketPolicy` と `PutTablePolicy` は `resourcePolicy` 1 フィールドだけを送る。
fn resource_policy_body(resource_policy: &str) -> Vec<u8> {
    nojson::object(|formatter| formatter.member("resourcePolicy", resource_policy))
        .to_string()
        .into_bytes()
}

/// GetTableBucketPolicy の Fluent Builder
pub struct GetTableBucketPolicyFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
}

impl<'a> GetTableBucketPolicyFluentBuilder<'a> {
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
            &["buckets".to_string(), arn.to_string(), "policy".to_string()],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableBucketPolicyOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTableBucketPolicyOutput {
            resource_policy: json::req_string(value, "resourcePolicy")?,
        })
    }
}

/// PutTableBucketPolicy の Fluent Builder
pub struct PutTableBucketPolicyFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    resource_policy: Option<String>,
}

impl<'a> PutTableBucketPolicyFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            resource_policy: None,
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

    /// ポリシー本体の JSON 文字列を指定する
    pub fn resource_policy(mut self, policy: impl Into<String>) -> Self {
        self.resource_policy = Some(policy.into());
        self
    }

    /// ポリシー本体を `Option` で指定する
    pub fn set_resource_policy(mut self, policy: Option<String>) -> Self {
        self.resource_policy = policy;
        self
    }

    /// 設定済みのポリシー本体を返す
    pub fn get_resource_policy(&self) -> &Option<String> {
        &self.resource_policy
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_table_bucket_arn(arn)?;
        let resource_policy = required(self.resource_policy.as_deref(), "resource_policy")?;
        validate_resource_policy(resource_policy)?;
        let body = resource_policy_body(resource_policy);
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &["buckets".to_string(), arn.to_string(), "policy".to_string()],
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
    ) -> Result<PutTableBucketPolicyOutput, Error> {
        json::success_empty(response)?;
        Ok(PutTableBucketPolicyOutput {})
    }
}

/// DeleteTableBucketPolicy の Fluent Builder
pub struct DeleteTableBucketPolicyFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
}

impl<'a> DeleteTableBucketPolicyFluentBuilder<'a> {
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
            &["buckets".to_string(), arn.to_string(), "policy".to_string()],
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
    ) -> Result<DeleteTableBucketPolicyOutput, Error> {
        json::success_empty(response)?;
        Ok(DeleteTableBucketPolicyOutput {})
    }
}

/// GetTablePolicy の Fluent Builder
pub struct GetTablePolicyFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
}

impl<'a> GetTablePolicyFluentBuilder<'a> {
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
                "policy".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<GetTablePolicyOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTablePolicyOutput {
            resource_policy: json::req_string(value, "resourcePolicy")?,
        })
    }
}

/// PutTablePolicy の Fluent Builder
pub struct PutTablePolicyFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
    resource_policy: Option<String>,
}

impl<'a> PutTablePolicyFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
            name: None,
            resource_policy: None,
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

    /// ポリシー本体の JSON 文字列を指定する
    pub fn resource_policy(mut self, policy: impl Into<String>) -> Self {
        self.resource_policy = Some(policy.into());
        self
    }

    /// ポリシー本体を `Option` で指定する
    pub fn set_resource_policy(mut self, policy: Option<String>) -> Self {
        self.resource_policy = policy;
        self
    }

    /// 設定済みのポリシー本体を返す
    pub fn get_resource_policy(&self) -> &Option<String> {
        &self.resource_policy
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let (arn, namespace, name) = table_path(
            self.table_bucket_arn.as_deref(),
            self.namespace.as_deref(),
            self.name.as_deref(),
        )?;
        let resource_policy = required(self.resource_policy.as_deref(), "resource_policy")?;
        validate_resource_policy(resource_policy)?;
        let body = resource_policy_body(resource_policy);
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &[
                "tables".to_string(),
                arn.to_string(),
                namespace.to_string(),
                name.to_string(),
                "policy".to_string(),
            ],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 200 でボディが空である。
    pub fn parse_response(response: &S3TablesResponse) -> Result<PutTablePolicyOutput, Error> {
        json::success_empty(response)?;
        Ok(PutTablePolicyOutput {})
    }
}

/// DeleteTablePolicy の Fluent Builder
pub struct DeleteTablePolicyFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
}

impl<'a> DeleteTablePolicyFluentBuilder<'a> {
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
            "DELETE",
            &[
                "tables".to_string(),
                arn.to_string(),
                namespace.to_string(),
                name.to_string(),
                "policy".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 204 でボディが空である。
    pub fn parse_response(response: &S3TablesResponse) -> Result<DeleteTablePolicyOutput, Error> {
        json::success_empty(response)?;
        Ok(DeleteTablePolicyOutput {})
    }
}
