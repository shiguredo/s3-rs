//! 高水準マルチパートアップロード
//!
//! `AsyncRead` からデータを読み込み、S3 のマルチパートアップロードを
//! パート分割・並列送信・失敗時の中断まで含めて実行する。

use std::time::SystemTime;

use shiguredo_s3::api::{
    CompleteMultipartUploadFluentBuilder, CreateMultipartUploadFluentBuilder,
    PutObjectFluentBuilder, UploadPartFluentBuilder,
};
use shiguredo_s3::types::{
    CompleteMultipartUploadOutput, CompletedMultipartUpload, CompletedPart, PutObjectOutput,
};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::task::JoinSet;

use crate::client::Client;
use crate::error::Error;

/// S3 の最小パートサイズ (5 MiB)
pub const MIN_PART_SIZE: usize = 5 * 1024 * 1024;
/// 既定のパートサイズ (16 MiB)
pub const DEFAULT_PART_SIZE: usize = 16 * 1024 * 1024;
/// 既定の並行数
pub const DEFAULT_CONCURRENCY: usize = 12;
/// S3 の最大パート数
const MAX_PARTS: u64 = 10_000;
/// S3 の最大パートサイズ (5 GiB)
const MAX_PART_SIZE: u64 = 5 * 1024 * 1024 * 1024;

/// マルチパートアップロードの設定
#[derive(Debug, Clone)]
pub struct MultipartUploadOptions {
    part_size: usize,
    concurrency: usize,
    content_type: Option<String>,
}

impl Default for MultipartUploadOptions {
    fn default() -> Self {
        Self {
            part_size: DEFAULT_PART_SIZE,
            concurrency: DEFAULT_CONCURRENCY,
            content_type: None,
        }
    }
}

impl MultipartUploadOptions {
    /// 既定値で設定を作る
    pub fn new() -> Self {
        Self::default()
    }

    /// パートサイズを設定する
    ///
    /// 5 MiB 以上、5 GiB 以下である必要がある。
    pub fn part_size(mut self, part_size: usize) -> Self {
        self.part_size = part_size;
        self
    }

    /// 同時に送信するパート数を設定する
    pub fn concurrency(mut self, concurrency: usize) -> Self {
        self.concurrency = concurrency;
        self
    }

    /// CreateMultipartUpload に設定する Content-Type
    pub fn content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into());
        self
    }

    /// パートサイズを返す
    pub(crate) fn part_size_value(&self) -> usize {
        self.part_size
    }

    /// 並行数を返す
    pub(crate) fn concurrency_value(&self) -> usize {
        self.concurrency
    }

    /// Content-Type を返す
    pub(crate) fn content_type_value(&self) -> Option<&str> {
        self.content_type.as_deref()
    }
}

impl Client {
    /// `AsyncRead` から読み込んでマルチパートアップロードする
    ///
    /// パートは設定された並行数まで同時に送信する。各パートは
    /// `concurrency * part_size` を上限にメモリへ読み込む。
    /// 失敗時は `AbortMultipartUpload` を試みる。
    ///
    /// Content-Length が 0 の場合は通常の PutObject を使う。
    pub async fn upload_multipart<R: AsyncRead + Unpin>(
        &self,
        bucket: impl Into<String>,
        key: impl Into<String>,
        reader: &mut R,
        content_length: u64,
        options: &MultipartUploadOptions,
    ) -> Result<PutObjectOutput, Error> {
        let bucket = bucket.into();
        let key = key.into();
        validate_options(content_length, options)?;

        if content_length == 0 {
            return self.put_empty_object(&bucket, &key, options).await;
        }

        let upload_id = self.create_multipart_upload(&bucket, &key, options).await?;

        match self
            .upload_parts(&bucket, &key, &upload_id, reader, content_length, options)
            .await
        {
            Ok(parts) => match self
                .complete_multipart_upload(&bucket, &key, &upload_id, parts)
                .await
            {
                Ok(output) => Ok(into_put_object_output(output)),
                Err(error) => {
                    self.abort_multipart_upload(&bucket, &key, &upload_id).await;
                    Err(error)
                }
            },
            Err(error) => {
                self.abort_multipart_upload(&bucket, &key, &upload_id).await;
                Err(error)
            }
        }
    }

