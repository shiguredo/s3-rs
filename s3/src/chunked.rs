//! AWS Signature V4 の aws-chunked 形式を扱うモジュール
//!
//! S3 の chunked upload で使う aws-chunked のボディを、I/O に依存しない
//! 状態機械として提供する。I/O 層は `update` と `finish` を駆動するだけでよい。
//!
//! 仕様:
//! - <https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-streaming.html>
//! - <https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-streaming-trailers.html>
//!
//! 上記の仕様は将来変更される可能性がある。

use std::fmt;

use base64ct::{Base64, Encoding};

use crate::error::Error;
use crate::signing::{derive_signing_key, hex_encode, hex_sha256, hmac_sha256};
use crate::types::ChecksumAlgorithm;

/// 1 チャンクの最小データ長 (AWS の仕様)
const MIN_CHUNK_SIZE: usize = 8 * 1024;
/// 署名付きチャンクの署名ヘッダー
const CHUNK_SIGNATURE_HEADER: &str = ";chunk-signature=";
/// 署名の 16 進数表現の長さ
const SIGNATURE_HEX_LEN: usize = 64;
/// トレーラー署名のヘッダー名
const TRAILER_SIGNATURE_HEADER: &str = "x-amz-trailer-signature:";

/// 署名付きチャンクを生成するための鍵と署名コンテキスト
///
/// `key` は SigV4 の署名鍵、`seed_signature` はヘッダーだけを署名した
/// シード署名である。どちらも認証情報に由来するため `Debug` では伏せる。
pub struct ChunkSigningKey {
    key: [u8; 32],
    scope: String,
    amz_date: String,
    seed_signature: String,
}

impl ChunkSigningKey {
    /// 署名鍵とシード署名からコンテキストを作る
    pub fn new(
        key: [u8; 32],
        scope: impl Into<String>,
        amz_date: impl Into<String>,
        seed_signature: impl Into<String>,
    ) -> Self {
        Self {
            key,
            scope: scope.into(),
            amz_date: amz_date.into(),
            seed_signature: seed_signature.into(),
        }
    }

    /// アクセスキーとシークレットキーから署名鍵を導出してコンテキストを作る
    pub fn from_credentials(
        secret_access_key: &str,
        region: &str,
        date_stamp: &str,
        amz_date: impl Into<String>,
        scope: impl Into<String>,
        seed_signature: impl Into<String>,
    ) -> Self {
        Self::new(
            derive_signing_key(secret_access_key, date_stamp, region),
            scope,
            amz_date,
            seed_signature,
        )
    }
}

impl fmt::Debug for ChunkSigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChunkSigningKey")
            .field("key", &"<redacted>")
            .field("scope", &self.scope)
            .field("amz_date", &self.amz_date)
            .field("seed_signature", &"<redacted>")
            .finish()
    }
}

/// `ChunkedBody` の構築パラメータ
#[derive(Debug)]
pub struct ChunkedBodyParams {
    /// デコード後のボディ長 (バイト)
    pub content_length: u64,
    /// 1 チャンクあたりのデータ長 (バイト)
    pub chunk_size: usize,
    /// トレーラーで送るチェックサム
    pub checksum: Option<ChecksumAlgorithm>,
    /// 署名付きチャンクにする場合の署名コンテキスト
    pub signing: Option<ChunkSigningKey>,
}

/// aws-chunked のチェックサム状態
enum ChecksumState {
    Crc32(shiguredo_s3_crc::Crc32),
    Crc32c(shiguredo_s3_crc::Crc32c),
    Crc64Nvme(shiguredo_s3_crc::Crc64Nvme),
}

impl ChecksumState {
    /// アルゴリズムに対応する状態と、トレーラーに書く値を返す
    fn new(algorithm: &ChecksumAlgorithm) -> Result<(Self, &'static str, usize), Error> {
        // ヘッダー名の解決を共通化し、未対応アルゴリズムのエラーを揃える
        let name = crate::checksum::header_name(algorithm)?;
        let (state, value_len) = match algorithm {
            ChecksumAlgorithm::Crc32 => (Self::Crc32(shiguredo_s3_crc::Crc32::new()), 8),
            ChecksumAlgorithm::Crc32C => (Self::Crc32c(shiguredo_s3_crc::Crc32c::new()), 8),
            ChecksumAlgorithm::Crc64Nvme => {
                (Self::Crc64Nvme(shiguredo_s3_crc::Crc64Nvme::new()), 12)
            }
            // 現時点のストリーミング実装は CRC トレーラーのみ扱う
            ChecksumAlgorithm::Sha1 | ChecksumAlgorithm::Sha256 => {
                return Err(Error::InvalidInput(
                    "streaming checksum trailer supports CRC algorithms only".to_string(),
                ));
            }
            other => {
                return Err(Error::InvalidInput(format!(
                    "unsupported checksum algorithm for streaming: {}",
                    other.as_str()
                )));
            }
        };
        Ok((state, name, value_len))
    }

