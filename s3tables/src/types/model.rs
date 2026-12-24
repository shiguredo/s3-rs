//! リクエストとレスポンスで共有する構造体を定義するモジュール

use std::time::SystemTime;

use nojson::{DisplayJson, JsonFormatter};

use crate::error::Error;

use super::enums::{ReplicationStatus, SseAlgorithm, StorageClass};

/// テーブルバケットまたはテーブルの暗号化設定
///
/// 仕様: `api/API_s3Buckets_EncryptionConfiguration.md`。
/// `sseAlgorithm` が `aws:kms` のとき、`kmsKeyArn` は必須である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptionConfiguration {
    /// サーバー側暗号化アルゴリズム
    pub sse_algorithm: SseAlgorithm,
    /// SSE-KMS で使う KMS キーの ARN
    pub kms_key_arn: Option<String>,
}

impl EncryptionConfiguration {
    /// アルゴリズムだけを指定して作る
    pub fn new(sse_algorithm: SseAlgorithm) -> Self {
        Self {
            sse_algorithm,
            kms_key_arn: None,
        }
    }

    /// ビルダーを返す
    pub fn builder() -> EncryptionConfigurationBuilder {
        EncryptionConfigurationBuilder::default()
    }

    /// 暗号化アルゴリズムを返す
    pub fn sse_algorithm(&self) -> &SseAlgorithm {
        &self.sse_algorithm
    }

    /// KMS キーの ARN を返す
    pub fn kms_key_arn(&self) -> Option<&str> {
        self.kms_key_arn.as_deref()
    }
}

/// `EncryptionConfiguration` のビルダー
#[derive(Debug, Clone, Default)]
pub struct EncryptionConfigurationBuilder {
    sse_algorithm: Option<SseAlgorithm>,
    kms_key_arn: Option<String>,
}

impl EncryptionConfigurationBuilder {
    /// 暗号化アルゴリズムを指定する
    pub fn sse_algorithm(mut self, sse_algorithm: SseAlgorithm) -> Self {
        self.sse_algorithm = Some(sse_algorithm);
        self
    }

    /// 暗号化アルゴリズムを `Option` で指定する
    pub fn set_sse_algorithm(mut self, sse_algorithm: Option<SseAlgorithm>) -> Self {
        self.sse_algorithm = sse_algorithm;
        self
    }

    /// 設定済みの暗号化アルゴリズムを返す
    pub fn get_sse_algorithm(&self) -> &Option<SseAlgorithm> {
        &self.sse_algorithm
    }

    /// KMS キーの ARN を指定する
    pub fn kms_key_arn(mut self, arn: impl Into<String>) -> Self {
        self.kms_key_arn = Some(arn.into());
        self
    }

    /// KMS キーの ARN を `Option` で指定する
    pub fn set_kms_key_arn(mut self, arn: Option<String>) -> Self {
        self.kms_key_arn = arn;
        self
    }

    /// 設定済みの KMS キー ARN を返す
    pub fn get_kms_key_arn(&self) -> &Option<String> {
        &self.kms_key_arn
    }

    /// 設定を構築する
    ///
    /// `sse_algorithm` が無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<EncryptionConfiguration, Error> {
        let sse_algorithm = self
            .sse_algorithm
            .ok_or_else(|| Error::InvalidInput("sse_algorithm is required".to_string()))?;
        Ok(EncryptionConfiguration {
            sse_algorithm,
            kms_key_arn: self.kms_key_arn,
        })
    }
}

/// テーブルバケットまたはテーブルのストレージクラス
///
/// 仕様: `api/API_s3Buckets_StorageClassConfiguration.md`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageClassConfiguration {
    /// 適用するストレージクラス
    pub storage_class: StorageClass,
}

impl StorageClassConfiguration {
    /// ビルダーを返す
    pub fn builder() -> StorageClassConfigurationBuilder {
        StorageClassConfigurationBuilder::default()
    }

    /// ストレージクラスを返す
    pub fn storage_class(&self) -> &StorageClass {
        &self.storage_class
    }
}

/// `StorageClassConfiguration` のビルダー
#[derive(Debug, Clone, Default)]
pub struct StorageClassConfigurationBuilder {
    storage_class: Option<StorageClass>,
}

impl StorageClassConfigurationBuilder {
    /// ストレージクラスを指定する
    pub fn storage_class(mut self, storage_class: StorageClass) -> Self {
        self.storage_class = Some(storage_class);
        self
    }

    /// ストレージクラスを `Option` で指定する
    pub fn set_storage_class(mut self, storage_class: Option<StorageClass>) -> Self {
        self.storage_class = storage_class;
        self
    }

    /// 設定済みのストレージクラスを返す
    pub fn get_storage_class(&self) -> &Option<StorageClass> {
        &self.storage_class
    }

