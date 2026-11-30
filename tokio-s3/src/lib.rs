//! Tokio ベースの Amazon S3 クライアント
//!
//! `shiguredo_s3` の Sans I/O なリクエスト構築とレスポンス解析を、
//! Tokio の TCP / TLS で駆動する。`shiguredo_s3` の型は re-export しない。
//! 利用者は両方のクレートを直接使う。

mod client;
mod config;
mod error;
pub mod multipart;
mod pool;
mod retry;
mod stream;
mod tls;
mod transport;

pub use client::Client;
pub use config::{Config, ConfigBuilder, TlsConfig};
pub use error::Error;
pub use stream::{GetObjectResponse, GetObjectStream};
