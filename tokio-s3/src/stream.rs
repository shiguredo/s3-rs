//! GetObject のストリーミングレスポンス

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use shiguredo_http11::{BodyProgress, ResponseDecoder};
use shiguredo_s3::types::GetObjectOutput;
use tokio::io::{AsyncRead, ReadBuf};

use crate::pool::{ConnectionPool, PoolKey, PooledStream};

/// GetObject のヘッダー解析結果とボディストリーム
pub struct GetObjectResponse<'a> {
    /// ヘッダーから解析した出力 (body は空)
    pub output: GetObjectOutput,
    /// レスポンスボディ
    pub body: GetObjectStream<'a>,
}

/// GetObject のレスポンスボディを読み取るストリーム
///
/// 読み切ると接続をプールへ返却する。途中で drop した場合は
/// 接続を破棄する。
pub struct GetObjectStream<'a> {
    stream: Option<PooledStream>,
    decoder: ResponseDecoder,
    pool: &'a ConnectionPool,
    key: Option<PoolKey>,
    done: bool,
    eof: bool,
}

impl<'a> GetObjectStream<'a> {
    /// ストリームを作る
    pub(crate) fn new(
        stream: PooledStream,
        decoder: ResponseDecoder,
        pool: &'a ConnectionPool,
        key: PoolKey,
    ) -> Self {
        Self {
            stream: Some(stream),
            decoder,
            pool,
            key: Some(key),
            done: false,
            eof: false,
        }
    }

    /// 読み取り完了として接続をプールへ返却する
    fn finish(&mut self) {
        self.done = true;
        if let (Some(stream), Some(key)) = (self.stream.take(), self.key.take()) {
            self.pool.release(key, stream);
        }
    }
}

impl AsyncRead for GetObjectStream<'_> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if buffer.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }

        loop {
            if this.done {
                return Poll::Ready(Ok(()));
            }

            if let Some(data) = this.decoder.peek_body() {
                let len = data.len().min(buffer.remaining());
                if len > 0 {
                    buffer.put_slice(&data[..len]);
                    this.decoder.consume_body(len).map_err(io::Error::other)?;
                    return Poll::Ready(Ok(()));
                }
            }

            match this.decoder.progress() {
                Ok(BodyProgress::Complete { .. }) => {
                    this.finish();
                    return Poll::Ready(Ok(()));
                }
                Ok(BodyProgress::Advanced) => {}
                Ok(BodyProgress::NeedData) => {
                    if this.eof {
                        return Poll::Ready(Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "unexpected EOF while reading GetObject body",
                        )));
                    }
                    let Some(stream) = this.stream.as_mut() else {
                        return Poll::Ready(Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "GetObject stream is already closed",
                        )));
                    };
                    let mut temporary = [0u8; 8192];
                    let mut read_buffer = ReadBuf::new(&mut temporary);
                    match Pin::new(stream).poll_read(cx, &mut read_buffer) {
                        Poll::Pending => return Poll::Pending,
                        Poll::Ready(Err(error)) => return Poll::Ready(Err(error)),
                        Poll::Ready(Ok(())) => {
                            let read = read_buffer.filled().len();
                            if read == 0 {
                                this.eof = true;
                                this.decoder.mark_eof();
                            } else {
                                this.decoder
                                    .feed(read_buffer.filled())
                                    .map_err(io::Error::other)?;
                            }
                        }
                    }
                }
                Err(error) => return Poll::Ready(Err(io::Error::other(error))),
            }
        }
    }
}
