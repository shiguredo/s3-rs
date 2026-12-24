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
    DeleteTableBucketOutput, DeleteTableBucketPolicyOutput, DeleteTableOutput,
    DeleteTablePolicyOutput, GetNamespaceOutput, GetTableBucketOutput, GetTableBucketPolicyOutput,
    GetTableMetadataLocationOutput, GetTableOutput, GetTablePolicyOutput, ListNamespacesOutput,
    ListTableBucketsOutput, ListTablesOutput, ListTagsForResourceOutput, NamespaceSummary,
    PutTableBucketPolicyOutput, PutTablePolicyOutput, RenameTableOutput, TableBucketSummary,
    TableSummary, TagResourceOutput, UntagResourceOutput, UpdateTableMetadataLocationOutput,
};
