//! S3 Tables の公開型をまとめるモジュール
//!
//! サブモジュールは private とし、外部からは `shiguredo_s3tables::types` だけを見せる。

mod enums;
mod iceberg;
mod maintenance;
mod model;
mod output;

pub use enums::{
    IcebergCompactionStrategy, IcebergNullOrder, IcebergSortDirection, JobStatus,
    MaintenanceStatus, OpenTableFormat, ReplicationStatus, SchemaV2FieldType, SseAlgorithm,
    StorageClass, TableBucketMaintenanceType, TableBucketType, TableMaintenanceJobType,
    TableMaintenanceType, TableRecordExpirationJobStatus, TableRecordExpirationStatus, TableType,
};
pub use iceberg::{
    IcebergMetadata, IcebergMetadataBuilder, IcebergPartitionField, IcebergPartitionFieldBuilder,
    IcebergPartitionSpec, IcebergPartitionSpecBuilder, IcebergSchema, IcebergSchemaBuilder,
    IcebergSchemaV2, IcebergSchemaV2Builder, IcebergSortField, IcebergSortFieldBuilder,
    IcebergSortOrder, IcebergSortOrderBuilder, SchemaField, SchemaFieldBuilder, SchemaV2Field,
    SchemaV2FieldBuilder, SchemaV2FieldValue, TableMetadata,
};
pub use maintenance::{
    IcebergCompactionSettings, IcebergCompactionSettingsBuilder, IcebergSnapshotManagementSettings,
    IcebergSnapshotManagementSettingsBuilder, IcebergUnreferencedFileRemovalSettings,
    IcebergUnreferencedFileRemovalSettingsBuilder, TableBucketMaintenanceConfigurationValue,
    TableBucketMaintenanceConfigurationValueBuilder, TableBucketMaintenanceSettings,
    TableMaintenanceConfigurationValue, TableMaintenanceConfigurationValueBuilder,
    TableMaintenanceJobStatusValue, TableMaintenanceSettings,
    TableRecordExpirationConfigurationValue, TableRecordExpirationConfigurationValueBuilder,
    TableRecordExpirationJobMetrics, TableRecordExpirationSettings,
    TableRecordExpirationSettingsBuilder,
};
pub use model::{
    EncryptionConfiguration, EncryptionConfigurationBuilder, LastSuccessfulReplicatedUpdate,
    ManagedTableInformation, ReplicationDestination, ReplicationDestinationBuilder,
    ReplicationDestinationStatusModel, ReplicationInformation, StorageClassConfiguration,
    StorageClassConfigurationBuilder, TableBucketReplicationConfiguration,
    TableBucketReplicationConfigurationBuilder, TableBucketReplicationRule,
    TableBucketReplicationRuleBuilder, TableReplicationConfiguration,
    TableReplicationConfigurationBuilder, TableReplicationRule, TableReplicationRuleBuilder,
};
pub use output::{
    CreateNamespaceOutput, CreateTableBucketOutput, CreateTableOutput, DeleteNamespaceOutput,
    DeleteTableBucketEncryptionOutput, DeleteTableBucketOutput, DeleteTableBucketPolicyOutput,
    DeleteTableBucketReplicationOutput, DeleteTableOutput, DeleteTablePolicyOutput,
    DeleteTableReplicationOutput, GetNamespaceOutput, GetTableBucketEncryptionOutput,
    GetTableBucketMaintenanceConfigurationOutput, GetTableBucketOutput, GetTableBucketPolicyOutput,
    GetTableBucketReplicationOutput, GetTableBucketStorageClassOutput, GetTableEncryptionOutput,
    GetTableMaintenanceConfigurationOutput, GetTableMaintenanceJobStatusOutput,
    GetTableMetadataLocationOutput, GetTableOutput, GetTablePolicyOutput,
    GetTableRecordExpirationConfigurationOutput, GetTableRecordExpirationJobStatusOutput,
    GetTableReplicationOutput, GetTableReplicationStatusOutput, GetTableStorageClassOutput,
    ListNamespacesOutput, ListTableBucketsOutput, ListTablesOutput, ListTagsForResourceOutput,
    NamespaceSummary, PutTableBucketEncryptionOutput, PutTableBucketMaintenanceConfigurationOutput,
    PutTableBucketPolicyOutput, PutTableBucketReplicationOutput, PutTableBucketStorageClassOutput,
    PutTableMaintenanceConfigurationOutput, PutTablePolicyOutput,
    PutTableRecordExpirationConfigurationOutput, PutTableReplicationOutput, RenameTableOutput,
    TableBucketSummary, TableSummary, TagResourceOutput, UntagResourceOutput,
    UpdateTableMetadataLocationOutput,
};
