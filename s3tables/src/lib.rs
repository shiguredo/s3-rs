//! Amazon S3 Tables 向けの Sans I/O クライアントライブラリ
//!
//! Fluent Builder でリクエストを構築し、レスポンスをパースする。
//! ソケット I/O は利用者が行う。
//!
//! S3 Tables は Amazon S3 とは別のサービスである。署名の service 名は `s3tables`、
//! プロトコルは rest-json、デフォルトのホストは `s3tables.{region}.amazonaws.com` である。
//!
//! 現在実装しているのは、テーブルバケット、namespace、テーブル、metadata location、
//! ポリシー、タグ、暗号化設定、ストレージクラス設定、メンテナンス、レコード有効期限、
//! レプリケーションの管理 API と、`CreateTable` の Iceberg `metadata` である。
//! テーブルバケットのメトリクス設定、テーブル移行、Storage Lens for Tables、PutRows
//! などはまだ扱わない。
//!
//! 仕様の出典は `shiguredo/s3-md` の `api/API_s3Buckets_*.md` と
//! [Amazon S3 Tables API Reference](https://docs.aws.amazon.com/AmazonS3/latest/API/API_Operations_Amazon_S3_Tables.html)
//! である。サービス側の変更でパスやフィールドが変わる可能性がある。
//!
//! # 例
//!
//! ```
//! use std::time::{Duration, SystemTime};
//! use shiguredo_s3tables::{Client, Config, Credentials};
//!
//! # fn example() -> Result<(), shiguredo_s3tables::Error> {
//! let config = Config::builder()
//!     .region("us-east-1")
//!     .credentials_provider(Credentials::new(
//!         "AKIAIOSFODNN7EXAMPLE",
//!         "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
//!         None,
//!         None,
//!         "example",
//!     ))
//!     .build()?;
//! let client = Client::from_conf(config);
//! let request = client
//!     .create_table_bucket()
//!     .name("analytics")
//!     .build_request(SystemTime::UNIX_EPOCH + Duration::from_secs(1_369_353_600))?;
//! assert_eq!(request.method, "PUT");
//! assert_eq!(request.uri, "/buckets");
//! # Ok(())
//! # }
//! # example().expect("例が成功すること");
//! ```

pub mod api;
mod client;
mod credential;
mod datetime;
mod endpoint;
mod error;
mod json;
mod request;
mod signing;
pub mod types;

pub use client::{Client, Config, ConfigBuilder};
pub use credential::Credentials;
pub use error::Error;
pub use request::{S3TablesRequest, S3TablesResponse};
pub use types::{
    CreateNamespaceOutput, CreateTableBucketOutput, CreateTableOutput, DeleteNamespaceOutput,
    DeleteTableBucketEncryptionOutput, DeleteTableBucketOutput, DeleteTableBucketPolicyOutput,
    DeleteTableBucketReplicationOutput, DeleteTableOutput, DeleteTablePolicyOutput,
    DeleteTableReplicationOutput, EncryptionConfiguration, EncryptionConfigurationBuilder,
    GetNamespaceOutput, GetTableBucketEncryptionOutput,
    GetTableBucketMaintenanceConfigurationOutput, GetTableBucketOutput, GetTableBucketPolicyOutput,
    GetTableBucketReplicationOutput, GetTableBucketStorageClassOutput, GetTableEncryptionOutput,
    GetTableMaintenanceConfigurationOutput, GetTableMaintenanceJobStatusOutput,
    GetTableMetadataLocationOutput, GetTableOutput, GetTablePolicyOutput,
    GetTableRecordExpirationConfigurationOutput, GetTableRecordExpirationJobStatusOutput,
    GetTableReplicationOutput, GetTableReplicationStatusOutput, GetTableStorageClassOutput,
    IcebergCompactionSettings, IcebergCompactionSettingsBuilder, IcebergCompactionStrategy,
    IcebergMetadata, IcebergMetadataBuilder, IcebergNullOrder, IcebergPartitionField,
    IcebergPartitionFieldBuilder, IcebergPartitionSpec, IcebergPartitionSpecBuilder, IcebergSchema,
    IcebergSchemaBuilder, IcebergSchemaV2, IcebergSchemaV2Builder,
    IcebergSnapshotManagementSettings, IcebergSnapshotManagementSettingsBuilder,
    IcebergSortDirection, IcebergSortField, IcebergSortFieldBuilder, IcebergSortOrder,
    IcebergSortOrderBuilder, IcebergUnreferencedFileRemovalSettings,
    IcebergUnreferencedFileRemovalSettingsBuilder, JobStatus, LastSuccessfulReplicatedUpdate,
    ListNamespacesOutput, ListTableBucketsOutput, ListTablesOutput, ListTagsForResourceOutput,
    MaintenanceStatus, ManagedTableInformation, NamespaceSummary, OpenTableFormat,
    PutTableBucketEncryptionOutput, PutTableBucketMaintenanceConfigurationOutput,
    PutTableBucketPolicyOutput, PutTableBucketReplicationOutput, PutTableBucketStorageClassOutput,
    PutTableMaintenanceConfigurationOutput, PutTablePolicyOutput,
    PutTableRecordExpirationConfigurationOutput, PutTableReplicationOutput, RenameTableOutput,
    ReplicationDestination, ReplicationDestinationBuilder, ReplicationDestinationStatusModel,
    ReplicationInformation, ReplicationStatus, SchemaField, SchemaFieldBuilder, SchemaV2Field,
    SchemaV2FieldBuilder, SchemaV2FieldType, SchemaV2FieldValue, SseAlgorithm, StorageClass,
    StorageClassConfiguration, StorageClassConfigurationBuilder,
    TableBucketMaintenanceConfigurationValue, TableBucketMaintenanceConfigurationValueBuilder,
    TableBucketMaintenanceSettings, TableBucketMaintenanceType,
    TableBucketReplicationConfiguration, TableBucketReplicationConfigurationBuilder,
    TableBucketReplicationRule, TableBucketReplicationRuleBuilder, TableBucketSummary,
    TableBucketType, TableMaintenanceConfigurationValue, TableMaintenanceConfigurationValueBuilder,
    TableMaintenanceJobStatusValue, TableMaintenanceJobType, TableMaintenanceSettings,
    TableMaintenanceType, TableMetadata, TableRecordExpirationConfigurationValue,
    TableRecordExpirationConfigurationValueBuilder, TableRecordExpirationJobMetrics,
    TableRecordExpirationJobStatus, TableRecordExpirationSettings,
    TableRecordExpirationSettingsBuilder, TableRecordExpirationStatus,
    TableReplicationConfiguration, TableReplicationConfigurationBuilder, TableReplicationRule,
    TableReplicationRuleBuilder, TableSummary, TableType, TagResourceOutput, UntagResourceOutput,
    UpdateTableMetadataLocationOutput,
};
