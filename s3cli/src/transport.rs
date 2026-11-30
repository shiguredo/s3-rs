//! shiguredo_tokio_s3 を使った送信ヘルパー
//!
//! s3cli の各コマンドは、署名済みの `S3Request` をこのモジュール経由で送信する。

use std::error::Error as StdError;

use shiguredo_s3::{S3Request, S3Response};
use shiguredo_tokio_s3::Client;

/// s3cli が共有するトランスポート
pub(crate) type Transport = Client;

/// S3Request を送信して S3Response を返す
pub(crate) async fn execute(
    transport: &Transport,
    request: S3Request,
) -> Result<S3Response, Box<dyn StdError + Send + Sync>> {
    Ok(transport.execute(request).await?)
}

/// 送信とレスポンスのパースをまとめて行う
pub(crate) async fn send<T>(
    transport: &Transport,
    request: S3Request,
    parse: impl FnOnce(&S3Response) -> Result<T, shiguredo_s3::Error>,
) -> Result<T, Box<dyn StdError + Send + Sync>> {
    let response = execute(transport, request).await?;
    Ok(parse(&response)?)
}
