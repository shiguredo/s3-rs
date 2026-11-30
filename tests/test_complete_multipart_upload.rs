//! CompleteMultipartUpload の parse_response 単体テスト
//!
//! checksum フィールドが XML ボディから正しく読み取られることを検証する。
//! S3 仕様では CompleteMultipartUpload の checksum はレスポンスヘッダーではなく
//! XML ボディの `<CompleteMultipartUploadResult>` 内に含まれる。

use shiguredo_s3::api::{CompleteMultipartUploadFluentBuilder, S3Response};
use shiguredo_s3::types::{CompletedMultipartUpload, CompletedPart};
use shiguredo_s3::{Client, Config, Credentials, Error};
use std::time::{Duration, SystemTime};

/// XML ボディに checksum が含まれる場合、parse_response が checksum を Some で返す
#[test]
fn test_parse_response_checksums_from_xml_body() {
    let xml = r#"<CompleteMultipartUploadResult>
  <Location>https://example-bucket.s3.amazonaws.com/test-key</Location>
  <Bucket>example-bucket</Bucket>
  <Key>test-key</Key>
  <ETag>"3858f62230ac3c915f300c664312c11f-9"</ETag>
  <ChecksumCRC32>c2VydmljZQ==</ChecksumCRC32>
  <ChecksumCRC32C>c2VydmljZQ==</ChecksumCRC32C>
  <ChecksumCRC64NVME>c2VydmljZQ==</ChecksumCRC64NVME>
  <ChecksumSHA1>c2VydmljZQ==</ChecksumSHA1>
  <ChecksumSHA256>c2VydmljZQ==</ChecksumSHA256>
  <ChecksumType>COMPOSITE</ChecksumType>
</CompleteMultipartUploadResult>"#;

    let response = S3Response {
        status_code: 200,
        headers: vec![],
        body: xml.as_bytes().to_vec(),
    };
    let output = CompleteMultipartUploadFluentBuilder::parse_response(&response)
        .expect("XML ボディのパースに成功すること");

    // XML ボディから読み取った checksum が Some になる
    assert_eq!(output.checksum_crc32.as_deref(), Some("c2VydmljZQ=="));
    assert_eq!(output.checksum_crc32_c.as_deref(), Some("c2VydmljZQ=="));
    assert_eq!(output.checksum_crc64_nvme.as_deref(), Some("c2VydmljZQ=="));
    assert_eq!(output.checksum_sha1.as_deref(), Some("c2VydmljZQ=="));
    assert_eq!(output.checksum_sha256.as_deref(), Some("c2VydmljZQ=="));
    assert_eq!(output.checksum_type.as_deref(), Some("COMPOSITE"));

    // 基本フィールドも XML から読み取れる
    assert_eq!(output.bucket.as_deref(), Some("example-bucket"));
    assert_eq!(output.key.as_deref(), Some("test-key"));
    assert!(output.e_tag.is_some());
}

/// XML ボディに checksum が含まれない場合、parse_response が checksum を None で返す
#[test]
fn test_parse_response_no_checksums_in_xml_body() {
    let xml = r#"<CompleteMultipartUploadResult>
  <Location>https://example-bucket.s3.amazonaws.com/test-key</Location>
  <Bucket>example-bucket</Bucket>
  <Key>test-key</Key>
  <ETag>"3858f62230ac3c915f300c664312c11f-9"</ETag>
</CompleteMultipartUploadResult>"#;

    let response = S3Response {
        status_code: 200,
        headers: vec![],
        body: xml.as_bytes().to_vec(),
    };
    let output = CompleteMultipartUploadFluentBuilder::parse_response(&response)
        .expect("XML ボディのパースに成功すること");

    // checksum タグが無ければ None
    assert!(output.checksum_crc32.is_none());
    assert!(output.checksum_crc32_c.is_none());
    assert!(output.checksum_crc64_nvme.is_none());
    assert!(output.checksum_sha1.is_none());
    assert!(output.checksum_sha256.is_none());
    assert!(output.checksum_type.is_none());
}

/// レスポンスヘッダーに checksum があっても XML ボディに無ければ None を返す
///
/// 修正前はヘッダーから読んでいたため Some になっていたが、
/// S3 仕様では checksum は XML ボディに含まれるため、ヘッダーは無視する。
#[test]
fn test_parse_response_ignores_checksum_headers() {
    let xml = r#"<CompleteMultipartUploadResult>
  <Location>https://example-bucket.s3.amazonaws.com/test-key</Location>
  <Bucket>example-bucket</Bucket>
  <Key>test-key</Key>
  <ETag>"3858f62230ac3c915f300c664312c11f-9"</ETag>
</CompleteMultipartUploadResult>"#;

    let response = S3Response {
        status_code: 200,
        headers: vec![
            (
                "x-amz-checksum-crc32".to_string(),
                "header-value".to_string(),
            ),
            (
                "x-amz-checksum-sha256".to_string(),
                "header-value".to_string(),
            ),
        ],
        body: xml.as_bytes().to_vec(),
    };
    let output = CompleteMultipartUploadFluentBuilder::parse_response(&response)
        .expect("XML ボディのパースに成功すること");

    // ヘッダーに値があっても XML ボディに無ければ None
    assert!(output.checksum_crc32.is_none());
    assert!(output.checksum_sha256.is_none());
}

