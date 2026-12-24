//! S3 Tables API のレスポンス型を定義するモジュール
//!
//! 名前は API の camelCase を snake_case にしたものである。
//! 応答に必ず含まれるメンバーは `Option` にしない。無いとパースは失敗する。

use std::collections::HashMap;
use std::time::SystemTime;

use super::enums::{
    OpenTableFormat, TableBucketMaintenanceType, TableBucketType, TableMaintenanceJobType,
    TableMaintenanceType, TableRecordExpirationJobStatus, TableType,
};
use super::maintenance::{
    TableBucketMaintenanceConfigurationValue, TableMaintenanceConfigurationValue,
    TableMaintenanceJobStatusValue, TableRecordExpirationConfigurationValue,
    TableRecordExpirationJobMetrics,
};
use super::model::{
    EncryptionConfiguration, ManagedTableInformation, ReplicationDestinationStatusModel,
    StorageClassConfiguration, TableBucketReplicationConfiguration, TableReplicationConfiguration,
};

/// CreateTableBucket の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateTableBucketOutput {
    /// 作成したテーブルバケットの ARN
    pub arn: String,
}

/// テーブルバケットの要約
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableBucketSummary {
    /// テーブルバケットの ARN
    pub arn: String,
    /// 作成時刻
    pub created_at: SystemTime,
    /// テーブルバケット名
    pub name: String,
    /// 所有者のアカウント ID
    pub owner_account_id: String,
    /// システムが割り当てた ID
    pub table_bucket_id: Option<String>,
    /// テーブルバケットの種別
    pub r#type: Option<TableBucketType>,
}

/// GetTableBucket の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableBucketOutput {
    /// テーブルバケットの ARN
    pub arn: String,
    /// 作成時刻
    pub created_at: SystemTime,
    /// テーブルバケット名
    pub name: String,
    /// 所有者のアカウント ID
    pub owner_account_id: String,
    /// システムが割り当てた ID
    pub table_bucket_id: Option<String>,
    /// テーブルバケットの種別
    pub r#type: Option<TableBucketType>,
}

/// ListTableBuckets の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListTableBucketsOutput {
    /// テーブルバケットの一覧。0 件のときは空
    pub table_buckets: Vec<TableBucketSummary>,
    /// 次のページを取るためのトークン
    pub continuation_token: Option<String>,
}

/// DeleteTableBucket の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteTableBucketOutput {}

/// CreateNamespace の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateNamespaceOutput {
    /// namespace を作ったテーブルバケットの ARN
    pub table_bucket_arn: String,
    /// 作成した namespace。要素数は 1
    pub namespace: Vec<String>,
}

/// namespace の要約
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamespaceSummary {
    /// namespace 名。要素数は 1
    pub namespace: Vec<String>,
    /// 作成時刻
    pub created_at: SystemTime,
    /// 作成したアカウント ID
    pub created_by: String,
    /// 所有者のアカウント ID
    pub owner_account_id: String,
    /// システムが割り当てた ID
    pub namespace_id: Option<String>,
    /// 所属するテーブルバケットの ID
    pub table_bucket_id: Option<String>,
}

/// GetNamespace の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetNamespaceOutput {
    /// namespace 名。要素数は 1
    pub namespace: Vec<String>,
    /// 作成時刻
    pub created_at: SystemTime,
    /// 作成したアカウント ID
    pub created_by: String,
    /// 所有者のアカウント ID
    pub owner_account_id: String,
    /// システムが割り当てた ID
    pub namespace_id: Option<String>,
    /// 所属するテーブルバケットの ID
    pub table_bucket_id: Option<String>,
}

/// ListNamespaces の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListNamespacesOutput {
    /// namespace の一覧。0 件のときは空
    pub namespaces: Vec<NamespaceSummary>,
    /// 次のページを取るためのトークン
    pub continuation_token: Option<String>,
}

/// DeleteNamespace の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteNamespaceOutput {}

/// CreateTable の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateTableOutput {
    /// 作成したテーブルの ARN
    pub table_arn: String,
    /// 作成直後の version token
    pub version_token: String,
}

