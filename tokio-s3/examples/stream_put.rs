//! PutObject のストリーミング送信を試すサンプル
//!
//! 環境変数:
//! - `AWS_ACCESS_KEY_ID`
//! - `AWS_SECRET_ACCESS_KEY`
//! - `AWS_ENDPOINT_URL_S3`
//! - `S3_BUCKET`
//! - `S3_KEY`
//! - `S3_FILE`
//! - `S3_IGNORE_CERT_CHECK` (`1` で TLS 証明書の検証を無視する)

use std::time::SystemTime;

use shiguredo_s3::{Config as CoreConfig, Credentials};
use shiguredo_tokio_s3::{Client, Config};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let access_key = std::env::var("AWS_ACCESS_KEY_ID")?;
    let secret_key = std::env::var("AWS_SECRET_ACCESS_KEY")?;
    let endpoint = std::env::var("AWS_ENDPOINT_URL_S3")?;
    let bucket = std::env::var("S3_BUCKET")?;
    let key = std::env::var("S3_KEY")?;
    let path = std::env::var("S3_FILE")?;
    let ignore_cert_check = std::env::var("S3_IGNORE_CERT_CHECK")
        .map(|value| value == "1")
        .unwrap_or(false);

    let content_length = tokio::fs::metadata(&path).await?.len();
    let core_config = CoreConfig::builder()
        .region("us-east-1")
        .credentials_provider(Credentials::new(
            access_key, secret_key, None, None, "example",
        ))
        .endpoint(endpoint)
        .force_path_style(true)
        .build()?;
    let client = Client::from_conf(
        Config::builder()
            .s3(core_config)
            .ignore_cert_check(ignore_cert_check)
            .build()?,
    )?;

    let request = client
        .core()
        .put_object()
        .bucket(bucket)
        .key(key)
        .stream(content_length)
        .build_request(SystemTime::now())?;
    let mut file = tokio::fs::File::open(path).await?;
    let response = client.execute_streaming(request, &mut file).await?;
    println!(
        "status={} etag={:?}",
        response.status_code,
        response.get_header("etag")
    );
    Ok(())
}
