//! メンテナンス設定とレコード有効期限設定の API
//!
//! 仕様: `api/API_s3Buckets_GetTableBucketMaintenanceConfiguration.md`、
//! `PutTableBucketMaintenanceConfiguration.md`、
//! `GetTableMaintenanceConfiguration.md`、`PutTableMaintenanceConfiguration.md`、
//! `GetTableMaintenanceJobStatus.md`、`GetTableRecordExpirationConfiguration.md`、
//! `PutTableRecordExpirationConfiguration.md`、
//! `GetTableRecordExpirationJobStatus.md`。
//!
//! メンテナンス設定は `value.settings` が union で、メンバーは 1 個だけである。
//! レコード有効期限設定は union ではない。

use std::time::SystemTime;

use crate::client::Client;
use crate::error::Error;
use crate::json;
use crate::signing::build_signed_request;
use crate::types::{
    GetTableBucketMaintenanceConfigurationOutput, GetTableMaintenanceConfigurationOutput,
    GetTableMaintenanceJobStatusOutput, GetTableRecordExpirationConfigurationOutput,
    GetTableRecordExpirationJobStatusOutput, IcebergCompactionSettings,
    IcebergSnapshotManagementSettings, IcebergUnreferencedFileRemovalSettings, JobStatus,
    MaintenanceStatus, PutTableBucketMaintenanceConfigurationOutput,
    PutTableMaintenanceConfigurationOutput, PutTableRecordExpirationConfigurationOutput,
    TableBucketMaintenanceConfigurationValue, TableBucketMaintenanceSettings,
    TableBucketMaintenanceType, TableMaintenanceConfigurationValue, TableMaintenanceJobStatusValue,
    TableMaintenanceJobType, TableMaintenanceSettings, TableMaintenanceType,
    TableRecordExpirationConfigurationValue, TableRecordExpirationJobMetrics,
    TableRecordExpirationJobStatus, TableRecordExpirationSettings, TableRecordExpirationStatus,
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

/// テーブルの ARN を検証する
fn validate_table_arn(arn: &str) -> Result<(), Error> {
    validate_bounded(arn, 1, 2048, "table_arn")
}

/// 1 以上の整数であることを検証する
///
/// 仕様の `Valid Range` は 1 以上 `i32` の最大値以下である。
fn validate_positive(value: Option<i32>, name: &str) -> Result<(), Error> {
    if value.is_some_and(|value| value < 1) {
        return Err(Error::InvalidInput(format!(
            "{name} must be between 1 and 2147483647"
        )));
    }
    Ok(())
}

/// テーブルバケットのメンテナンス設定の値を検証する
///
/// union の `Unknown` はリクエストに使えない。数値は 1 以上でなければならない。
fn validate_bucket_maintenance_value(
    value: &TableBucketMaintenanceConfigurationValue,
) -> Result<(), Error> {
    if let Some(settings) = &value.settings {
        match settings {
            TableBucketMaintenanceSettings::IcebergUnreferencedFileRemoval(settings) => {
                validate_positive(settings.unreferenced_days, "unreferenced_days")?;
                validate_positive(settings.non_current_days, "non_current_days")?;
            }
            TableBucketMaintenanceSettings::Unknown => {
                return Err(Error::InvalidInput(
                    "settings must be icebergUnreferencedFileRemoval".to_string(),
                ));
            }
        }
    }
    Ok(())
}

/// テーブルのメンテナンス設定の値を検証する
///
/// union の `Unknown` はリクエストに使えない。数値は 1 以上でなければならない。
fn validate_table_maintenance_value(
    value: &TableMaintenanceConfigurationValue,
) -> Result<(), Error> {
    if let Some(settings) = &value.settings {
        match settings {
            TableMaintenanceSettings::IcebergCompaction(settings) => {
                validate_positive(settings.target_file_size_mb, "target_file_size_mb")?;
            }
            TableMaintenanceSettings::IcebergSnapshotManagement(settings) => {
                validate_positive(settings.max_snapshot_age_hours, "max_snapshot_age_hours")?;
                validate_positive(settings.min_snapshots_to_keep, "min_snapshots_to_keep")?;
            }
            TableMaintenanceSettings::Unknown => {
                return Err(Error::InvalidInput(
                    "settings must be icebergCompaction or icebergSnapshotManagement".to_string(),
                ));
            }
        }
    }
    Ok(())
}

/// レコード有効期限設定の値を検証する
fn validate_record_expiration_value(
    value: &TableRecordExpirationConfigurationValue,
) -> Result<(), Error> {
    if let Some(settings) = &value.settings {
        validate_positive(settings.days, "days")?;
    }
    Ok(())
}

/// テーブルバケットのメンテナンス設定の 1 値をパースする
fn parse_bucket_maintenance_value(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableBucketMaintenanceConfigurationValue, Error> {
    Ok(TableBucketMaintenanceConfigurationValue {
        status: json::opt_enum(value, "status", MaintenanceStatus::from_api_str)?,
        settings: match json::opt_value(value, "settings")? {
            Some(settings) => Some(parse_bucket_maintenance_settings(settings)?),
            None => None,
        },
    })
}

/// テーブルバケットのメンテナンス設定の union をパースする
///
/// 未知のメンバーだけのときは `Unknown` にする。
fn parse_bucket_maintenance_settings(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableBucketMaintenanceSettings, Error> {
    let mut parsed = TableBucketMaintenanceSettings::Unknown;
    for (key, member) in json::object_members(value)? {
        if key == "icebergUnreferencedFileRemoval" {
            parsed = TableBucketMaintenanceSettings::IcebergUnreferencedFileRemoval(
                IcebergUnreferencedFileRemovalSettings {
                    unreferenced_days: json::opt_i32(member, "unreferencedDays")?,
                    non_current_days: json::opt_i32(member, "nonCurrentDays")?,
                },
            );
        }
    }
    Ok(parsed)
}

/// テーブルのメンテナンス設定の 1 値をパースする
fn parse_table_maintenance_value(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableMaintenanceConfigurationValue, Error> {
    Ok(TableMaintenanceConfigurationValue {
        status: json::opt_enum(value, "status", MaintenanceStatus::from_api_str)?,
        settings: match json::opt_value(value, "settings")? {
            Some(settings) => Some(parse_table_maintenance_settings(settings)?),
            None => None,
        },
    })
}

/// テーブルのメンテナンス設定の union をパースする
///
/// 未知のメンバーだけのときは `Unknown` にする。
fn parse_table_maintenance_settings(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableMaintenanceSettings, Error> {
    let mut parsed = TableMaintenanceSettings::Unknown;
    for (key, member) in json::object_members(value)? {
        match key.as_str() {
            "icebergCompaction" => {
                parsed = TableMaintenanceSettings::IcebergCompaction(IcebergCompactionSettings {
                    target_file_size_mb: json::opt_i32(member, "targetFileSizeMB")?,
                    strategy: json::opt_enum(
                        member,
                        "strategy",
                        crate::types::IcebergCompactionStrategy::from_api_str,
                    )?,
                });
            }
            "icebergSnapshotManagement" => {
                parsed = TableMaintenanceSettings::IcebergSnapshotManagement(
                    IcebergSnapshotManagementSettings {
                        min_snapshots_to_keep: json::opt_i32(member, "minSnapshotsToKeep")?,
                        max_snapshot_age_hours: json::opt_i32(member, "maxSnapshotAgeHours")?,
                    },
                );
            }
            _ => {}
        }
    }
    Ok(parsed)
}

/// メンテナンスジョブの状態の 1 値をパースする
fn parse_maintenance_job_status_value(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableMaintenanceJobStatusValue, Error> {
    Ok(TableMaintenanceJobStatusValue {
        status: json::req_enum(value, "status", JobStatus::from_api_str)?,
        last_run_timestamp: json::opt_timestamp(value, "lastRunTimestamp")?,
        failure_message: json::opt_string(value, "failureMessage")?,
    })
}

/// レコード有効期限設定の値をパースする
fn parse_record_expiration_value(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableRecordExpirationConfigurationValue, Error> {
    Ok(TableRecordExpirationConfigurationValue {
        status: json::opt_enum(value, "status", TableRecordExpirationStatus::from_api_str)?,
        settings: match json::opt_value(value, "settings")? {
            Some(settings) => Some(TableRecordExpirationSettings {
                days: json::opt_i32(settings, "days")?,
            }),
            None => None,
        },
    })
}

/// レコード有効期限ジョブのメトリクスをパースする
fn parse_record_expiration_metrics(
    value: nojson::RawJsonValue<'_, '_>,
) -> Result<TableRecordExpirationJobMetrics, Error> {
    Ok(TableRecordExpirationJobMetrics {
        deleted_data_files: json::opt_i64(value, "deletedDataFiles")?,
        deleted_records: json::opt_i64(value, "deletedRecords")?,
        removed_files_size: json::opt_i64(value, "removedFilesSize")?,
    })
}

/// GetTableBucketMaintenanceConfiguration の Fluent Builder
pub struct GetTableBucketMaintenanceConfigurationFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
}

impl<'a> GetTableBucketMaintenanceConfigurationFluentBuilder<'a> {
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
                "maintenance".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableBucketMaintenanceConfigurationOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTableBucketMaintenanceConfigurationOutput {
            table_bucket_arn: json::req_string(value, "tableBucketARN")?,
            configuration: json::req_map(
                value,
                "configuration",
                TableBucketMaintenanceType::from_api_str,
                parse_bucket_maintenance_value,
            )?,
        })
    }
}

/// PutTableBucketMaintenanceConfiguration の Fluent Builder
pub struct PutTableBucketMaintenanceConfigurationFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    r#type: Option<TableBucketMaintenanceType>,
    value: Option<TableBucketMaintenanceConfigurationValue>,
}

impl<'a> PutTableBucketMaintenanceConfigurationFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            r#type: None,
            value: None,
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

    /// メンテナンス種別を指定する
    pub fn r#type(mut self, r#type: TableBucketMaintenanceType) -> Self {
        self.r#type = Some(r#type);
        self
    }

    /// メンテナンス種別を `Option` で指定する
    pub fn set_type(mut self, r#type: Option<TableBucketMaintenanceType>) -> Self {
        self.r#type = r#type;
        self
    }

    /// 設定済みのメンテナンス種別を返す
    pub fn get_type(&self) -> &Option<TableBucketMaintenanceType> {
        &self.r#type
    }

    /// メンテナンス設定の値を指定する
    pub fn value(mut self, value: TableBucketMaintenanceConfigurationValue) -> Self {
        self.value = Some(value);
        self
    }

    /// メンテナンス設定の値を `Option` で指定する
    pub fn set_value(mut self, value: Option<TableBucketMaintenanceConfigurationValue>) -> Self {
        self.value = value;
        self
    }

    /// 設定済みのメンテナンス設定の値を返す
    pub fn get_value(&self) -> &Option<TableBucketMaintenanceConfigurationValue> {
        &self.value
    }

    /// 署名済みリクエストを作る
    ///
    /// `type` と `value` は必須である。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_bucket_arn.as_deref(), "table_bucket_arn")?;
        validate_table_bucket_arn(arn)?;
        let maintenance_type = self
            .r#type
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("type is required".to_string()))?;
        let value = self
            .value
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("value is required".to_string()))?;
        validate_bucket_maintenance_value(value)?;
        let body = nojson::object(|formatter| formatter.member("value", value))
            .to_string()
            .into_bytes();
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &[
                "buckets".to_string(),
                arn.to_string(),
                "maintenance".to_string(),
                maintenance_type.as_str().to_string(),
            ],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 204 でボディが空である。
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<PutTableBucketMaintenanceConfigurationOutput, Error> {
        json::success_empty(response)?;
        Ok(PutTableBucketMaintenanceConfigurationOutput {})
    }
}

