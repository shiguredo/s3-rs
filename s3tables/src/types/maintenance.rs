//! メンテナンス設定とレコード有効期限設定の型を定義するモジュール
//!
//! 仕様: `api/API_s3Buckets_GetTableBucketMaintenanceConfiguration.md`、
//! `GetTableMaintenanceConfiguration.md`、`GetTableMaintenanceJobStatus.md`、
//! `GetTableRecordExpirationConfiguration.md`、`GetTableRecordExpirationJobStatus.md`、
//! `PutTableBucketMaintenanceConfiguration.md`、`PutTableMaintenanceConfiguration.md`、
//! `PutTableRecordExpirationConfiguration.md` と、その関連型である。
//!
//! 設定値はリクエストとレスポンスの両方で使い、未知の列挙値は `Unknown` に残す。
//! 数値の範囲 (1 以上) は `build_request` で検証する。

use std::time::SystemTime;

use nojson::{DisplayJson, JsonFormatter};

use crate::error::Error;

use super::enums::{
    IcebergCompactionStrategy, JobStatus, MaintenanceStatus, TableRecordExpirationStatus,
};

/// Iceberg のコンパクション設定
///
/// 仕様: `api/API_s3Buckets_IcebergCompactionSettings.md`。すべてのメンバーは任意である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergCompactionSettings {
    /// ターゲットファイルサイズ (MB)。1 以上
    pub target_file_size_mb: Option<i32>,
    /// ファイル選択と結合の方式
    pub strategy: Option<IcebergCompactionStrategy>,
}

impl IcebergCompactionSettings {
    /// ビルダーを返す
    pub fn builder() -> IcebergCompactionSettingsBuilder {
        IcebergCompactionSettingsBuilder::default()
    }
}

impl DisplayJson for IcebergCompactionSettings {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            if let Some(size) = self.target_file_size_mb {
                f.member("targetFileSizeMB", size)?;
            }
            if let Some(strategy) = &self.strategy {
                f.member("strategy", strategy.as_str())?;
            }
            Ok(())
        })
    }
}

/// `IcebergCompactionSettings` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergCompactionSettingsBuilder {
    target_file_size_mb: Option<i32>,
    strategy: Option<IcebergCompactionStrategy>,
}

impl IcebergCompactionSettingsBuilder {
    /// ターゲットファイルサイズ (MB) を指定する
    pub fn target_file_size_mb(mut self, size: i32) -> Self {
        self.target_file_size_mb = Some(size);
        self
    }

    /// ターゲットファイルサイズ (MB) を `Option` で指定する
    pub fn set_target_file_size_mb(mut self, size: Option<i32>) -> Self {
        self.target_file_size_mb = size;
        self
    }

    /// 設定済みのターゲットファイルサイズ (MB) を返す
    pub fn get_target_file_size_mb(&self) -> &Option<i32> {
        &self.target_file_size_mb
    }

    /// コンパクション方式を指定する
    pub fn strategy(mut self, strategy: IcebergCompactionStrategy) -> Self {
        self.strategy = Some(strategy);
        self
    }

    /// コンパクション方式を `Option` で指定する
    pub fn set_strategy(mut self, strategy: Option<IcebergCompactionStrategy>) -> Self {
        self.strategy = strategy;
        self
    }

    /// 設定済みのコンパクション方式を返す
    pub fn get_strategy(&self) -> &Option<IcebergCompactionStrategy> {
        &self.strategy
    }

    /// 設定を構築する
    ///
    /// すべてのメンバーが任意なので失敗しない。範囲の検証は `build_request` で行う。
    pub fn build(self) -> Result<IcebergCompactionSettings, Error> {
        Ok(IcebergCompactionSettings {
            target_file_size_mb: self.target_file_size_mb,
            strategy: self.strategy,
        })
    }
}

/// Iceberg のスナップショット管理設定
///
/// 仕様: `api/API_s3Buckets_IcebergSnapshotManagementSettings.md`。
/// すべてのメンバーは任意である。最古のスナップショットは、
/// `max_snapshot_age_hours` を超え、かつスナップショットの総数が
/// `min_snapshots_to_keep` を超える場合に期限切れになる。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergSnapshotManagementSettings {
    /// 保持する最小スナップショット数。1 以上
    pub min_snapshots_to_keep: Option<i32>,
    /// 期限切れ可能になる最大スナップショット年齢 (時間)。1 以上
    pub max_snapshot_age_hours: Option<i32>,
}

