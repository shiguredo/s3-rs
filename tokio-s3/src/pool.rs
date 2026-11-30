//! S3 エンドポイントへの接続プール

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::error::Error;

/// 接続先を識別するキー
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PoolKey {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) https: bool,
}

impl PoolKey {
    /// 接続先情報からキーを作る
    pub(crate) fn new(host: impl Into<String>, port: u16, https: bool) -> Self {
        Self {
            host: host.into(),
            port,
            https,
        }
    }
}

/// プールされた接続
pub(crate) enum PooledStream {
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
    Plain(TcpStream),
}

impl AsyncRead for PooledStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.as_mut().get_mut() {
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_read(cx, buffer),
            Self::Plain(stream) => Pin::new(stream).poll_read(cx, buffer),
        }
    }
}

impl AsyncWrite for PooledStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.as_mut().get_mut() {
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_write(cx, buffer),
            Self::Plain(stream) => Pin::new(stream).poll_write(cx, buffer),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.as_mut().get_mut() {
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_flush(cx),
            Self::Plain(stream) => Pin::new(stream).poll_flush(cx),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.as_mut().get_mut() {
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_shutdown(cx),
            Self::Plain(stream) => Pin::new(stream).poll_shutdown(cx),
        }
    }
}

/// S3 エンドポイントへの接続プール
///
/// 接続の取得と返却はロック内で Vec の push / pop だけを行い、
/// await をまたいでロックを保持しない。チャネル構成も検討したが、
/// 接続の返却が同期関数から呼ばれるため、ここでは保持時間の短い
/// `Mutex` を選んでいる。
pub(crate) struct ConnectionPool {
    idle: Mutex<HashMap<PoolKey, Vec<IdleConnection>>>,
    tls_config: Arc<rustls::ClientConfig>,
    max_idle_per_key: usize,
    idle_timeout: Duration,
}

/// idle 接続と最後に使った時刻
struct IdleConnection {
    stream: PooledStream,
    since: Instant,
}

impl ConnectionPool {
    /// 接続プールを作る
    pub(crate) fn new(
        tls_config: Arc<rustls::ClientConfig>,
        max_idle_per_key: usize,
        idle_timeout: Duration,
    ) -> Self {
        Self {
            idle: Mutex::new(HashMap::new()),
            tls_config,
            max_idle_per_key,
            idle_timeout,
        }
    }

    /// プールから接続を取得する (空なら新規作成する)
    pub(crate) async fn acquire(
        &self,
        key: &PoolKey,
        connect_timeout: Duration,
    ) -> Result<PooledStream, Error> {
        loop {
            let connection = self
                .idle
                .lock()
                .expect("failed to lock connection pool")
                .get_mut(key)
                .and_then(Vec::pop);
            let Some(connection) = connection else {
                break;
            };
            // 保持時間を超えた接続は捨てる
            if connection.since.elapsed() <= self.idle_timeout {
                return Ok(connection.stream);
            }
        }
        self.create_new(key, connect_timeout).await
    }

    /// 接続をプールに返却する
    pub(crate) fn release(&self, key: PoolKey, stream: PooledStream) {
        let mut idle = self.idle.lock().expect("failed to lock connection pool");
        let entry = idle.entry(key).or_default();
        if entry.len() < self.max_idle_per_key {
            entry.push(IdleConnection {
                stream,
                since: Instant::now(),
            });
        }
    }

    /// 新規接続を作成する
    async fn create_new(
        &self,
        key: &PoolKey,
        connect_timeout: Duration,
    ) -> Result<PooledStream, Error> {
        let tcp = tokio::time::timeout(
            connect_timeout,
            TcpStream::connect((key.host.as_str(), key.port)),
        )
        .await
        .map_err(|_| Error::Timeout("connect"))??;
        tcp.set_nodelay(true)?;

        if !key.https {
            return Ok(PooledStream::Plain(tcp));
        }

        let server_name = ServerName::try_from(key.host.clone())
            .map_err(|_| Error::InvalidDnsName(key.host.clone()))?;
        let connector = TlsConnector::from(Arc::clone(&self.tls_config));
        let tls = tokio::time::timeout(connect_timeout, connector.connect(server_name, tcp))
            .await
            .map_err(|_| Error::Timeout("TLS handshake"))??;
        Ok(PooledStream::Tls(Box::new(tls)))
    }
}