    /// データをチェックサム状態へ反映する
    fn update(&mut self, data: &[u8]) {
        match self {
            Self::Crc32(crc) => {
                crc.update(data);
            }
            Self::Crc32c(crc) => {
                crc.update(data);
            }
            Self::Crc64Nvme(crc) => {
                crc.update(data);
            }
        }
    }

    /// 現在のチェックサムを Base64 で返す
    fn finalize(self) -> String {
        match self {
            Self::Crc32(crc) => Base64::encode_string(&crc.finalize().to_be_bytes()),
            Self::Crc32c(crc) => Base64::encode_string(&crc.finalize().to_be_bytes()),
            Self::Crc64Nvme(crc) => Base64::encode_string(&crc.finalize().to_be_bytes()),
        }
    }
}

/// 署名付きチャンクの連鎖状態
struct SigningState {
    key: [u8; 32],
    scope: String,
    amz_date: String,
    previous_signature: String,
    empty_payload_hash: String,
}

impl SigningState {
    fn new(context: ChunkSigningKey) -> Self {
        Self {
            key: context.key,
            scope: context.scope,
            amz_date: context.amz_date,
            previous_signature: context.seed_signature,
            empty_payload_hash: hex_sha256(b""),
        }
    }

    /// チャンク 1 個分の署名を計算し、直前の署名を更新する
    fn sign_chunk(&mut self, data: &[u8]) -> String {
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256-PAYLOAD\n{}\n{}\n{}\n{}\n{}",
            self.amz_date,
            self.scope,
            self.previous_signature,
            self.empty_payload_hash,
            hex_sha256(data)
        );
        let signature = hex_encode(&hmac_sha256(&self.key, string_to_sign.as_bytes()));
        self.previous_signature = signature.clone();
        signature
    }

    /// トレーラー 1 個分の署名を計算する
    fn sign_trailer(&self, trailer: &str) -> String {
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256-TRAILER\n{}\n{}\n{}\n{}",
            self.amz_date,
            self.scope,
            self.previous_signature,
            hex_sha256(trailer.as_bytes())
        );
        hex_encode(&hmac_sha256(&self.key, string_to_sign.as_bytes()))
    }
}

/// aws-chunked のエンコーダ
///
/// 署名付きチャンクと、CRC トレーラー付きの署名なしチャンクを扱う。
/// `update` でデータを渡し、最後に `finish` を呼ぶと最終チャンクと
/// トレーラーが出力される。
pub struct ChunkedBody {
    content_length: u64,
    chunk_size: usize,
    encoded_content_length: u64,
    checksum_name: Option<&'static str>,
    checksum_value_len: usize,
    checksum: Option<ChecksumState>,
    signing: Option<SigningState>,
    pending: Vec<u8>,
    received: u64,
    finished: bool,
}

impl ChunkedBody {
    /// パラメータからエンコーダを作る
    ///
    /// 署名なしの場合はトレーラー用チェックサムが必須である。
    /// 署名なしでチェックサムもない場合は、署名のない aws-chunked を
    /// 使う意味がないためエラーにする。
    pub fn new(params: ChunkedBodyParams) -> Result<Self, Error> {
        if params.chunk_size < MIN_CHUNK_SIZE {
            return Err(Error::InvalidInput(format!(
                "chunk_size must be at least {MIN_CHUNK_SIZE} bytes"
            )));
        }
        if params.content_length > 0 && params.chunk_size == 0 {
            return Err(Error::InvalidInput(
                "chunk_size must not be zero".to_string(),
            ));
        }
        if params.signing.is_none() && params.checksum.is_none() {
            return Err(Error::InvalidInput(
                "unsigned chunked body requires a trailer checksum".to_string(),
            ));
        }

        let (checksum, checksum_name, checksum_value_len) = match params.checksum {
            Some(algorithm) => {
                let (state, name, value_len) = ChecksumState::new(&algorithm)?;
                (Some(state), Some(name), value_len)
            }
            None => (None, None, 0),
        };

        let signed = params.signing.is_some();
        let encoded_content_length = encoded_content_length(
            params.content_length,
            params.chunk_size,
            signed,
            checksum_name,
            checksum_value_len,
        );

        Ok(Self {
            content_length: params.content_length,
            chunk_size: params.chunk_size,
            encoded_content_length,
            checksum_name,
            checksum_value_len,
            checksum,
            signing: params.signing.map(SigningState::new),
            pending: Vec::new(),
            received: 0,
            finished: false,
        })
    }

