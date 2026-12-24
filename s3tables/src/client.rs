//! S3 Tables クライアントと設定ビルダーを定義するモジュール
//!
//! エンドポイントの解決と、各 API ビルダーの生成を行う。

use crate::api::{
    CreateNamespaceFluentBuilder, CreateTableBucketFluentBuilder, CreateTableFluentBuilder,
    DeleteNamespaceFluentBuilder, DeleteTableBucketEncryptionFluentBuilder,
    DeleteTableBucketFluentBuilder, DeleteTableBucketPolicyFluentBuilder,
    DeleteTableBucketReplicationFluentBuilder, DeleteTableFluentBuilder,
    DeleteTablePolicyFluentBuilder, DeleteTableReplicationFluentBuilder, GetNamespaceFluentBuilder,
    GetTableBucketEncryptionFluentBuilder, GetTableBucketFluentBuilder,
    GetTableBucketMaintenanceConfigurationFluentBuilder, GetTableBucketPolicyFluentBuilder,
    GetTableBucketReplicationFluentBuilder, GetTableBucketStorageClassFluentBuilder,
    GetTableEncryptionFluentBuilder, GetTableFluentBuilder,
    GetTableMaintenanceConfigurationFluentBuilder, GetTableMaintenanceJobStatusFluentBuilder,
    GetTableMetadataLocationFluentBuilder, GetTablePolicyFluentBuilder,
    GetTableRecordExpirationConfigurationFluentBuilder,
    GetTableRecordExpirationJobStatusFluentBuilder, GetTableReplicationFluentBuilder,
    GetTableReplicationStatusFluentBuilder, GetTableStorageClassFluentBuilder,
    ListNamespacesFluentBuilder, ListTableBucketsFluentBuilder, ListTablesFluentBuilder,
    ListTagsForResourceFluentBuilder, PutTableBucketEncryptionFluentBuilder,
    PutTableBucketMaintenanceConfigurationFluentBuilder, PutTableBucketPolicyFluentBuilder,
    PutTableBucketReplicationFluentBuilder, PutTableBucketStorageClassFluentBuilder,
    PutTableMaintenanceConfigurationFluentBuilder, PutTablePolicyFluentBuilder,
    PutTableRecordExpirationConfigurationFluentBuilder, PutTableReplicationFluentBuilder,
    RenameTableFluentBuilder, TagResourceFluentBuilder, UntagResourceFluentBuilder,
    UpdateTableMetadataLocationFluentBuilder,
};
use crate::credential::Credentials;
use crate::endpoint::ClientConfig;
use crate::error::Error;

/// S3 Tables クライアントの設定
#[derive(Debug, Clone)]
pub struct Config {
    /// AWS リージョン (例: `ap-northeast-1`)
    pub(crate) region: String,
    /// AWS クレデンシャル
    pub(crate) credentials_provider: Credentials,
    /// カスタムエンドポイント。未指定なら AWS のデフォルトを使う
    ///
    /// パスを含めると、そのパスを操作パスの前に付ける。
    /// 例: `http://127.0.0.1:9000/s3tables`
    pub(crate) endpoint: Option<String>,
}

impl Config {
    /// `ConfigBuilder` を返す
    pub fn builder() -> ConfigBuilder {
        ConfigBuilder::default()
    }

    /// リージョンを返す
    pub fn region(&self) -> &str {
        &self.region
    }

    /// クレデンシャルを返す
    pub fn credentials_provider(&self) -> &Credentials {
        &self.credentials_provider
    }

    /// エンドポイントを返す
    pub fn endpoint(&self) -> Option<&str> {
        self.endpoint.as_deref()
    }
}

/// `Config` のビルダー
#[derive(Debug, Clone, Default)]
pub struct ConfigBuilder {
    region: Option<String>,
    credentials_provider: Option<Credentials>,
    endpoint: Option<String>,
}

impl ConfigBuilder {
    /// AWS リージョンを指定する (必須)
    pub fn region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    /// リージョンを `Option` で指定する
    pub fn set_region(mut self, region: Option<String>) -> Self {
        self.region = region;
        self
    }

