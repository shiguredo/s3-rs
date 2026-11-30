//! HTTP/1.1 のエンコードとデコード

use shiguredo_http11::{
    BodyKind, BodyProgress, DecoderLimits, HeaderName, HttpHead, Method, ResponseDecoder,
};
use shiguredo_s3::chunked::ChunkedBody;
use shiguredo_s3::{S3Request, S3Response, S3ResponseHead};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::Error;
use crate::pool::PooledStream;

/// エラーレスポンスのボディとして受け付ける上限
pub(crate) const MAX_ERROR_BODY_BYTES: usize = 1024 * 1024;

/// S3Request を HTTP/1.1 のリクエストバイト列へエンコードする
///
/// バッファ済みボディ専用である。ストリーミングボディは `encode_head` を使う。
pub(crate) fn encode_request(request: &S3Request) -> Result<Vec<u8>, Error> {
    let method = Method::new(&request.method)?;
    let mut http_request = shiguredo_http11::Request::new(method, &request.uri)?;
    for (name, value) in &request.headers {
        let header_name = HeaderName::new(name)?;
        http_request.add_header(header_name, value)?;
    }
    match request.body.buffered() {
        Some(body) if !body.is_empty() => {
            http_request.set_body(body.to_vec());
        }
        Some(_) => {}
        None => {
            return Err(Error::UnsupportedBody);
        }
    }
    Ok(http_request.encode()?)
}

/// ストリーミングリクエストのヘッダー部だけをエンコードする
///
/// `shiguredo_http11` の `Request` は Content-Length とボディ長の一致を
/// 検証するため、ボディを持たないストリーミングリクエストのヘッダーには
/// そのまま使えない。ヘッダーの妥当性は `Request::add_header` で検証し、
/// バイト列は自前で組み立てる。
pub(crate) fn encode_head(request: &S3Request) -> Result<Vec<u8>, Error> {
    let method = Method::new(&request.method)?;
    let mut validated = shiguredo_http11::Request::new(method, &request.uri)?;
    for (name, value) in &request.headers {
        let header_name = HeaderName::new(name)?;
        validated.add_header(header_name, value)?;
    }

    let mut out = Vec::new();
    out.extend_from_slice(request.method.as_bytes());
    out.push(b' ');
    out.extend_from_slice(request.uri.as_bytes());
    out.extend_from_slice(b" HTTP/1.1\r\n");
    for (name, value) in &request.headers {
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(value.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"\r\n");
    Ok(out)
}

/// プールされた接続上でバッファ済みリクエストを送信する
pub(crate) async fn execute_on_stream(
    stream: &mut PooledStream,
    encoded: &[u8],
    request_method: &str,
) -> Result<S3Response, Error> {
    stream.write_all(encoded).await?;
    read_response_from_pool(stream, request_method).await
}

/// ストリーミングボディを読み取りながら aws-chunked で書き込む
pub(crate) async fn write_streaming_body<W: AsyncWrite + Unpin, R: AsyncRead + Unpin>(
    writer: &mut W,
    body: &mut ChunkedBody,
    reader: &mut R,
) -> Result<(), Error> {
    let expected = body.encoded_content_length();
    let mut written = 0u64;
    let mut read_buffer = [0u8; 65536];
    let mut encoded = Vec::new();

    loop {
        let read = reader.read(&mut read_buffer).await?;
        if read == 0 {
            break;
        }
        body.update(&read_buffer[..read], &mut encoded)?;
        if !encoded.is_empty() {
            writer.write_all(&encoded).await?;
            written += encoded.len() as u64;
            encoded.clear();
        }
    }

    body.finish(&mut encoded)?;
    if !encoded.is_empty() {
        writer.write_all(&encoded).await?;
        written += encoded.len() as u64;
    }

    if written != expected {
        return Err(Error::BodyLengthMismatch {
            expected,
            actual: written,
        });
    }
    Ok(())
}

/// プールされた接続から HTTP レスポンスを読み取る
pub(crate) async fn read_response_from_pool(
    stream: &mut PooledStream,
    request_method: &str,
) -> Result<S3Response, Error> {
    let mut decoder = ResponseDecoder::new();
    decoder.set_request_method(request_method);
    let mut buffer = [0u8; 65536];
    loop {
        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            decoder.mark_eof();
            if let Some(response) = decoder.decode()? {
                return Ok(into_s3_response(response));
            }
            return Err(Error::UnexpectedEof);
        }
        decoder.feed(&buffer[..read])?;
        if let Some(response) = decoder.decode()? {
            return Ok(into_s3_response(response));
        }
    }
}

/// レスポンスヘッダーだけを読み取り、ボディデコーダーを返す
pub(crate) async fn read_response_head(
    stream: &mut PooledStream,
    request_method: &str,
) -> Result<(S3ResponseHead, ResponseDecoder, BodyKind), Error> {
    // ストリーミングではボディ全体をメモリに保持しないため、
    // Content-Length に対する max_body_size の制限を外す。
    // バッファやヘッダーの上限はデフォルトのまま使う。
    let limits = DecoderLimits {
        max_body_size: u64::MAX,
        ..DecoderLimits::default()
    };
    let mut decoder = ResponseDecoder::with_limits(limits);
    decoder.set_request_method(request_method);
    let mut buffer = [0u8; 65536];
    loop {
        if let Some((head, body_kind)) = decoder.decode_headers()? {
            let headers = head
                .headers()
                .iter()
                .map(|(name, value)| (name.to_string(), value.clone()))
                .collect();
            let head = S3ResponseHead {
                status_code: head.status_code(),
                headers,
            };
            return Ok((head, decoder, body_kind));
        }

        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            decoder.mark_eof();
            return Err(Error::UnexpectedEof);
        }
        decoder.feed(&buffer[..read])?;
    }
}

