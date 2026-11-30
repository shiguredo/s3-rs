//! Sans I/O のワイヤー型を定義するモジュール
//!
//! S3 リクエスト、S3 レスポンス、Presigned URL を表現する。
//! I/O 層はこのモジュールの型を受け取り、ソケットとの送受信だけを行う。

use std::collections::HashMap;

use crate::chunked::ChunkedBody;

// -------------------------------------------------------
// ワイヤー型 (Sans I/O)
// -------------------------------------------------------

/// Presigned リクエスト
///
/// URL だけでなく、リクエストに必要なボディも保持する。
/// GET / HEAD / DELETE など body が不要な場合は `body` は空。
/// CompleteMultipartUpload のように POST body が必要な場合は XML 等が入る。
#[derive(Debug, Clone)]
pub struct PresignedRequest {
    /// Presigned URL
    pub url: String,
    /// HTTP メソッド
    pub method: String,
    /// リクエスト時に付与が必要な header (署名対象に含まれる)
    pub headers: Vec<(String, String)>,
    /// リクエストボディ (不要な場合は空)
    pub body: Vec<u8>,
}

/// S3 リクエストのボディ
///
/// バッファ済みのバイト列と、aws-chunked で送るストリーミングボディを
/// 同じ型で表現する。I/O 層は `Stream` の場合に `ChunkedBody` を駆動する。
#[derive(Debug)]
pub enum RequestBody {
    /// ボディなし
    Empty,
    /// バッファ済みのボディ
    Bytes(Vec<u8>),
    /// aws-chunked で送るストリーミングボディ
    Stream(Box<ChunkedBody>),
}

impl RequestBody {
    /// バイト列からボディを作る
    ///
    /// 空のバイト列は `Empty` として扱う。
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        if bytes.is_empty() {
            Self::Empty
        } else {
            Self::Bytes(bytes)
        }
    }

    /// バッファ済みのボディを返す
    ///
    /// ストリーミングボディの場合は `None` を返す。
    pub fn buffered(&self) -> Option<&[u8]> {
        match self {
            Self::Empty => Some(&[]),
            Self::Bytes(bytes) => Some(bytes),
            Self::Stream(_) => None,
        }
    }

    /// エンコード後の Content-Length を返す
    ///
    /// `Stream` の場合は aws-chunked のメタデータを含む長さを返す。
    pub fn encoded_content_length(&self) -> u64 {
        match self {
            Self::Empty => 0,
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::Stream(body) => body.encoded_content_length(),
        }
    }
}

/// 署名済み S3 リクエスト
///
/// `build_request()` で構築する。
/// 利用者は各フィールドを使って任意の HTTP クライアントでリクエストを送信する。
#[derive(Debug)]
pub struct S3Request {
    /// HTTP メソッド (GET, PUT, DELETE, POST, HEAD)
    pub method: String,
    /// リクエスト URI (パス + クエリ文字列)
    pub uri: String,
    /// HTTP リクエストヘッダー (名前, 値) のリスト (署名済み)
    pub headers: Vec<(String, String)>,
    /// リクエストボディ
    pub body: RequestBody,
    /// 接続先ホスト名
    pub host: String,
    /// 接続先ポート番号
    pub port: u16,
    /// HTTPS を使用するかどうか
    pub https: bool,
    /// レスポンスにボディがないことを期待するか (HEAD リクエスト)
    pub expect_no_body: bool,
}

/// S3 レスポンスのヘッダー部
///
/// ストリーミングレスポンスでは、ボディを読み込む前にこの型だけを
/// 構築して解析に使う。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S3ResponseHead {
    /// HTTP ステータスコード
    pub status_code: u16,
    /// HTTP レスポンスヘッダー (名前, 値) のリスト
    pub headers: Vec<(String, String)>,
}

impl S3ResponseHead {
    /// レスポンスが成功 (2xx) かどうかを返す
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status_code)
    }

    /// 指定した名前のヘッダー値を返す (大文字小文字を区別しない)
    pub fn get_header(&self, name: &str) -> Option<&str> {
        get_header(&self.headers, name)
    }

    /// Content-Length ヘッダーの値を返す
    pub fn content_length(&self) -> Option<u64> {
        self.get_header("content-length")
            .and_then(|v| v.parse().ok())
    }

    /// x-amz-meta-* ヘッダーからカスタムメタデータを抽出する
    ///
    /// メタデータが存在しない場合は None を返す。
    /// aws-sdk-rust と同様に、キーの大文字小文字は元のヘッダー名を保持する。
    pub fn extract_metadata(&self) -> Option<HashMap<String, String>> {
        extract_metadata(&self.headers)
    }
}