    /// AWS クレデンシャルを指定する (必須)
    pub fn credentials_provider(mut self, credentials: Credentials) -> Self {
        self.credentials_provider = Some(credentials);
        self
    }

    /// クレデンシャルを `Option` で指定する
    pub fn set_credentials_provider(mut self, credentials: Option<Credentials>) -> Self {
        self.credentials_provider = credentials;
        self
    }

    /// カスタムエンドポイントを指定する
    ///
    /// スキームを省略したときは HTTPS として扱う。パスは操作パスの前に付く。
    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    /// エンドポイントを `Option` で指定する
    pub fn set_endpoint(mut self, endpoint: Option<String>) -> Self {
        self.endpoint = endpoint;
        self
    }

    /// `Config` を構築する
    ///
    /// region または credentials が無い、あるいは region が空のときは
    /// `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<Config, Error> {
        let region = self
            .region
            .ok_or_else(|| Error::InvalidInput("region is required".to_string()))?;
        if region.is_empty() {
            return Err(Error::InvalidInput("region must not be empty".to_string()));
        }
        let credentials_provider = self
            .credentials_provider
            .ok_or_else(|| Error::InvalidInput("credentials_provider is required".to_string()))?;
        Ok(Config {
            region,
            credentials_provider,
            endpoint: self.endpoint,
        })
    }
}

/// S3 Tables クライアント (Sans I/O)
///
/// 設定を保持し、各 API の Fluent Builder を返す。I/O は行わない。
#[derive(Debug, Clone)]
pub struct Client {
    pub(crate) config: Config,
}

impl Client {
    /// 設定からクライアントを作る
    pub fn from_conf(config: Config) -> Self {
        Self { config }
    }

    /// 設定を返す
    pub fn config(&self) -> &Config {
        &self.config
    }