/// テーブルの要約
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableSummary {
    /// namespace 名。要素数は 1
    pub namespace: Vec<String>,
    /// テーブル名
    pub name: String,
    /// テーブルの種別
    pub r#type: TableType,
    /// テーブルの ARN
    pub table_arn: String,
    /// 作成時刻
    pub created_at: SystemTime,
    /// 最終更新時刻
    pub modified_at: SystemTime,
    /// このテーブルを管理している AWS サービス
    pub managed_by_service: Option<String>,
    /// namespace の ID
    pub namespace_id: Option<String>,
    /// 所属するテーブルバケットの ID
    pub table_bucket_id: Option<String>,
}

/// GetTable の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableOutput {
    /// テーブル名
    pub name: String,
    /// テーブルの種別
    pub r#type: TableType,
    /// テーブルの ARN
    pub table_arn: String,
    /// namespace 名。要素数は 1
    pub namespace: Vec<String>,
    /// namespace の ID
    pub namespace_id: Option<String>,
    /// 楽観ロックに使う version token
    pub version_token: String,
    /// メタデータファイルの位置
    pub metadata_location: Option<String>,
    /// テーブルの warehouse location
    pub warehouse_location: String,
    /// 作成時刻
    pub created_at: SystemTime,
    /// 作成したアカウント ID
    pub created_by: String,
    /// このテーブルを管理している AWS サービス
    pub managed_by_service: Option<String>,
    /// 最終更新時刻
    pub modified_at: SystemTime,
    /// 最終更新したアカウント ID
    pub modified_by: String,
    /// 所有者のアカウント ID
    pub owner_account_id: String,
    /// テーブルフォーマット
    pub format: OpenTableFormat,
    /// 所属するテーブルバケットの ID
    pub table_bucket_id: Option<String>,
    /// S3 Tables 管理テーブルの追加情報
    pub managed_table_information: Option<ManagedTableInformation>,
}

/// ListTables の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListTablesOutput {
    /// テーブルの一覧。0 件のときは空
    pub tables: Vec<TableSummary>,
    /// 次のページを取るためのトークン
    pub continuation_token: Option<String>,
}

/// DeleteTable の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteTableOutput {}

/// RenameTable の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameTableOutput {}

/// GetTableMetadataLocation の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableMetadataLocationOutput {
    /// 現在の version token
    pub version_token: String,
    /// メタデータファイルの位置
    pub metadata_location: Option<String>,
    /// warehouse location
    pub warehouse_location: String,
}

/// UpdateTableMetadataLocation の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateTableMetadataLocationOutput {
    /// テーブル名
    pub name: String,
    /// テーブルの ARN
    pub table_arn: String,
    /// namespace 名。要素数は 1
    pub namespace: Vec<String>,
    /// 更新後の version token
    pub version_token: String,
    /// 更新後のメタデータファイルの位置
    pub metadata_location: String,
}

/// GetTableBucketPolicy の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableBucketPolicyOutput {
    /// ポリシーを定義する JSON 文字列
    pub resource_policy: String,
}

/// PutTableBucketPolicy の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutTableBucketPolicyOutput {}

/// DeleteTableBucketPolicy の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteTableBucketPolicyOutput {}

/// GetTablePolicy の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTablePolicyOutput {
    /// ポリシーを定義する JSON 文字列
    pub resource_policy: String,
}

/// PutTablePolicy の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutTablePolicyOutput {}

/// DeleteTablePolicy の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteTablePolicyOutput {}

/// ListTagsForResource の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListTagsForResourceOutput {
    /// リソースに付与されたタグ。無いときは `None`
    pub tags: Option<HashMap<String, String>>,
}

/// TagResource の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagResourceOutput {}

/// UntagResource の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UntagResourceOutput {}

/// PutTableBucketEncryption の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutTableBucketEncryptionOutput {}

/// GetTableBucketEncryption の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableBucketEncryptionOutput {
    /// テーブルバケットの暗号化設定
    pub encryption_configuration: Option<EncryptionConfiguration>,
}

