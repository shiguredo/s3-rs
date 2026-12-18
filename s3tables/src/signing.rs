//! S3 Tables 用の AWS Signature Version 4 を計算するモジュール
//!
//! service 名は `s3tables` である。Amazon S3 と違い、`x-amz-content-sha256`
//! ヘッダーは送らない。ペイロードハッシュは Canonical Request の最終行にだけ置く。
//!
//! 仕様: <https://docs.aws.amazon.com/IAM/latest/UserGuide/reference_sigv-create-signed-request.html>
//! Amazon S3 以外のサービスは、Canonical URI の各パスセグメントを 2 回 URI エンコードする。
//! 実際に送る URI は 1 回だけエンコードする。この手順は AWS の仕様変更で変わりうる。

use std::time::SystemTime;

use crate::datetime::UtcDateTime;
use crate::endpoint::{self, ClientConfig};
use crate::error::Error;
use crate::request::S3TablesRequest;

const SERVICE: &str = "s3tables";

/// 操作パスを署名し、送信用のリクエストを作る
///
/// `segments` はエンコード前の操作パスである。エンドポイントのベースパスはここで前に付ける。
pub(crate) fn build_signed_request(
    config: &ClientConfig<'_>,
    method: &str,
    segments: &[String],
    query: &[(String, String)],
    body: &[u8],
    now: SystemTime,
) -> Result<S3TablesRequest, Error> {
    let resolved = endpoint::resolve(config.region, config.endpoint)?;
    let mut path_segments = resolved.base_segments;
    path_segments.extend(segments.iter().cloned());

    let datetime = UtcDateTime::from_system_time(now)?;
    let amz_date = datetime.iso8601();
    let payload_hash = hex_sha256(body);
    let canonical_uri = canonical_uri(&path_segments);
    let canonical_query = canonical_query(query);

    let mut signed: Vec<(&str, String)> = Vec::new();
    if !body.is_empty() {
        signed.push(("content-type", "application/json".to_string()));
    }
    signed.push(("host", resolved.host_header.clone()));
    signed.push(("x-amz-date", amz_date.clone()));
    if let Some(token) = config.credentials.session_token() {
        signed.push(("x-amz-security-token", token.to_string()));
    }
    signed.sort_by(|left, right| left.0.cmp(right.0));

    let headers_for_signing: Vec<(&str, &str)> = signed
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let date_stamp = datetime.date_stamp();
    let authorization = authorization_header(&AuthorizationInput {
        access_key_id: &config.credentials.access_key_id,
        secret_access_key: &config.credentials.secret_access_key,
        method,
        canonical_uri: &canonical_uri,
        canonical_query: &canonical_query,
        headers: &headers_for_signing,
        payload_hash: &payload_hash,
        amz_date: &amz_date,
        date_stamp: &date_stamp,
        region: config.region,
    });

    let mut headers = Vec::new();
    headers.push(("Host".to_string(), resolved.host_header));
    if !body.is_empty() {
        headers.push(("content-type".to_string(), "application/json".to_string()));
    }
    headers.push(("x-amz-date".to_string(), amz_date));
    if let Some(token) = config.credentials.session_token() {
        headers.push(("x-amz-security-token".to_string(), token.to_string()));
    }
    headers.push(("Authorization".to_string(), authorization));

    Ok(S3TablesRequest {
        method: method.to_string(),
        uri: request_uri(&path_segments, &canonical_query),
        headers,
        body: body.to_vec(),
        host: resolved.connect_host,
        port: resolved.port,
        https: resolved.https,
    })
}

struct AuthorizationInput<'a> {
    access_key_id: &'a str,
    secret_access_key: &'a str,
    method: &'a str,
    canonical_uri: &'a str,
    canonical_query: &'a str,
    headers: &'a [(&'a str, &'a str)],
    payload_hash: &'a str,
    amz_date: &'a str,
    date_stamp: &'a str,
    region: &'a str,
}

fn authorization_header(input: &AuthorizationInput<'_>) -> String {
    let (canonical_headers, signed_headers) = canonical_headers(input.headers);
    let canonical_request = format!(
        "{}\n{}\n{}\n{canonical_headers}{signed_headers}\n{}",
        input.method, input.canonical_uri, input.canonical_query, input.payload_hash
    );
    let scope = format!(
        "{}/{}/{SERVICE}/aws4_request",
        input.date_stamp, input.region
    );
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
        input.amz_date,
        hex_sha256(canonical_request.as_bytes())
    );
    let signing_key = derive_signing_key(input.secret_access_key, input.date_stamp, input.region);
    let signature = hex_encode(&hmac_sha256(&signing_key, string_to_sign.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
        input.access_key_id
    )
}