/// S3 レスポンス
///
/// HTTP レスポンスのステータスコード、ヘッダー、ボディを保持する。
/// 利用者が任意の HTTP クライアントから構築して `parse_response()` に渡す。
/// ボディをストリームとして扱う場合は `S3ResponseHead` を使う。
#[derive(Debug, Clone)]
pub struct S3Response {
    /// HTTP ステータスコード
    pub status_code: u16,
    /// HTTP レスポンスヘッダー (名前, 値) のリスト
    pub headers: Vec<(String, String)>,
    /// レスポンスボディ
    pub body: Vec<u8>,
}

impl S3Response {
    /// ステータスコード、ヘッダー、ボディからレスポンスを作る
    pub fn new(status_code: u16, headers: Vec<(String, String)>, body: Vec<u8>) -> Self {
        Self {
            status_code,
            headers,
            body,
        }
    }

    /// ヘッダー部とボディからレスポンスを作る
    pub fn from_head_and_body(head: S3ResponseHead, body: Vec<u8>) -> Self {
        Self::new(head.status_code, head.headers, body)
    }

    /// ヘッダー部を取り出す
    pub fn head(&self) -> S3ResponseHead {
        S3ResponseHead {
            status_code: self.status_code,
            headers: self.headers.clone(),
        }
    }

    /// レスポンスが成功 (2xx) かどうかを返す
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status_code)
    }

    /// 指定した名前のヘッダー値を返す (大文字小文字を区別しない)
    pub fn get_header(&self, name: &str) -> Option<&str> {
        get_header(&self.headers, name)
    }

    /// Content-Length ヘッダーの値を返す
    pub fn content_length(&self) -> Option<u64> {
        self.get_header("content-length")
            .and_then(|v| v.parse().ok())
    }

    /// x-amz-meta-* ヘッダーからカスタムメタデータを抽出する
    ///
    /// メタデータが存在しない場合は None を返す。
    /// aws-sdk-rust と同様に、キーの大文字小文字は元のヘッダー名を保持する。
    pub fn extract_metadata(&self) -> Option<HashMap<String, String>> {
        extract_metadata(&self.headers)
    }
}

/// ヘッダー名を大文字小文字を区別せずに検索する
fn get_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let name_lower = name.to_ascii_lowercase();
    headers
        .iter()
        .find(|(k, _)| k.to_ascii_lowercase() == name_lower)
        .map(|(_, v)| v.as_str())
}

/// x-amz-meta-* ヘッダーからカスタムメタデータを抽出する
fn extract_metadata(headers: &[(String, String)]) -> Option<HashMap<String, String>> {
    let prefix = "x-amz-meta-";
    let prefix_len = prefix.len();
    let map: HashMap<String, String> = headers
        .iter()
        .filter_map(|(k, v)| {
            k.to_ascii_lowercase()
                .strip_prefix(prefix)
                .map(|_| (k[prefix_len..].to_string(), v.clone()))
        })
        .collect();
    if map.is_empty() { None } else { Some(map) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ヘッダー名の大文字小文字を区別せずに値を取得できること
    #[test]
    fn test_response_head_get_header_is_case_insensitive() {
        let head = S3ResponseHead {
            status_code: 200,
            headers: vec![("Content-Length".to_string(), "123".to_string())],
        };
        assert_eq!(head.get_header("content-length"), Some("123"));
        assert_eq!(head.content_length(), Some(123));
        assert!(head.is_success());
    }

    /// x-amz-meta-* のキーが元の大文字小文字を保持すること
    #[test]
    fn test_response_head_extract_metadata() {
        let head = S3ResponseHead {
            status_code: 200,
            headers: vec![
                ("X-Amz-Meta-Foo".to_string(), "bar".to_string()),
                ("content-type".to_string(), "text/plain".to_string()),
            ],
        };
        let metadata = head.extract_metadata().expect("メタデータが取得できること");
        assert_eq!(metadata.get("Foo").map(String::as_str), Some("bar"));
    }

    /// ヘッダー部とボディから S3Response を構築できること
    #[test]
    fn test_response_from_head_and_body() {
        let head = S3ResponseHead {
            status_code: 404,
            headers: vec![("x-amz-request-id".to_string(), "id".to_string())],
        };
        let response = S3Response::from_head_and_body(head, b"body".to_vec());
        assert!(!response.is_success());
        assert_eq!(response.get_header("X-Amz-Request-Id"), Some("id"));
        assert_eq!(response.body, b"body");
    }

    /// 空のバイト列は Empty として扱われること
    #[test]
    fn test_request_body_from_empty_bytes() {
        assert!(matches!(
            RequestBody::from_bytes(Vec::new()),
            RequestBody::Empty
        ));
        assert_eq!(
            RequestBody::from_bytes(b"abc".to_vec()).buffered(),
            Some(b"abc".as_slice())
        );
    }
}
