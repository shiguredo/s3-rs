//! テーブルバケットとテーブルのレプリケーション設定の API
//!
//! 仕様: `api/API_s3Buckets_GetTableBucketReplication.md`、
//! `PutTableBucketReplication.md`、`DeleteTableBucketReplication.md`、
//! `GetTableReplication.md`、`PutTableReplication.md`、`DeleteTableReplication.md`、
//! `GetTableReplicationStatus.md`。
//!
//! テーブルバケットの操作は `tableBucketARN` を、テーブルの操作は `tableArn` を
//! クエリで指定する。`versionToken` は指定されたときだけクエリに載せる。
//! `TableReplication` の `Delete` だけは仕様上 `versionToken` が必須である。

use std::time::SystemTime;

use crate::client::Client;
use crate::error::Error;
use crate::json;
use crate::signing::build_signed_request;
use crate::types::{
    DeleteTableBucketReplicationOutput, DeleteTableReplicationOutput,
    GetTableBucketReplicationOutput, GetTableReplicationOutput, GetTableReplicationStatusOutput,
    LastSuccessfulReplicatedUpdate, PutTableBucketReplicationOutput, PutTableReplicationOutput,
    ReplicationDestination, ReplicationDestinationStatusModel, ReplicationStatus,
    TableBucketReplicationConfiguration, TableBucketReplicationRule, TableReplicationConfiguration,
    TableReplicationRule,
};
use crate::{S3TablesRequest, S3TablesResponse};

use super::required;
use super::validate_bounded;

/// テーブルバケットの ARN を検証する
///
/// 仕様の Pattern は `(arn:aws[-a-z0-9]*:[a-z0-9]+:[-a-z0-9]*:[0-9]{12}:bucket/[a-z0-9_-]{3,63})`。
fn validate_table_bucket_arn(arn: &str) -> Result<(), Error> {
    validate_bounded(arn, 1, 2048, "table_bucket_arn")
}

/// テーブルの ARN を検証する
///
/// 仕様の Pattern は `(arn:...:bucket/.../table/[a-zA-Z0-9-_]{1,255})`。
fn validate_table_arn(arn: &str) -> Result<(), Error> {
    validate_bounded(arn, 1, 2048, "table_arn")
}

/// version token を検証する
///
/// 指定されたときだけ長さ 1 以上 2048 以下を確認する。
fn validate_version_token(token: Option<&str>) -> Result<(), Error> {
    if let Some(token) = token {
        validate_bounded(token, 1, 2048, "version_token")?;
    }
    Ok(())
}

/// レプリケーション先の配列を検証する
///
/// 仕様の `Array Members: Minimum 1, Maximum 5`。
fn validate_destinations(destinations: &[ReplicationDestination]) -> Result<(), Error> {
    if !(1..=5).contains(&destinations.len()) {
        return Err(Error::InvalidInput(
            "destinations must contain 1 to 5 items".to_string(),
        ));
    }
    for destination in destinations {
        validate_bounded(
            &destination.destination_table_bucket_arn,
            1,
            2048,
            "destination_table_bucket_arn",
        )?;
    }
    Ok(())
}

/// テーブルバケットのレプリケーション設定を検証する
///
/// `role` は 20 文字以上 2048 文字以下、`rules` は要素数 1 個、各ルールの
/// `destinations` は 1 個以上 5 個以下である。
fn validate_bucket_replication(
    configuration: &TableBucketReplicationConfiguration,
) -> Result<(), Error> {
    validate_bounded(&configuration.role, 20, 2048, "role")?;
    if configuration.rules.len() != 1 {
        return Err(Error::InvalidInput(
            "rules must contain exactly one item".to_string(),
        ));
    }
    validate_destinations(&configuration.rules[0].destinations)
}