/// SigV4 の署名キーを導出する
///
/// 仕様: <https://docs.aws.amazon.com/IAM/latest/UserGuide/reference_sigv-create-signed-request.html>
/// `DateKey`、`DateRegionKey`、`DateRegionServiceKey`、`SigningKey` の 4 段 HMAC である。
/// service は `s3tables` に固定する。導出手順は将来変わる可能性がある。
fn derive_signing_key(secret_key: &str, date_stamp: &str, region: &str) -> [u8; 32] {
    let date_key = hmac_sha256(
        format!("AWS4{secret_key}").as_bytes(),
        date_stamp.as_bytes(),
    );
    let date_region_key = hmac_sha256(&date_key, region.as_bytes());
    let date_region_service_key = hmac_sha256(&date_region_key, SERVICE.as_bytes());
    hmac_sha256(&date_region_service_key, b"aws4_request")
}

fn canonical_headers(headers: &[(&str, &str)]) -> (String, String) {
    let mut canonical = String::new();
    for (name, value) in headers {
        canonical.push_str(name);
        canonical.push(':');
        canonical.push_str(&fold_whitespace(value));
        canonical.push('\n');
    }
    let signed = headers
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(";");
    (canonical, signed)
}

fn fold_whitespace(value: &str) -> String {
    let mut folded = String::new();
    let mut previous_space = false;
    for character in value.trim().chars() {
        if character.is_ascii_whitespace() {
            if !previous_space {
                folded.push(' ');
                previous_space = true;
            }
        } else {
            folded.push(character);
            previous_space = false;
        }
    }
    folded
}

/// 送信用の URI を作る。パスは 1 回だけエンコードする
fn request_uri(segments: &[String], canonical_query: &str) -> String {
    let mut uri = String::new();
    for segment in segments {
        uri.push('/');
        uri.push_str(&uri_encode(segment));
    }
    if uri.is_empty() {
        uri.push('/');
    }
    if !canonical_query.is_empty() {
        uri.push('?');
        uri.push_str(canonical_query);
    }
    uri
}

/// Canonical URI を作る。S3 以外の SigV4 に従い、各セグメントを 2 回エンコードする
fn canonical_uri(segments: &[String]) -> String {
    let mut uri = String::new();
    for segment in segments {
        uri.push('/');
        uri.push_str(&uri_encode(&uri_encode(segment)));
    }
    if uri.is_empty() { "/".to_string() } else { uri }
}

fn canonical_query(params: &[(String, String)]) -> String {
    if params.is_empty() {
        return String::new();
    }
    let mut encoded = Vec::new();
    for (key, value) in params {
        encoded.push((uri_encode(key), uri_encode(value)));
    }
    encoded.sort();
    encoded
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

/// RFC 3986 の非予約文字以外をパーセントエンコードする
///
/// スラッシュもエンコードする。16 進数は大文字にする。
fn uri_encode(input: &str) -> String {
    let mut encoded = String::new();
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => {
                encoded.push('%');
                encoded.push(HEX[(byte >> 4) as usize] as char);
                encoded.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
    }
    encoded
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn sha256(data: &[u8]) -> [u8; 32] {
    let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, data);
    digest
        .as_ref()
        .try_into()
        .expect("SHA-256 digest is 32 bytes")
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let key = aws_lc_rs::hmac::Key::new(aws_lc_rs::hmac::HMAC_SHA256, key);
    let tag = aws_lc_rs::hmac::sign(&key, data);
    tag.as_ref()
        .try_into()
        .expect("HMAC-SHA256 tag is 32 bytes")
}

fn hex_sha256(data: &[u8]) -> String {
    hex_encode(&sha256(data))
}

fn hex_encode(bytes: &[u8]) -> String {
    const LOWER: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::new();
    for byte in bytes {
        encoded.push(LOWER[(byte >> 4) as usize] as char);
        encoded.push(LOWER[(byte & 0x0f) as usize] as char);
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_reserved_characters_once() {
        assert_eq!(
            uri_encode("arn:aws:s3tables:bucket/name"),
            "arn%3Aaws%3As3tables%3Abucket%2Fname"
        );
    }

    #[test]
    fn sorts_query_by_encoded_key() {
        let query = canonical_query(&[
            ("prefix".to_string(), "a/b".to_string()),
            ("maxBuckets".to_string(), "10".to_string()),
        ]);
        assert_eq!(query, "maxBuckets=10&prefix=a%2Fb");
    }
}