    /// エンコード後の Content-Length を返す
    pub fn encoded_content_length(&self) -> u64 {
        self.encoded_content_length
    }

    /// デコード後のボディ長を返す
    pub fn content_length(&self) -> u64 {
        self.content_length
    }

    /// データを渡し、エンコード済みのバイト列を `out` に追記する
    ///
    /// データは内部で `chunk_size` 単位に分割される。
    /// 予定した `content_length` を超えた場合はエラーを返す。
    pub fn update(&mut self, input: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
        if self.finished {
            return Err(Error::InvalidInput(
                "ChunkedBody::update called after finish".to_string(),
            ));
        }
        let new_received = self
            .received
            .checked_add(input.len() as u64)
            .ok_or_else(|| Error::InvalidInput("content length overflow".to_string()))?;
        if new_received > self.content_length {
            return Err(Error::InvalidInput(format!(
                "body is longer than content_length: {} > {}",
                new_received, self.content_length
            )));
        }
        self.received = new_received;

        let mut rest = input;
        while !rest.is_empty() {
            let remaining_in_chunk = self.chunk_size - self.pending.len();
            let take = remaining_in_chunk.min(rest.len());
            self.pending.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.pending.len() == self.chunk_size {
                self.emit_data_chunk(out);
            }
        }
        Ok(())
    }

    /// 最終チャンクとトレーラーを出力する
    ///
    /// `update` で渡した合計が `content_length` と一致しない場合はエラーを返す。
    pub fn finish(&mut self, out: &mut Vec<u8>) -> Result<(), Error> {
        if self.finished {
            return Err(Error::InvalidInput(
                "ChunkedBody::finish called twice".to_string(),
            ));
        }
        if self.received != self.content_length {
            return Err(Error::InvalidInput(format!(
                "body is shorter than content_length: {} < {}",
                self.received, self.content_length
            )));
        }

        if !self.pending.is_empty() {
            self.emit_data_chunk(out);
        }

        if let Some(signing) = self.signing.as_mut() {
            let signature = signing.sign_chunk(b"");
            out.extend_from_slice(format!("0{CHUNK_SIGNATURE_HEADER}{signature}\r\n").as_bytes());
        } else {
            out.extend_from_slice(b"0\r\n");
        }

        if let Some(checksum) = self.checksum.take() {
            let name = self
                .checksum_name
                .expect("checksum_name is set when checksum is set");
            let value = checksum.finalize();
            let trailer_line = format!("{name}:{value}\r\n");

            if let Some(signing) = self.signing.as_ref() {
                // トレーラー署名のハッシュ対象は LF 終端の 1 行である
                let trailer_for_hash = format!("{name}:{value}\n");
                let signature = signing.sign_trailer(&trailer_for_hash);
                out.extend_from_slice(trailer_line.as_bytes());
                out.extend_from_slice(
                    format!("{TRAILER_SIGNATURE_HEADER}{signature}\r\n").as_bytes(),
                );
            } else {
                out.extend_from_slice(trailer_line.as_bytes());
            }
        }

        // ボディ全体の終端となる空行。トレーラーは最終チャンクの行とこの空行の間に
        // 置く必要がある。最終チャンクの直後に空行を書くと、トレーラーがないものと
        // して扱われるか、トレーラーの終端がないボディとして拒否される。
        out.extend_from_slice(b"\r\n");

        self.finished = true;
        Ok(())
    }

    /// 溜まっているデータを 1 チャンクとして出力する
    fn emit_data_chunk(&mut self, out: &mut Vec<u8>) {
        let data = std::mem::take(&mut self.pending);
        if let Some(checksum) = self.checksum.as_mut() {
            checksum.update(&data);
        }

        if let Some(signing) = self.signing.as_mut() {
            let signature = signing.sign_chunk(&data);
            out.extend_from_slice(
                format!("{:x}{CHUNK_SIGNATURE_HEADER}{signature}\r\n", data.len()).as_bytes(),
            );
        } else {
            out.extend_from_slice(format!("{:x}\r\n", data.len()).as_bytes());
        }
        out.extend_from_slice(&data);
        out.extend_from_slice(b"\r\n");
    }
}