/// GetTableMaintenanceConfiguration の Fluent Builder
pub struct GetTableMaintenanceConfigurationFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
}

impl<'a> GetTableMaintenanceConfigurationFluentBuilder<'a> {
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
                "maintenance".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableMaintenanceConfigurationOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTableMaintenanceConfigurationOutput {
            table_arn: json::req_string(value, "tableARN")?,
            configuration: json::req_map(
                value,
                "configuration",
                TableMaintenanceType::from_api_str,
                parse_table_maintenance_value,
            )?,
        })
    }
}

/// PutTableMaintenanceConfiguration の Fluent Builder
pub struct PutTableMaintenanceConfigurationFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
    r#type: Option<TableMaintenanceType>,
    value: Option<TableMaintenanceConfigurationValue>,
}

impl<'a> PutTableMaintenanceConfigurationFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_bucket_arn: None,
            namespace: None,
            name: None,
            r#type: None,
            value: None,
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

    /// メンテナンス種別を指定する
    pub fn r#type(mut self, r#type: TableMaintenanceType) -> Self {
        self.r#type = Some(r#type);
        self
    }

    /// メンテナンス種別を `Option` で指定する
    pub fn set_type(mut self, r#type: Option<TableMaintenanceType>) -> Self {
        self.r#type = r#type;
        self
    }

    /// 設定済みのメンテナンス種別を返す
    pub fn get_type(&self) -> &Option<TableMaintenanceType> {
        &self.r#type
    }

    /// メンテナンス設定の値を指定する
    pub fn value(mut self, value: TableMaintenanceConfigurationValue) -> Self {
        self.value = Some(value);
        self
    }

    /// メンテナンス設定の値を `Option` で指定する
    pub fn set_value(mut self, value: Option<TableMaintenanceConfigurationValue>) -> Self {
        self.value = value;
        self
    }

    /// 設定済みのメンテナンス設定の値を返す
    pub fn get_value(&self) -> &Option<TableMaintenanceConfigurationValue> {
        &self.value
    }

    /// 署名済みリクエストを作る
    ///
    /// `type` と `value` は必須である。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let (arn, namespace, name) = table_path(
            self.table_bucket_arn.as_deref(),
            self.namespace.as_deref(),
            self.name.as_deref(),
        )?;
        let maintenance_type = self
            .r#type
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("type is required".to_string()))?;
        let value = self
            .value
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("value is required".to_string()))?;
        validate_table_maintenance_value(value)?;
        let body = nojson::object(|formatter| formatter.member("value", value))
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
                "maintenance".to_string(),
                maintenance_type.as_str().to_string(),
            ],
            &[],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 204 でボディが空である。
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<PutTableMaintenanceConfigurationOutput, Error> {
        json::success_empty(response)?;
        Ok(PutTableMaintenanceConfigurationOutput {})
    }
}