/// テーブルのレプリケーション設定を検証する
///
/// 内容の制約はテーブルバケット側と同じである。
fn validate_table_replication(configuration: &TableReplicationConfiguration) -> Result<(), Error> {
    validate_bounded(&configuration.role, 20, 2048, "role")?;
    if configuration.rules.len() != 1 {
        return Err(Error::InvalidInput(
            "rules must contain exactly one item".to_string(),
        ));
    }
    validate_destinations(&configuration.rules[0].destinations)
}

/// レプリケーション先をパースする
fn parse_destination(value: nojson::RawJsonValue<'_, '_>) -> Result<ReplicationDestination, Error> {
    Ok(ReplicationDestination {
        destination_table_bucket_arn: json::req_string(value, "destinationTableBucketARN")?,
    })
}

/// テーブルバケットのレプリケーションルールをパースする
fn parse_bucket_replication_rule(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableBucketReplicationRule, Error> {
    Ok(TableBucketReplicationRule {
        destinations: json::req_array(value, "destinations", parse_destination)?,
    })
}

/// テーブルのレプリケーションルールをパースする
fn parse_table_replication_rule(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableReplicationRule, Error> {
    Ok(TableReplicationRule {
        destinations: json::req_array(value, "destinations", parse_destination)?,
    })
}

/// テーブルバケットのレプリケーション設定をパースする
fn parse_bucket_replication(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableBucketReplicationConfiguration, Error> {
    Ok(TableBucketReplicationConfiguration {
        role: json::req_string(value, "role")?,
        rules: json::req_array(value, "rules", parse_bucket_replication_rule)?,
    })
}

/// テーブルのレプリケーション設定をパースする
fn parse_table_replication(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableReplicationConfiguration, Error> {
    Ok(TableReplicationConfiguration {
        role: json::req_string(value, "role")?,
        rules: json::req_array(value, "rules", parse_table_replication_rule)?,
    })
}

/// レプリケーション先の状態をパースする
fn parse_destination_status(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<ReplicationDestinationStatusModel, Error> {
    Ok(ReplicationDestinationStatusModel {
        replication_status: json::req_enum(
            value,
            "replicationStatus",
            ReplicationStatus::from_api_str,
        )?,
        destination_table_bucket_arn: json::req_string(value, "destinationTableBucketArn")?,
        destination_table_arn: json::opt_string(value, "destinationTableArn")?,
        last_successful_replicated_update: match json::opt_value(
            value,
            "lastSuccessfulReplicatedUpdate",
        )? {
            Some(update) => Some(LastSuccessfulReplicatedUpdate {
                metadata_location: json::req_string(update, "metadataLocation")?,
                timestamp: json::req_timestamp(update, "timestamp")?,
            }),
            None => None,
        },
        failure_message: json::opt_string(value, "failureMessage")?,
    })
}

/// GetTableBucketReplication の Fluent Builder
pub struct GetTableBucketReplicationFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
}

impl<'a> GetTableBucketReplicationFluentBuilder<'a> {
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
            &["table-bucket-replication".to_string()],
            &[("tableBucketARN".to_string(), arn.to_string())],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableBucketReplicationOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTableBucketReplicationOutput {
            version_token: json::req_string(value, "versionToken")?,
            configuration: match json::opt_value(value, "configuration")? {
                Some(configuration) => Some(parse_bucket_replication(configuration)?),
                None => None,
            },
        })
    }
}

/// PutTableBucketReplication の Fluent Builder
pub struct PutTableBucketReplicationFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    version_token: Option<String>,
    configuration: Option<TableBucketReplicationConfiguration>,
}

impl<'a> PutTableBucketReplicationFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            version_token: None,
            configuration: None,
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

    /// 設定済みの version token を返す
    pub fn get_version_token(&self) -> &Option<String> {
        &self.version_token
    }

    /// 適用するレプリケーション設定を指定する
    pub fn configuration(mut self, configuration: TableBucketReplicationConfiguration) -> Self {
        self.configuration = Some(configuration);
        self
    }

    /// レプリケーション設定を `Option` で指定する
    pub fn set_configuration(
        mut self,
        configuration: Option<TableBucketReplicationConfiguration>,
    ) -> Self {
        self.configuration = configuration;
        self
    }

    /// 設定済みのレプリケーション設定を返す
    pub fn get_configuration(&self) -> &Option<TableBucketReplicationConfiguration> {
        &self.configuration
    }

    /// 署名済みリクエストを作る
    ///
    /// `configuration` は必須である。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_table_bucket_arn(arn)?;
        validate_version_token(self.version_token.as_deref())?;
        let configuration = self
            .configuration
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("configuration is required".to_string()))?;
        validate_bucket_replication(configuration)?;
        let body = nojson::object(|formatter| formatter.member("configuration", configuration))
            .to_string()
            .into_bytes();
        let mut query = vec![("tableBucketARN".to_string(), arn.to_string())];
        if let Some(token) = &self.version_token {
            query.push(("versionToken".to_string(), token.clone()));
        }
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &["table-bucket-replication".to_string()],
            &query,
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<PutTableBucketReplicationOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(PutTableBucketReplicationOutput {
            version_token: json::req_string(value, "versionToken")?,
            status: json::req_string(value, "status")?,
        })
    }
}

