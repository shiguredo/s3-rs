//! GetObject API
//!
//! バケットからオブジェクトを取得する。
//! Range ヘッダーや PartNumber による部分取得にも対応。
//!
//! <https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetObject.html>

use crate::client::Client;
use crate::error::Error;
use std::time::SystemTime;

use crate::types::{ChecksumMode, GetObjectOutput};

use super::{
    S3Request, build_presigned_url, build_signed_request, parse_error_response, required,
    validate_part_number, validate_presign_expires,
};

pub struct GetObjectFluentBuilder<'a> {
    client: &'a Client,
    bucket: Option<String>,
    key: Option<String>,
    range: Option<String>,
    part_number: Option<i32>,
    if_match: Option<String>,
    if_none_match: Option<String>,
    if_modified_since: Option<SystemTime>,
    if_unmodified_since: Option<SystemTime>,
    sse_customer_algorithm: Option<String>,
    sse_customer_key: Option<String>,
    version_id: Option<String>,
    response_cache_control: Option<String>,
    response_content_disposition: Option<String>,
    response_content_encoding: Option<String>,
    response_content_language: Option<String>,
    response_content_type: Option<String>,
    response_expires: Option<String>,
    checksum_mode: Option<ChecksumMode>,
}

impl<'a> GetObjectFluentBuilder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            bucket: None,
            key: None,
            range: None,
            part_number: None,
            if_match: None,
            if_none_match: None,
            if_modified_since: None,
            if_unmodified_since: None,
            sse_customer_algorithm: None,
            sse_customer_key: None,
            version_id: None,
            response_cache_control: None,
            response_content_disposition: None,
            response_content_encoding: None,
            response_content_language: None,
            response_content_type: None,
            response_expires: None,
            checksum_mode: None,
        }
    }

    pub fn bucket(mut self, bucket: impl Into<String>) -> Self {
        self.bucket = Some(bucket.into());
        self
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Range ヘッダーを指定する (例: "bytes=0-999")
    pub fn range(mut self, range: impl Into<String>) -> Self {
        self.range = Some(range.into());
        self
    }

    pub fn set_range(mut self, input: Option<String>) -> Self {
        self.range = input;
        self
    }

    /// マルチパートアップロードされたオブジェクトの特定パートを取得する
    pub fn part_number(mut self, part_number: i32) -> Self {
        self.part_number = Some(part_number);
        self
    }

    pub fn set_part_number(mut self, input: Option<i32>) -> Self {
        self.part_number = input;
        self
    }

    /// ETag が一致する場合のみオブジェクトを返す
    ///
    /// 不一致の場合は 412 Precondition Failed が返される。
    pub fn if_match(mut self, e_tag: impl Into<String>) -> Self {
        self.if_match = Some(e_tag.into());
        self
    }

    pub fn set_if_match(mut self, input: Option<String>) -> Self {
        self.if_match = input;
        self
    }

    /// ETag が異なる場合のみオブジェクトを返す
    ///
    /// 一致する場合は 304 Not Modified が返される。
    pub fn if_none_match(mut self, e_tag: impl Into<String>) -> Self {
        self.if_none_match = Some(e_tag.into());
        self
    }

    pub fn set_if_none_match(mut self, input: Option<String>) -> Self {
        self.if_none_match = input;
        self
    }

    /// 指定日時以降に変更されている場合のみオブジェクトを返す
    ///
    /// 変更されていない場合は 304 Not Modified が返される。
    pub fn if_modified_since(mut self, input: SystemTime) -> Self {
        self.if_modified_since = Some(input);
        self
    }

    pub fn set_if_modified_since(mut self, input: Option<SystemTime>) -> Self {
        self.if_modified_since = input;
        self
    }

    /// 指定日時以降に変更されていない場合のみオブジェクトを返す
    ///
    /// 変更されている場合は 412 Precondition Failed が返される。
    pub fn if_unmodified_since(mut self, input: SystemTime) -> Self {
        self.if_unmodified_since = Some(input);
        self
    }

    pub fn set_if_unmodified_since(mut self, input: Option<SystemTime>) -> Self {
        self.if_unmodified_since = input;
        self
    }

    /// SSE-C アルゴリズムを指定する (AES256)
    pub fn sse_customer_algorithm(mut self, algorithm: impl Into<String>) -> Self {
        self.sse_customer_algorithm = Some(algorithm.into());
        self
    }

    pub fn set_sse_customer_algorithm(mut self, input: Option<String>) -> Self {
        self.sse_customer_algorithm = input;
        self
    }

    /// SSE-C キーを指定する (Base64 エンコード)
    ///
    /// MD5 はキーから自動計算される。
    pub fn sse_customer_key(mut self, key: impl Into<String>) -> Self {
        self.sse_customer_key = Some(key.into());
        self
    }

    pub fn set_sse_customer_key(mut self, input: Option<String>) -> Self {
        self.sse_customer_key = input;
        self
    }

    /// バージョン ID を指定する (バージョニング有効時)
    pub fn version_id(mut self, version_id: impl Into<String>) -> Self {
        self.version_id = Some(version_id.into());
        self
    }

    pub fn set_version_id(mut self, input: Option<String>) -> Self {
        self.version_id = input;
        self
    }

    /// レスポンスの Cache-Control ヘッダーを上書きする
    pub fn response_cache_control(mut self, value: impl Into<String>) -> Self {
        self.response_cache_control = Some(value.into());
        self
    }

    pub fn set_response_cache_control(mut self, input: Option<String>) -> Self {
        self.response_cache_control = input;
        self
    }

    /// レスポンスの Content-Disposition ヘッダーを上書きする
    pub fn response_content_disposition(mut self, value: impl Into<String>) -> Self {
        self.response_content_disposition = Some(value.into());
        self
    }

    pub fn set_response_content_disposition(mut self, input: Option<String>) -> Self {
        self.response_content_disposition = input;
        self
    }

    /// レスポンスの Content-Encoding ヘッダーを上書きする
    pub fn response_content_encoding(mut self, value: impl Into<String>) -> Self {
        self.response_content_encoding = Some(value.into());
        self
    }

    pub fn set_response_content_encoding(mut self, input: Option<String>) -> Self {
        self.response_content_encoding = input;
        self
    }

    /// レスポンスの Content-Language ヘッダーを上書きする
    pub fn response_content_language(mut self, value: impl Into<String>) -> Self {
        self.response_content_language = Some(value.into());
        self
    }

    pub fn set_response_content_language(mut self, input: Option<String>) -> Self {
        self.response_content_language = input;
        self
    }

    /// レスポンスの Content-Type ヘッダーを上書きする
    pub fn response_content_type(mut self, value: impl Into<String>) -> Self {
        self.response_content_type = Some(value.into());
        self
    }

    pub fn set_response_content_type(mut self, input: Option<String>) -> Self {
        self.response_content_type = input;
        self
    }

    /// レスポンスの Expires ヘッダーを上書きする
    pub fn response_expires(mut self, value: impl Into<String>) -> Self {
        self.response_expires = Some(value.into());
        self
    }

    pub fn set_response_expires(mut self, input: Option<String>) -> Self {
        self.response_expires = input;
        self
    }

    /// チェックサムモードを指定する ("ENABLED")
    ///
    /// ENABLED を指定するとレスポンスにチェックサム値が含まれる。
    pub fn checksum_mode(mut self, input: ChecksumMode) -> Self {
        self.checksum_mode = Some(input);
        self
    }

    pub fn set_checksum_mode(mut self, input: Option<ChecksumMode>) -> Self {
        self.checksum_mode = input;
        self
    }

    /// 署名済みリクエストを構築する (Sans I/O)
    pub fn build_request(&self, now: std::time::SystemTime) -> Result<S3Request, Error> {
        let bucket = required(self.bucket.as_deref(), "bucket")?;
        let key = required(self.key.as_deref(), "key")?;

        let mut extra_headers = Vec::new();
        if let Some(ref range) = self.range {
            extra_headers.push(("range", range.as_str()));
        }
        if let Some(ref v) = self.if_match {
            extra_headers.push(("if-match", v.as_str()));
        }
        if let Some(ref v) = self.if_none_match {
            extra_headers.push(("if-none-match", v.as_str()));
        }
        let if_modified_since_str;
        if let Some(t) = self.if_modified_since {
            if_modified_since_str = crate::datetime::format_imf_fixdate(t)?;
            extra_headers.push(("if-modified-since", if_modified_since_str.as_str()));
        }
        let if_unmodified_since_str;
        if let Some(t) = self.if_unmodified_since {
            if_unmodified_since_str = crate::datetime::format_imf_fixdate(t)?;
            extra_headers.push(("if-unmodified-since", if_unmodified_since_str.as_str()));
        }
        if let Some(ref v) = self.checksum_mode {
            extra_headers.push(("x-amz-checksum-mode", v.as_str()));
        }
        let mut computed_key_md5 = None;
        super::add_sse_c_headers(
            &mut extra_headers,
            self.sse_customer_algorithm.as_deref(),
            self.sse_customer_key.as_deref(),
            &mut computed_key_md5,
            false,
        )?;

        let part_number_str;
        let mut query_params = Vec::new();
        if let Some(pn) = self.part_number {
            validate_part_number(pn)?;
            part_number_str = pn.to_string();
            query_params.push(("partNumber", part_number_str.as_str()));
        }
        if let Some(ref v) = self.version_id {
            query_params.push(("versionId", v.as_str()));
        }
        if let Some(ref v) = self.response_cache_control {
            query_params.push(("response-cache-control", v.as_str()));
        }
        if let Some(ref v) = self.response_content_disposition {
            query_params.push(("response-content-disposition", v.as_str()));
        }
        if let Some(ref v) = self.response_content_encoding {
            query_params.push(("response-content-encoding", v.as_str()));
        }
        if let Some(ref v) = self.response_content_language {
            query_params.push(("response-content-language", v.as_str()));
        }
        if let Some(ref v) = self.response_content_type {
            query_params.push(("response-content-type", v.as_str()));
        }
        if let Some(ref v) = self.response_expires {
            query_params.push(("response-expires", v.as_str()));
        }
        let query = if query_params.is_empty() {
            None
        } else {
            Some(query_params.as_slice())
        };

        build_signed_request(
            &self.client.config_ref(),
            "GET",
            bucket,
            key,
            &extra_headers,
            b"",
            query,
            now,
        )
    }

    /// レスポンスをパースする (Sans I/O)
    pub fn parse_response(response: &super::S3Response) -> Result<GetObjectOutput, Error> {
        if response.status_code == 304 {
            return Err(Error::NotModified);
        }
        if response.status_code == 412 {
            return Err(Error::PreconditionFailed);
        }
        if !response.is_success() {
            return Err(parse_error_response(response));
        }

        Self::parse_success(response)
    }

    /// レスポンスヘッダーだけをパースする (ストリーミング用)
    ///
    /// 2xx / 304 / 412 のみ扱う。それ以外のエラーは XML ボディが必要なため、
    /// 呼び出し側がボディを読み込んで `parse_response` に渡すこと。
    /// 返る `GetObjectOutput.body` は空である。
    pub fn parse_response_head(head: &super::S3ResponseHead) -> Result<GetObjectOutput, Error> {
        if head.status_code == 304 {
            return Err(Error::NotModified);
        }
        if head.status_code == 412 {
            return Err(Error::PreconditionFailed);
        }
        if !head.is_success() {
            return Err(Error::InvalidResponse(
                "error response body is required for GetObject".to_string(),
            ));
        }

        let response = super::S3Response::from_head_and_body(head.clone(), Vec::new());
        Self::parse_success(&response)
    }

    /// 2xx レスポンスの共通パース処理
    fn parse_success(response: &super::S3Response) -> Result<GetObjectOutput, Error> {
        Ok(GetObjectOutput {
            body: response.body.clone(),
            content_type: response.get_header("content-type").map(String::from),
            content_length: response.content_length().map(|v| v as i64),
            e_tag: response.get_header("etag").map(String::from),
            last_modified: response
                .get_header("last-modified")
                .map(crate::datetime::parse_imf_fixdate)
                .transpose()?,
            version_id: response.get_header("x-amz-version-id").map(String::from),
            metadata: response.extract_metadata(),
            checksum_crc32: response
                .get_header("x-amz-checksum-crc32")
                .map(String::from),
            checksum_crc32_c: response
                .get_header("x-amz-checksum-crc32c")
                .map(String::from),
            checksum_crc64_nvme: response
                .get_header("x-amz-checksum-crc64nvme")
                .map(String::from),
            checksum_sha1: response.get_header("x-amz-checksum-sha1").map(String::from),
            checksum_sha256: response
                .get_header("x-amz-checksum-sha256")
                .map(String::from),
            content_encoding: response.get_header("content-encoding").map(String::from),
            content_disposition: response.get_header("content-disposition").map(String::from),
            content_language: response.get_header("content-language").map(String::from),
            cache_control: response.get_header("cache-control").map(String::from),
            expires: response
                .get_header("expires")
                .map(crate::datetime::parse_imf_fixdate)
                .transpose()?,
            storage_class: response
                .get_header("x-amz-storage-class")
                .map(crate::types::StorageClass::from),
            parts_count: response
                .get_header("x-amz-mp-parts-count")
                .and_then(|s| s.parse::<i32>().ok()),
            accept_ranges: response.get_header("accept-ranges").map(String::from),
            delete_marker: response
                .get_header("x-amz-delete-marker")
                .map(crate::xml::parse_xml_bool)
                .transpose()?,
            replication_status: response
                .get_header("x-amz-replication-status")
                .map(String::from),
            restore: response.get_header("x-amz-restore").map(String::from),
            expiration: response.get_header("x-amz-expiration").map(String::from),
            server_side_encryption: response
                .get_header("x-amz-server-side-encryption")
                .map(crate::types::ServerSideEncryption::from),
            sse_customer_algorithm: response
                .get_header("x-amz-server-side-encryption-customer-algorithm")
                .map(String::from),
            sse_customer_key_md5: response
                .get_header("x-amz-server-side-encryption-customer-key-md5")
                .map(String::from),
            ssekms_key_id: response
                .get_header("x-amz-server-side-encryption-aws-kms-key-id")
                .map(String::from),
            bucket_key_enabled: response
                .get_header("x-amz-server-side-encryption-bucket-key-enabled")
                .map(crate::xml::parse_xml_bool)
                .transpose()?,
            request_charged: response
                .get_header("x-amz-request-charged")
                .map(String::from),
            tag_count: response
                .get_header("x-amz-tagging-count")
                .and_then(|s| s.parse::<i32>().ok()),
            website_redirect_location: response
                .get_header("x-amz-website-redirect-location")
                .map(String::from),
        })
    }

    /// Presigned リクエストを生成する (Sans I/O)
    pub fn presigned(
        self,
        expires_in_secs: u64,
        now: std::time::SystemTime,
    ) -> Result<super::PresignedRequest, Error> {
        validate_presign_expires(expires_in_secs)?;
        let bucket = required(self.bucket.as_deref(), "bucket")?;
        let key = required(self.key.as_deref(), "key")?;

        let part_number_str;
        let mut extra_query_params = Vec::new();
        if let Some(pn) = self.part_number {
            validate_part_number(pn)?;
            part_number_str = pn.to_string();
            extra_query_params.push(("partNumber", part_number_str.as_str()));
        }
        if let Some(ref v) = self.version_id {
            extra_query_params.push(("versionId", v.as_str()));
        }
        if let Some(ref v) = self.response_cache_control {
            extra_query_params.push(("response-cache-control", v.as_str()));
        }
        if let Some(ref v) = self.response_content_disposition {
            extra_query_params.push(("response-content-disposition", v.as_str()));
        }
        if let Some(ref v) = self.response_content_encoding {
            extra_query_params.push(("response-content-encoding", v.as_str()));
        }
        if let Some(ref v) = self.response_content_language {
            extra_query_params.push(("response-content-language", v.as_str()));
        }
        if let Some(ref v) = self.response_content_type {
            extra_query_params.push(("response-content-type", v.as_str()));
        }
        if let Some(ref v) = self.response_expires {
            extra_query_params.push(("response-expires", v.as_str()));
        }

        let mut extra_headers = Vec::new();
        if let Some(ref range) = self.range {
            extra_headers.push(("range", range.as_str()));
        }
        if let Some(ref v) = self.if_match {
            extra_headers.push(("if-match", v.as_str()));
        }
        if let Some(ref v) = self.if_none_match {
            extra_headers.push(("if-none-match", v.as_str()));
        }
        let if_modified_since_str;
        if let Some(t) = self.if_modified_since {
            if_modified_since_str = crate::datetime::format_imf_fixdate(t)?;
            extra_headers.push(("if-modified-since", if_modified_since_str.as_str()));
        }
        let if_unmodified_since_str;
        if let Some(t) = self.if_unmodified_since {
            if_unmodified_since_str = crate::datetime::format_imf_fixdate(t)?;
            extra_headers.push(("if-unmodified-since", if_unmodified_since_str.as_str()));
        }
        if let Some(ref v) = self.checksum_mode {
            extra_headers.push(("x-amz-checksum-mode", v.as_str()));
        }
        let mut computed_key_md5 = None;
        super::add_sse_c_headers(
            &mut extra_headers,
            self.sse_customer_algorithm.as_deref(),
            self.sse_customer_key.as_deref(),
            &mut computed_key_md5,
            false,
        )?;

        let url = build_presigned_url(
            &self.client.config_ref(),
            "GET",
            bucket,
            key,
            expires_in_secs,
            &extra_query_params,
            &extra_headers,
            now,
        )?;
        let headers = extra_headers
            .iter()
            .map(|&(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Ok(super::PresignedRequest {
            url,
            method: "GET".to_string(),
            headers,
            body: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::S3ResponseHead;

    /// ヘッダーだけから GetObject の出力を作れること
    #[test]
    fn test_parse_response_head_success() {
        let head = S3ResponseHead {
            status_code: 200,
            headers: vec![
                ("content-type".to_string(), "text/plain".to_string()),
                ("content-length".to_string(), "123".to_string()),
                ("etag".to_string(), "\"abc\"".to_string()),
                (
                    "last-modified".to_string(),
                    "Wed, 21 Oct 2015 07:28:00 GMT".to_string(),
                ),
                ("x-amz-checksum-crc32".to_string(), "AAAAAA==".to_string()),
            ],
        };
        let output = GetObjectFluentBuilder::parse_response_head(&head)
            .expect("ヘッダーのパースに成功すること");
        assert!(output.body.is_empty());
        assert_eq!(output.content_type.as_deref(), Some("text/plain"));
        assert_eq!(output.content_length, Some(123));
        assert_eq!(output.e_tag.as_deref(), Some("\"abc\""));
        assert_eq!(
            output.last_modified,
            Some(
                crate::datetime::parse_imf_fixdate("Wed, 21 Oct 2015 07:28:00 GMT")
                    .expect("IMF-fixdate のパースに成功すること")
            )
        );
        assert_eq!(output.checksum_crc32.as_deref(), Some("AAAAAA=="));
    }

    /// 304 と 412 はヘッダーだけで判定できること
    #[test]
    fn test_parse_response_head_conditional_errors() {
        let not_modified = S3ResponseHead {
            status_code: 304,
            headers: Vec::new(),
        };
        assert!(matches!(
            GetObjectFluentBuilder::parse_response_head(&not_modified),
            Err(Error::NotModified)
        ));

        let precondition_failed = S3ResponseHead {
            status_code: 412,
            headers: Vec::new(),
        };
        assert!(matches!(
            GetObjectFluentBuilder::parse_response_head(&precondition_failed),
            Err(Error::PreconditionFailed)
        ));
    }

    /// その他のエラーはボディが必要であること
    #[test]
    fn test_parse_response_head_requires_error_body() {
        let head = S3ResponseHead {
            status_code: 404,
            headers: Vec::new(),
        };
        assert!(matches!(
            GetObjectFluentBuilder::parse_response_head(&head),
            Err(Error::InvalidResponse(_))
        ));
    }
}
