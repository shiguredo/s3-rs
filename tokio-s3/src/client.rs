//! Tokio と rustls を使って Sans I/O コアを駆動するクライアント

use std::sync::Arc;

use shiguredo_s3::{RequestBody, S3Request, S3Response};
use tokio::io::{AsyncRead, AsyncWriteExt};

use crate::config::Config;
use crate::error::Error;
use crate::pool::{ConnectionPool, PoolKey};
use crate::retry::{backoff, is_retryable_error, is_retryable_status};
use crate::stream::{GetObjectResponse, GetObjectStream};
use crate::tls;
use crate::transport::{self, MAX_ERROR_BODY_BYTES};

/// 1 接続先あたりに保持する idle 接続の上限
const MAX_IDLE_PER_KEY: usize = 8;

/// S3 クライアント
///
/// `shiguredo_s3::Client` が構築した Sans I/O のリクエストを送信し、
/// レスポンスを `S3Response` に変換する。S3 API の Fluent Builder は
/// `core()` から取得する。
#[derive(Clone)]
pub struct Client {
    inner: Arc<ClientInner>,
}

/// クライアントの共有状態
struct ClientInner {
    config: Config,
    core: shiguredo_s3::Client,
    pool: ConnectionPool,
}

impl Client {
    /// 設定からクライアントを作る
    pub fn from_conf(config: Config) -> Result<Self, Error> {
        let tls_config = Arc::new(tls::build_client_config(&config.tls)?);
        let core = shiguredo_s3::Client::from_conf(config.s3.clone());
        let idle_timeout = config.idle_timeout;
        Ok(Self {
            inner: Arc::new(ClientInner {
                config,
                core,
                pool: ConnectionPool::new(tls_config, MAX_IDLE_PER_KEY, idle_timeout),
            }),
        })
    }

    /// 設定を返す
    pub fn config(&self) -> &Config {
        &self.inner.config
    }

    /// Sans I/O コアのクライアントを返す
    ///
    /// 各 API の Fluent Builder はここから取得する。
    pub fn core(&self) -> &shiguredo_s3::Client {
        &self.inner.core
    }

    /// 署名済みリクエストを送信する
    ///
    /// バッファ済みのボディだけに対応する。ストリーミングボディは
    /// `execute_streaming` を使う。接続エラー、タイムアウト、
    /// 429 / 5xx は設定された回数まで再試行する。
    pub async fn execute(&self, request: S3Request) -> Result<S3Response, Error> {
        let encoded = transport::encode_request(&request)?;
        let mut attempt = 0;
        loop {
            let result = self.execute_once(&request, &encoded).await;
            let retryable = match &result {
                Ok(response) => is_retryable_status(response.status_code),
                Err(error) => is_retryable_error(error),
            };
            if !retryable || attempt + 1 >= self.inner.config.max_attempts {
                return result;
            }
            let wait = backoff(
                self.inner.config.initial_backoff,
                self.inner.config.max_backoff,
                attempt,
            );
            tokio::time::sleep(wait).await;
            attempt += 1;
        }
    }

    /// 1 回分のリクエストを送信する
    async fn execute_once(&self, request: &S3Request, encoded: &[u8]) -> Result<S3Response, Error> {
        let key = PoolKey::new(&request.host, request.port, request.https);
        let mut stream = self
            .inner
            .pool
            .acquire(&key, self.inner.config.connect_timeout)
            .await?;

        let result = tokio::time::timeout(
            self.inner.config.request_timeout,
            transport::execute_on_stream(&mut stream, encoded, &request.method),
        )
        .await;

        match result {
            Ok(Ok(response)) => {
                // サーバーが接続を閉じる意思を示した場合は返却しない
                if !is_connection_close(&response) {
                    self.inner.pool.release(key, stream);
                }
                Ok(response)
            }
            Ok(Err(error)) => Err(error),
            Err(_) => Err(Error::Timeout("request")),
        }
    }

    /// ストリーミングボディを送信する
    ///
    /// `request.body` は `RequestBody::Stream` であること。
    /// `reader` から読み取ったデータを aws-chunked でエンコードして送信する。
    pub async fn execute_streaming<R: AsyncRead + Unpin>(
        &self,
        request: S3Request,
        reader: &mut R,
    ) -> Result<S3Response, Error> {
        let key = PoolKey::new(&request.host, request.port, request.https);
        let head = transport::encode_head(&request)?;
        let method = request.method.clone();
        let RequestBody::Stream(mut body) = request.body else {
            return Err(Error::UnsupportedBody);
        };

        let mut stream = self
            .inner
            .pool
            .acquire(&key, self.inner.config.connect_timeout)
            .await?;

        let result = tokio::time::timeout(self.inner.config.request_timeout, async {
            stream.write_all(&head).await?;
            transport::write_streaming_body(&mut stream, &mut body, reader).await?;
            transport::read_response_from_pool(&mut stream, &method).await
        })
        .await;

        match result {
            Ok(Ok(response)) => {
                if !is_connection_close(&response) {
                    self.inner.pool.release(key, stream);
                }
                Ok(response)
            }
            Ok(Err(error)) => Err(error),
            Err(_) => Err(Error::Timeout("request")),
        }
    }

    /// GetObject のレスポンスをストリーミングで受け取る
    ///
    /// ヘッダーを解析して `GetObjectResponse` を返す。ボディは
    /// `response.body` から読み取る。読み切ると接続はプールへ返却される。
    ///
    /// 2xx 以外のレスポンスはボディを上限付きで読み込み、S3 エラーとして返す。
    pub async fn get_object_stream(
        &self,
        request: S3Request,
    ) -> Result<GetObjectResponse<'_>, Error> {
        let key = PoolKey::new(&request.host, request.port, request.https);
        let encoded = transport::encode_request(&request)?;
        let mut stream = self
            .inner
            .pool
            .acquire(&key, self.inner.config.connect_timeout)
            .await?;

        let head_result = tokio::time::timeout(self.inner.config.request_timeout, async {
            stream.write_all(&encoded).await?;
            transport::read_response_head(&mut stream, &request.method).await
        })
        .await;
        let (head, mut decoder, _body_kind) = match head_result {
            Ok(Ok(value)) => value,
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err(Error::Timeout("request")),
        };

        if head.is_success() {
            let output = shiguredo_s3::api::GetObjectFluentBuilder::parse_response_head(&head)?;
            return Ok(GetObjectResponse {
                output,
                body: GetObjectStream::new(stream, decoder, &self.inner.pool, key),
            });
        }

        let body_result = tokio::time::timeout(
            self.inner.config.request_timeout,
            transport::read_body_to_vec(&mut stream, &mut decoder, MAX_ERROR_BODY_BYTES),
        )
        .await;
        let body = match body_result {
            Ok(Ok(body)) => body,
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err(Error::Timeout("request")),
        };

        // ボディを読み切った接続は再利用できる
        self.inner.pool.release(key, stream);
        let response = S3Response::from_head_and_body(head, body);
        let error = match shiguredo_s3::api::GetObjectFluentBuilder::parse_response(&response) {
            Ok(_) => shiguredo_s3::Error::InvalidResponse(
                "unexpected successful error response".to_string(),
            ),
            Err(error) => error,
        };
        Err(Error::Core(error))
    }
}

/// レスポンスが接続の終了を要求しているかを返す
fn is_connection_close(response: &S3Response) -> bool {
    response
        .get_header("connection")
        .is_some_and(|value| value.eq_ignore_ascii_case("close"))
}