/// DeleteTableBucketReplication の Fluent Builder
pub struct DeleteTableBucketReplicationFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    version_token: Option<String>,
}

impl<'a> DeleteTableBucketReplicationFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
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

    /// 設定済みのテーブルバケットの ARN を返す
    pub fn get_table_bucket_arn(&self) -> &Option<String> {
        &self.table_bucket_arn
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

    /// 設定済みの version token を返す
    pub fn get_version_token(&self) -> &Option<String> {
        &self.version_token
    }

    /// 署名済みリクエストを作る
    ///
    /// 仕様では `versionToken` に Required の記載がないため、指定されたときだけ送る。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_table_bucket_arn(arn)?;
        validate_version_token(self.version_token.as_deref())?;
        let mut query = vec![("tableBucketARN".to_string(), arn.to_string())];
        if let Some(token) = &self.version_token {
            query.push(("versionToken".to_string(), token.clone()));
        }
        build_signed_request(
            &self.client.config_ref(),
            "DELETE",
            &["table-bucket-replication".to_string()],
            &query,
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 204 でボディが空である。
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<DeleteTableBucketReplicationOutput, Error> {
        json::success_empty(response)?;
        Ok(DeleteTableBucketReplicationOutput {})
    }
}

/// GetTableReplication の Fluent Builder
pub struct GetTableReplicationFluentBuilder<'a> {
    client: &'a Client,
    table_arn: Option<String>,
}

impl<'a> GetTableReplicationFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_arn: None,
        }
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

    /// 設定済みのテーブルの ARN を返す
    pub fn get_table_arn(&self) -> &Option<String> {
        &self.table_arn
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_arn.as_deref(), "table_arn")?;
        validate_table_arn(arn)?;
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &["table-replication".to_string()],
            &[("tableArn".to_string(), arn.to_string())],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<GetTableReplicationOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTableReplicationOutput {
            version_token: json::req_string(value, "versionToken")?,
            configuration: match json::opt_value(value, "configuration")? {
                Some(configuration) => Some(parse_table_replication(configuration)?),
                None => None,
            },
        })
    }
}

/// PutTableReplication の Fluent Builder
pub struct PutTableReplicationFluentBuilder<'a> {
    client: &'a Client,
    table_arn: Option<String>,
    version_token: Option<String>,
    configuration: Option<TableReplicationConfiguration>,
}