/// DeleteTableBucketEncryption の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteTableBucketEncryptionOutput {}

/// GetTableEncryption の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableEncryptionOutput {
    /// テーブルの暗号化設定
    pub encryption_configuration: Option<EncryptionConfiguration>,
}

/// PutTableBucketStorageClass の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutTableBucketStorageClassOutput {}

/// GetTableBucketStorageClass の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableBucketStorageClassOutput {
    /// テーブルバケットのストレージクラス設定
    pub storage_class_configuration: Option<StorageClassConfiguration>,
}

/// GetTableStorageClass の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableStorageClassOutput {
    /// テーブルのストレージクラス設定
    pub storage_class_configuration: Option<StorageClassConfiguration>,
}

/// PutTableBucketMaintenanceConfiguration の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutTableBucketMaintenanceConfigurationOutput {}

/// GetTableBucketMaintenanceConfiguration の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableBucketMaintenanceConfigurationOutput {
    /// テーブルバケットの ARN
    pub table_bucket_arn: String,
    /// メンテナンス種別ごとの設定
    pub configuration:
        HashMap<TableBucketMaintenanceType, TableBucketMaintenanceConfigurationValue>,
}

/// PutTableMaintenanceConfiguration の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutTableMaintenanceConfigurationOutput {}

/// GetTableMaintenanceConfiguration の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableMaintenanceConfigurationOutput {
    /// テーブルの ARN
    pub table_arn: String,
    /// メンテナンス種別ごとの設定
    pub configuration: HashMap<TableMaintenanceType, TableMaintenanceConfigurationValue>,
}

/// GetTableMaintenanceJobStatus の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableMaintenanceJobStatusOutput {
    /// テーブルの ARN
    pub table_arn: String,
    /// メンテナンスジョブ種別ごとの状態
    pub status: HashMap<TableMaintenanceJobType, TableMaintenanceJobStatusValue>,
}

/// GetTableRecordExpirationConfiguration の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableRecordExpirationConfigurationOutput {
    /// レコード有効期限設定
    pub configuration: Option<TableRecordExpirationConfigurationValue>,
}

/// PutTableRecordExpirationConfiguration の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutTableRecordExpirationConfigurationOutput {}

/// GetTableRecordExpirationJobStatus の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableRecordExpirationJobStatusOutput {
    /// 直近のジョブの状態
    pub status: TableRecordExpirationJobStatus,
    /// ジョブが最後に実行された日時
    pub last_run_timestamp: Option<SystemTime>,
    /// ジョブが失敗した場合の失敗メッセージ
    pub failure_message: Option<String>,
    /// 直近のジョブのメトリクス
    pub metrics: Option<TableRecordExpirationJobMetrics>,
}

/// GetTableBucketReplication の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableBucketReplicationOutput {
    /// 設定の現在の状態を表す version token
    pub version_token: String,
    /// テーブルバケットのレプリケーション設定
    pub configuration: Option<TableBucketReplicationConfiguration>,
}

/// PutTableBucketReplication の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutTableBucketReplicationOutput {
    /// 新しい version token
    pub version_token: String,
    /// レプリケーション設定の操作の状態
    pub status: String,
}

/// DeleteTableBucketReplication の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteTableBucketReplicationOutput {}

/// GetTableReplication の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableReplicationOutput {
    /// 設定の現在の状態を表す version token
    pub version_token: String,
    /// テーブルのレプリケーション設定
    pub configuration: Option<TableReplicationConfiguration>,
}

/// PutTableReplication の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutTableReplicationOutput {
    /// 新しい version token
    pub version_token: String,
    /// レプリケーション設定の操作の状態
    pub status: String,
}

/// DeleteTableReplication の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteTableReplicationOutput {}

/// GetTableReplicationStatus の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetTableReplicationStatusOutput {
    /// レプリケーションされるソーステーブルの ARN
    pub source_table_arn: String,
    /// レプリケーション先ごとの状態
    pub destinations: Vec<ReplicationDestinationStatusModel>,
}