/// ボディを上限付きで読み切る
///
/// エラーレスポンスの XML をパースするために使う。
pub(crate) async fn read_body_to_vec(
    stream: &mut PooledStream,
    decoder: &mut ResponseDecoder,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    let mut buffer = [0u8; 8192];
    let mut eof = false;
    loop {
        if let Some(data) = decoder.peek_body() {
            if body.len() + data.len() > limit {
                return Err(Error::ResponseBodyTooLarge { limit });
            }
            let len = data.len();
            body.extend_from_slice(data);
            decoder.consume_body(len)?;
        }

        match decoder.progress()? {
            BodyProgress::Complete { .. } => return Ok(body),
            BodyProgress::Advanced => continue,
            BodyProgress::NeedData => {
                if eof {
                    return Err(Error::UnexpectedEof);
                }
                let read = stream.read(&mut buffer).await?;
                if read == 0 {
                    decoder.mark_eof();
                    eof = true;
                    continue;
                }
                decoder.feed(&buffer[..read])?;
            }
        }
    }
}

/// `shiguredo_http11::Response` を `S3Response` に変換する
fn into_s3_response(response: shiguredo_http11::Response) -> S3Response {
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect();
    S3Response::new(
        response.status_code(),
        headers,
        response.body_bytes().unwrap_or_default().to_vec(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use shiguredo_s3::chunked::{ChunkedBody, ChunkedBodyParams};
    use shiguredo_s3::types::ChecksumAlgorithm;
    use tokio::io::AsyncReadExt;

    /// テスト用の S3Request を作る
    fn test_request(body: shiguredo_s3::RequestBody) -> S3Request {
        S3Request {
            method: "PUT".to_string(),
            uri: "/bucket/key".to_string(),
            headers: vec![
                ("host".to_string(), "example.com".to_string()),
                ("x-amz-date".to_string(), "20130524T000000Z".to_string()),
            ],
            body,
            host: "example.com".to_string(),
            port: 443,
            https: true,
            expect_no_body: false,
        }
    }

    /// バッファ済みボディが HTTP/1.1 リクエストに含まれること
    #[test]
    fn test_encode_request_with_bytes() {
        let encoded = encode_request(&test_request(shiguredo_s3::RequestBody::Bytes(
            b"abc".to_vec(),
        )))
        .expect("リクエストのエンコードに成功すること");
        let text = String::from_utf8(encoded).expect("エンコード結果が UTF-8 であること");
        assert!(text.starts_with("PUT /bucket/key HTTP/1.1\r\n"));
        assert!(text.to_ascii_lowercase().contains("content-length: 3"));
        assert!(text.ends_with("\r\n\r\nabc"));
    }

    /// 空ボディのリクエストは本文なしでエンコードされること
    #[test]
    fn test_encode_request_without_body() {
        let encoded = encode_request(&test_request(shiguredo_s3::RequestBody::Empty))
            .expect("リクエストのエンコードに成功すること");
        let text = String::from_utf8(encoded).expect("エンコード結果が UTF-8 であること");
        assert!(text.ends_with("\r\n\r\n"));
    }

    /// ストリーミングボディはバッファ済みエンコーダで拒否すること
    #[test]
    fn test_encode_request_rejects_streaming_body() {
        let body = ChunkedBody::new(ChunkedBodyParams {
            content_length: 0,
            chunk_size: 8 * 1024,
            checksum: Some(ChecksumAlgorithm::Crc32),
            signing: None,
        })
        .expect("ChunkedBody の構築に成功すること");
        let result = encode_request(&test_request(shiguredo_s3::RequestBody::Stream(Box::new(
            body,
        ))));
        assert!(matches!(result, Err(Error::UnsupportedBody)));
    }

    /// ヘッダー部だけをエンコードできること
    #[test]
    fn test_encode_head() {
        let request = test_request(shiguredo_s3::RequestBody::Empty);
        let encoded = encode_head(&request).expect("ヘッダーのエンコードに成功すること");
        let text = String::from_utf8(encoded).expect("エンコード結果が UTF-8 であること");
        assert!(text.starts_with("PUT /bucket/key HTTP/1.1\r\n"));
        assert!(text.contains("host: example.com\r\n"));
        assert!(text.ends_with("\r\n\r\n"));
    }

    /// ストリーミングボディが aws-chunked として書き出されること
    #[tokio::test]
    async fn test_write_streaming_body() {
        let (mut reader, mut writer) = tokio::io::duplex(1024);
        let mut body = ChunkedBody::new(ChunkedBodyParams {
            content_length: 9,
            chunk_size: 8 * 1024,
            checksum: Some(ChecksumAlgorithm::Crc32),
            signing: None,
        })
        .expect("ChunkedBody の構築に成功すること");
        let mut source = b"123456789".as_slice();

        write_streaming_body(&mut writer, &mut body, &mut source)
            .await
            .expect("ストリーミングボディの書き込みに成功すること");
        drop(writer);

        let mut encoded = Vec::new();
        reader
            .read_to_end(&mut encoded)
            .await
            .expect("エンコード結果の読み取りに成功すること");
        assert_eq!(
            String::from_utf8(encoded).expect("エンコード結果が UTF-8 であること"),
            "9\r\n123456789\r\n0\r\nx-amz-checksum-crc32:y/Q5Jg==\r\n\r\n"
        );
    }
}
