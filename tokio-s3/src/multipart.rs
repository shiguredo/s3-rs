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
use shiguredo_s3::{ChecksumAlgorithm, ObjectCannedAcl, ServerSideEncryption, StorageClass};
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
    acl: Option<ObjectCannedAcl>,
    cache_control: Option<String>,
    content_disposition: Option<String>,
    content_encoding: Option<String>,
    content_language: Option<String>,
    expires: Option<String>,
    metadata: Vec<(String, String)>,
    storage_class: Option<StorageClass>,
    server_side_encryption: Option<ServerSideEncryption>,
    ssekms_key_id: Option<String>,
    sse_customer_algorithm: Option<String>,
    sse_customer_key: Option<String>,
    checksum_algorithm: Option<ChecksumAlgorithm>,
}

impl Default for MultipartUploadOptions {
    fn default() -> Self {
        Self {
            part_size: DEFAULT_PART_SIZE,
            concurrency: DEFAULT_CONCURRENCY,
            content_type: None,
            acl: None,
            cache_control: None,
            content_disposition: None,
            content_encoding: None,
            content_language: None,
            expires: None,
            metadata: Vec::new(),
            storage_class: None,
            server_side_encryption: None,
            ssekms_key_id: None,
            sse_customer_algorithm: None,
            sse_customer_key: None,
            checksum_algorithm: None,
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

    /// オブジェクトの ACL を設定する
    pub fn acl(mut self, acl: ObjectCannedAcl) -> Self {
        self.acl = Some(acl);
        self
    }

    /// Cache-Control ヘッダーを設定する
    pub fn cache_control(mut self, cache_control: impl Into<String>) -> Self {
        self.cache_control = Some(cache_control.into());
        self
    }

    /// Content-Disposition ヘッダーを設定する
    pub fn content_disposition(mut self, content_disposition: impl Into<String>) -> Self {
        self.content_disposition = Some(content_disposition.into());
        self
    }

    /// Content-Encoding ヘッダーを設定する
    pub fn content_encoding(mut self, content_encoding: impl Into<String>) -> Self {
        self.content_encoding = Some(content_encoding.into());
        self
    }

    /// Content-Language ヘッダーを設定する
    pub fn content_language(mut self, content_language: impl Into<String>) -> Self {
        self.content_language = Some(content_language.into());
        self
    }

    /// Expires ヘッダーを設定する
    pub fn expires(mut self, expires: impl Into<String>) -> Self {
        self.expires = Some(expires.into());
        self
    }

    /// ユーザーメタデータを追加する
    pub fn metadata(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.push((key.into(), value.into()));
        self
    }

    /// ストレージクラスを設定する
    pub fn storage_class(mut self, storage_class: StorageClass) -> Self {
        self.storage_class = Some(storage_class);
        self
    }

    /// サーバー側暗号化を設定する
    pub fn server_side_encryption(mut self, server_side_encryption: ServerSideEncryption) -> Self {
        self.server_side_encryption = Some(server_side_encryption);
        self
    }

    /// SSE-KMS のキー ID を設定する
    pub fn ssekms_key_id(mut self, ssekms_key_id: impl Into<String>) -> Self {
        self.ssekms_key_id = Some(ssekms_key_id.into());
        self
    }

    /// SSE-C のアルゴリズムを設定する
    pub fn sse_customer_algorithm(mut self, sse_customer_algorithm: impl Into<String>) -> Self {
        self.sse_customer_algorithm = Some(sse_customer_algorithm.into());
        self
    }

    /// SSE-C のキーを設定する
    pub fn sse_customer_key(mut self, sse_customer_key: impl Into<String>) -> Self {
        self.sse_customer_key = Some(sse_customer_key.into());
        self
    }

    /// チェックサムアルゴリズムを設定する
    pub fn checksum_algorithm(mut self, checksum_algorithm: ChecksumAlgorithm) -> Self {
        self.checksum_algorithm = Some(checksum_algorithm);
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

    /// PutObject ビルダーへオプションを適用する
    fn apply_to_put<'a>(
        &self,
        mut builder: PutObjectFluentBuilder<'a>,
    ) -> PutObjectFluentBuilder<'a> {
        if let Some(ref content_type) = self.content_type {
            builder = builder.content_type(content_type);
        }
        if let Some(ref acl) = self.acl {
            builder = builder.acl(acl.clone());
        }
        if let Some(ref cache_control) = self.cache_control {
            builder = builder.cache_control(cache_control);
        }
        if let Some(ref content_disposition) = self.content_disposition {
            builder = builder.content_disposition(content_disposition);
        }
        if let Some(ref content_encoding) = self.content_encoding {
            builder = builder.content_encoding(content_encoding);
        }
        if let Some(ref content_language) = self.content_language {
            builder = builder.content_language(content_language);
        }
        if let Some(ref expires) = self.expires {
            builder = builder.expires(expires);
        }
        for (key, value) in &self.metadata {
            builder = builder.metadata(key, value);
        }
        if let Some(ref storage_class) = self.storage_class {
            builder = builder.storage_class(storage_class.clone());
        }
        if let Some(ref server_side_encryption) = self.server_side_encryption {
            builder = builder.server_side_encryption(server_side_encryption.clone());
        }
        if let Some(ref ssekms_key_id) = self.ssekms_key_id {
            builder = builder.ssekms_key_id(ssekms_key_id);
        }
        if let Some(ref algorithm) = self.sse_customer_algorithm {
            builder = builder.sse_customer_algorithm(algorithm);
        }
        if let Some(ref key) = self.sse_customer_key {
            builder = builder.sse_customer_key(key);
        }
        if let Some(ref checksum_algorithm) = self.checksum_algorithm {
            builder = builder.checksum_algorithm(checksum_algorithm.clone());
        }
        builder
    }

    /// CreateMultipartUpload ビルダーへオプションを適用する
    fn apply_to_create<'a>(
        &self,
        mut builder: CreateMultipartUploadFluentBuilder<'a>,
    ) -> CreateMultipartUploadFluentBuilder<'a> {
        if let Some(ref content_type) = self.content_type {
            builder = builder.content_type(content_type);
        }
        if let Some(ref acl) = self.acl {
            builder = builder.acl(acl.clone());
        }
        if let Some(ref cache_control) = self.cache_control {
            builder = builder.cache_control(cache_control);
        }
        if let Some(ref content_disposition) = self.content_disposition {
            builder = builder.content_disposition(content_disposition);
        }
        if let Some(ref content_encoding) = self.content_encoding {
            builder = builder.content_encoding(content_encoding);
        }
        if let Some(ref content_language) = self.content_language {
            builder = builder.content_language(content_language);
        }
        if let Some(ref expires) = self.expires {
            builder = builder.expires(expires);
        }
        for (key, value) in &self.metadata {
            builder = builder.metadata(key, value);
        }
        if let Some(ref storage_class) = self.storage_class {
            builder = builder.storage_class(storage_class.clone());
        }
        if let Some(ref server_side_encryption) = self.server_side_encryption {
            builder = builder.server_side_encryption(server_side_encryption.clone());
        }
        if let Some(ref ssekms_key_id) = self.ssekms_key_id {
            builder = builder.ssekms_key_id(ssekms_key_id);
        }
        if let Some(ref algorithm) = self.sse_customer_algorithm {
            builder = builder.sse_customer_algorithm(algorithm);
        }
        if let Some(ref key) = self.sse_customer_key {
            builder = builder.sse_customer_key(key);
        }
        if let Some(ref checksum_algorithm) = self.checksum_algorithm {
            builder = builder.checksum_algorithm(checksum_algorithm.clone());
        }
        builder
    }

    /// UploadPart ビルダーへオプションを適用する
    fn apply_to_upload_part<'a>(
        &self,
        mut builder: UploadPartFluentBuilder<'a>,
    ) -> UploadPartFluentBuilder<'a> {
        if let Some(ref algorithm) = self.sse_customer_algorithm {
            builder = builder.sse_customer_algorithm(algorithm);
        }
        if let Some(ref key) = self.sse_customer_key {
            builder = builder.sse_customer_key(key);
        }
        if let Some(ref checksum_algorithm) = self.checksum_algorithm {
            builder = builder.checksum_algorithm(checksum_algorithm.clone());
        }
        builder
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
        let builder = options.apply_to_put(
            self.core()
                .put_object()
                .bucket(bucket)
                .key(key)
                .body(Vec::new()),
        );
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
        let builder = options.apply_to_create(
            self.core()
                .create_multipart_upload()
                .bucket(bucket)
                .key(key),
        );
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
            let options = options.clone();
            join_set.spawn(async move {
                let builder = options.apply_to_upload_part(
                    client
                        .core()
                        .upload_part()
                        .bucket(&bucket)
                        .key(&key)
                        .upload_id(&upload_id)
                        .part_number(part_number)
                        .body(data),
                );
                let request = builder.build_request(SystemTime::now())?;
                let response = client.execute(request).await?;
                let output = UploadPartFluentBuilder::parse_response(&response)?;
                let checksum_algorithm = options.checksum_algorithm.as_ref();
                let crc32 = matches!(checksum_algorithm, Some(ChecksumAlgorithm::Crc32));
                let crc32_c = matches!(checksum_algorithm, Some(ChecksumAlgorithm::Crc32C));
                let crc64_nvme = matches!(checksum_algorithm, Some(ChecksumAlgorithm::Crc64Nvme));
                let sha1 = matches!(checksum_algorithm, Some(ChecksumAlgorithm::Sha1));
                let sha256 = matches!(checksum_algorithm, Some(ChecksumAlgorithm::Sha256));
                Ok::<CompletedPart, Error>(CompletedPart {
                    e_tag: output.e_tag,
                    part_number: Some(part_number),
                    checksum_crc32: crc32.then_some(output.checksum_crc32).flatten(),
                    checksum_crc32_c: crc32_c.then_some(output.checksum_crc32_c).flatten(),
                    checksum_crc64_nvme: crc64_nvme.then_some(output.checksum_crc64_nvme).flatten(),
                    checksum_sha1: sha1.then_some(output.checksum_sha1).flatten(),
                    checksum_sha256: sha256.then_some(output.checksum_sha256).flatten(),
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

#[cfg(test)]
mod option_tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    /// テスト用のコアクライアントを作る
    fn build_client() -> shiguredo_s3::Client {
        let config = shiguredo_s3::Config::builder()
            .region("us-east-1")
            .credentials_provider(shiguredo_s3::Credentials::new(
                "access", "secret", None, None, "test",
            ))
            .endpoint("http://127.0.0.1:9000")
            .force_path_style(true)
            .build()
            .expect("テスト用の設定の構築に成功すること");
        shiguredo_s3::Client::from_conf(config)
    }

    /// リクエストヘッダーを取得する
    fn header<'a>(request: &'a shiguredo_s3::S3Request, name: &str) -> Option<&'a str> {
        request
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// すべてのアップロード用オプションを作る
    fn build_options() -> MultipartUploadOptions {
        MultipartUploadOptions::new()
            .content_type("text/plain")
            .acl(ObjectCannedAcl::Private)
            .cache_control("no-cache")
            .content_disposition("inline")
            .content_encoding("gzip")
            .content_language("ja")
            .expires("Wed, 21 Oct 2015 07:28:00 GMT")
            .metadata("foo", "bar")
            .storage_class(StorageClass::StandardIa)
            .server_side_encryption(ServerSideEncryption::Aes256)
            .ssekms_key_id("kms-key")
            .sse_customer_algorithm("AES256")
            .sse_customer_key("MDEyMzQ1Njc4OWFiY2RlZg==")
            .checksum_algorithm(ChecksumAlgorithm::Crc32)
    }

    /// マルチパート開始リクエストへオプションが反映されること
    #[test]
    fn test_options_apply_to_create_multipart_upload() {
        let client = build_client();
        let request = build_options()
            .apply_to_create(client.create_multipart_upload().bucket("bucket").key("key"))
            .build_request(UNIX_EPOCH + Duration::from_secs(1_369_353_600))
            .expect("マルチパート開始リクエストの構築に成功すること");

        assert_eq!(header(&request, "content-type"), Some("text/plain"));
        assert_eq!(header(&request, "x-amz-acl"), Some("private"));
        assert_eq!(header(&request, "cache-control"), Some("no-cache"));
        assert_eq!(header(&request, "content-disposition"), Some("inline"));
        assert_eq!(header(&request, "content-encoding"), Some("gzip"));
        assert_eq!(header(&request, "content-language"), Some("ja"));
        assert_eq!(
            header(&request, "expires"),
            Some("Wed, 21 Oct 2015 07:28:00 GMT")
        );
        assert_eq!(header(&request, "x-amz-meta-foo"), Some("bar"));
        assert_eq!(header(&request, "x-amz-storage-class"), Some("STANDARD_IA"));
        assert_eq!(
            header(&request, "x-amz-server-side-encryption"),
            Some("AES256")
        );
        assert_eq!(
            header(&request, "x-amz-server-side-encryption-customer-algorithm"),
            Some("AES256")
        );
        assert_eq!(header(&request, "x-amz-checksum-algorithm"), Some("CRC32"));
    }

    /// パート送信リクエストへ SSE-C とチェックサムが反映されること
    #[test]
    fn test_options_apply_to_upload_part() {
        let client = build_client();
        let request = build_options()
            .apply_to_upload_part(
                client
                    .upload_part()
                    .bucket("bucket")
                    .key("key")
                    .upload_id("upload-1")
                    .part_number(1)
                    .body(vec![1, 2, 3]),
            )
            .build_request(UNIX_EPOCH + Duration::from_secs(1_369_353_600))
            .expect("パート送信リクエストの構築に成功すること");

        assert_eq!(
            header(&request, "x-amz-server-side-encryption-customer-algorithm"),
            Some("AES256")
        );
        assert_eq!(
            header(&request, "x-amz-sdk-checksum-algorithm"),
            Some("CRC32")
        );
    }

    /// 空オブジェクトの PutObject へオプションが反映されること
    #[test]
    fn test_options_apply_to_put_object() {
        let client = build_client();
        let request = build_options()
            .apply_to_put(
                client
                    .put_object()
                    .bucket("bucket")
                    .key("key")
                    .body(Vec::new()),
            )
            .build_request(UNIX_EPOCH + Duration::from_secs(1_369_353_600))
            .expect("PutObject リクエストの構築に成功すること");

        assert_eq!(header(&request, "content-type"), Some("text/plain"));
        assert_eq!(header(&request, "x-amz-meta-foo"), Some("bar"));
        assert_eq!(header(&request, "x-amz-acl"), Some("private"));
        assert_eq!(
            header(&request, "x-amz-server-side-encryption"),
            Some("AES256")
        );
    }
}