    /// 空のオブジェクトを PutObject で作成する
    async fn put_empty_object(
        &self,
        bucket: &str,
        key: &str,
        options: &MultipartUploadOptions,
    ) -> Result<PutObjectOutput, Error> {
        let mut builder = self
            .core()
            .put_object()
            .bucket(bucket)
            .key(key)
            .body(Vec::new());
        if let Some(content_type) = options.content_type_value() {
            builder = builder.content_type(content_type);
        }
        let request = builder.build_request(SystemTime::now())?;
        let response = self.execute(request).await?;
        Ok(PutObjectFluentBuilder::parse_response(&response)?)
    }

    /// マルチパートアップロードを開始する
    async fn create_multipart_upload(
        &self,
        bucket: &str,
        key: &str,
        options: &MultipartUploadOptions,
    ) -> Result<String, Error> {
        let mut builder = self
            .core()
            .create_multipart_upload()
            .bucket(bucket)
            .key(key);
        if let Some(content_type) = options.content_type_value() {
            builder = builder.content_type(content_type);
        }
        let request = builder.build_request(SystemTime::now())?;
        let response = self.execute(request).await?;
        let output = CreateMultipartUploadFluentBuilder::parse_response(&response)?;
        output
            .upload_id
            .ok_or_else(|| Error::Config("CreateMultipartUpload returned no upload_id".to_string()))
    }

    /// パートを並行アップロードする
    async fn upload_parts<R: AsyncRead + Unpin>(
        &self,
        bucket: &str,
        key: &str,
        upload_id: &str,
        reader: &mut R,
        content_length: u64,
        options: &MultipartUploadOptions,
    ) -> Result<Vec<CompletedPart>, Error> {
        let part_size = options.part_size_value();
        let concurrency = options.concurrency_value();
        let mut join_set = JoinSet::new();
        let mut completed_parts = Vec::new();
        let mut remaining = content_length;
        let mut part_number = 1i32;

        while remaining > 0 {
            let length = remaining.min(part_size as u64) as usize;
            let mut data = vec![0u8; length];
            reader.read_exact(&mut data).await?;
            remaining -= length as u64;

            let client = self.clone();
            let bucket = bucket.to_string();
            let key = key.to_string();
            let upload_id = upload_id.to_string();
            join_set.spawn(async move {
                let request = client
                    .core()
                    .upload_part()
                    .bucket(&bucket)
                    .key(&key)
                    .upload_id(&upload_id)
                    .part_number(part_number)
                    .body(data)
                    .build_request(SystemTime::now())?;
                let response = client.execute(request).await?;
                let output = UploadPartFluentBuilder::parse_response(&response)?;
                Ok::<CompletedPart, Error>(CompletedPart {
                    e_tag: output.e_tag,
                    part_number: Some(part_number),
                    checksum_crc32: None,
                    checksum_crc32_c: None,
                    checksum_crc64_nvme: None,
                    checksum_sha1: None,
                    checksum_sha256: None,
                })
            });

            part_number += 1;
            if join_set.len() >= concurrency {
                completed_parts.push(join_next(&mut join_set).await?);
            }
        }

        while !join_set.is_empty() {
            completed_parts.push(join_next(&mut join_set).await?);
        }
        completed_parts.sort_by_key(|part| part.part_number);
        Ok(completed_parts)
    }

    /// マルチパートアップロードを完了する
    async fn complete_multipart_upload(
        &self,
        bucket: &str,
        key: &str,
        upload_id: &str,
        parts: Vec<CompletedPart>,
    ) -> Result<CompleteMultipartUploadOutput, Error> {
        let request = self
            .core()
            .complete_multipart_upload()
            .bucket(bucket)
            .key(key)
            .upload_id(upload_id)
            .multipart_upload(CompletedMultipartUpload { parts: Some(parts) })
            .build_request(SystemTime::now())?;
        let response = self.execute(request).await?;
        Ok(CompleteMultipartUploadFluentBuilder::parse_response(
            &response,
        )?)
    }