impl IcebergSnapshotManagementSettings {
    /// ビルダーを返す
    pub fn builder() -> IcebergSnapshotManagementSettingsBuilder {
        IcebergSnapshotManagementSettingsBuilder::default()
    }
}

impl DisplayJson for IcebergSnapshotManagementSettings {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            if let Some(min) = self.min_snapshots_to_keep {
                f.member("minSnapshotsToKeep", min)?;
            }
            if let Some(hours) = self.max_snapshot_age_hours {
                f.member("maxSnapshotAgeHours", hours)?;
            }
            Ok(())
        })
    }
}

/// `IcebergSnapshotManagementSettings` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergSnapshotManagementSettingsBuilder {
    min_snapshots_to_keep: Option<i32>,
    max_snapshot_age_hours: Option<i32>,
}

impl IcebergSnapshotManagementSettingsBuilder {
    /// 保持する最小スナップショット数を指定する
    pub fn min_snapshots_to_keep(mut self, count: i32) -> Self {
        self.min_snapshots_to_keep = Some(count);
        self
    }

    /// 保持する最小スナップショット数を `Option` で指定する
    pub fn set_min_snapshots_to_keep(mut self, count: Option<i32>) -> Self {
        self.min_snapshots_to_keep = count;
        self
    }

    /// 設定済みの保持する最小スナップショット数を返す
    pub fn get_min_snapshots_to_keep(&self) -> &Option<i32> {
        &self.min_snapshots_to_keep
    }

    /// 期限切れ可能になる最大スナップショット年齢 (時間) を指定する
    pub fn max_snapshot_age_hours(mut self, hours: i32) -> Self {
        self.max_snapshot_age_hours = Some(hours);
        self
    }

    /// 期限切れ可能になる最大スナップショット年齢 (時間) を `Option` で指定する
    pub fn set_max_snapshot_age_hours(mut self, hours: Option<i32>) -> Self {
        self.max_snapshot_age_hours = hours;
        self
    }

    /// 設定済みの期限切れ可能になる最大スナップショット年齢 (時間) を返す
    pub fn get_max_snapshot_age_hours(&self) -> &Option<i32> {
        &self.max_snapshot_age_hours
    }

    /// 設定を構築する
    ///
    /// すべてのメンバーが任意なので失敗しない。範囲の検証は `build_request` で行う。
    pub fn build(self) -> Result<IcebergSnapshotManagementSettings, Error> {
        Ok(IcebergSnapshotManagementSettings {
            min_snapshots_to_keep: self.min_snapshots_to_keep,
            max_snapshot_age_hours: self.max_snapshot_age_hours,
        })
    }
}

/// Iceberg の未参照ファイル削除設定
///
/// 仕様: `api/API_s3Buckets_IcebergUnreferencedFileRemovalSettings.md`。
/// すべてのメンバーは任意である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcebergUnreferencedFileRemovalSettings {
    /// non-current とマークする前に unreferenced であるべき日数。1 以上
    pub unreferenced_days: Option<i32>,
    /// 削除される前に non-current であるべき日数。1 以上
    pub non_current_days: Option<i32>,
}

impl IcebergUnreferencedFileRemovalSettings {
    /// ビルダーを返す
    pub fn builder() -> IcebergUnreferencedFileRemovalSettingsBuilder {
        IcebergUnreferencedFileRemovalSettingsBuilder::default()
    }
}

impl DisplayJson for IcebergUnreferencedFileRemovalSettings {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            if let Some(days) = self.unreferenced_days {
                f.member("unreferencedDays", days)?;
            }
            if let Some(days) = self.non_current_days {
                f.member("nonCurrentDays", days)?;
            }
            Ok(())
        })
    }
}

/// `IcebergUnreferencedFileRemovalSettings` のビルダー
#[derive(Debug, Clone, Default)]
pub struct IcebergUnreferencedFileRemovalSettingsBuilder {
    unreferenced_days: Option<i32>,
    non_current_days: Option<i32>,
}

impl IcebergUnreferencedFileRemovalSettingsBuilder {
    /// non-current とマークする前に unreferenced であるべき日数を指定する
    pub fn unreferenced_days(mut self, days: i32) -> Self {
        self.unreferenced_days = Some(days);
        self
    }

    /// non-current とマークする前に unreferenced であるべき日数を `Option` で指定する
    pub fn set_unreferenced_days(mut self, days: Option<i32>) -> Self {
        self.unreferenced_days = days;
        self
    }

