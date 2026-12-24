//! リソースのタグの一覧、付与、削除
//!
//! 仕様: `api/API_s3Buckets_ListTagsForResource.md`、`TagResource.md`、
//! `UntagResource.md`。対象はテーブルバケット、テーブル、S3 Storage Lens for Tables の
//! 設定である。リソースは ARN で指定する。
//! `TagResource` のタグは最大 50 個、キーは 1 文字以上 128 文字以下、
//! 値は 0 文字以上 256 文字以下である。

use std::collections::HashMap;
use std::time::SystemTime;

use crate::client::Client;
use crate::error::Error;
use crate::json;
use crate::signing::build_signed_request;
use crate::types::{ListTagsForResourceOutput, TagResourceOutput, UntagResourceOutput};
use crate::{S3TablesRequest, S3TablesResponse};

use super::{required, sorted_tags, validate_bounded, validate_tags};

/// タグキーの最大長
const MAX_TAG_KEY_LENGTH: usize = 128;

/// リソースの ARN を検証する
///
/// 仕様の Pattern は `arn:aws[-a-z0-9]*:[a-z0-9]+:[-a-z0-9]*:[0-9]{12}:(bucket|storage-lens)/.+`。
/// 既存の操作と同じく、ここでは長さだけを見る。
fn validate_resource_arn(arn: &str) -> Result<(), Error> {
    validate_bounded(arn, 1, 2048, "resource_arn")
}

/// タグのキー一覧を検証する
///
/// 1 個以上必要で、各キーは 1 文字以上 128 文字以下である。
fn validate_tag_keys(tag_keys: &[String]) -> Result<(), Error> {
    if tag_keys.is_empty() {
        return Err(Error::InvalidInput(
            "tag_keys must contain at least one key".to_string(),
        ));
    }
    for key in tag_keys {
        validate_bounded(key, 1, MAX_TAG_KEY_LENGTH, "tag key")?;
    }
    Ok(())
}

/// ListTagsForResource の Fluent Builder
pub struct ListTagsForResourceFluentBuilder<'a> {
    client: &'a Client,
    resource_arn: Option<String>,
}

impl<'a> ListTagsForResourceFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            resource_arn: None,
        }
    }

    /// リソースの ARN を指定する
    pub fn resource_arn(mut self, arn: impl Into<String>) -> Self {
        self.resource_arn = Some(arn.into());
        self
    }

    /// リソースの ARN を `Option` で指定する
    pub fn set_resource_arn(mut self, arn: Option<String>) -> Self {
        self.resource_arn = arn;
        self
    }

    /// 設定済みのリソースの ARN を返す
    pub fn get_resource_arn(&self) -> &Option<String> {
        &self.resource_arn
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.resource_arn.as_deref(), "resource_arn")?;
        validate_resource_arn(arn)?;
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &["tag".to_string(), arn.to_string()],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// `tags` が無い、または JSON null のときは `None` にする。
    pub fn parse_response(response: &S3TablesResponse) -> Result<ListTagsForResourceOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(ListTagsForResourceOutput {
            tags: json::opt_string_map(value, "tags")?,
        })
    }
}

/// TagResource の Fluent Builder
pub struct TagResourceFluentBuilder<'a> {
    client: &'a Client,
    resource_arn: Option<String>,
    tags: Option<HashMap<String, String>>,
}

impl<'a> TagResourceFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            resource_arn: None,
            tags: None,
        }
    }

    /// リソースの ARN を指定する
    pub fn resource_arn(mut self, arn: impl Into<String>) -> Self {
        self.resource_arn = Some(arn.into());
        self
    }

    /// リソースの ARN を `Option` で指定する
    pub fn set_resource_arn(mut self, arn: Option<String>) -> Self {
        self.resource_arn = arn;
        self
    }

    /// 設定済みのリソースの ARN を返す
    pub fn get_resource_arn(&self) -> &Option<String> {
        &self.resource_arn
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
    /// タグは必須である。タグのキーと値、および個数の上限は `validate_tags` で検証する。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.resource_arn.as_deref(), "resource_arn")?;
        validate_resource_arn(arn)?;
        let tags = self
            .tags
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("tags is required".to_string()))?;
        validate_tags(tags)?;
        // 同じタグ集合なら JSON と署名が同じになるように、キーを昇順に並べる
        let pairs = sorted_tags(tags);
        let body = nojson::object(|formatter| {
            formatter.member(
                "tags",
                nojson::object(|formatter| {
                    for (key, value) in &pairs {
                        formatter.member(key, value)?;
                    }
                    Ok(())
                }),
            )
        })
        .to_string()
        .into_bytes();
        build_signed_request(
            &self.client.config_ref(),
            "POST",
            &["tag".to_string(), arn.to_string()],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 200 でボディが空である。
    pub fn parse_response(response: &S3TablesResponse) -> Result<TagResourceOutput, Error> {
        json::success_empty(response)?;
        Ok(TagResourceOutput {})
    }
}

/// UntagResource の Fluent Builder
pub struct UntagResourceFluentBuilder<'a> {
    client: &'a Client,
    resource_arn: Option<String>,
    tag_keys: Option<Vec<String>>,
}

impl<'a> UntagResourceFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            resource_arn: None,
            tag_keys: None,
        }
    }

    /// リソースの ARN を指定する
    pub fn resource_arn(mut self, arn: impl Into<String>) -> Self {
        self.resource_arn = Some(arn.into());
        self
    }

    /// リソースの ARN を `Option` で指定する
    pub fn set_resource_arn(mut self, arn: Option<String>) -> Self {
        self.resource_arn = arn;
        self
    }

    /// 設定済みのリソースの ARN を返す
    pub fn get_resource_arn(&self) -> &Option<String> {
        &self.resource_arn
    }

    /// 削除するタグキーを 1 個追加する
    ///
    /// 置き換えるときは `set_tag_keys` を使う。
    pub fn tag_keys(mut self, key: impl Into<String>) -> Self {
        self.tag_keys.get_or_insert_with(Vec::new).push(key.into());
        self
    }

    /// 削除するタグキーの配列を `Option` で指定する
    pub fn set_tag_keys(mut self, keys: Option<Vec<String>>) -> Self {
        self.tag_keys = keys;
        self
    }

    /// 設定済みのタグキーの配列を返す
    pub fn get_tag_keys(&self) -> &Option<Vec<String>> {
        &self.tag_keys
    }

    /// 署名済みリクエストを作る
    ///
    /// タグキーは 1 個以上必要である。クエリは `tagKeys` をキーの数だけ繰り返す。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.resource_arn.as_deref(), "resource_arn")?;
        validate_resource_arn(arn)?;
        let tag_keys = self
            .tag_keys
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("tag_keys is required".to_string()))?;
        validate_tag_keys(tag_keys)?;
        let query: Vec<(String, String)> = tag_keys
            .iter()
            .map(|key| ("tagKeys".to_string(), key.clone()))
            .collect();
        build_signed_request(
            &self.client.config_ref(),
            "DELETE",
            &["tag".to_string(), arn.to_string()],
            &query,
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 204 でボディが空である。
    pub fn parse_response(response: &S3TablesResponse) -> Result<UntagResourceOutput, Error> {
        json::success_empty(response)?;
        Ok(UntagResourceOutput {})
    }
}