    /// 設定を構築する
    ///
    /// `storage_class` が無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<StorageClassConfiguration, Error> {
        let storage_class = self
            .storage_class
            .ok_or_else(|| Error::InvalidInput("storage_class is required".to_string()))?;
        Ok(StorageClassConfiguration { storage_class })
    }
}

/// レプリカテーブルの複製元
///
/// 仕様: `api/API_s3Buckets_ReplicationInformation.md`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicationInformation {
    /// 複製元テーブルの ARN
    pub source_table_arn: String,
}

impl ReplicationInformation {
    /// 複製元テーブルの ARN を返す
    pub fn source_table_arn(&self) -> &str {
        &self.source_table_arn
    }
}

/// S3 Tables が管理するテーブルの追加情報
///
/// 仕様: `api/API_s3Buckets_ManagedTableInformation.md`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedTableInformation {
    /// レプリカの場合の複製元
    pub replication_information: Option<ReplicationInformation>,
}

/// テーブルバケットのレプリケーション設定
///
/// 仕様: `api/API_s3Buckets_TableBucketReplicationConfiguration.md`。
/// `role` は IAM ロールの ARN、`rules` は要素数 1 個のルールの配列である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableBucketReplicationConfiguration {
    /// レプリケーションのために引き受ける IAM ロールの ARN
    pub role: String,
    /// どのテーブルをどこへレプリケーションするかのルール。要素数は 1
    pub rules: Vec<TableBucketReplicationRule>,
}

impl TableBucketReplicationConfiguration {
    /// ビルダーを返す
    pub fn builder() -> TableBucketReplicationConfigurationBuilder {
        TableBucketReplicationConfigurationBuilder::default()
    }
}

impl DisplayJson for TableBucketReplicationConfiguration {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member("role", &self.role)?;
            f.member(
                "rules",
                nojson::json(|f| {
                    f.array(|array| {
                        for rule in &self.rules {
                            array.element(rule)?;
                        }
                        Ok(())
                    })
                }),
            )
        })
    }
}

/// `TableBucketReplicationConfiguration` のビルダー
#[derive(Debug, Clone, Default)]
pub struct TableBucketReplicationConfigurationBuilder {
    role: Option<String>,
    rules: Option<Vec<TableBucketReplicationRule>>,
}

impl TableBucketReplicationConfigurationBuilder {
    /// IAM ロールの ARN を指定する
    pub fn role(mut self, role: impl Into<String>) -> Self {
        self.role = Some(role.into());
        self
    }

    /// IAM ロールの ARN を `Option` で指定する
    pub fn set_role(mut self, role: Option<String>) -> Self {
        self.role = role;
        self
    }

    /// 設定済みの IAM ロールの ARN を返す
    pub fn get_role(&self) -> &Option<String> {
        &self.role
    }

    /// ルールを 1 個追加する
    pub fn rules(mut self, rule: TableBucketReplicationRule) -> Self {
        self.rules.get_or_insert_with(Vec::new).push(rule);
        self
    }

    /// ルールの配列を置き換える
    pub fn set_rules(mut self, rules: Option<Vec<TableBucketReplicationRule>>) -> Self {
        self.rules = rules;
        self
    }

    /// 設定済みのルールの配列を返す
    pub fn get_rules(&self) -> &Option<Vec<TableBucketReplicationRule>> {
        &self.rules
    }

    /// 設定を構築する
    ///
    /// `role` と `rules` が無いときは `Error::InvalidInput` を返す。
    /// 要素数の検証は `build_request` で行う。
    pub fn build(self) -> Result<TableBucketReplicationConfiguration, Error> {
        let role = self
            .role
            .ok_or_else(|| Error::InvalidInput("role is required".to_string()))?;
        let rules = self
            .rules
            .ok_or_else(|| Error::InvalidInput("rules is required".to_string()))?;
        Ok(TableBucketReplicationConfiguration { role, rules })
    }
}

/// テーブルバケットのレプリケーションルール
///
/// 仕様: `api/API_s3Buckets_TableBucketReplicationRule.md`。
/// `destinations` は 1 個以上 5 個以下である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableBucketReplicationRule {
    /// レプリケーション先のテーブルバケット
    pub destinations: Vec<ReplicationDestination>,
}

impl TableBucketReplicationRule {
    /// ビルダーを返す
    pub fn builder() -> TableBucketReplicationRuleBuilder {
        TableBucketReplicationRuleBuilder::default()
    }
}

impl DisplayJson for TableBucketReplicationRule {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member(
                "destinations",
                nojson::json(|f| {
                    f.array(|array| {
                        for destination in &self.destinations {
                            array.element(destination)?;
                        }
                        Ok(())
                    })
                }),
            )
        })
    }
}