impl fmt::Debug for ChunkedBody {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChunkedBody")
            .field("content_length", &self.content_length)
            .field("chunk_size", &self.chunk_size)
            .field("encoded_content_length", &self.encoded_content_length)
            .field("checksum_name", &self.checksum_name)
            .field("checksum_value_len", &self.checksum_value_len)
            .field("signed", &self.signing.is_some())
            .field("received", &self.received)
            .field("finished", &self.finished)
            .finish()
    }
}

/// エンコード後の Content-Length を計算する
fn encoded_content_length(
    content_length: u64,
    chunk_size: usize,
    signed: bool,
    checksum_name: Option<&str>,
    checksum_value_len: usize,
) -> u64 {
    let mut total = 0u64;
    let mut remaining = content_length;
    while remaining > 0 {
        let chunk_len = remaining.min(chunk_size as u64);
        total += chunk_len;
        total += hex_len(chunk_len as usize) as u64;
        total += if signed {
            // ";chunk-signature=" + 署名 + CRLF + データ後の CRLF
            (CHUNK_SIGNATURE_HEADER.len() + SIGNATURE_HEX_LEN + 4) as u64
        } else {
            // サイズ行の CRLF + データ後の CRLF
            4
        };
        remaining -= chunk_len;
    }

    // 最終チャンク
    total += if signed {
        // "0" + ";chunk-signature=" + 署名 + CRLF
        (1 + CHUNK_SIGNATURE_HEADER.len() + SIGNATURE_HEX_LEN + 2) as u64
    } else {
        // "0" + CRLF
        3
    };

    // トレーラー
    if let Some(name) = checksum_name {
        total += (name.len() + 1 + checksum_value_len + 2) as u64;
        if signed {
            // トレーラー署名行
            total += (TRAILER_SIGNATURE_HEADER.len() + SIGNATURE_HEX_LEN + 2) as u64;
        }
    }

    // ボディ全体の終端となる空行
    total + 2
}

