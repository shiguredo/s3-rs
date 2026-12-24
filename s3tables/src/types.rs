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
    MaintenanceStatus, OpenTableFormat, SchemaV2FieldType, SseAlgorithm, StorageClass,
    TableBucketMaintenanceType, TableBucketType, TableMaintenanceJobType, TableMaintenanceType,
    TableRecordExpirationJobStatus, TableRecordExpirationStatus, TableType,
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
    EncryptionConfiguration, EncryptionConfigurationBuilder, ManagedTableInformation,
    ReplicationInformation, StorageClassConfiguration, StorageClassConfigurationBuilder,
};
pub use output::{
    CreateNamespaceOutput, CreateTableBucketOutput, CreateTableOutput, DeleteNamespaceOutput,
    DeleteTableBucketEncryptionOutput, DeleteTableBucketOutput, DeleteTableBucketPolicyOutput,
    DeleteTableOutput, DeleteTablePolicyOutput, GetNamespaceOutput, GetTableBucketEncryptionOutput,
    GetTableBucketMaintenanceConfigurationOutput, GetTableBucketOutput, GetTableBucketPolicyOutput,
    GetTableBucketStorageClassOutput, GetTableEncryptionOutput,
    GetTableMaintenanceConfigurationOutput, GetTableMaintenanceJobStatusOutput,
    GetTableMetadataLocationOutput, GetTableOutput, GetTablePolicyOutput,
    GetTableRecordExpirationConfigurationOutput, GetTableRecordExpirationJobStatusOutput,
    GetTableStorageClassOutput, ListNamespacesOutput, ListTableBucketsOutput, ListTablesOutput,
    ListTagsForResourceOutput, NamespaceSummary, PutTableBucketEncryptionOutput,
    PutTableBucketMaintenanceConfigurationOutput, PutTableBucketPolicyOutput,
    PutTableBucketStorageClassOutput, PutTableMaintenanceConfigurationOutput, PutTablePolicyOutput,
    PutTableRecordExpirationConfigurationOutput, RenameTableOutput, TableBucketSummary,
    TableSummary, TagResourceOutput, UntagResourceOutput, UpdateTableMetadataLocationOutput,
};