    /// 設定済みの non-current とマークする前に unreferenced であるべき日数を返す
    pub fn get_unreferenced_days(&self) -> &Option<i32> {
        &self.unreferenced_days
    }

    /// 削除される前に non-current であるべき日数を指定する
    pub fn non_current_days(mut self, days: i32) -> Self {
        self.non_current_days = Some(days);
        self
    }

    /// 削除される前に non-current であるべき日数を `Option` で指定する
    pub fn set_non_current_days(mut self, days: Option<i32>) -> Self {
        self.non_current_days = days;
        self
    }

    /// 設定済みの削除される前に non-current であるべき日数を返す
    pub fn get_non_current_days(&self) -> &Option<i32> {
        &self.non_current_days
    }

    /// 設定を構築する
    ///
    /// すべてのメンバーが任意なので失敗しない。範囲の検証は `build_request` で行う。
    pub fn build(self) -> Result<IcebergUnreferencedFileRemovalSettings, Error> {
        Ok(IcebergUnreferencedFileRemovalSettings {
            unreferenced_days: self.unreferenced_days,
            non_current_days: self.non_current_days,
        })
    }
}

/// テーブルバケットのメンテナンス設定
///
/// 仕様: `api/API_s3Buckets_TableBucketMaintenanceSettings.md`。Union なので
/// メンバーは 1 個だけである。`Unknown` はリクエストに使えない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableBucketMaintenanceSettings {
    /// 未参照ファイルの削除設定
    IcebergUnreferencedFileRemoval(IcebergUnreferencedFileRemovalSettings),
    /// ドキュメントに無いメンバー。リクエストには使えない
    Unknown,
}

impl DisplayJson for TableBucketMaintenanceSettings {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| match self {
            Self::IcebergUnreferencedFileRemoval(settings) => {
                f.member("icebergUnreferencedFileRemoval", settings)
            }
            // Unknown は送らない。`build_request` で弾く
            Self::Unknown => Ok(()),
        })
    }
}

/// テーブルバケットのメンテナンス設定の値
///
/// 仕様: `api/API_s3Buckets_TableBucketMaintenanceConfigurationValue.md`。
/// `status` と `settings` はどちらも任意である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableBucketMaintenanceConfigurationValue {
    /// メンテナンス設定の状態
    pub status: Option<MaintenanceStatus>,
    /// メンテナンス設定の詳細
    pub settings: Option<TableBucketMaintenanceSettings>,
}

impl TableBucketMaintenanceConfigurationValue {
    /// ビルダーを返す
    pub fn builder() -> TableBucketMaintenanceConfigurationValueBuilder {
        TableBucketMaintenanceConfigurationValueBuilder::default()
    }
}

impl DisplayJson for TableBucketMaintenanceConfigurationValue {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            if let Some(status) = &self.status {
                f.member("status", status.as_str())?;
            }
            if let Some(settings) = &self.settings {
                f.member("settings", settings)?;
            }
            Ok(())
        })
    }
}

/// `TableBucketMaintenanceConfigurationValue` のビルダー
#[derive(Debug, Clone, Default)]
pub struct TableBucketMaintenanceConfigurationValueBuilder {
    status: Option<MaintenanceStatus>,
    settings: Option<TableBucketMaintenanceSettings>,
}

impl TableBucketMaintenanceConfigurationValueBuilder {
    /// メンテナンス設定の状態を指定する
    pub fn status(mut self, status: MaintenanceStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// メンテナンス設定の状態を `Option` で指定する
    pub fn set_status(mut self, status: Option<MaintenanceStatus>) -> Self {
        self.status = status;
        self
    }

    /// 設定済みのメンテナンス設定の状態を返す
    pub fn get_status(&self) -> &Option<MaintenanceStatus> {
        &self.status
    }

    /// メンテナンス設定の詳細を指定する
    pub fn settings(mut self, settings: TableBucketMaintenanceSettings) -> Self {
        self.settings = Some(settings);
        self
    }

    /// メンテナンス設定の詳細を `Option` で指定する
    pub fn set_settings(mut self, settings: Option<TableBucketMaintenanceSettings>) -> Self {
        self.settings = settings;
        self
    }

    /// 設定済みのメンテナンス設定の詳細を返す
    pub fn get_settings(&self) -> &Option<TableBucketMaintenanceSettings> {
        &self.settings
    }

    /// 設定を構築する
    ///
    /// すべてのメンバーが任意なので失敗しない。
    pub fn build(self) -> Result<TableBucketMaintenanceConfigurationValue, Error> {
        Ok(TableBucketMaintenanceConfigurationValue {
            status: self.status,
            settings: self.settings,
        })
    }
}

/// テーブルのメンテナンス設定
///
/// 仕様: `api/API_s3Buckets_TableMaintenanceSettings.md`。Union なので
/// メンバーは 1 個だけである。`Unknown` はリクエストに使えない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableMaintenanceSettings {
    /// Iceberg のコンパクション設定
    IcebergCompaction(IcebergCompactionSettings),
    /// Iceberg のスナップショット管理設定
    IcebergSnapshotManagement(IcebergSnapshotManagementSettings),
    /// ドキュメントに無いメンバー。リクエストには使えない
    Unknown,
}