/// 16 進数表現の桁数を返す
fn hex_len(value: usize) -> usize {
    format!("{value:x}").len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signing::sha256;

    // AWS 公式テストベクトルで使うクレデンシャル
    const SECRET_ACCESS_KEY: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
    const AMZ_DATE: &str = "20130524T000000Z";
    const SCOPE: &str = "20130524/us-east-1/s3/aws4_request";

    /// 65 KB の 'a' からなるテストデータを返す
    fn test_data() -> Vec<u8> {
        vec![b'a'; 66_560]
    }

    /// 署名付きチャンクのテスト用パラメータを返す
    fn signed_params(
        seed_signature: &str,
        checksum: Option<ChecksumAlgorithm>,
    ) -> ChunkedBodyParams {
        ChunkedBodyParams {
            content_length: 66_560,
            chunk_size: 65_536,
            checksum,
            signing: Some(ChunkSigningKey::from_credentials(
                SECRET_ACCESS_KEY,
                "us-east-1",
                "20130524",
                AMZ_DATE,
                SCOPE,
                seed_signature,
            )),
        }
    }

    /// AWS 公式テストベクトルの署名付きチャンクを検証する
    #[test]
    fn test_signed_chunks_match_aws_vector() {
        let mut body = ChunkedBody::new(signed_params(
            "4f232c4386841ef735655705268965c44a0e4690baa4adea153f7db9fa80a0a9",
            None,
        ))
        .expect("署名付きチャンクの構築に成功すること");

        let mut out = Vec::new();
        body.update(&test_data(), &mut out)
            .expect("チャンクのエンコードに成功すること");
        body.finish(&mut out)
            .expect("最終チャンクのエンコードに成功すること");

        assert_eq!(body.encoded_content_length(), 66_824);
        assert_eq!(out.len() as u64, body.encoded_content_length());

        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with(
            "10000;chunk-signature=ad80c730a21e5b8d04586a2213dd63b9a0e99e0e2307b0ade35a65485a288648\r\n"
        ));
        assert!(text.contains(
            "\r\n400;chunk-signature=0055627c9e194cb4542bae2aa5492e3c1575bbb81b612b7d234b86a503ef5497\r\n"
        ));
        assert!(text.contains(
            "\r\n0;chunk-signature=b6c6ea8a5354eaf15b3cb7646744f4275b71ea724fed81ceb9323e279d449df9\r\n\r\n"
        ));
    }

    /// AWS 公式テストベクトルのトレーラー付きチャンクを検証する
    #[test]
    fn test_signed_trailer_matches_aws_vector() {
        let mut body = ChunkedBody::new(signed_params(
            "106e2a8a18243abcf37539882f36619c00e2dfc72633413f02d3b74544bfeb8e",
            Some(ChecksumAlgorithm::Crc32C),
        ))
        .expect("トレーラー付きチャンクの構築に成功すること");

        let mut out = Vec::new();
        body.update(&test_data(), &mut out)
            .expect("チャンクのエンコードに成功すること");
        body.finish(&mut out)
            .expect("最終チャンクのエンコードに成功すること");

        assert_eq!(body.encoded_content_length(), 66_946);
        assert_eq!(out.len() as u64, body.encoded_content_length());

        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with(
            "10000;chunk-signature=b474d8862b1487a5145d686f57f013e54db672cee1c953b3010fb58501ef5aa2\r\n"
        ));
        assert!(text.contains(
            "\r\n400;chunk-signature=1c1344b170168f8e65b41376b44b20fe354e373826ccbbe2c1d40a8cae51e5c7\r\n"
        ));
        // CRLF の位置を間違えても全体の長さは変わらないため、最終チャンクから
        // ボディの終端までを連続した 1 つの文字列として検証する
        assert!(text.ends_with(concat!(
            "\r\n0;chunk-signature=2ca2aba2005185cf7159c6277faf83795951dd77a3a99e6e65d5c9f85863f992\r\n",
            "x-amz-checksum-crc32c:sOO8/Q==\r\n",
            "x-amz-trailer-signature:d81f82fc3505edab99d459891051a732e8730629a2e4a59689829ca17fe2e435\r\n",
            "\r\n",
        )));
    }

    /// 署名なしトレーラーのチェックサムと長さを検証する
    #[test]
    fn test_unsigned_trailer_writes_checksum() {
        let mut body = ChunkedBody::new(ChunkedBodyParams {
            content_length: 9,
            chunk_size: 8 * 1024,
            checksum: Some(ChecksumAlgorithm::Crc32),
            signing: None,
        })
        .expect("署名なしトレーラーの構築に成功すること");

        let mut out = Vec::new();
        body.update(b"123456789", &mut out)
            .expect("チャンクのエンコードに成功すること");
        body.finish(&mut out)
            .expect("最終チャンクのエンコードに成功すること");

        assert_eq!(out.len() as u64, body.encoded_content_length());
        let text = String::from_utf8_lossy(&out);
        assert_eq!(
            text,
            "9\r\n123456789\r\n0\r\nx-amz-checksum-crc32:y/Q5Jg==\r\n\r\n"
        );
    }

    /// チャンクサイズが小さすぎる場合はエラーになること
    #[test]
    fn test_rejects_too_small_chunk_size() {
        let result = ChunkedBody::new(ChunkedBodyParams {
            content_length: 1,
            chunk_size: 1024,
            checksum: Some(ChecksumAlgorithm::Crc32),
            signing: None,
        });
        assert!(result.is_err());
    }

    /// 署名なしでチェックサムもない場合はエラーになること
    #[test]
    fn test_rejects_unsigned_without_checksum() {
        let result = ChunkedBody::new(ChunkedBodyParams {
            content_length: 1,
            chunk_size: 8 * 1024,
            checksum: None,
            signing: None,
        });
        assert!(result.is_err());
    }

    /// content_length より短いデータで finish するとエラーになること
    #[test]
    fn test_rejects_short_body() {
        let mut body = ChunkedBody::new(ChunkedBodyParams {
            content_length: 10,
            chunk_size: 8 * 1024,
            checksum: Some(ChecksumAlgorithm::Crc32),
            signing: None,
        })
        .expect("署名なしトレーラーの構築に成功すること");

        let mut out = Vec::new();
        body.update(b"1234", &mut out)
            .expect("チャンクのエンコードに成功すること");
        assert!(body.finish(&mut out).is_err());
    }

    /// content_length を超えるデータは受け付けないこと
    #[test]
    fn test_rejects_long_body() {
        let mut body = ChunkedBody::new(ChunkedBodyParams {
            content_length: 4,
            chunk_size: 8 * 1024,
            checksum: Some(ChecksumAlgorithm::Crc32),
            signing: None,
        })
        .expect("署名なしトレーラーの構築に成功すること");

        let mut out = Vec::new();
        assert!(body.update(b"12345", &mut out).is_err());
    }

    /// SHA-1 / SHA-256 のトレーラーは未対応であること
    #[test]
    fn test_rejects_sha_checksum() {
        let result = ChunkedBody::new(ChunkedBodyParams {
            content_length: 1,
            chunk_size: 8 * 1024,
            checksum: Some(ChecksumAlgorithm::Sha256),
            signing: None,
        });
        assert!(result.is_err());
    }

    /// 署名の検証に使わない SHA-256 参照実装をコンパイル時に使う
    #[test]
    fn test_empty_sha256_reference() {
        assert_eq!(
            hex_encode(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
