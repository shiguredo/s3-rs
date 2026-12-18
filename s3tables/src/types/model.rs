//! リクエストとレスポンスで共有する構造体を定義するモジュール

use crate::error::Error;

use super::enums::{SseAlgorithm, StorageClass};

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