impl DisplayJson for TableMaintenanceSettings {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| match self {
            Self::IcebergCompaction(settings) => f.member("icebergCompaction", settings),
            Self::IcebergSnapshotManagement(settings) => {
                f.member("icebergSnapshotManagement", settings)
            }
            // Unknown は送らない。`build_request` で弾く
            Self::Unknown => Ok(()),
        })
    }
}

/// テーブルのメンテナンス設定の値
///
/// 仕様: `api/API_s3Buckets_TableMaintenanceConfigurationValue.md`。
/// `status` と `settings` はどちらも任意である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableMaintenanceConfigurationValue {
    /// メンテナンス設定の状態
    pub status: Option<MaintenanceStatus>,
    /// メンテナンス設定の詳細
    pub settings: Option<TableMaintenanceSettings>,
}

impl TableMaintenanceConfigurationValue {
    /// ビルダーを返す
    pub fn builder() -> TableMaintenanceConfigurationValueBuilder {
        TableMaintenanceConfigurationValueBuilder::default()
    }
}

impl DisplayJson for TableMaintenanceConfigurationValue {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            if let Some(status) = &self.status {
                f.member("status", status.as_str())?;
            }
            if let Some(settings) = &self.settings {
                f.member("settings", settings)?;
            }
            Ok(())
        })
    }
}

/// `TableMaintenanceConfigurationValue` のビルダー
#[derive(Debug, Clone, Default)]
pub struct TableMaintenanceConfigurationValueBuilder {
    status: Option<MaintenanceStatus>,
    settings: Option<TableMaintenanceSettings>,
}

impl TableMaintenanceConfigurationValueBuilder {
    /// メンテナンス設定の状態を指定する
    pub fn status(mut self, status: MaintenanceStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// メンテナンス設定の状態を `Option` で指定する
    pub fn set_status(mut self, status: Option<MaintenanceStatus>) -> Self {
        self.status = status;
        self
    }

    /// 設定済みのメンテナンス設定の状態を返す
    pub fn get_status(&self) -> &Option<MaintenanceStatus> {
        &self.status
    }

    /// メンテナンス設定の詳細を指定する
    pub fn settings(mut self, settings: TableMaintenanceSettings) -> Self {
        self.settings = Some(settings);
        self
    }

    /// メンテナンス設定の詳細を `Option` で指定する
    pub fn set_settings(mut self, settings: Option<TableMaintenanceSettings>) -> Self {
        self.settings = settings;
        self
    }

    /// 設定済みのメンテナンス設定の詳細を返す
    pub fn get_settings(&self) -> &Option<TableMaintenanceSettings> {
        &self.settings
    }

    /// 設定を構築する
    ///
    /// すべてのメンバーが任意なので失敗しない。
    pub fn build(self) -> Result<TableMaintenanceConfigurationValue, Error> {
        Ok(TableMaintenanceConfigurationValue {
            status: self.status,
            settings: self.settings,
        })
    }
}

/// メンテナンスジョブの状態の詳細
///
/// 仕様: `api/API_s3Buckets_TableMaintenanceJobStatusValue.md`。出力専用の型である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableMaintenanceJobStatusValue {
    /// ジョブの現在の状態
    pub status: JobStatus,
    /// ジョブが最後に実行された日時
    pub last_run_timestamp: Option<SystemTime>,
    /// ジョブが失敗した場合の失敗メッセージ
    pub failure_message: Option<String>,
}

/// テーブルのレコード有効期限設定の値
///
/// 仕様: `api/API_s3Buckets_TableRecordExpirationConfigurationValue.md`。
/// `status` と `settings` はどちらも任意である。union ではない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRecordExpirationConfigurationValue {
    /// 設定の状態
    pub status: Option<TableRecordExpirationStatus>,
    /// 設定の詳細
    pub settings: Option<TableRecordExpirationSettings>,
}