/// GetTableMaintenanceJobStatus の Fluent Builder
pub struct GetTableMaintenanceJobStatusFluentBuilder<'a> {
    client: &'a Client,
    table_bucket_arn: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
}

impl<'a> GetTableMaintenanceJobStatusFluentBuilder<'a> {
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
                "maintenance-job-status".to_string(),
            ],
            &[],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableMaintenanceJobStatusOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTableMaintenanceJobStatusOutput {
            table_arn: json::req_string(value, "tableARN")?,
            status: json::req_map(
                value,
                "status",
                TableMaintenanceJobType::from_api_str,
                parse_maintenance_job_status_value,
            )?,
        })
    }
}

/// GetTableRecordExpirationConfiguration の Fluent Builder
pub struct GetTableRecordExpirationConfigurationFluentBuilder<'a> {
    client: &'a Client,
    table_arn: Option<String>,
}

impl<'a> GetTableRecordExpirationConfigurationFluentBuilder<'a> {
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
            &["table-record-expiration".to_string()],
            &[("tableArn".to_string(), arn.to_string())],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableRecordExpirationConfigurationOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        let configuration = match json::opt_value(value, "configuration")? {
            Some(member) => Some(parse_record_expiration_value(member)?),
            None => None,
        };
        Ok(GetTableRecordExpirationConfigurationOutput { configuration })
    }
}