    /// マルチパートアップロードを中断する
    ///
    /// 中断自体のエラーは呼び出し元のエラーを優先するため無視する。
    async fn abort_multipart_upload(&self, bucket: &str, key: &str, upload_id: &str) {
        let Ok(request) = self
            .core()
            .abort_multipart_upload()
            .bucket(bucket)
            .key(key)
            .upload_id(upload_id)
            .build_request(SystemTime::now())
        else {
            return;
        };
        let _ = self.execute(request).await;
    }
}

/// 設定値を検証する
fn validate_options(content_length: u64, options: &MultipartUploadOptions) -> Result<(), Error> {
    let part_size = options.part_size_value();
    if part_size < MIN_PART_SIZE {
        return Err(Error::Config(format!(
            "part_size must be at least {MIN_PART_SIZE} bytes"
        )));
    }
    if part_size as u64 > MAX_PART_SIZE {
        return Err(Error::Config(format!(
            "part_size must be at most {MAX_PART_SIZE} bytes"
        )));
    }
    if options.concurrency_value() == 0 {
        return Err(Error::Config(
            "concurrency must be greater than zero".to_string(),
        ));
    }
    if content_length > 0 {
        let parts = content_length.div_ceil(part_size as u64);
        if parts > MAX_PARTS {
            return Err(Error::Config(format!(
                "multipart upload requires {parts} parts, but S3 allows at most {MAX_PARTS}"
            )));
        }
    }
    Ok(())
}

/// JoinSet から 1 パート分の結果を取り出す
async fn join_next(
    join_set: &mut JoinSet<Result<CompletedPart, Error>>,
) -> Result<CompletedPart, Error> {
    match join_set.join_next().await {
        Some(Ok(result)) => result,
        Some(Err(error)) => Err(Error::Config(format!(
            "multipart upload task failed: {error}"
        ))),
        None => Err(Error::Config(
            "multipart upload task set became empty".to_string(),
        )),
    }
}

/// CompleteMultipartUploadOutput を PutObjectOutput に変換する
fn into_put_object_output(output: CompleteMultipartUploadOutput) -> PutObjectOutput {
    PutObjectOutput {
        e_tag: output.e_tag,
        version_id: output.version_id,
        expiration: output.expiration,
        server_side_encryption: output.server_side_encryption,
        sse_customer_algorithm: None,
        sse_customer_key_md5: None,
        ssekms_key_id: output.ssekms_key_id,
        bucket_key_enabled: output.bucket_key_enabled,
        request_charged: output.request_charged,
        checksum_crc32: output.checksum_crc32,
        checksum_crc32_c: output.checksum_crc32_c,
        checksum_crc64_nvme: output.checksum_crc64_nvme,
        checksum_sha1: output.checksum_sha1,
        checksum_sha256: output.checksum_sha256,
        checksum_type: output.checksum_type,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// パートサイズが小さすぎる設定を拒否すること
    #[test]
    fn test_rejects_small_part_size() {
        let options = MultipartUploadOptions::new().part_size(MIN_PART_SIZE - 1);
        assert!(validate_options(1, &options).is_err());
    }

    /// 並行数 0 の設定を拒否すること
    #[test]
    fn test_rejects_zero_concurrency() {
        let options = MultipartUploadOptions::new().concurrency(0);
        assert!(validate_options(1, &options).is_err());
    }

    /// パート数が上限を超える設定を拒否すること
    #[test]
    fn test_rejects_too_many_parts() {
        let options = MultipartUploadOptions::new().part_size(MIN_PART_SIZE);
        let content_length = (MAX_PARTS + 1) * MIN_PART_SIZE as u64;
        assert!(validate_options(content_length, &options).is_err());
    }

    /// 既定値が有効であること
    #[test]
    fn test_default_options_are_valid() {
        assert!(validate_options(1024, &MultipartUploadOptions::new()).is_ok());
    }
}