/// `TableBucketReplicationRule` のビルダー
#[derive(Debug, Clone, Default)]
pub struct TableBucketReplicationRuleBuilder {
    destinations: Option<Vec<ReplicationDestination>>,
}

impl TableBucketReplicationRuleBuilder {
    /// レプリケーション先を 1 個追加する
    pub fn destinations(mut self, destination: ReplicationDestination) -> Self {
        self.destinations
            .get_or_insert_with(Vec::new)
            .push(destination);
        self
    }

    /// レプリケーション先の配列を置き換える
    pub fn set_destinations(mut self, destinations: Option<Vec<ReplicationDestination>>) -> Self {
        self.destinations = destinations;
        self
    }

    /// 設定済みのレプリケーション先の配列を返す
    pub fn get_destinations(&self) -> &Option<Vec<ReplicationDestination>> {
        &self.destinations
    }

    /// 設定を構築する
    ///
    /// `destinations` が無いときは `Error::InvalidInput` を返す。
    /// 要素数の検証は `build_request` で行う。
    pub fn build(self) -> Result<TableBucketReplicationRule, Error> {
        let destinations = self
            .destinations
            .ok_or_else(|| Error::InvalidInput("destinations is required".to_string()))?;
        Ok(TableBucketReplicationRule { destinations })
    }
}

/// テーブルのレプリケーション設定
///
/// 仕様: `api/API_s3Buckets_TableReplicationConfiguration.md`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableReplicationConfiguration {
    /// レプリケーションのために引き受ける IAM ロールの ARN
    pub role: String,
    /// どのテーブルをどこへレプリケーションするかのルール。要素数は 1
    pub rules: Vec<TableReplicationRule>,
}

impl TableReplicationConfiguration {
    /// ビルダーを返す
    pub fn builder() -> TableReplicationConfigurationBuilder {
        TableReplicationConfigurationBuilder::default()
    }
}

impl DisplayJson for TableReplicationConfiguration {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member("role", &self.role)?;
            f.member(
                "rules",
                nojson::json(|f| {
                    f.array(|array| {
                        for rule in &self.rules {
                            array.element(rule)?;
                        }
                        Ok(())
                    })
                }),
            )
        })
    }
}

/// `TableReplicationConfiguration` のビルダー
#[derive(Debug, Clone, Default)]
pub struct TableReplicationConfigurationBuilder {
    role: Option<String>,
    rules: Option<Vec<TableReplicationRule>>,
}

impl TableReplicationConfigurationBuilder {
    /// IAM ロールの ARN を指定する
    pub fn role(mut self, role: impl Into<String>) -> Self {
        self.role = Some(role.into());
        self
    }

    /// IAM ロールの ARN を `Option` で指定する
    pub fn set_role(mut self, role: Option<String>) -> Self {
        self.role = role;
        self
    }

    /// 設定済みの IAM ロールの ARN を返す
    pub fn get_role(&self) -> &Option<String> {
        &self.role
    }

    /// ルールを 1 個追加する
    pub fn rules(mut self, rule: TableReplicationRule) -> Self {
        self.rules.get_or_insert_with(Vec::new).push(rule);
        self
    }

    /// ルールの配列を置き換える
    pub fn set_rules(mut self, rules: Option<Vec<TableReplicationRule>>) -> Self {
        self.rules = rules;
        self
    }

    /// 設定済みのルールの配列を返す
    pub fn get_rules(&self) -> &Option<Vec<TableReplicationRule>> {
        &self.rules
    }

    /// 設定を構築する
    ///
    /// `role` と `rules` が無いときは `Error::InvalidInput` を返す。
    /// 要素数の検証は `build_request` で行う。
    pub fn build(self) -> Result<TableReplicationConfiguration, Error> {
        let role = self
            .role
            .ok_or_else(|| Error::InvalidInput("role is required".to_string()))?;
        let rules = self
            .rules
            .ok_or_else(|| Error::InvalidInput("rules is required".to_string()))?;
        Ok(TableReplicationConfiguration { role, rules })
    }
}

/// テーブルのレプリケーションルール
///
/// 仕様: `api/API_s3Buckets_TableReplicationRule.md`。
/// `destinations` は 1 個以上 5 個以下である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableReplicationRule {
    /// レプリケーション先のテーブルバケット
    pub destinations: Vec<ReplicationDestination>,
}

impl TableReplicationRule {
    /// ビルダーを返す
    pub fn builder() -> TableReplicationRuleBuilder {
        TableReplicationRuleBuilder::default()
    }
}

impl DisplayJson for TableReplicationRule {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member(
                "destinations",
                nojson::json(|f| {
                    f.array(|array| {
                        for destination in &self.destinations {
                            array.element(destination)?;
                        }
                        Ok(())
                    })
                }),
            )
        })
    }
}

