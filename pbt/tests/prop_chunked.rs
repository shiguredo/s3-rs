//! aws-chunked（署名なし CRC トレーラー）の分割一致性の PBT。

use base64ct::{Base64, Encoding};
use noprop::{Runner, sample_u8, sample_usize_in, seed_from_env_or_time};
use shiguredo_s3::chunked::{ChunkedBody, ChunkedBodyParams};
use shiguredo_s3::types::ChecksumAlgorithm;

/// aws-chunked の署名なしボディをデコードして、データとトレーラーを返す
fn decode_unsigned_chunked(input: &[u8]) -> (Vec<u8>, String) {
    let mut pos = 0;
    let mut data = Vec::new();

    loop {
        let line_end = find_crlf(&input[pos..]).expect("チャンクサイズ行の CRLF が存在すること");
        let size_text = std::str::from_utf8(&input[pos..pos + line_end])
            .expect("チャンクサイズが UTF-8 であること");
        let size =
            usize::from_str_radix(size_text, 16).expect("チャンクサイズが 16 進数であること");
        pos += line_end + 2;

        if size == 0 {
            break;
        }

        data.extend_from_slice(&input[pos..pos + size]);
        pos += size;
        assert_eq!(
            &input[pos..pos + 2],
            b"\r\n",
            "チャンクデータの終端が CRLF であること"
        );
        pos += 2;
    }

    let mut checksum = String::new();
    loop {
        let line_end = find_crlf(&input[pos..]).expect("トレーラー行の CRLF が存在すること");
        if line_end == 0 {
            pos += 2;
            break;
        }
        let line = std::str::from_utf8(&input[pos..pos + line_end])
            .expect("トレーラー行が UTF-8 であること");
        if let Some(value) = line.strip_prefix("x-amz-checksum-") {
            checksum = value
                .split_once(':')
                .expect("トレーラーが名前と値に分かれていること")
                .1
                .to_string();
        }
        pos += line_end + 2;
    }

    assert_eq!(pos, input.len(), "入力全体を消費すること");
    (data, checksum)
}

/// スライス内の最初の CRLF の位置を返す
fn find_crlf(input: &[u8]) -> Option<usize> {
    input.windows(2).position(|window| window == b"\r\n")
}

#[test]
fn properties() {
    let seed =
        seed_from_env_or_time("SHIGUREDO_S3_CHUNKED_PROP_SEED").expect("シードの取得に失敗しない");
    Runner::new(seed)
        .run(256, |ctx| {
            let len = sample_usize_in(ctx, 0..=4096);
            let mut bytes = Vec::new();
            for _ in 0..len {
                bytes.push(sample_u8(ctx));
            }
            let chunk_size = sample_usize_in(ctx, 8 * 1024..=16 * 1024);

            // 3 種の CRC をランダムに選ぶ
            let (algorithm, expected_checksum) = match sample_usize_in(ctx, 0..=2) {
                0 => (
                    ChecksumAlgorithm::Crc32,
                    Base64::encode_string(&shiguredo_s3_crc::crc32(&bytes).to_be_bytes()),
                ),
                1 => (
                    ChecksumAlgorithm::Crc32C,
                    Base64::encode_string(&shiguredo_s3_crc::crc32c(&bytes).to_be_bytes()),
                ),
                _ => (
                    ChecksumAlgorithm::Crc64Nvme,
                    Base64::encode_string(&shiguredo_s3_crc::crc64nvme(&bytes).to_be_bytes()),
                ),
            };

            let mut body = ChunkedBody::new(ChunkedBodyParams {
                content_length: len as u64,
                chunk_size,
                checksum: Some(algorithm),
                signing: None,
            })
            .expect("ChunkedBody の構築に成功すること");

            let mut out = Vec::new();
            let mut offset = 0;
            while offset < bytes.len() {
                let remaining = bytes.len() - offset;
                let take = sample_usize_in(ctx, 1..=remaining);
                body.update(&bytes[offset..offset + take], &mut out)
                    .expect("チャンクのエンコードに成功すること");
                offset += take;
            }
            body.finish(&mut out)
                .expect("最終チャンクのエンコードに成功すること");

            assert_eq!(
                out.len() as u64,
                body.encoded_content_length(),
                "エンコード後の長さが Content-Length と一致すること"
            );
            let (decoded, checksum) = decode_unsigned_chunked(&out);
            assert_eq!(decoded, bytes, "デコードしたデータが入力と一致すること");
            assert_eq!(
                checksum, expected_checksum,
                "トレーラーのチェックサムが一致すること"
            );

            Ok(())
        })
        .expect("PBT が通る");
}