/// XML が途中で切断されたケースで InvalidResponse エラーが返る
#[test]
fn test_malformed_xml_truncated() {
    let response = S3Response {
        status_code: 200,
        headers: vec![],
        body: b"<CompleteMultipartUploadResult><Bucket>example-bucket</Bucket><Key>test-key"
            .to_vec(),
    };
    let result = CompleteMultipartUploadFluentBuilder::parse_response(&response);
    assert!(matches!(
        result,
        Err(shiguredo_s3::Error::InvalidResponse(_))
    ));
}

/// 200 OK でもボディに Error 要素が含まれる場合はエラーが返る
///
/// S3 は CompleteMultipartUpload で 200 OK でもボディにエラーを返すことがある。
#[test]
fn test_parse_response_body_error() {
    let xml = r#"<Error><Code>InternalError</Code><Message>We encountered an internal error. Please try again.</Message></Error>"#;
    let response = S3Response {
        status_code: 200,
        headers: vec![],
        body: xml.as_bytes().to_vec(),
    };
    let result = CompleteMultipartUploadFluentBuilder::parse_response(&response);
    assert!(result.is_err());
}

/// テスト用の S3 クライアントを作成する
fn test_client() -> Client {
    let config = Config::builder()
        .region("ap-northeast-1")
        .credentials_provider(Credentials::new(
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            None,
            None,
            "test",
        ))
        .build()
        .expect("テスト用 Config の構築に成功すること");
    Client::from_conf(config)
}

fn test_now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

/// multipart_upload 未指定で build_request が InvalidInput を返す
#[test]
fn test_build_request_missing_multipart_upload() {
    let client = test_client();
    let result = client
        .complete_multipart_upload()
        .bucket("test-bucket")
        .key("test-key")
        .upload_id("test-upload-id")
        .build_request(test_now());
    assert!(matches!(result, Err(Error::InvalidInput(_))));
}

/// parts が空 Vec で build_request が InvalidInput を返す
#[test]
fn test_build_request_empty_parts() {
    let client = test_client();
    let result = client
        .complete_multipart_upload()
        .bucket("test-bucket")
        .key("test-key")
        .upload_id("test-upload-id")
        .multipart_upload(CompletedMultipartUpload {
            parts: Some(vec![]),
        })
        .build_request(test_now());
    assert!(matches!(result, Err(Error::InvalidInput(_))));
}

/// parts が None で build_request が InvalidInput を返す
#[test]
fn test_build_request_none_parts() {
    let client = test_client();
    let result = client
        .complete_multipart_upload()
        .bucket("test-bucket")
        .key("test-key")
        .upload_id("test-upload-id")
        .multipart_upload(CompletedMultipartUpload { parts: None })
        .build_request(test_now());
    assert!(matches!(result, Err(Error::InvalidInput(_))));
}

/// presigned で part_number 欠落の parts が InvalidInput を返す
#[test]
fn test_presigned_missing_part_number() {
    let client = test_client();
    let result = client
        .complete_multipart_upload()
        .bucket("test-bucket")
        .key("test-key")
        .upload_id("test-upload-id")
        .multipart_upload(CompletedMultipartUpload {
            parts: Some(vec![CompletedPart {
                e_tag: Some("\"etag\"".to_string()),
                part_number: None,
                checksum_crc32: None,
                checksum_crc32_c: None,
                checksum_crc64_nvme: None,
                checksum_sha1: None,
                checksum_sha256: None,
            }]),
        })
        .presigned(3600, test_now());
    assert!(matches!(result, Err(Error::InvalidInput(_))));
}

/// presigned で e_tag 欠落の parts が InvalidInput を返す
#[test]
fn test_presigned_missing_e_tag() {
    let client = test_client();
    let result = client
        .complete_multipart_upload()
        .bucket("test-bucket")
        .key("test-key")
        .upload_id("test-upload-id")
        .multipart_upload(CompletedMultipartUpload {
            parts: Some(vec![CompletedPart {
                e_tag: None,
                part_number: Some(1),
                checksum_crc32: None,
                checksum_crc32_c: None,
                checksum_crc64_nvme: None,
                checksum_sha1: None,
                checksum_sha256: None,
            }]),
        })
        .presigned(3600, test_now());
    assert!(matches!(result, Err(Error::InvalidInput(_))));
}

/// presigned で非昇順の parts が InvalidInput を返す
#[test]
fn test_presigned_non_ascending_parts() {
    let client = test_client();
    let result = client
        .complete_multipart_upload()
        .bucket("test-bucket")
        .key("test-key")
        .upload_id("test-upload-id")
        .multipart_upload(CompletedMultipartUpload {
            parts: Some(vec![
                CompletedPart {
                    e_tag: Some("\"etag2\"".to_string()),
                    part_number: Some(2),
                    checksum_crc32: None,
                    checksum_crc32_c: None,
                    checksum_crc64_nvme: None,
                    checksum_sha1: None,
                    checksum_sha256: None,
                },
                CompletedPart {
                    e_tag: Some("\"etag1\"".to_string()),
                    part_number: Some(1),
                    checksum_crc32: None,
                    checksum_crc32_c: None,
                    checksum_crc64_nvme: None,
                    checksum_sha1: None,
                    checksum_sha256: None,
                },
            ]),
        })
        .presigned(3600, test_now());
    assert!(matches!(result, Err(Error::InvalidInput(_))));
}