    pub(crate) fn config_ref(&self) -> ClientConfig<'_> {
        ClientConfig {
            region: &self.config.region,
            credentials: &self.config.credentials_provider,
            endpoint: self.config.endpoint.as_deref(),
        }
    }

    /// テーブルバケットを作る
    pub fn create_table_bucket(&self) -> CreateTableBucketFluentBuilder<'_> {
        CreateTableBucketFluentBuilder::new(self)
    }

    /// テーブルバケットを取得する
    pub fn get_table_bucket(&self) -> GetTableBucketFluentBuilder<'_> {
        GetTableBucketFluentBuilder::new(self)
    }

    /// テーブルバケットを一覧する
    pub fn list_table_buckets(&self) -> ListTableBucketsFluentBuilder<'_> {
        ListTableBucketsFluentBuilder::new(self)
    }

    /// テーブルバケットを削除する
    pub fn delete_table_bucket(&self) -> DeleteTableBucketFluentBuilder<'_> {
        DeleteTableBucketFluentBuilder::new(self)
    }

    /// namespace を作る
    pub fn create_namespace(&self) -> CreateNamespaceFluentBuilder<'_> {
        CreateNamespaceFluentBuilder::new(self)
    }

    /// namespace を取得する
    pub fn get_namespace(&self) -> GetNamespaceFluentBuilder<'_> {
        GetNamespaceFluentBuilder::new(self)
    }

    /// namespace を一覧する
    pub fn list_namespaces(&self) -> ListNamespacesFluentBuilder<'_> {
        ListNamespacesFluentBuilder::new(self)
    }

    /// namespace を削除する
    pub fn delete_namespace(&self) -> DeleteNamespaceFluentBuilder<'_> {
        DeleteNamespaceFluentBuilder::new(self)
    }

    /// テーブルを作る
    pub fn create_table(&self) -> CreateTableFluentBuilder<'_> {
        CreateTableFluentBuilder::new(self)
    }

    /// テーブルを取得する
    pub fn get_table(&self) -> GetTableFluentBuilder<'_> {
        GetTableFluentBuilder::new(self)
    }

    /// テーブルを一覧する
    pub fn list_tables(&self) -> ListTablesFluentBuilder<'_> {
        ListTablesFluentBuilder::new(self)
    }

    /// テーブルを削除する
    pub fn delete_table(&self) -> DeleteTableFluentBuilder<'_> {
        DeleteTableFluentBuilder::new(self)
    }

    /// テーブルの名前、または namespace を変える
    pub fn rename_table(&self) -> RenameTableFluentBuilder<'_> {
        RenameTableFluentBuilder::new(self)
    }

    /// テーブルの metadata location を取得する
    pub fn get_table_metadata_location(&self) -> GetTableMetadataLocationFluentBuilder<'_> {
        GetTableMetadataLocationFluentBuilder::new(self)
    }

    /// テーブルの metadata location を更新する
    pub fn update_table_metadata_location(&self) -> UpdateTableMetadataLocationFluentBuilder<'_> {
        UpdateTableMetadataLocationFluentBuilder::new(self)
    }

    /// テーブルバケットのポリシーを取得する
    pub fn get_table_bucket_policy(&self) -> GetTableBucketPolicyFluentBuilder<'_> {
        GetTableBucketPolicyFluentBuilder::new(self)
    }

    /// テーブルバケットのポリシーを設定する
    pub fn put_table_bucket_policy(&self) -> PutTableBucketPolicyFluentBuilder<'_> {
        PutTableBucketPolicyFluentBuilder::new(self)
    }

    /// テーブルバケットのポリシーを削除する
    pub fn delete_table_bucket_policy(&self) -> DeleteTableBucketPolicyFluentBuilder<'_> {
        DeleteTableBucketPolicyFluentBuilder::new(self)
    }

    /// テーブルのポリシーを取得する
    pub fn get_table_policy(&self) -> GetTablePolicyFluentBuilder<'_> {
        GetTablePolicyFluentBuilder::new(self)
    }

    /// テーブルのポリシーを設定する
    pub fn put_table_policy(&self) -> PutTablePolicyFluentBuilder<'_> {
        PutTablePolicyFluentBuilder::new(self)
    }

    /// テーブルのポリシーを削除する
    pub fn delete_table_policy(&self) -> DeleteTablePolicyFluentBuilder<'_> {
        DeleteTablePolicyFluentBuilder::new(self)
    }

    /// リソースのタグを一覧する
    pub fn list_tags_for_resource(&self) -> ListTagsForResourceFluentBuilder<'_> {
        ListTagsForResourceFluentBuilder::new(self)
    }

    /// リソースにタグを付与する
    pub fn tag_resource(&self) -> TagResourceFluentBuilder<'_> {
        TagResourceFluentBuilder::new(self)
    }

    /// リソースからタグを削除する
    pub fn untag_resource(&self) -> UntagResourceFluentBuilder<'_> {
        UntagResourceFluentBuilder::new(self)
    }

    /// テーブルバケットの暗号化設定を設定する
    pub fn put_table_bucket_encryption(&self) -> PutTableBucketEncryptionFluentBuilder<'_> {
        PutTableBucketEncryptionFluentBuilder::new(self)
    }

    /// テーブルバケットの暗号化設定を取得する
    pub fn get_table_bucket_encryption(&self) -> GetTableBucketEncryptionFluentBuilder<'_> {
        GetTableBucketEncryptionFluentBuilder::new(self)
    }

    /// テーブルバケットの暗号化設定を削除する
    pub fn delete_table_bucket_encryption(&self) -> DeleteTableBucketEncryptionFluentBuilder<'_> {
        DeleteTableBucketEncryptionFluentBuilder::new(self)
    }

    /// テーブルの暗号化設定を取得する
    pub fn get_table_encryption(&self) -> GetTableEncryptionFluentBuilder<'_> {
        GetTableEncryptionFluentBuilder::new(self)
    }

    /// テーブルバケットのストレージクラス設定を設定する
    pub fn put_table_bucket_storage_class(&self) -> PutTableBucketStorageClassFluentBuilder<'_> {
        PutTableBucketStorageClassFluentBuilder::new(self)
    }

    /// テーブルバケットのストレージクラス設定を取得する
    pub fn get_table_bucket_storage_class(&self) -> GetTableBucketStorageClassFluentBuilder<'_> {
        GetTableBucketStorageClassFluentBuilder::new(self)
    }

    /// テーブルのストレージクラス設定を取得する
    pub fn get_table_storage_class(&self) -> GetTableStorageClassFluentBuilder<'_> {
        GetTableStorageClassFluentBuilder::new(self)
    }

    /// テーブルバケットのメンテナンス設定を取得する
    pub fn get_table_bucket_maintenance_configuration(
        &self,
    ) -> GetTableBucketMaintenanceConfigurationFluentBuilder<'_> {
        GetTableBucketMaintenanceConfigurationFluentBuilder::new(self)
    }

    /// テーブルバケットのメンテナンス設定を設定する
    pub fn put_table_bucket_maintenance_configuration(
        &self,
    ) -> PutTableBucketMaintenanceConfigurationFluentBuilder<'_> {
        PutTableBucketMaintenanceConfigurationFluentBuilder::new(self)
    }

    /// テーブルのメンテナンス設定を取得する
    pub fn get_table_maintenance_configuration(
        &self,
    ) -> GetTableMaintenanceConfigurationFluentBuilder<'_> {
        GetTableMaintenanceConfigurationFluentBuilder::new(self)
    }

    /// テーブルのメンテナンス設定を設定する
    pub fn put_table_maintenance_configuration(
        &self,
    ) -> PutTableMaintenanceConfigurationFluentBuilder<'_> {
        PutTableMaintenanceConfigurationFluentBuilder::new(self)
    }

    /// テーブルのメンテナンスジョブの状態を取得する
    pub fn get_table_maintenance_job_status(
        &self,
    ) -> GetTableMaintenanceJobStatusFluentBuilder<'_> {
        GetTableMaintenanceJobStatusFluentBuilder::new(self)
    }

    /// テーブルのレコード有効期限設定を取得する
    pub fn get_table_record_expiration_configuration(
        &self,
    ) -> GetTableRecordExpirationConfigurationFluentBuilder<'_> {
        GetTableRecordExpirationConfigurationFluentBuilder::new(self)
    }

    /// テーブルのレコード有効期限設定を設定する
    pub fn put_table_record_expiration_configuration(
        &self,
    ) -> PutTableRecordExpirationConfigurationFluentBuilder<'_> {
        PutTableRecordExpirationConfigurationFluentBuilder::new(self)
    }

    /// テーブルのレコード有効期限ジョブの状態を取得する
    pub fn get_table_record_expiration_job_status(
        &self,
    ) -> GetTableRecordExpirationJobStatusFluentBuilder<'_> {
        GetTableRecordExpirationJobStatusFluentBuilder::new(self)
    }

    /// テーブルバケットのレプリケーション設定を取得する
    pub fn get_table_bucket_replication(&self) -> GetTableBucketReplicationFluentBuilder<'_> {
        GetTableBucketReplicationFluentBuilder::new(self)
    }

    /// テーブルバケットのレプリケーション設定を設定する
    pub fn put_table_bucket_replication(&self) -> PutTableBucketReplicationFluentBuilder<'_> {
        PutTableBucketReplicationFluentBuilder::new(self)
    }

    /// テーブルバケットのレプリケーション設定を削除する
    pub fn delete_table_bucket_replication(&self) -> DeleteTableBucketReplicationFluentBuilder<'_> {
        DeleteTableBucketReplicationFluentBuilder::new(self)
    }

    /// テーブルのレプリケーション設定を取得する
    pub fn get_table_replication(&self) -> GetTableReplicationFluentBuilder<'_> {
        GetTableReplicationFluentBuilder::new(self)
    }

    /// テーブルのレプリケーション設定を設定する
    pub fn put_table_replication(&self) -> PutTableReplicationFluentBuilder<'_> {
        PutTableReplicationFluentBuilder::new(self)
    }

    /// テーブルのレプリケーション設定を削除する
    pub fn delete_table_replication(&self) -> DeleteTableReplicationFluentBuilder<'_> {
        DeleteTableReplicationFluentBuilder::new(self)
    }

    /// テーブルのレプリケーション状態を取得する
    pub fn get_table_replication_status(&self) -> GetTableReplicationStatusFluentBuilder<'_> {
        GetTableReplicationStatusFluentBuilder::new(self)
    }
}