impl TableRecordExpirationConfigurationValue {
    /// ビルダーを返す
    pub fn builder() -> TableRecordExpirationConfigurationValueBuilder {
        TableRecordExpirationConfigurationValueBuilder::default()
    }
}

impl DisplayJson for TableRecordExpirationConfigurationValue {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            if let Some(status) = &self.status {
                f.member("status", status.as_str())?;
            }
            if let Some(settings) = &self.settings {
                f.member("settings", settings)?;
            }
            Ok(())
        })
    }
}

/// `TableRecordExpirationConfigurationValue` のビルダー
#[derive(Debug, Clone, Default)]
pub struct TableRecordExpirationConfigurationValueBuilder {
    status: Option<TableRecordExpirationStatus>,
    settings: Option<TableRecordExpirationSettings>,
}

impl TableRecordExpirationConfigurationValueBuilder {
    /// 設定の状態を指定する
    pub fn status(mut self, status: TableRecordExpirationStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// 設定の状態を `Option` で指定する
    pub fn set_status(mut self, status: Option<TableRecordExpirationStatus>) -> Self {
        self.status = status;
        self
    }

    /// 設定済みの設定の状態を返す
    pub fn get_status(&self) -> &Option<TableRecordExpirationStatus> {
        &self.status
    }

    /// 設定の詳細を指定する
    pub fn settings(mut self, settings: TableRecordExpirationSettings) -> Self {
        self.settings = Some(settings);
        self
    }

    /// 設定の詳細を `Option` で指定する
    pub fn set_settings(mut self, settings: Option<TableRecordExpirationSettings>) -> Self {
        self.settings = settings;
        self
    }

    /// 設定済みの設定の詳細を返す
    pub fn get_settings(&self) -> &Option<TableRecordExpirationSettings> {
        &self.settings
    }

    /// 設定を構築する
    ///
    /// すべてのメンバーが任意なので失敗しない。
    pub fn build(self) -> Result<TableRecordExpirationConfigurationValue, Error> {
        Ok(TableRecordExpirationConfigurationValue {
            status: self.status,
            settings: self.settings,
        })
    }
}

/// レコード有効期限の設定
///
/// 仕様: `api/API_s3Buckets_TableRecordExpirationSettings.md`。
/// `days` は任意で、レコードを保持する日数 (1 以上) を表す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRecordExpirationSettings {
    /// レコードを保持する日数。1 以上
    pub days: Option<i32>,
}

impl TableRecordExpirationSettings {
    /// ビルダーを返す
    pub fn builder() -> TableRecordExpirationSettingsBuilder {
        TableRecordExpirationSettingsBuilder::default()
    }
}

impl DisplayJson for TableRecordExpirationSettings {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            if let Some(days) = self.days {
                f.member("days", days)?;
            }
            Ok(())
        })
    }
}

/// `TableRecordExpirationSettings` のビルダー
#[derive(Debug, Clone, Default)]
pub struct TableRecordExpirationSettingsBuilder {
    days: Option<i32>,
}

impl TableRecordExpirationSettingsBuilder {
    /// レコードを保持する日数を指定する
    pub fn days(mut self, days: i32) -> Self {
        self.days = Some(days);
        self
    }

    /// レコードを保持する日数を `Option` で指定する
    pub fn set_days(mut self, days: Option<i32>) -> Self {
        self.days = days;
        self
    }

    /// 設定済みのレコードを保持する日数を返す
    pub fn get_days(&self) -> &Option<i32> {
        &self.days
    }

    /// 設定を構築する
    ///
    /// すべてのメンバーが任意なので失敗しない。範囲の検証は `build_request` で行う。
    pub fn build(self) -> Result<TableRecordExpirationSettings, Error> {
        Ok(TableRecordExpirationSettings { days: self.days })
    }
}

/// レコード有効期限ジョブのメトリクス
///
/// 仕様: `api/API_s3Buckets_TableRecordExpirationJobMetrics.md`。出力専用の型である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRecordExpirationJobMetrics {
    /// 削除されたデータファイルの総数
    pub deleted_data_files: Option<i64>,
    /// 削除されたレコードの総数
    pub deleted_records: Option<i64>,
    /// 削除されたデータファイルの総サイズ (バイト)
    pub removed_files_size: Option<i64>,
}
