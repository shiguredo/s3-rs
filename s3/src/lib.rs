//! Amazon S3 互換オブジェクトストレージ向けの Sans I/O クライアントライブラリ
//!
//! aws-sdk-rust スタイルの Fluent Builder API でリクエストを構築し、
//! レスポンスをパースする。ソケット I/O は利用者が行う。
//!
//! 署名計算とチェックサム計算には aws-lc-rs を使用する。

pub mod api;
mod checksum;
pub mod chunked;
mod client;
mod credential;
mod datetime;
mod error;
mod request;
mod signing;
pub mod types;
mod xml;

pub use api::{PresignedRequest, RequestBody, S3Request, S3Response, S3ResponseHead};
pub use client::{Client, Config, ConfigBuilder};
pub use credential::Credentials;
pub use error::{Error, s3_error_code};
pub use types::{
    ChecksumAlgorithm, ChecksumMode, CopyObjectResult, CreateBucketConfiguration, Delete,
    DeleteBuilder, EncodingType, ListObjectsOutput, MetadataDirective, ObjectCannedAcl,
    ObjectIdentifier, Owner, RestoreStatus, ServerSideEncryption, ServerSideEncryptionByDefault,
    ServerSideEncryptionRule, StorageClass, TaggingDirective, validate_imf_fixdate,
};