impl<'a> PutTableReplicationFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_arn: None,
            version_token: None,
            configuration: None,
        }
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

    /// 設定済みのテーブルの ARN を返す
    pub fn get_table_arn(&self) -> &Option<String> {
        &self.table_arn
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

    /// 設定済みの version token を返す
    pub fn get_version_token(&self) -> &Option<String> {
        &self.version_token
    }

    /// 適用するレプリケーション設定を指定する
    pub fn configuration(mut self, configuration: TableReplicationConfiguration) -> Self {
        self.configuration = Some(configuration);
        self
    }

    /// レプリケーション設定を `Option` で指定する
    pub fn set_configuration(
        mut self,
        configuration: Option<TableReplicationConfiguration>,
    ) -> Self {
        self.configuration = configuration;
        self
    }

    /// 設定済みのレプリケーション設定を返す
    pub fn get_configuration(&self) -> &Option<TableReplicationConfiguration> {
        &self.configuration
    }

    /// 署名済みリクエストを作る
    ///
    /// `configuration` は必須である。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_arn.as_deref(), "table_arn")?;
        validate_table_arn(arn)?;
        validate_version_token(self.version_token.as_deref())?;
        let configuration = self
            .configuration
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("configuration is required".to_string()))?;
        validate_table_replication(configuration)?;
        let body = nojson::object(|formatter| formatter.member("configuration", configuration))
            .to_string()
            .into_bytes();
        let mut query = vec![("tableArn".to_string(), arn.to_string())];
        if let Some(token) = &self.version_token {
            query.push(("versionToken".to_string(), token.clone()));
        }
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &["table-replication".to_string()],
            &query,
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(response: &S3TablesResponse) -> Result<PutTableReplicationOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(PutTableReplicationOutput {
            version_token: json::req_string(value, "versionToken")?,
            status: json::req_string(value, "status")?,
        })
    }
}

/// DeleteTableReplication の Fluent Builder
pub struct DeleteTableReplicationFluentBuilder<'a> {
    client: &'a Client,
    table_arn: Option<String>,
    version_token: Option<String>,
}

impl<'a> DeleteTableReplicationFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_arn: None,
            version_token: None,
        }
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

    /// 設定済みのテーブルの ARN を返す
    pub fn get_table_arn(&self) -> &Option<String> {
        &self.table_arn
    }

    /// version token を指定する
    ///
    /// 仕様上必須である。
    pub fn version_token(mut self, token: impl Into<String>) -> Self {
        self.version_token = Some(token.into());
        self
    }

    /// version token を `Option` で指定する
    pub fn set_version_token(mut self, token: Option<String>) -> Self {
        self.version_token = token;
        self
    }

    /// 設定済みの version token を返す
    pub fn get_version_token(&self) -> &Option<String> {
        &self.version_token
    }

    /// 署名済みリクエストを作る
    ///
    /// 仕様で `versionToken` が Required: Yes のため、未指定は `Error::InvalidInput` にする。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_arn.as_deref(), "table_arn")?;
        validate_table_arn(arn)?;
        let token = required(self.version_token.as_deref(), "version_token")?;
        validate_version_token(Some(token))?;
        build_signed_request(
            &self.client.config_ref(),
            "DELETE",
            &["table-replication".to_string()],
            &[
                ("tableArn".to_string(), arn.to_string()),
                ("versionToken".to_string(), token.to_string()),
            ],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 204 でボディが空である。
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<DeleteTableReplicationOutput, Error> {
        json::success_empty(response)?;
        Ok(DeleteTableReplicationOutput {})
    }
}

/// GetTableReplicationStatus の Fluent Builder
pub struct GetTableReplicationStatusFluentBuilder<'a> {
    client: &'a Client,
    table_arn: Option<String>,
}

impl<'a> GetTableReplicationStatusFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_arn: None,
        }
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

    /// 設定済みのテーブルの ARN を返す
    pub fn get_table_arn(&self) -> &Option<String> {
        &self.table_arn
    }

    /// 署名済みリクエストを作る
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_arn.as_deref(), "table_arn")?;
        validate_table_arn(arn)?;
        build_signed_request(
            &self.client.config_ref(),
            "GET",
            &["replication-status".to_string()],
            &[("tableArn".to_string(), arn.to_string())],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableReplicationStatusOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTableReplicationStatusOutput {
            source_table_arn: json::req_string(value, "sourceTableArn")?,
            destinations: json::req_array(value, "destinations", parse_destination_status)?,
        })
    }
}