/// `TableReplicationRule` のビルダー
#[derive(Debug, Clone, Default)]
pub struct TableReplicationRuleBuilder {
    destinations: Option<Vec<ReplicationDestination>>,
}

impl TableReplicationRuleBuilder {
    /// レプリケーション先を 1 個追加する
    pub fn destinations(mut self, destination: ReplicationDestination) -> Self {
        self.destinations
            .get_or_insert_with(Vec::new)
            .push(destination);
        self
    }

    /// レプリケーション先の配列を置き換える
    pub fn set_destinations(mut self, destinations: Option<Vec<ReplicationDestination>>) -> Self {
        self.destinations = destinations;
        self
    }

    /// 設定済みのレプリケーション先の配列を返す
    pub fn get_destinations(&self) -> &Option<Vec<ReplicationDestination>> {
        &self.destinations
    }

    /// 設定を構築する
    ///
    /// `destinations` が無いときは `Error::InvalidInput` を返す。
    /// 要素数の検証は `build_request` で行う。
    pub fn build(self) -> Result<TableReplicationRule, Error> {
        let destinations = self
            .destinations
            .ok_or_else(|| Error::InvalidInput("destinations is required".to_string()))?;
        Ok(TableReplicationRule { destinations })
    }
}

/// レプリケーション先のテーブルバケット
///
/// 仕様: `api/API_s3Buckets_ReplicationDestination.md`。
/// JSON のメンバー名は `destinationTableBucketARN` と大文字の `ARN` で終わる。
/// aws-sdk-rust は `metrics` も持つが、一次資料に無いため送らない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicationDestination {
    /// レプリケーション先のテーブルバケットの ARN
    pub destination_table_bucket_arn: String,
}

impl ReplicationDestination {
    /// ビルダーを返す
    pub fn builder() -> ReplicationDestinationBuilder {
        ReplicationDestinationBuilder::default()
    }
}

impl DisplayJson for ReplicationDestination {
    fn fmt(&self, f: &mut JsonFormatter<'_, '_>) -> std::fmt::Result {
        f.object(|f| {
            f.member(
                "destinationTableBucketARN",
                &self.destination_table_bucket_arn,
            )
        })
    }
}

/// `ReplicationDestination` のビルダー
#[derive(Debug, Clone, Default)]
pub struct ReplicationDestinationBuilder {
    destination_table_bucket_arn: Option<String>,
}

impl ReplicationDestinationBuilder {
    /// レプリケーション先のテーブルバケットの ARN を指定する
    pub fn destination_table_bucket_arn(mut self, arn: impl Into<String>) -> Self {
        self.destination_table_bucket_arn = Some(arn.into());
        self
    }

    /// レプリケーション先のテーブルバケットの ARN を `Option` で指定する
    pub fn set_destination_table_bucket_arn(mut self, arn: Option<String>) -> Self {
        self.destination_table_bucket_arn = arn;
        self
    }

    /// 設定済みのレプリケーション先のテーブルバケットの ARN を返す
    pub fn get_destination_table_bucket_arn(&self) -> &Option<String> {
        &self.destination_table_bucket_arn
    }

    /// 設定を構築する
    ///
    /// `destination_table_bucket_arn` が無いときは `Error::InvalidInput` を返す。
    pub fn build(self) -> Result<ReplicationDestination, Error> {
        let destination_table_bucket_arn = self.destination_table_bucket_arn.ok_or_else(|| {
            Error::InvalidInput("destination_table_bucket_arn is required".to_string())
        })?;
        Ok(ReplicationDestination {
            destination_table_bucket_arn,
        })
    }
}

/// レプリケーション先の状態
///
/// 仕様: `api/API_s3Buckets_ReplicationDestinationStatusModel.md`。出力専用の型である。
/// JSON のメンバー名は設定側と異なり `destinationTableBucketArn` と小文字の `Arn` で終わる。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicationDestinationStatusModel {
    /// このレプリケーション先への現在の状態
    pub replication_status: ReplicationStatus,
    /// レプリケーション先のテーブルバケットの ARN
    pub destination_table_bucket_arn: String,
    /// レプリケーション先のテーブルの ARN
    pub destination_table_arn: Option<String>,
    /// このレプリケーション先への直近の成功した更新
    pub last_successful_replicated_update: Option<LastSuccessfulReplicatedUpdate>,
    /// レプリケーションが失敗した場合の失敗理由のメッセージ
    pub failure_message: Option<String>,
}

/// 直近の成功したレプリケーション更新
///
/// 仕様: `api/API_s3Buckets_LastSuccessfulReplicatedUpdate.md`。出力専用の型である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastSuccessfulReplicatedUpdate {
    /// 正常にレプリケーションされた metadata の S3 の位置
    pub metadata_location: String,
    /// レプリケーションの更新が完了した日時
    pub timestamp: SystemTime,
}
