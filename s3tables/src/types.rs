//! S3 Tables の公開型をまとめるモジュール
//!
//! サブモジュールは private とし、外部からは `shiguredo_s3tables::types` だけを見せる。

mod enums;
mod model;
mod output;

pub use enums::{OpenTableFormat, SseAlgorithm, StorageClass, TableBucketType, TableType};
pub use model::{
    EncryptionConfiguration, EncryptionConfigurationBuilder, ManagedTableInformation,
    ReplicationInformation, StorageClassConfiguration, StorageClassConfigurationBuilder,
};
pub use output::{
    CreateNamespaceOutput, CreateTableBucketOutput, CreateTableOutput, DeleteNamespaceOutput,
    DeleteTableBucketEncryptionOutput, DeleteTableBucketOutput, DeleteTableBucketPolicyOutput,
    DeleteTableOutput, DeleteTablePolicyOutput, GetNamespaceOutput, GetTableBucketEncryptionOutput,
    GetTableBucketOutput, GetTableBucketPolicyOutput, GetTableBucketStorageClassOutput,
    GetTableEncryptionOutput, GetTableMetadataLocationOutput, GetTableOutput, GetTablePolicyOutput,
    GetTableStorageClassOutput, ListNamespacesOutput, ListTableBucketsOutput, ListTablesOutput,
    ListTagsForResourceOutput, NamespaceSummary, PutTableBucketEncryptionOutput,
    PutTableBucketPolicyOutput, PutTableBucketStorageClassOutput, PutTablePolicyOutput,
    RenameTableOutput, TableBucketSummary, TableSummary, TagResourceOutput, UntagResourceOutput,
    UpdateTableMetadataLocationOutput,
};
