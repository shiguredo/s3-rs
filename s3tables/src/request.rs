//! Sans I/O のワイヤー型を定義するモジュール
//!
//! I/O 層はこのモジュールの型を受け取り、ソケットとの送受信だけを行う。

/// 署名済み S3 Tables リクエスト
///
/// `build_request()` が返す。`Content-Length` は署名対象に含めない。
/// I/O 層がボディ長から付与してよい。
#[derive(Debug)]
pub struct S3TablesRequest {
    /// HTTP メソッド
    pub method: String,
    /// リクエスト URI (パスとクエリ)
    pub uri: String,
    /// 署名済みヘッダー
    pub headers: Vec<(String, String)>,
    /// リクエストボディ。ボディがないときは空
    pub body: Vec<u8>,
    /// 接続先ホスト (ポートを含まない。IPv6 は括弧付き)
    pub host: String,
    /// 接続先ポート
    pub port: u16,
    /// HTTPS を使うか
    pub https: bool,
}

impl S3TablesRequest {
    /// ヘッダー値を返す (名前の大文字小文字は区別しない)
    pub fn header(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }
}

/// S3 Tables レスポンス
///
/// 利用者が HTTP クライアントの結果から組み立て、`parse_response()` に渡す。
#[derive(Debug, Clone)]
pub struct S3TablesResponse {
    /// HTTP ステータスコード
    pub status_code: u16,
    /// レスポンスヘッダー
    pub headers: Vec<(String, String)>,
    /// レスポンスボディ
    pub body: Vec<u8>,
}

impl S3TablesResponse {
    /// ステータスコード、ヘッダー、ボディからレスポンスを作る
    pub fn new(status_code: u16, headers: Vec<(String, String)>, body: Vec<u8>) -> Self {
        Self {
            status_code,
            headers,
            body,
        }
    }

    /// 2xx かどうかを返す
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status_code)
    }

    /// ヘッダー値を返す (名前の大文字小文字は区別しない)
    pub fn header(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }
}

pub(crate) fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}