/// PutTableRecordExpirationConfiguration の Fluent Builder
pub struct PutTableRecordExpirationConfigurationFluentBuilder<'a> {
    client: &'a Client,
    table_arn: Option<String>,
    value: Option<TableRecordExpirationConfigurationValue>,
}

impl<'a> PutTableRecordExpirationConfigurationFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            table_arn: None,
            value: None,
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

    /// レコード有効期限設定の値を指定する
    pub fn value(mut self, value: TableRecordExpirationConfigurationValue) -> Self {
        self.value = Some(value);
        self
    }

    /// レコード有効期限設定の値を `Option` で指定する
    pub fn set_value(mut self, value: Option<TableRecordExpirationConfigurationValue>) -> Self {
        self.value = value;
        self
    }

    /// 設定済みのレコード有効期限設定の値を返す
    pub fn get_value(&self) -> &Option<TableRecordExpirationConfigurationValue> {
        &self.value
    }

    /// 署名済みリクエストを作る
    ///
    /// `value` は必須である。
    pub fn build_request(&self, now: SystemTime) -> Result<S3TablesRequest, Error> {
        let arn = required(self.table_arn.as_deref(), "table_arn")?;
        validate_table_arn(arn)?;
        let value = self
            .value
            .as_ref()
            .ok_or_else(|| Error::InvalidInput("value is required".to_string()))?;
        validate_record_expiration_value(value)?;
        let body = nojson::object(|formatter| formatter.member("value", value))
            .to_string()
            .into_bytes();
        build_signed_request(
            &self.client.config_ref(),
            "PUT",
            &["table-record-expiration".to_string()],
            &[("tableArn".to_string(), arn.to_string())],
            &body,
            now,
        )
    }

    /// レスポンスをパースする
    ///
    /// 成功時は 204 でボディが空である。
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<PutTableRecordExpirationConfigurationOutput, Error> {
        json::success_empty(response)?;
        Ok(PutTableRecordExpirationConfigurationOutput {})
    }
}

/// GetTableRecordExpirationJobStatus の Fluent Builder
pub struct GetTableRecordExpirationJobStatusFluentBuilder<'a> {
    client: &'a Client,
    table_arn: Option<String>,
}

impl<'a> GetTableRecordExpirationJobStatusFluentBuilder<'a> {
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
            &["table-record-expiration-job-status".to_string()],
            &[("tableArn".to_string(), arn.to_string())],
            &[],
            now,
        )
    }

    /// レスポンスをパースする
    pub fn parse_response(
        response: &S3TablesResponse,
    ) -> Result<GetTableRecordExpirationJobStatusOutput, Error> {
        let json = json::success_object(response)?;
        let value = json.value();
        Ok(GetTableRecordExpirationJobStatusOutput {
            status: json::req_enum(
                value,
                "status",
                TableRecordExpirationJobStatus::from_api_str,
            )?,
            last_run_timestamp: json::opt_timestamp(value, "lastRunTimestamp")?,
            failure_message: json::opt_string(value, "failureMessage")?,
            metrics: match json::opt_value(value, "metrics")? {
                Some(metrics) => Some(parse_record_expiration_metrics(metrics)?),
                None => None,
            },
        })
    }
}
