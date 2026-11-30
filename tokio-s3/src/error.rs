//! I/O 層のエラー型

use std::fmt;

/// `shiguredo_tokio_s3` のエラー
#[derive(Debug)]
pub enum Error {
    /// TCP / TLS ストリームの入出力エラー
    Io(std::io::Error),
    /// TLS ハンドシェイクや証明書検証のエラー
    Tls(rustls::Error),
    /// 接続先ホスト名を TLS のサーバー名として解釈できない
    InvalidDnsName(String),
    /// HTTP/1.1 のエンコード・デコードエラー
    Http(shiguredo_http11::Error),
    /// HTTP メソッドのエラー
    HttpMethod(shiguredo_http11::MethodError),
    /// HTTP ヘッダー名のエラー
    HttpHeaderName(shiguredo_http11::HeaderNameError),
    /// HTTP リクエストのエンコードエラー
    HttpEncode(shiguredo_http11::EncodeError),
    /// Sans I/O コアクレートのエラー
    Core(shiguredo_s3::Error),
    /// 設定の構築エラー
    Config(String),
    /// タイムアウト (どの段階で発生したかを表す)
    Timeout(&'static str),
    /// レスポンスの読み取り中に接続が終了した
    UnexpectedEof,
    /// バッファ済みでないボディを送ろうとした
    UnsupportedBody,
    /// ストリーミングボディの長さが Content-Length と一致しない
    BodyLengthMismatch { expected: u64, actual: u64 },
    /// エラーレスポンスのボディが上限を超えた
    ResponseBodyTooLarge { limit: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::Tls(error) => write!(f, "TLS error: {error}"),
            Self::InvalidDnsName(name) => write!(f, "invalid DNS name: {name}"),
            Self::Http(error) => write!(f, "HTTP error: {error}"),
            Self::HttpMethod(error) => write!(f, "HTTP method error: {error}"),
            Self::HttpHeaderName(error) => write!(f, "HTTP header name error: {error}"),
            Self::HttpEncode(error) => write!(f, "HTTP encode error: {error}"),
            Self::Core(error) => write!(f, "S3 error: {error}"),
            Self::Config(message) => write!(f, "configuration error: {message}"),
            Self::Timeout(phase) => write!(f, "timeout during {phase}"),
            Self::UnexpectedEof => write!(f, "unexpected EOF while reading the response"),
            Self::UnsupportedBody => {
                write!(f, "request body type is not supported by this operation")
            }
            Self::BodyLengthMismatch { expected, actual } => {
                write!(
                    f,
                    "streaming body length mismatch: expected {expected}, actual {actual}"
                )
            }
            Self::ResponseBodyTooLarge { limit } => {
                write!(f, "response body exceeds the limit of {limit} bytes")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Tls(error) => Some(error),
            Self::Http(error) => Some(error),
            Self::HttpMethod(error) => Some(error),
            Self::HttpHeaderName(error) => Some(error),
            Self::HttpEncode(error) => Some(error),
            Self::Core(error) => Some(error),
            Self::InvalidDnsName(_)
            | Self::Config(_)
            | Self::Timeout(_)
            | Self::UnexpectedEof
            | Self::UnsupportedBody
            | Self::BodyLengthMismatch { .. }
            | Self::ResponseBodyTooLarge { .. } => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<rustls::Error> for Error {
    fn from(error: rustls::Error) -> Self {
        Self::Tls(error)
    }
}

impl From<shiguredo_http11::Error> for Error {
    fn from(error: shiguredo_http11::Error) -> Self {
        Self::Http(error)
    }
}

impl From<shiguredo_http11::MethodError> for Error {
    fn from(error: shiguredo_http11::MethodError) -> Self {
        Self::HttpMethod(error)
    }
}

impl From<shiguredo_http11::HeaderNameError> for Error {
    fn from(error: shiguredo_http11::HeaderNameError) -> Self {
        Self::HttpHeaderName(error)
    }
}

impl From<shiguredo_http11::EncodeError> for Error {
    fn from(error: shiguredo_http11::EncodeError) -> Self {
        Self::HttpEncode(error)
    }
}

impl From<shiguredo_s3::Error> for Error {
    fn from(error: shiguredo_s3::Error) -> Self {
        Self::Core(error)
    }
}
