//! S3 Tables リクエストの符号化が入力を保つことの PBT。
//!
//! テーブルバケット名は API の `[0-9a-z-]{3,63}` から取り、ARN のパスは
//! コロンとスラッシュを必ず含む。署名は名前が変わると変わり、
//! 送信用 URI の ARN セグメントは 1 回だけのパーセントエンコードである。

use std::time::{Duration, UNIX_EPOCH};

use nojson::RawJson;
use noprop::{Ratio, Runner, sample_usize_in, sample_with_boundaries, seed_from_env_or_time};
use shiguredo_s3tables::{Client, Config, Credentials};

const NAME_CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789-";

fn client() -> Client {
    Client::from_conf(
        Config::builder()
            .region("us-east-1")
            .credentials_provider(Credentials::new(
                "AKIAIOSFODNN7EXAMPLE",
                "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
                None,
                None,
                "pbt",
            ))
            .build()
            .expect("設定の構築に成功すること"),
    )
}

fn sample_name(ctx: &mut noprop::TestCaseContext) -> String {
    // 境界 3 と 63 は各ケースの約 1/10。残りは 3 以上 63 以下の一様分布。
    // 256 ケースで長さ 3 を一度も引かない確率は約 (0.9)^256。
    let length = sample_with_boundaries(ctx, &[3usize, 63], Ratio::one_nth(5), |ctx| {
        sample_usize_in(ctx, 3..=63)
    });
    let mut name = String::new();
    for _ in 0..length {
        let index = sample_usize_in(ctx, 0..NAME_CHARS.len());
        name.push(NAME_CHARS[index] as char);
    }
    name
}

fn different_name(name: &str) -> String {
    let mut chars: Vec<char> = name.chars().collect();
    let last = chars.len() - 1;
    chars[last] = if chars[last] == 'a' { 'b' } else { 'a' };
    chars.into_iter().collect()
}

/// RFC 3986 の非予約文字以外を 1 回エンコードする
fn encode_once(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::new();
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => {
                encoded.push('%');
                encoded.push(HEX[(byte >> 4) as usize] as char);
                encoded.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
    }
    encoded
}

#[test]
fn request_encoding_preserves_inputs() {
    let seed =
        seed_from_env_or_time("SHIGUREDO_S3TABLES_PROP_SEED").expect("シードの取得に失敗しない");
    let short_names = std::cell::Cell::new(0usize);
    let long_names = std::cell::Cell::new(0usize);
    let hyphenated = std::cell::Cell::new(0usize);
    let client = client();
    let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);

    let mut runner = Runner::new(seed);
    runner
        .run(256, |ctx| {
            let name = sample_name(ctx);
            if name.len() == 3 {
                short_names.set(short_names.get() + 1);
            }
            if name.len() == 63 {
                long_names.set(long_names.get() + 1);
            }
            if name.contains('-') {
                hyphenated.set(hyphenated.get() + 1);
            }

            let request = client
                .create_table_bucket()
                .name(&name)
                .build_request(now)
                .expect("有効なテーブルバケット名でリクエストを作れること");
            assert_eq!(request.method, "PUT");
            assert_eq!(request.uri, "/buckets");
            assert!(request.header("x-amz-content-sha256").is_none());
            let authorization = request
                .header("authorization")
                .expect("Authorization があること");
            assert!(authorization.contains("/us-east-1/s3tables/aws4_request"));

            let body = std::str::from_utf8(&request.body).expect("ボディが UTF-8 であること");
            let json = RawJson::parse(body).expect("ボディが JSON であること");
            let parsed: String = json
                .value()
                .to_member("name")
                .expect("オブジェクトであること")
                .required()
                .expect("name があること")
                .try_into()
                .expect("name が文字列であること");
            assert_eq!(parsed, name);

            let other = different_name(&name);
            let other_request = client
                .create_table_bucket()
                .name(&other)
                .build_request(now)
                .expect("別の名前でもリクエストを作れること");
            assert_ne!(
                request.header("authorization"),
                other_request.header("authorization"),
                "ボディが変わると署名も変わること"
            );

            // コロンとスラッシュを必ず含む ARN。送信用パスは 1 回エンコードである。
            let arn = format!("arn:aws:s3tables:us-east-1:123456789012:bucket/{name}");
            let get = client
                .get_table_bucket()
                .table_bucket_arn(&arn)
                .build_request(now)
                .expect("ARN 付きの取得リクエストを作れること");
            let segment = get
                .uri
                .strip_prefix("/buckets/")
                .expect("取得パスが /buckets/ で始まること");
            assert_eq!(segment, encode_once(&arn));
            assert!(
                !segment.contains("%252F"),
                "ワイヤ上で二重エンコードしないこと"
            );
            Ok(())
        })
        .expect("PBT が通る");

    assert!(
        short_names.get() > 0,
        "長さ 3 の名前を試していない\n{runner}"
    );
    assert!(
        long_names.get() > 0,
        "長さ 63 の名前を試していない\n{runner}"
    );
    assert!(
        hyphenated.get() > 0,
        "ハイフンを含む名前を試していない\n{runner}"
    );
}
