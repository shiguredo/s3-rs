//! ライブラリの公開エラー型を定義するモジュール

use std::fmt;

/// S3 Tables クライアントのエラー
#[derive(Debug)]
pub enum Error {
    /// レスポンスの解釈に失敗した
    InvalidResponse(String),
    /// 呼び出し側の入力が API の制約を満たさない
    InvalidInput(String),
    /// サービスが 2xx 以外を返した
    Service {
        /// HTTP ステータスコード
        status_code: u16,
        /// `x-amzn-errortype` または JSON の `__type` から得た例外名
        code: String,
        /// サービスのエラーメッセージ
        message: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidResponse(message) => write!(f, "invalid response: {message}"),
            Error::InvalidInput(message) => write!(f, "invalid input: {message}"),
            Error::Service {
                status_code,
                code,
                message,
            } => write!(f, "S3 Tables error ({status_code}): {code} - {message}"),
        }
    }
}

impl std::error::Error for Error {}
