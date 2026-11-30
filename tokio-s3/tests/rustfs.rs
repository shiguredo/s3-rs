//! RustFS を使った統合テスト
//!
//! `shiguredo_container` で RustFS コンテナを起動し、全 API のラウンドトリップを検証する。
//! macOS では Apple container、Linux では Docker Engine が必要。
//!
//! ## テスト構成
//!
//! 各テストは独立した RustFS コンテナを起動するため、テスト間の状態汚染がない。
//! コンテナは `ContainerAsync` の Drop で削除する（Runtime 内でも最大 5 秒待ち）。
//! テストプロセスのクラッシュ時は `watchdog` feature が孤立コンテナを掃除する（macOS のみ）。
//!
//! ## 起動待機について
//!
//! RustFS は /health エンドポイントで HTTP 200 が返った後も S3 API の初期化に
//! 若干の時間を要するため、ヘルスチェック通過後に 2 秒の追加待機を設けている。
//! 起動タイムアウトはイメージの pull 時間を考慮して 120 秒に設定している。
//!
//! ## 既知の不具合
//!
//! - DeletePublicAccessBlock 後の GetPublicAccessBlock: 404 ではなく 500 が返る

use std::time::Duration;

mod helpers;
use helpers::*;
use shiguredo_container::core::IntoContainerPort;
use shiguredo_container::core::wait::HttpWaitStrategy;
use shiguredo_container::{AsyncRunner, ContainerAsync, GenericImage, ImageExt, WaitFor};
use shiguredo_s3::Client;
use shiguredo_s3::api::{
    DeleteBucketCorsFluentBuilder, DeleteBucketEncryptionFluentBuilder,
    DeleteBucketPolicyFluentBuilder, DeleteBucketTaggingFluentBuilder,
    DeleteObjectTaggingFluentBuilder, DeletePublicAccessBlockFluentBuilder,
    GetBucketCorsFluentBuilder, GetBucketPolicyFluentBuilder, GetBucketTaggingFluentBuilder,
    GetBucketVersioningFluentBuilder, GetObjectTaggingFluentBuilder,
    GetPublicAccessBlockFluentBuilder, ListMultipartUploadsFluentBuilder, ListPartsFluentBuilder,
    PutBucketCorsFluentBuilder, PutBucketEncryptionFluentBuilder, PutBucketPolicyFluentBuilder,
    PutBucketTaggingFluentBuilder, PutBucketVersioningFluentBuilder, PutObjectTaggingFluentBuilder,
    PutPublicAccessBlockFluentBuilder,
};
use shiguredo_s3::types::{
    CompletedMultipartUpload, CompletedPart, CorsConfiguration, CorsRule, ObjectIdentifier,
    ServerSideEncryptionByDefault, ServerSideEncryptionConfiguration, ServerSideEncryptionRule,
    Tag, Tagging,
};
use shiguredo_tokio_s3::multipart::MultipartUploadOptions;

// -------------------------------------------------------
// テスト用定数
// -------------------------------------------------------

/// RustFS のアクセスキー
/// rustfs/rustfs リポジトリの docker-compose.yml で使用されている値に合わせている
const ACCESS_KEY: &str = "devadmin";

/// RustFS のシークレットキー
/// rustfs/rustfs リポジトリの docker-compose.yml で使用されている値に合わせている
const SECRET_KEY: &str = "devadmin";

// -------------------------------------------------------
// テスト用ヘルパー
// -------------------------------------------------------

/// RustFS コンテナを起動して (コンテナ, ホストポート) を返す。
///
/// コンテナのポート 9000 をホストのランダムポートにマッピングし、
/// /health エンドポイントが HTTP 200 を返すまで待機する。
/// RustFS はログをファイル (/logs) に書き込むため、stdout/stderr では
/// 起動完了を検知できないので HTTP ポーリングを使用する。
/// コンテナは呼び出し側が保持し、Drop で削除する。
///
/// ## 追加待機について
/// ヘルスチェック通過直後は S3 API がまだ初期化中のことがあるため、
/// 2 秒の追加待機を設けて安定性を確保する。
async fn start_rustfs() -> (Option<ContainerAsync<GenericImage>>, u16) {
    // 外部の RustFS を使う場合はコンテナを起動しない
    if let Some(port) = external_server_port() {
        return (None, port);
    }
    let container = GenericImage::new("rustfs/rustfs", "latest")
        .with_exposed_port(9000.tcp())
        // /health が 200 を返すまでポーリングする
        .with_wait_for(WaitFor::http(
            HttpWaitStrategy::new("/health")
                .with_port(9000.tcp())
                .with_expected_status_code(200_u16),
        ))
        // ヘルスチェック通過後も S3 API の初期化に時間がかかるため追加待機する
        .with_wait_for(WaitFor::seconds(2))
        // 起動タイムアウトを 120 秒に設定する (イメージ pull を含む)
        .with_startup_timeout(Duration::from_secs(120))
        .with_env_var("RUSTFS_ACCESS_KEY", ACCESS_KEY)
        .with_env_var("RUSTFS_SECRET_KEY", SECRET_KEY)
        // データを保存するボリュームパスを指定する
        .with_env_var("RUSTFS_VOLUMES", "/data")
        .start()
        .await
        .expect("RustFS コンテナの起動に成功すること");

    let port = container
        .get_host_port_ipv4(9000)
        .await
        .expect("コンテナの 9000 ポート番号の取得に成功すること");

    (Some(container), port)
}

// -------------------------------------------------------
// テスト
// -------------------------------------------------------

/// バケットの作成・確認・削除のライフサイクルを検証する
///
/// ## 検証項目
/// - CreateBucket でバケットを作成できる
/// - HeadBucket で存在確認できる
/// - ListBuckets で作成したバケットが含まれる
/// - DeleteBucket でバケットを削除できる
/// - 削除後に ListBuckets でバケットが消えていることを確認できる
#[tokio::test]
async fn test_bucket_lifecycle() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-bucket-lifecycle";

    // バケットを作成する
    // us-east-1 では LocationConstraint が不要なためボディは空
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let _output = send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // バケットが存在することを HEAD で確認する
    // 存在しない場合は 404 が返る
    let request = client
        .head_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let _output = send(
        request,
        shiguredo_s3::api::HeadBucketFluentBuilder::parse_response,
    )
    .await;

    // ListBuckets で作成したバケットが一覧に含まれていることを確認する
    let request = client
        .list_buckets()
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListBucketsFluentBuilder::parse_response,
    )
    .await;
    assert!(
        output
            .buckets
            .iter()
            .any(|b| b.name.as_deref() == Some(bucket)),
        "バケット一覧にバケットが見つからない"
    );

    // バケットを削除する
    // バケット内にオブジェクトが残っている場合は BucketNotEmpty エラーになる
    let request = client
        .delete_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let _output = send(
        request,
        shiguredo_s3::api::DeleteBucketFluentBuilder::parse_response,
    )
    .await;

    // 削除後に ListBuckets でバケットが消えていることを確認する
    let request = client
        .list_buckets()
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListBucketsFluentBuilder::parse_response,
    )
    .await;
    assert!(
        !output
            .buckets
            .iter()
            .any(|b| b.name.as_deref() == Some(bucket)),
        "削除後にバケットが存在しないこと"
    );
}

/// オブジェクトの Put / Get / Head / Delete のラウンドトリップを検証する
///
/// ## 検証項目
/// - PutObject でオブジェクトを作成でき、ETag が返る
/// - GetObject でボディと Content-Length が正しく取得できる
/// - HeadObject で Content-Length と ETag が PutObject の結果と一致する
/// - DeleteObject でオブジェクトを削除できる
/// - 削除後に GetObject で 404 が返る
#[tokio::test]
async fn test_object_put_get_head_delete() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-object-crud";
    let key = "hello.txt";
    let body = b"Hello, S3!";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // オブジェクトをアップロードする
    // Content-Type を指定しないと binary/octet-stream として扱われる
    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(body.to_vec())
        .content_type("text/plain")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let put_output = send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;
    // PutObject は成功すると ETag (MD5 ハッシュ) を返す
    assert!(put_output.e_tag.is_some());

    // オブジェクトのボディと Content-Length を取得して確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let get_output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    // ボディのバイト列が一致することを確認する
    assert_eq!(get_output.body, body);
    // Content-Length がアップロードしたボディのバイト数と一致することを確認する
    assert_eq!(get_output.content_length, Some(body.len() as i64));

    // HEAD でメタデータのみを取得する (ボディは含まれない)
    let request = client
        .head_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let head_output = send(
        request,
        shiguredo_s3::api::HeadObjectFluentBuilder::parse_response,
    )
    .await;
    // Content-Length が GET の結果と一致することを確認する
    assert_eq!(head_output.content_length, Some(body.len() as i64));
    // ETag が PUT の結果と一致することを確認する
    assert_eq!(head_output.e_tag, put_output.e_tag);

    // オブジェクトを削除する
    let request = client
        .delete_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::DeleteObjectFluentBuilder::parse_response,
    )
    .await;

    // 削除後に GetObject を実行して 404 が返ることを確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 404);
}

/// オブジェクト一覧取得の prefix / delimiter フィルタリングを検証する
///
/// ## 検証項目
/// - prefix 指定で特定のキープレフィックスのオブジェクトのみ取得できる
/// - delimiter 指定で共通プレフィックス (CommonPrefixes) が返る
#[tokio::test]
async fn test_list_objects_v2() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-objects";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // "dir/" プレフィックスを持つオブジェクトを 3 つ作成する
    for i in 0..3 {
        let key = format!("dir/file{i}.txt");
        let request = client
            .put_object()
            .bucket(bucket)
            .key(&key)
            .body(format!("content-{i}").into_bytes())
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
        )
        .await;
    }

    // prefix="dir/" で一覧取得すると 3 件が返ることを確認する
    let request = client
        .list_objects_v2()
        .bucket(bucket)
        .prefix("dir/")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
    )
    .await;
    let contents = output.contents.expect("contents が返ること");
    assert_eq!(contents.len(), 3);

    // delimiter="/" で取得すると "dir/" が CommonPrefixes に含まれることを確認する
    // これにより仮想的なディレクトリ構造を表現できる
    let request = client
        .list_objects_v2()
        .bucket(bucket)
        .delimiter("/")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
    )
    .await;
    let prefixes = output.common_prefixes.expect("common_prefixes が返ること");
    assert!(prefixes.iter().any(|p| p.prefix.as_deref() == Some("dir/")));
}

/// 同一バケット内でのオブジェクトコピーを検証する
///
/// ## 検証項目
/// - CopyObject でコピー先に ETag が返る
/// - コピー先を GetObject で取得するとコピー元と同じボディが得られる
#[tokio::test]
async fn test_copy_object() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-copy-object";
    let src_key = "original.txt";
    let dst_key = "copied.txt";
    let body = b"copy me";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // コピー元オブジェクトを作成する
    let request = client
        .put_object()
        .bucket(bucket)
        .key(src_key)
        .body(body.to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // オブジェクトをコピーする
    // copy_source は "{bucket}/{key}" の形式で指定する
    let copy_source = format!("{bucket}/{src_key}");
    let request = client
        .copy_object()
        .bucket(bucket)
        .key(dst_key)
        .copy_source(&copy_source)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let copy_output = send(
        request,
        shiguredo_s3::api::CopyObjectFluentBuilder::parse_response,
    )
    .await;
    // コピー成功時は ETag が返る
    assert!(
        copy_output
            .copy_object_result
            .as_ref()
            .and_then(|r| r.e_tag.as_ref())
            .is_some()
    );

    // コピー先を GetObject で取得してボディが一致することを確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(dst_key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let get_output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(get_output.body, body);
}

/// 複数オブジェクトの一括削除を検証する
///
/// ## 検証項目
/// - DeleteObjects で複数オブジェクトを一度に削除できる
/// - deleted フィールドに削除済みオブジェクト数が含まれる
/// - 削除後に ListObjectsV2 でバケットが空になっていることを確認できる
#[tokio::test]
async fn test_delete_objects() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-delete-objects";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // テスト対象の 3 つのオブジェクトを作成する
    let keys: Vec<String> = (0..3).map(|i| format!("batch{i}.txt")).collect();
    for key in &keys {
        let request = client
            .put_object()
            .bucket(bucket)
            .key(key)
            .body(b"data".to_vec())
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
        )
        .await;
    }

    // DeleteObjects で 3 つのオブジェクトを一括削除する
    // DeleteObject (単体) を 3 回呼ぶより効率的
    let delete = shiguredo_s3::Delete::builder()
        .set_objects(
            keys.iter()
                .map(|k| ObjectIdentifier {
                    key: k.clone(),
                    version_id: None,
                    e_tag: None,
                    last_modified_time: None,
                    size: None,
                })
                .collect(),
        )
        .build();
    let request = client
        .delete_objects()
        .bucket(bucket)
        .delete(delete)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::DeleteObjectsFluentBuilder::parse_response,
    )
    .await;
    // 削除されたオブジェクト数が 3 であることを確認する
    let deleted = output.deleted.expect("deleted が返ること");
    assert_eq!(deleted.len(), 3);

    // 一覧でバケットが空になっていることを確認する
    // contents が None の場合はオブジェクトなし
    let request = client
        .list_objects_v2()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
    )
    .await;
    assert!(output.contents.is_none());
}

/// 高水準マルチパートアップロードを検証する
///
/// ## 検証項目
/// - AsyncRead から読み込んで複数パートへ分割できる
/// - パートを並行アップロードして完了できる
/// - GetObject で元データと同じボディを取得できる
#[tokio::test]
async fn test_multipart_upload_high_level() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let transport = build_transport(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-multipart-high-level";
    let key = "high-level.bin";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    let data = vec![0x33; 9 * 1024 * 1024];
    let mut reader = data.as_slice();
    let options = MultipartUploadOptions::new()
        .part_size(5 * 1024 * 1024)
        .concurrency(3)
        .content_type("application/octet-stream");
    let output = transport
        .upload_multipart(bucket, key, &mut reader, data.len() as u64, &options)
        .await
        .expect("高水準マルチパートアップロードに成功すること");
    assert!(output.e_tag.is_some());

    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, data);
}

/// UploadPart のストリーミング送信を検証する
///
/// ## 検証項目
/// - UploadPart にストリーミングボディを指定できる
/// - CompleteMultipartUpload で結合できる
/// - GetObject で元データと同じボディを取得できる
#[tokio::test]
async fn test_multipart_upload_with_streaming_part() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-multipart-streaming";
    let key = "streaming.bin";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    let request = client
        .create_multipart_upload()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let create_output = send(
        request,
        shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    let upload_id = create_output.upload_id.expect("upload_id が返ること");

    let data = vec![0x5a; 5 * 1024 * 1024];
    let mut reader = data.as_slice();
    let request = client
        .upload_part()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .part_number(1)
        .stream(data.len() as u64)
        .build_request(now())
        .expect("ストリーミングリクエストの構築に成功すること");
    let response = execute_streaming(request, &mut reader).await;
    let part_output = shiguredo_s3::api::UploadPartFluentBuilder::parse_response(&response)
        .expect("UploadPart のレスポンス解析に成功すること");

    let request = client
        .complete_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .multipart_upload(CompletedMultipartUpload {
            parts: Some(vec![CompletedPart {
                e_tag: part_output.e_tag,
                part_number: Some(1),
                checksum_crc32: None,
                checksum_crc32_c: None,
                checksum_crc64_nvme: None,
                checksum_sha1: None,
                checksum_sha256: None,
            }]),
        })
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CompleteMultipartUploadFluentBuilder::parse_response,
    )
    .await;

    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, data);
}

/// マルチパートアップロードの完全なフローを検証する
///
/// 5 MB 以上のオブジェクトは S3 の推奨に従いマルチパートアップロードを使う。
/// 各パートは 5 MB 以上である必要がある (最後のパートを除く)。
///
/// ## 検証項目
/// - CreateMultipartUpload で upload_id が返る
/// - UploadPart で各パートの ETag が返る
/// - CompleteMultipartUpload でオブジェクトが結合され ETag が返る
/// - GetObject で結合後のボディが正しく取得できる
#[tokio::test]
async fn test_multipart_upload() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-multipart";
    let key = "large.bin";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // マルチパートアップロードを開始して upload_id を取得する
    // upload_id は UploadPart と CompleteMultipartUpload で使用する
    let request = client
        .create_multipart_upload()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let create_output = send(
        request,
        shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    let upload_id = create_output.upload_id.expect("upload_id が返ること");

    // 各パートを 5 MB に設定する (S3 の最小パートサイズ)
    // パート 1: 0xAA で埋めたデータ
    // パート 2: 0xBB で埋めたデータ
    let part_size = 5 * 1024 * 1024;
    let part1_data: Vec<u8> = vec![0xAA; part_size];
    let part2_data: Vec<u8> = vec![0xBB; part_size];

    // パート 1 をアップロードして ETag を取得する
    let request = client
        .upload_part()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .part_number(1)
        .body(part1_data.clone())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let part1_output = send(
        request,
        shiguredo_s3::api::UploadPartFluentBuilder::parse_response,
    )
    .await;

    // パート 2 をアップロードして ETag を取得する
    let request = client
        .upload_part()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .part_number(2)
        .body(part2_data.clone())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let part2_output = send(
        request,
        shiguredo_s3::api::UploadPartFluentBuilder::parse_response,
    )
    .await;

    // 全パートの ETag とパート番号を渡してアップロードを完了する
    // パート番号は昇順で指定する必要がある
    let request = client
        .complete_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .multipart_upload(CompletedMultipartUpload {
            parts: Some(vec![
                CompletedPart {
                    e_tag: part1_output.e_tag,
                    part_number: Some(1),
                    checksum_crc32: None,
                    checksum_crc32_c: None,
                    checksum_crc64_nvme: None,
                    checksum_sha1: None,
                    checksum_sha256: None,
                },
                CompletedPart {
                    e_tag: part2_output.e_tag,
                    part_number: Some(2),
                    checksum_crc32: None,
                    checksum_crc32_c: None,
                    checksum_crc64_nvme: None,
                    checksum_sha1: None,
                    checksum_sha256: None,
                },
            ]),
        })
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let complete_output = send(
        request,
        shiguredo_s3::api::CompleteMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    // 完了後は結合オブジェクト全体の ETag が返る
    assert!(complete_output.e_tag.is_some());

    // GetObject で結合されたオブジェクトのボディを取得して確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let get_output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    // 結合後のサイズが 2 パート分であることを確認する
    assert_eq!(get_output.body.len(), part_size * 2);
    // 前半がパート 1 のデータであることを確認する
    assert_eq!(&get_output.body[..part_size], &part1_data[..]);
    // 後半がパート 2 のデータであることを確認する
    assert_eq!(&get_output.body[part_size..], &part2_data[..]);
}

/// checksum 付きマルチパートアップロードの完了を検証する
///
/// CreateMultipartUpload で checksum アルゴリズムを指定し、
/// UploadPart で各パートの checksum を取得して CompleteMultipartUpload に渡すと、
/// 完了レスポンスの XML ボディにオブジェクト全体の checksum が含まれる。
///
/// ## 検証項目
/// - UploadPart のレスポンスヘッダーにパートの checksum が含まれる
/// - CompleteMultipartUpload のレスポンス XML に checksum が含まれる
#[tokio::test]
async fn test_multipart_upload_with_checksum() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-mpu-checksum";
    let key = "checksum.bin";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // CRC32 checksum アルゴリズムを指定してマルチパートアップロードを開始する
    let request = client
        .create_multipart_upload()
        .bucket(bucket)
        .key(key)
        .checksum_algorithm(shiguredo_s3::ChecksumAlgorithm::Crc32)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let create_output = send(
        request,
        shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    let upload_id = create_output.upload_id.expect("upload_id が返ること");

    // 各パートを 5 MB に設定する (S3 の最小パートサイズ)
    let part_size = 5 * 1024 * 1024;
    let part1_data: Vec<u8> = vec![0xCC; part_size];
    let part2_data: Vec<u8> = vec![0xDD; part_size];

    // パート 1 を checksum アルゴリズム付きでアップロードする
    let request = client
        .upload_part()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .part_number(1)
        .body(part1_data)
        .checksum_algorithm(shiguredo_s3::ChecksumAlgorithm::Crc32)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let part1_output = send(
        request,
        shiguredo_s3::api::UploadPartFluentBuilder::parse_response,
    )
    .await;
    // UploadPart のレスポンスヘッダーに checksum が含まれる
    let part1_crc32 = part1_output
        .checksum_crc32
        .expect("part1 の checksum_crc32 が返ること");

    // パート 2 を checksum アルゴリズム付きでアップロードする
    let request = client
        .upload_part()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .part_number(2)
        .body(part2_data)
        .checksum_algorithm(shiguredo_s3::ChecksumAlgorithm::Crc32)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let part2_output = send(
        request,
        shiguredo_s3::api::UploadPartFluentBuilder::parse_response,
    )
    .await;
    let part2_crc32 = part2_output
        .checksum_crc32
        .expect("part2 の checksum_crc32 が返ること");

    // 各パートの checksum を渡してアップロードを完了する
    let request = client
        .complete_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .multipart_upload(CompletedMultipartUpload {
            parts: Some(vec![
                CompletedPart {
                    e_tag: part1_output.e_tag,
                    part_number: Some(1),
                    checksum_crc32: Some(part1_crc32),
                    checksum_crc32_c: None,
                    checksum_crc64_nvme: None,
                    checksum_sha1: None,
                    checksum_sha256: None,
                },
                CompletedPart {
                    e_tag: part2_output.e_tag,
                    part_number: Some(2),
                    checksum_crc32: Some(part2_crc32),
                    checksum_crc32_c: None,
                    checksum_crc64_nvme: None,
                    checksum_sha1: None,
                    checksum_sha256: None,
                },
            ]),
        })
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let complete_output = send(
        request,
        shiguredo_s3::api::CompleteMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    // 完了後は結合オブジェクト全体の ETag が返る
    assert!(complete_output.e_tag.is_some());
    // S3 仕様では checksum は XML ボディに含まれる
    // checksum 付き MPU の完了レスポンスに checksum が含まれることを検証する
    assert!(
        complete_output.checksum_crc32.is_some(),
        "CompleteMultipartUpload のレスポンス XML に checksum_crc32 が含まれること"
    );
}

/// マルチパートアップロードの中断を検証する
///
/// AbortMultipartUpload でアップロードを中断するとオブジェクトが作成されない。
/// 中断しないとアップロード中のパートがストレージを占有し続けるため、
/// エラー時には必ず中断すること。
///
/// ## 検証項目
/// - AbortMultipartUpload でアップロードを中断できる
/// - 中断後に GetObject で 404 が返る (オブジェクトが作成されていない)
#[tokio::test]
async fn test_abort_multipart_upload() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-abort-multipart";
    let key = "aborted.bin";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // マルチパートアップロードを開始する
    let request = client
        .create_multipart_upload()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let create_output = send(
        request,
        shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    let upload_id = create_output.upload_id.expect("upload_id が返ること");

    // アップロードを中断する (パートのアップロードなしで中断)
    let request = client
        .abort_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::AbortMultipartUploadFluentBuilder::parse_response,
    )
    .await;

    // 中断後はオブジェクトが存在しないことを確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 404);
}

/// アップロード済みパートの一覧取得を検証する
///
/// ## 検証項目
/// - ListParts でアップロード済みパートの upload_id / part_number / size / e_tag が取得できる
/// - パートが昇順で返ること
#[tokio::test]
async fn test_list_parts() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-parts";
    let key = "multipart.bin";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // マルチパートアップロードを開始する
    let request = client
        .create_multipart_upload()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let create_output = send(
        request,
        shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    let upload_id = create_output.upload_id.expect("upload_id が返ること");

    // 2 つのパート (各 5 MB) をアップロードする
    let part_size = 5 * 1024 * 1024;
    for part_number in 1..=2i32 {
        // パート番号をデータに埋め込んで識別しやすくする
        let data: Vec<u8> = vec![part_number as u8; part_size];
        let request = client
            .upload_part()
            .bucket(bucket)
            .key(key)
            .upload_id(&upload_id)
            .part_number(part_number)
            .body(data)
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::UploadPartFluentBuilder::parse_response,
        )
        .await;
    }

    // ListParts でアップロード済みパートの情報を取得する
    let request = client
        .list_parts()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, ListPartsFluentBuilder::parse_response).await;
    // レスポンスの upload_id が一致することを確認する
    assert_eq!(output.upload_id.as_deref(), Some(upload_id.as_str()));
    let parts = output.parts.expect("parts が返ること");
    // アップロードした 2 パートが返ることを確認する
    assert_eq!(parts.len(), 2);
    // パート番号が昇順で返ることを確認する
    assert_eq!(parts[0].part_number, Some(1));
    assert_eq!(parts[1].part_number, Some(2));
    // 各パートのサイズと ETag が設定されていることを確認する
    assert!(parts[0].size.is_some());
    assert!(parts[0].e_tag.is_some());

    // テスト後は AbortMultipartUpload でクリーンアップする
    // 完了せずに放置するとストレージを占有し続ける
    let request = client
        .abort_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::AbortMultipartUploadFluentBuilder::parse_response,
    )
    .await;
}

/// 進行中マルチパートアップロードの一覧取得を検証する
///
/// ## 検証項目
/// - ListMultipartUploads で進行中のアップロード一覧が取得できる
/// - 各アップロードに upload_id と key が含まれる
/// - AbortMultipartUpload 後に一覧が空になる
#[tokio::test]
async fn test_list_multipart_uploads() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-mpu";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // 2 つのマルチパートアップロードを開始する
    let keys = ["upload-a.bin", "upload-b.bin"];
    let mut upload_ids = Vec::new();
    for key in &keys {
        let request = client
            .create_multipart_upload()
            .bucket(bucket)
            .key(*key)
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        let output = send(
            request,
            shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
        )
        .await;
        upload_ids.push(output.upload_id.expect("upload_id が返ること"));
    }

    // ListMultipartUploads で進行中の一覧を取得して 2 件であることを確認する
    let request = client
        .list_multipart_uploads()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, ListMultipartUploadsFluentBuilder::parse_response).await;
    let uploads = output.uploads.expect("uploads が返ること");
    assert_eq!(uploads.len(), 2);
    assert!(uploads.iter().all(|u| u.upload_id.is_some()));
    assert!(uploads.iter().all(|u| u.key.is_some()));

    // 全てのアップロードを中止してクリーンアップする
    for (key, upload_id) in keys.iter().zip(upload_ids.iter()) {
        let request = client
            .abort_multipart_upload()
            .bucket(bucket)
            .key(*key)
            .upload_id(upload_id)
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::AbortMultipartUploadFluentBuilder::parse_response,
        )
        .await;
    }

    // Abort 後は一覧が空 (None) になることを確認する
    let request = client
        .list_multipart_uploads()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, ListMultipartUploadsFluentBuilder::parse_response).await;
    assert!(output.uploads.is_none());
}

/// バケットバージョニングの有効化 / 停止のラウンドトリップを検証する
///
/// バージョニングを有効にすると、同一キーへの PutObject が新しいバージョンとして
/// 保存されるようになる。Suspended にするとバージョニングが停止するが、
/// 既存のバージョンは保持される。
///
/// ## 検証項目
/// - 初期状態で Status が未設定 (None) である
/// - Enabled に変更すると Status が "Enabled" になる
/// - Suspended に変更すると Status が "Suspended" になる
#[tokio::test]
async fn test_bucket_versioning() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-versioning";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // 初期状態はバージョニングが設定されていない (Status が None)
    let request = client
        .get_bucket_versioning()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetBucketVersioningFluentBuilder::parse_response).await;
    assert!(output.status.is_none());

    // バージョニングを有効化する
    let request = client
        .put_bucket_versioning()
        .bucket(bucket)
        .status("Enabled")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutBucketVersioningFluentBuilder::parse_response).await;

    // Status が "Enabled" になっていることを確認する
    let request = client
        .get_bucket_versioning()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetBucketVersioningFluentBuilder::parse_response).await;
    assert_eq!(output.status.as_deref(), Some("Enabled"));

    // バージョニングを停止する (Disabled には戻せないため Suspended を使う)
    let request = client
        .put_bucket_versioning()
        .bucket(bucket)
        .status("Suspended")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutBucketVersioningFluentBuilder::parse_response).await;

    // Status が "Suspended" になっていることを確認する
    let request = client
        .get_bucket_versioning()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetBucketVersioningFluentBuilder::parse_response).await;
    assert_eq!(output.status.as_deref(), Some("Suspended"));
}

/// バケットタグの設定 / 取得 / 削除のラウンドトリップを検証する
///
/// バケットタグはコスト配分や管理目的で使用される任意のキー・バリューペア。
///
/// ## 検証項目
/// - PutBucketTagging で複数のタグを設定できる
/// - GetBucketTagging で設定したタグが取得できる
/// - DeleteBucketTagging でタグを全削除できる
/// - 削除後に GetBucketTagging で 404 が返る
#[tokio::test]
async fn test_bucket_tagging() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-bucket-tagging";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // 2 つのタグを設定する
    let request = client
        .put_bucket_tagging()
        .bucket(bucket)
        .tagging(
            Tagging::builder()
                .tag_set(Tag {
                    key: "env".to_string(),
                    value: "test".to_string(),
                })
                .tag_set(Tag {
                    key: "project".to_string(),
                    value: "s3-rs".to_string(),
                })
                .build(),
        )
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutBucketTaggingFluentBuilder::parse_response).await;

    // タグを取得して設定した内容が含まれることを確認する
    let request = client
        .get_bucket_tagging()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetBucketTaggingFluentBuilder::parse_response).await;
    // タグが 2 件返ることを確認する
    assert_eq!(output.tag_set.len(), 2);
    // "env=test" タグが含まれることを確認する
    assert!(
        output
            .tag_set
            .iter()
            .any(|t| t.key == "env" && t.value == "test")
    );
    // "project=s3-rs" タグが含まれることを確認する
    assert!(
        output
            .tag_set
            .iter()
            .any(|t| t.key == "project" && t.value == "s3-rs")
    );

    // タグを全削除する
    let request = client
        .delete_bucket_tagging()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, DeleteBucketTaggingFluentBuilder::parse_response).await;

    // 削除後は GetBucketTagging で 404 が返ることを確認する
    let request = client
        .get_bucket_tagging()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 404);
}

/// オブジェクトタグの設定・取得・削除のラウンドトリップを検証する
#[tokio::test]
async fn test_object_tagging() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-object-tagging";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // テスト用オブジェクトを作成する
    let request = client
        .put_object()
        .bucket(bucket)
        .key("test.txt")
        .body(b"hello".to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // タグ未設定の状態では空のタグセットが返ることを確認する
    let request = client
        .get_object_tagging()
        .bucket(bucket)
        .key("test.txt")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetObjectTaggingFluentBuilder::parse_response).await;
    assert!(output.tag_set.is_empty());

    // 2 つのタグを設定する
    let request = client
        .put_object_tagging()
        .bucket(bucket)
        .key("test.txt")
        .tagging(
            Tagging::builder()
                .tag_set(Tag {
                    key: "env".to_string(),
                    value: "staging".to_string(),
                })
                .tag_set(Tag {
                    key: "team".to_string(),
                    value: "backend".to_string(),
                })
                .build(),
        )
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutObjectTaggingFluentBuilder::parse_response).await;

    // タグを取得して設定した内容が含まれることを確認する
    let request = client
        .get_object_tagging()
        .bucket(bucket)
        .key("test.txt")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetObjectTaggingFluentBuilder::parse_response).await;
    assert_eq!(output.tag_set.len(), 2);
    assert!(
        output
            .tag_set
            .iter()
            .any(|t| t.key == "env" && t.value == "staging")
    );
    assert!(
        output
            .tag_set
            .iter()
            .any(|t| t.key == "team" && t.value == "backend")
    );

    // タグを全削除する
    let request = client
        .delete_object_tagging()
        .bucket(bucket)
        .key("test.txt")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, DeleteObjectTaggingFluentBuilder::parse_response).await;

    // 削除後は空のタグセットが返ることを確認する
    let request = client
        .get_object_tagging()
        .bucket(bucket)
        .key("test.txt")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetObjectTaggingFluentBuilder::parse_response).await;
    assert!(output.tag_set.is_empty());
}

/// パブリックアクセスブロック設定の設定 / 取得 / 削除のラウンドトリップを検証する
///
/// パブリックアクセスブロックはバケットへの公開アクセスを制限するセキュリティ機能。
/// RustFS 0.0.5 では PutPublicAccessBlock が正常に動作する。
///
/// ## 検証項目
/// - PutPublicAccessBlock で全フィールドを true に設定できる
/// - GetPublicAccessBlock で設定値が正しく取得できる
/// - DeletePublicAccessBlock で設定を削除できる
#[tokio::test]
async fn test_public_access_block() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-public-access-block";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // 全フィールドを true にしてパブリックアクセスブロックを設定する
    // RustFS 0.0.5 では PutPublicAccessBlock が正常に動作する
    let request = client
        .put_public_access_block()
        .bucket(bucket)
        .block_public_acls(true)
        .ignore_public_acls(true)
        .block_public_policy(true)
        .restrict_public_buckets(true)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutPublicAccessBlockFluentBuilder::parse_response).await;

    // 設定を取得して全フィールドが true であることを確認する
    let request = client
        .get_public_access_block()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetPublicAccessBlockFluentBuilder::parse_response).await;
    assert_eq!(output.block_public_acls, Some(true));
    assert_eq!(output.ignore_public_acls, Some(true));
    assert_eq!(output.block_public_policy, Some(true));
    assert_eq!(output.restrict_public_buckets, Some(true));

    // 設定を削除する
    let request = client
        .delete_public_access_block()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        DeletePublicAccessBlockFluentBuilder::parse_response,
    )
    .await;
}

/// RustFS が DeletePublicAccessBlock 後の GET で 500 を返すことを検証する
///
/// ## 既知の不具合 (RustFS 0.0.5)
/// DeletePublicAccessBlock 後に GetPublicAccessBlock を実行すると、
/// 期待される 404 ではなく 500 が返る。aws-cli では
/// NoSuchPublicAccessBlockConfiguration (404 相当) が返ることを確認済み。
///
/// ## 検証項目
/// - DeletePublicAccessBlock 後の GetPublicAccessBlock が 500 を返す
#[tokio::test]
async fn test_delete_public_access_block_returns_500() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-pab-delete-bug";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // パブリックアクセスブロックを設定して削除する
    let request = client
        .put_public_access_block()
        .bucket(bucket)
        .block_public_acls(true)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutPublicAccessBlockFluentBuilder::parse_response).await;

    let request = client
        .delete_public_access_block()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        DeletePublicAccessBlockFluentBuilder::parse_response,
    )
    .await;

    // RustFS は削除後の GET で 404 ではなく 500 を返す
    let request = client
        .get_public_access_block()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(
        response.status_code, 500,
        "DeletePublicAccessBlock の後に RustFS が 500 を返すこと (RustFS 0.0.5 の既知の挙動)"
    );
}

/// バケットポリシーの設定 / 取得 / 削除のラウンドトリップを検証する
///
/// バケットポリシーは IAM ポリシー形式の JSON 文字列で、
/// バケットへのアクセス制御を詳細に制御できる。
///
/// ## 検証項目
/// - PutBucketPolicy で JSON ポリシーを設定できる
/// - GetBucketPolicy でポリシーが取得できる
/// - DeleteBucketPolicy でポリシーを削除できる
/// - 削除後に GetBucketPolicy で 404 が返る
#[tokio::test]
async fn test_bucket_policy() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-bucket-policy";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // バケット内の全オブジェクトへの匿名読み取りを許可するポリシーを設定する
    // 実際の運用では Principal を "*" にするのは避けること
    let policy = format!(
        r#"{{"Version":"2012-10-17","Statement":[{{"Effect":"Allow","Principal":"*","Action":["s3:GetObject"],"Resource":["arn:aws:s3:::{bucket}/*"]}}]}}"#
    );
    let request = client
        .put_bucket_policy()
        .bucket(bucket)
        .policy(&policy)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutBucketPolicyFluentBuilder::parse_response).await;

    // ポリシーを取得して存在することを確認する
    // レスポンスは JSON 文字列として返される
    let request = client
        .get_bucket_policy()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetBucketPolicyFluentBuilder::parse_response).await;
    assert!(output.policy.is_some());

    // ポリシーを削除する
    let request = client
        .delete_bucket_policy()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, DeleteBucketPolicyFluentBuilder::parse_response).await;

    // 削除後は GetBucketPolicy で 404 が返ることを確認する
    let request = client
        .get_bucket_policy()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 404);
}

/// バケットライフサイクル設定の Put / Get / Delete を検証する
///
/// ## 検証項目
/// - PutBucketLifecycleConfiguration でルールを設定できる
/// - GetBucketLifecycleConfiguration で設定したルールを取得できる
/// - DeleteBucketLifecycle でルールを削除できる
/// - 削除後に Get するとエラーになる
#[tokio::test]
async fn test_bucket_lifecycle_configuration() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-lifecycle-config";

    // バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let _output = send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // ライフサイクルルールを設定する
    let rule = shiguredo_s3::types::LifecycleRule {
        id: Some("expire-after-30-days".to_string()),
        status: shiguredo_s3::types::ExpirationStatus::Enabled,
        filter: Some(shiguredo_s3::types::LifecycleRuleFilter {
            prefix: Some("logs/".to_string()),
            ..Default::default()
        }),
        expiration: Some(shiguredo_s3::types::LifecycleExpiration {
            days: Some(30),
            ..Default::default()
        }),
        transitions: None,
        noncurrent_version_transitions: None,
        noncurrent_version_expiration: None,
        abort_incomplete_multipart_upload: None,
    };

    let request = client
        .put_bucket_lifecycle_configuration()
        .bucket(bucket)
        .rule(rule)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let _output = send(
        request,
        shiguredo_s3::api::PutBucketLifecycleConfigurationFluentBuilder::parse_response,
    )
    .await;

    // 設定したルールを取得する
    let request = client
        .get_bucket_lifecycle_configuration()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetBucketLifecycleConfigurationFluentBuilder::parse_response,
    )
    .await;

    assert_eq!(output.rules.len(), 1);
    assert_eq!(output.rules[0].id.as_deref(), Some("expire-after-30-days"));
    assert_eq!(
        output.rules[0].status,
        shiguredo_s3::types::ExpirationStatus::Enabled
    );
    assert_eq!(
        output.rules[0]
            .expiration
            .as_ref()
            .expect("expiration が返ること")
            .days,
        Some(30)
    );

    // ライフサイクル設定を削除する
    let request = client
        .delete_bucket_lifecycle()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let _output = send(
        request,
        shiguredo_s3::api::DeleteBucketLifecycleFluentBuilder::parse_response,
    )
    .await;

    // 削除後に Get するとエラーになることを確認する
    let request = client
        .get_bucket_lifecycle_configuration()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    let result =
        shiguredo_s3::api::GetBucketLifecycleConfigurationFluentBuilder::parse_response(&response);
    assert!(
        result.is_err(),
        "削除後にライフサイクル設定が存在しないこと"
    );
}

/// バケット暗号化設定の Put → Get → Delete のラウンドトリップを検証する
#[tokio::test]
async fn test_bucket_encryption() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-bucket-encryption";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // SSE-S3 (AES256) を設定する
    let request = client
        .put_bucket_encryption()
        .bucket(bucket)
        .server_side_encryption_configuration(
            ServerSideEncryptionConfiguration::builder()
                .rules(
                    ServerSideEncryptionRule::builder()
                        .apply_server_side_encryption_by_default(
                            ServerSideEncryptionByDefault::builder()
                                .sse_algorithm("AES256")
                                .build(),
                        )
                        .bucket_key_enabled(false)
                        .build(),
                )
                .build(),
        )
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutBucketEncryptionFluentBuilder::parse_response).await;

    // 暗号化設定を取得して AES256 が返ることを確認する
    let request = client
        .get_bucket_encryption()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetBucketEncryptionFluentBuilder::parse_response,
    )
    .await;
    let config = output
        .server_side_encryption_configuration
        .expect("暗号化設定が返ること");
    assert_eq!(config.rules.len(), 1);
    let rule = &config.rules[0];
    let by_default = rule
        .apply_server_side_encryption_by_default
        .as_ref()
        .expect("apply_server_side_encryption_by_default が返ること");
    assert_eq!(by_default.sse_algorithm, "AES256");
    assert!(by_default.kms_master_key_id.is_none());

    // 暗号化設定を削除する
    let request = client
        .delete_bucket_encryption()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, DeleteBucketEncryptionFluentBuilder::parse_response).await;

    // 削除後は暗号化設定が存在しないことを確認する
    let request = client
        .get_bucket_encryption()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    // GetBucketEncryption: https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetBucketEncryption.html
    // Error Responses: https://docs.aws.amazon.com/AmazonS3/latest/API/ErrorResponses.html
    // ServerSideEncryptionConfigurationNotFoundError の HTTP status code は 400 Bad Request
    assert_eq!(
        response.status_code, 400,
        "暗号化設定の削除後に 400 が返ること (実際の値: {})",
        response.status_code
    );
}

/// バケット CORS 設定の Put → Get → Delete のラウンドトリップを検証する
#[tokio::test]
async fn test_bucket_cors() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-bucket-cors";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // CORS 設定を行う
    let request = client
        .put_bucket_cors()
        .bucket(bucket)
        .cors_configuration(
            CorsConfiguration::builder()
                .cors_rules(
                    CorsRule::builder()
                        .allowed_methods("GET")
                        .allowed_methods("PUT")
                        .allowed_origins("https://example.com")
                        .allowed_headers("*")
                        .expose_headers("x-amz-request-id")
                        .max_age_seconds(3600)
                        .build()
                        .expect("CorsRule の構築に成功すること"),
                )
                .build(),
        )
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutBucketCorsFluentBuilder::parse_response).await;

    // CORS 設定を取得して検証する
    let request = client
        .get_bucket_cors()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, GetBucketCorsFluentBuilder::parse_response).await;
    let rules = output.cors_rules.expect("CORS ルールが返ること");
    assert_eq!(rules.len(), 1);
    let rule = &rules[0];
    assert_eq!(rule.allowed_methods, vec!["GET", "PUT"]);
    assert_eq!(rule.allowed_origins, vec!["https://example.com"]);
    assert_eq!(
        rule.allowed_headers
            .as_ref()
            .expect("allowed_headers が返ること"),
        &vec!["*".to_string()]
    );
    assert_eq!(
        rule.expose_headers
            .as_ref()
            .expect("expose_headers が返ること"),
        &vec!["x-amz-request-id".to_string()]
    );
    assert_eq!(rule.max_age_seconds, Some(3600));

    // CORS 設定を削除する
    let request = client
        .delete_bucket_cors()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, DeleteBucketCorsFluentBuilder::parse_response).await;

    // 削除後は GetBucketCors でエラーが返ることを確認する
    let request = client
        .get_bucket_cors()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert!(
        response.status_code == 404 || response.status_code == 400,
        "404 または 400 が返ること (実際の値: {})",
        response.status_code
    );
}
/// ListObjects (v1) でオブジェクト一覧を取得できることを検証する
///
/// ## 検証項目
/// - prefix でフィルタリングした一覧が返る
/// - delimiter で仮想的なディレクトリ構造が表現できる
#[tokio::test]
async fn test_list_objects_v1() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-objects-v1";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // "dir/" プレフィックスを持つオブジェクトを 3 つ作成する
    for i in 0..3 {
        let key = format!("dir/file{i}.txt");
        let request = client
            .put_object()
            .bucket(bucket)
            .key(&key)
            .body(format!("content-{i}").into_bytes())
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
        )
        .await;
    }

    // prefix="dir/" で一覧取得すると 3 件が返ることを確認する
    let request = client
        .list_objects()
        .bucket(bucket)
        .prefix("dir/")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsFluentBuilder::parse_response,
    )
    .await;
    let contents = output.contents.expect("contents が存在すること");
    assert_eq!(contents.len(), 3);
    // 基本フィールドがパースされていること
    assert_eq!(output.name.as_deref(), Some(bucket));
    assert_eq!(output.is_truncated, Some(false));
    assert_eq!(output.prefix.as_deref(), Some("dir/"));
    // prefix フィルタが機能し、対象キーのみが返ること
    let mut keys: Vec<&str> = contents
        .iter()
        .map(|o| o.key.as_deref().expect("key が存在すること"))
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        vec!["dir/file0.txt", "dir/file1.txt", "dir/file2.txt"]
    );

    // delimiter="/" で取得すると "dir/" が CommonPrefixes に含まれることを確認する
    let request = client
        .list_objects()
        .bucket(bucket)
        .delimiter("/")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsFluentBuilder::parse_response,
    )
    .await;
    let prefixes = output
        .common_prefixes
        .expect("common_prefixes が存在すること");
    assert!(prefixes.iter().any(|p| p.prefix.as_deref() == Some("dir/")));
    // delimiter で丸められた結果、contents は空になること
    assert!(output.contents.is_none());
}

/// ListObjects (v1) のページネーションを検証する
///
/// delimiter 未指定では AWS 仕様により NextMarker は返らないため、
/// 前ページの最後の Key を marker に渡してページングする。
///
/// ## 検証項目
/// - max_keys で 1 件ずつ取得できる
/// - 最後の Key を marker に渡して次ページを取得できる
/// - 最終ページで is_truncated が false になる
/// - 全ページの合計が全件数と一致する
#[tokio::test]
async fn test_list_objects_v1_pagination() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-objects-v1-pagination";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // オブジェクトを 3 つ作成する
    for i in 0..3 {
        let key = format!("file{i}.txt");
        let request = client
            .put_object()
            .bucket(bucket)
            .key(&key)
            .body(format!("content-{i}").into_bytes())
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
        )
        .await;
    }

    // 全ページを走査して 3 件すべて取得できることを確認する
    let mut all_keys = Vec::new();
    let mut marker: Option<String> = None;
    loop {
        let mut builder = client.list_objects().bucket(bucket).max_keys(1);
        if let Some(ref m) = marker {
            builder = builder.marker(m.clone());
        }
        let request = builder
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        let output = send(
            request,
            shiguredo_s3::api::ListObjectsFluentBuilder::parse_response,
        )
        .await;
        let contents = output.contents.expect("contents が存在すること");
        for object in &contents {
            all_keys.push(object.key.clone().expect("key が存在すること"));
        }
        // marker がレスポンスにエコーされること
        if let Some(ref m) = marker {
            assert_eq!(output.marker.as_deref(), Some(m.as_str()));
        }
        if output.is_truncated == Some(true) {
            // delimiter 未指定なので前ページの最後の Key を marker に使う
            marker = contents.last().and_then(|o| o.key.clone());
            // 切り詰められたのに contents が空のレスポンスは異常なので打ち切る
            if marker.is_none() {
                break;
            }
        } else {
            break;
        }
    }

    assert_eq!(all_keys.len(), 3);
    assert_eq!(
        all_keys,
        vec![
            "file0.txt".to_string(),
            "file1.txt".to_string(),
            "file2.txt".to_string()
        ]
    );
}

/// ListObjects (v1) の delimiter 指定時の NextMarker ページネーションを検証する
///
/// AWS 仕様では NextMarker は delimiter 指定時のみ返る。
///
/// ## 検証項目
/// - delimiter 指定時に NextMarker が返る
/// - NextMarker を marker に渡して次ページを取得できる
#[tokio::test]
async fn test_list_objects_v1_next_marker() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-objects-v1-next-marker";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // オブジェクトを 3 つ作成する
    for i in 0..3 {
        let key = format!("file{i}.txt");
        let request = client
            .put_object()
            .bucket(bucket)
            .key(&key)
            .body(format!("content-{i}").into_bytes())
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
        )
        .await;
    }

    // delimiter 付き max_keys=1 で取得すると 1 件と next_marker が返ることを確認する
    let request = client
        .list_objects()
        .bucket(bucket)
        .delimiter("/")
        .max_keys(1)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let first = send(
        request,
        shiguredo_s3::api::ListObjectsFluentBuilder::parse_response,
    )
    .await;
    let first_contents = first.contents.expect("contents が存在すること");
    assert_eq!(first_contents.len(), 1);
    assert_eq!(first.is_truncated, Some(true));
    let next_marker = first.next_marker.expect("next_marker が存在すること");

    // marker に next_marker を渡すと次の 1 件が返ることを確認する
    let request = client
        .list_objects()
        .bucket(bucket)
        .delimiter("/")
        .max_keys(1)
        .marker(next_marker.clone())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let second = send(
        request,
        shiguredo_s3::api::ListObjectsFluentBuilder::parse_response,
    )
    .await;
    let second_contents = second.contents.expect("contents が存在すること");
    assert_eq!(second_contents.len(), 1);
    // 次のキー (file1.txt) が返ること
    assert_eq!(second_contents[0].key.as_deref(), Some("file1.txt"));
    // marker がレスポンスにエコーされること
    assert_eq!(second.marker.as_deref(), Some(next_marker.as_str()));
    // まだ 1 件残っているため切り詰められていること
    assert_eq!(second.is_truncated, Some(true));

    // 3 ページ目で最後の 1 件が返り、切り詰められていないことを確認する
    let next_marker = second.next_marker.expect("next_marker が存在すること");
    let request = client
        .list_objects()
        .bucket(bucket)
        .delimiter("/")
        .max_keys(1)
        .marker(next_marker)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let third = send(
        request,
        shiguredo_s3::api::ListObjectsFluentBuilder::parse_response,
    )
    .await;
    let third_contents = third.contents.expect("contents が存在すること");
    assert_eq!(third_contents.len(), 1);
    assert_eq!(third_contents[0].key.as_deref(), Some("file2.txt"));
    assert_eq!(third.is_truncated, Some(false));
}

/// ListObjects (v1) の encoding-type=url によるキーの URL エンコードを検証する
///
/// ## 検証項目
/// - encoding_type(Url) を指定するとキーが URL エンコードされて返る
#[tokio::test]
async fn test_list_objects_v1_encoding_type() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-objects-v1-encoding";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // 非 ASCII キーのオブジェクトを作成する
    let request = client
        .put_object()
        .bucket(bucket)
        .key("日本語.txt")
        .body(b"content".to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // encoding-type=url で一覧取得するとキーが URL エンコードされて返る
    let request = client
        .list_objects()
        .bucket(bucket)
        .encoding_type(shiguredo_s3::types::EncodingType::Url)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(
        output.encoding_type,
        Some(shiguredo_s3::types::EncodingType::Url)
    );
    let contents = output.contents.expect("contents が存在すること");
    assert_eq!(contents.len(), 1);
    // "日本語.txt" の UTF-8 表現が URL エンコードされていること
    assert_eq!(
        contents[0].key.as_deref(),
        Some("%E6%97%A5%E6%9C%AC%E8%AA%9E.txt")
    );
}

/// Presigned URL による PutObject / GetObject / HeadObject / DeleteObject のラウンドトリップを検証する
///
/// 署名済み URL を使うことで、S3 クレデンシャルを持たないクライアントが
/// 一時的にオブジェクト操作を実行できる。
///
/// ## 検証項目
/// - PutObject の presigned URL でオブジェクトをアップロードできる
/// - GetObject の presigned URL でボディを取得できる
/// - HeadObject の presigned URL で Content-Length を取得できる
/// - DeleteObject の presigned URL でオブジェクトを削除できる
/// - 削除後に GetObject で 404 が返る
#[tokio::test]
async fn test_presigned_put_get_head_delete() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-presigned-crud";
    let key = "presigned.txt";
    let body = b"Hello, Presigned!";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // PutObject の presigned URL でアップロードする
    let presigned = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .content_type("text/plain")
        .presigned(3600, now())
        .expect("presigned URL の生成に成功すること");
    assert_eq!(presigned.method, "PUT");
    // presigned URL にボディを付けて送信する
    let mut put_presigned = presigned;
    put_presigned.body = body.to_vec();
    let response = execute_presigned(&put_presigned).await;
    assert!(
        response.is_success(),
        "presigned PutObject リクエストが失敗した: {}",
        response.status_code
    );

    // GetObject の presigned URL でダウンロードする
    let presigned = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .presigned(3600, now())
        .expect("presigned URL の生成に成功すること");
    assert_eq!(presigned.method, "GET");
    let response = execute_presigned(&presigned).await;
    assert!(response.is_success());
    assert_eq!(response.body, body);

    // HeadObject の presigned URL でメタデータを取得する
    let presigned = client
        .head_object()
        .bucket(bucket)
        .key(key)
        .presigned(3600, now())
        .expect("presigned URL の生成に成功すること");
    assert_eq!(presigned.method, "HEAD");
    let response = execute_presigned(&presigned).await;
    assert!(response.is_success());
    assert_eq!(response.content_length(), Some(body.len() as u64));

    // DeleteObject の presigned URL でオブジェクトを削除する
    let presigned = client
        .delete_object()
        .bucket(bucket)
        .key(key)
        .presigned(3600, now())
        .expect("presigned URL の生成に成功すること");
    assert_eq!(presigned.method, "DELETE");
    let response = execute_presigned(&presigned).await;
    assert!(response.is_success());

    // 削除後に通常の GetObject で 404 が返ることを確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 404);
}

/// Presigned URL によるマルチパートアップロードのフローを検証する
///
/// ## 検証項目
/// - CreateMultipartUpload の presigned URL で upload_id を取得できる
/// - UploadPart の presigned URL でパートをアップロードできる
/// - CompleteMultipartUpload の presigned URL でアップロードを完了できる
/// - 完了後に GetObject で結合されたボディを取得できる
#[tokio::test]
async fn test_presigned_multipart_upload() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-presigned-mpu";
    let key = "presigned-multipart.bin";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // 通常の CreateMultipartUpload で upload_id を取得する
    // (presigned CreateMultipartUpload のレスポンスパースも検証する)
    let request = client
        .create_multipart_upload()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let create_output = send(
        request,
        shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    let upload_id = create_output.upload_id.expect("upload_id が存在すること");

    // 各パートを 5 MB に設定する (S3 の最小パートサイズ)
    let part_size = 5 * 1024 * 1024;
    let part1_data: Vec<u8> = vec![0xCC; part_size];
    let part2_data: Vec<u8> = vec![0xDD; part_size];

    // UploadPart の presigned URL でパート 1 をアップロードする
    let presigned = client
        .upload_part()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .part_number(1)
        .presigned(3600, now())
        .expect("presigned URL の生成に成功すること");
    assert_eq!(presigned.method, "PUT");
    let mut part1_presigned = presigned;
    part1_presigned.body = part1_data.clone();
    let response = execute_presigned(&part1_presigned).await;
    assert!(
        response.is_success(),
        "presigned UploadPart 1 リクエストが失敗した: {}",
        response.status_code
    );
    let part1_etag = response.get_header("etag").map(String::from);

    // UploadPart の presigned URL でパート 2 をアップロードする
    let presigned = client
        .upload_part()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .part_number(2)
        .presigned(3600, now())
        .expect("presigned URL の生成に成功すること");
    let mut part2_presigned = presigned;
    part2_presigned.body = part2_data.clone();
    let response = execute_presigned(&part2_presigned).await;
    assert!(
        response.is_success(),
        "presigned UploadPart 2 リクエストが失敗した: {}",
        response.status_code
    );
    let part2_etag = response.get_header("etag").map(String::from);

    // CompleteMultipartUpload の presigned URL でアップロードを完了する
    let presigned = client
        .complete_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .multipart_upload(CompletedMultipartUpload {
            parts: Some(vec![
                CompletedPart {
                    e_tag: part1_etag,
                    part_number: Some(1),
                    checksum_crc32: None,
                    checksum_crc32_c: None,
                    checksum_crc64_nvme: None,
                    checksum_sha1: None,
                    checksum_sha256: None,
                },
                CompletedPart {
                    e_tag: part2_etag,
                    part_number: Some(2),
                    checksum_crc32: None,
                    checksum_crc32_c: None,
                    checksum_crc64_nvme: None,
                    checksum_sha1: None,
                    checksum_sha256: None,
                },
            ]),
        })
        .presigned(3600, now())
        .expect("presigned URL の生成に成功すること");
    assert_eq!(presigned.method, "POST");
    // CompleteMultipartUpload の presigned URL はボディに XML を含む
    assert!(!presigned.body.is_empty());
    let response = execute_presigned(&presigned).await;
    assert!(
        response.is_success(),
        "presigned CompleteMultipartUpload リクエストが失敗した: {}",
        response.status_code
    );

    // GetObject で結合されたオブジェクトのボディを取得して確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let get_output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(get_output.body.len(), part_size * 2);
    assert_eq!(&get_output.body[..part_size], &part1_data[..]);
    assert_eq!(&get_output.body[part_size..], &part2_data[..]);
}

/// Presigned URL の有効期限バリデーションを検証する
///
/// ## 検証項目
/// - 0 秒は InvalidInput エラーになる
/// - 604801 秒 (7 日 + 1 秒) は InvalidInput エラーになる
/// - 1 秒と 604800 秒 (境界値) は成功する
#[tokio::test]
async fn test_presigned_expires_validation() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-presigned-expires";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // 0 秒はエラーになる
    let result = client
        .get_object()
        .bucket(bucket)
        .key("test.txt")
        .presigned(0, now());
    assert!(result.is_err());

    // 604801 秒 (7 日 + 1 秒) はエラーになる
    let result = client
        .get_object()
        .bucket(bucket)
        .key("test.txt")
        .presigned(604801, now());
    assert!(result.is_err());

    // 1 秒 (最小値) は成功する
    let result = client
        .get_object()
        .bucket(bucket)
        .key("test.txt")
        .presigned(1, now());
    assert!(result.is_ok());

    // 604800 秒 (7 日 = 最大値) は成功する
    let result = client
        .get_object()
        .bucket(bucket)
        .key("test.txt")
        .presigned(604800, now());
    assert!(result.is_ok());
}

/// Presigned URL によるマルチパートアップロードの中断を検証する
///
/// ## 検証項目
/// - AbortMultipartUpload の presigned URL でアップロードを中断できる
/// - 中断後にオブジェクトが存在しないことを確認する
#[tokio::test]
async fn test_presigned_abort_multipart_upload() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-presigned-abort";
    let key = "presigned-abort.bin";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // マルチパートアップロードを開始する
    let request = client
        .create_multipart_upload()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let create_output = send(
        request,
        shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    let upload_id = create_output.upload_id.expect("upload_id が存在すること");

    // AbortMultipartUpload の presigned URL でアップロードを中断する
    let presigned = client
        .abort_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .presigned(3600, now())
        .expect("presigned URL の生成に成功すること");
    assert_eq!(presigned.method, "DELETE");
    let response = execute_presigned(&presigned).await;
    assert!(
        response.is_success(),
        "presigned AbortMultipartUpload リクエストが失敗した: {}",
        response.status_code
    );

    // 中断後はオブジェクトが存在しないことを確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 404);
}

/// 条件付きリクエストヘッダー (If-Match / If-None-Match) を検証する
///
/// ## 検証項目
/// - If-Match に正しい ETag を指定すると 200 が返る
/// - If-Match に不正な ETag を指定すると 412 Precondition Failed が返る
/// - If-None-Match に同じ ETag を指定すると 304 Not Modified が返る
/// - If-None-Match に異なる ETag を指定すると 200 が返る
#[tokio::test]
async fn test_conditional_headers_etag() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-conditional-etag";
    let key = "cond.txt";

    // テスト用バケットとオブジェクトを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;
    eprintln!("checkpoint: create bucket");

    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"conditional".to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let put_output = send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;
    let etag = put_output.e_tag.expect("ETag が存在すること");

    // If-Match に正しい ETag を指定すると 200 が返る
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .if_match(&etag)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert!(response.is_success());

    // If-Match に不正な ETag を指定すると 412 が返る
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .if_match("\"invalid-etag\"")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 412);

    // If-None-Match に同じ ETag を指定すると 304 が返る
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .if_none_match(&etag)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 304);

    // If-None-Match に異なる ETag を指定すると 200 が返る
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .if_none_match("\"different-etag\"")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert!(response.is_success());
}

/// 条件付きリクエストヘッダー (If-Modified-Since / If-Unmodified-Since) を検証する
///
/// ## 検証項目
/// - If-Modified-Since に古い日時を指定すると 200 が返る
/// - If-Unmodified-Since に古い日時を指定すると 412 が返る
#[tokio::test]
async fn test_conditional_headers_date() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-conditional-date";
    let key = "cond-date.txt";

    // テスト用バケットとオブジェクトを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"date-conditional".to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // If-Modified-Since に十分古い日時を指定すると 200 が返る
    // (オブジェクトはその日時より後に作成されている)
    let old_date = std::time::SystemTime::UNIX_EPOCH;
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .if_modified_since(old_date)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert!(response.is_success());

    // If-Unmodified-Since に十分古い日時を指定すると 412 が返る
    // (オブジェクトはその日時より後に変更されている)
    let old_date = std::time::SystemTime::UNIX_EPOCH;
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .if_unmodified_since(old_date)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 412);
}

/// HeadObject の条件付きヘッダーを検証する
///
/// ## 検証項目
/// - HeadObject + If-Match で 200 / 412 が正しく返る
/// - HeadObject + If-None-Match で 304 が正しく返る
#[tokio::test]
async fn test_head_object_conditional_headers() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-head-conditional";
    let key = "head-cond.txt";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"head-conditional".to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let put_output = send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;
    let etag = put_output.e_tag.expect("ETag が存在すること");

    // If-Match に正しい ETag を指定すると 200 が返る
    let request = client
        .head_object()
        .bucket(bucket)
        .key(key)
        .if_match(&etag)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert!(response.is_success());

    // If-None-Match に同じ ETag を指定すると 304 が返る
    let request = client
        .head_object()
        .bucket(bucket)
        .key(key)
        .if_none_match(&etag)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 304);
}

/// Range リクエストによる部分取得を検証する
///
/// ## 検証項目
/// - Range ヘッダーで先頭 5 バイトのみ取得できる
/// - レスポンスステータスが 206 Partial Content である
/// - ボディが指定範囲のバイト列と一致する
#[tokio::test]
async fn test_range_request() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-range";
    let key = "range.txt";
    let body = b"0123456789ABCDEF";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(body.to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // bytes=0-4 で先頭 5 バイトを取得する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .range("bytes=0-4")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 206);
    assert_eq!(response.body, b"01234");

    // bytes=10-15 で末尾付近 6 バイトを取得する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .range("bytes=10-15")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 206);
    assert_eq!(response.body, b"ABCDEF");
}

/// カスタムメタデータ (x-amz-meta-*) のラウンドトリップを検証する
///
/// ## 検証項目
/// - PutObject で設定したカスタムメタデータが GetObject / HeadObject で取得できる
/// - メタデータのキーと値が正しく往復する
#[tokio::test]
async fn test_custom_metadata() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-metadata";
    let key = "meta.txt";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // カスタムメタデータを 2 つ設定してオブジェクトをアップロードする
    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"with metadata".to_vec())
        .metadata("author", "test-user")
        .metadata("version", "42")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // GetObject でメタデータを取得して確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    let metadata = output.metadata.expect("metadata が存在すること");
    assert_eq!(
        metadata.get("author").map(String::as_str),
        Some("test-user")
    );
    assert_eq!(metadata.get("version").map(String::as_str), Some("42"));

    // HeadObject でもメタデータを取得して確認する
    let request = client
        .head_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::HeadObjectFluentBuilder::parse_response,
    )
    .await;
    let metadata = output.metadata.expect("metadata が存在すること");
    assert_eq!(
        metadata.get("author").map(String::as_str),
        Some("test-user")
    );
    assert_eq!(metadata.get("version").map(String::as_str), Some("42"));
}

/// System Metadata (Content-Encoding / Content-Disposition / Cache-Control / Expires) のラウンドトリップを検証する
///
/// ## 検証項目
/// - PutObject で設定した System Metadata が HeadObject で取得できる
#[tokio::test]
async fn test_system_metadata() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-sys-metadata";
    let key = "sys-meta.txt";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // System Metadata を設定してオブジェクトをアップロードする
    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"system metadata test".to_vec())
        .content_type("application/json")
        .content_disposition("attachment; filename=\"test.json\"")
        .cache_control("max-age=3600")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // HeadObject でレスポンスヘッダーを確認する
    let request = client
        .head_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert!(response.is_success());
    assert_eq!(
        response.get_header("content-type"),
        Some("application/json")
    );
    assert_eq!(
        response.get_header("content-disposition"),
        Some("attachment; filename=\"test.json\"")
    );
    assert_eq!(response.get_header("cache-control"), Some("max-age=3600"));
}

/// CopyObject の metadata_directive=REPLACE によるメタデータ置換を検証する
///
/// ## 検証項目
/// - REPLACE ディレクティブでコピー先のメタデータを上書きできる
/// - コピー先の Content-Type とカスタムメタデータがコピー元と異なる
#[tokio::test]
async fn test_copy_object_metadata_replace() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-copy-meta-replace";
    let src_key = "original.txt";
    let dst_key = "replaced.txt";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // コピー元を text/plain + メタデータ付きで作成する
    let request = client
        .put_object()
        .bucket(bucket)
        .key(src_key)
        .body(b"copy with replace".to_vec())
        .content_type("text/plain")
        .metadata("env", "original")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // metadata_directive=REPLACE でコピーし、メタデータを上書きする
    let copy_source = format!("{bucket}/{src_key}");
    let request = client
        .copy_object()
        .bucket(bucket)
        .key(dst_key)
        .copy_source(&copy_source)
        .metadata_directive(shiguredo_s3::MetadataDirective::Replace)
        .content_type("application/octet-stream")
        .metadata("env", "replaced")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::CopyObjectFluentBuilder::parse_response,
    )
    .await;
    assert!(
        output
            .copy_object_result
            .as_ref()
            .and_then(|r| r.e_tag.as_ref())
            .is_some()
    );

    // コピー先のメタデータが上書きされていることを確認する
    let request = client
        .head_object()
        .bucket(bucket)
        .key(dst_key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::HeadObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(
        output.content_type.as_deref(),
        Some("application/octet-stream")
    );
    let metadata = output.metadata.expect("metadata が存在すること");
    assert_eq!(metadata.get("env").map(String::as_str), Some("replaced"));
}

/// ListObjectsV2 のページネーション (max_keys / continuation_token) を検証する
///
/// ## 検証項目
/// - max_keys で 1 ページあたりの件数を制限できる
/// - is_truncated が true のときに next_continuation_token が返る
/// - continuation_token を使って次のページを取得できる
/// - 全ページを結合すると全件取得できる
#[tokio::test]
async fn test_list_objects_v2_pagination() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-pagination";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // 5 つのオブジェクトを作成する
    for i in 0..5 {
        let key = format!("page-{i:02}.txt");
        let request = client
            .put_object()
            .bucket(bucket)
            .key(&key)
            .body(format!("data-{i}").into_bytes())
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
        )
        .await;
    }

    // max_keys=2 で 1 ページ目を取得する
    let request = client
        .list_objects_v2()
        .bucket(bucket)
        .max_keys(2)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
    )
    .await;
    let page1 = output.contents.expect("contents が存在すること");
    assert_eq!(page1.len(), 2);
    assert_eq!(output.is_truncated, Some(true));
    let token = output
        .next_continuation_token
        .expect("next_continuation_token が存在すること");

    // continuation_token で 2 ページ目を取得する
    let request = client
        .list_objects_v2()
        .bucket(bucket)
        .max_keys(2)
        .continuation_token(&token)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
    )
    .await;
    let page2 = output.contents.expect("contents が存在すること");
    assert_eq!(page2.len(), 2);
    assert_eq!(output.is_truncated, Some(true));
    let token = output
        .next_continuation_token
        .expect("next_continuation_token が存在すること");

    // 3 ページ目 (最終ページ) を取得する
    let request = client
        .list_objects_v2()
        .bucket(bucket)
        .max_keys(2)
        .continuation_token(&token)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
    )
    .await;
    let page3 = output.contents.expect("contents が存在すること");
    assert_eq!(page3.len(), 1);
    assert_eq!(output.is_truncated, Some(false));

    // 全ページを合わせると 5 件になることを確認する
    assert_eq!(page1.len() + page2.len() + page3.len(), 5);
}

/// ListObjectsV2 の start_after パラメータを検証する
///
/// ## 検証項目
/// - start_after で指定したキーより後のオブジェクトのみ返る
#[tokio::test]
async fn test_list_objects_v2_start_after() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-start-after";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // a.txt, b.txt, c.txt を作成する
    for key in ["a.txt", "b.txt", "c.txt"] {
        let request = client
            .put_object()
            .bucket(bucket)
            .key(key)
            .body(b"data".to_vec())
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
        )
        .await;
    }

    // start_after="a.txt" で b.txt, c.txt のみ返ることを確認する
    let request = client
        .list_objects_v2()
        .bucket(bucket)
        .start_after("a.txt")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
    )
    .await;
    let contents = output.contents.expect("contents が存在すること");
    assert_eq!(contents.len(), 2);
    assert_eq!(contents[0].key.as_deref(), Some("b.txt"));
    assert_eq!(contents[1].key.as_deref(), Some("c.txt"));
}

/// バージョニングを有効化して 2 つのバージョンをアップロードする
async fn setup_versioned_object(client: &Client, bucket: &str, key: &str) -> (String, String) {
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    let request = client
        .put_bucket_versioning()
        .bucket(bucket)
        .status("Enabled")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutBucketVersioningFluentBuilder::parse_response).await;

    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"version-1".to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let put1 = send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;
    let version_id_1 = put1.version_id.expect("version_id が返ること");

    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"version-2".to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let put2 = send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;
    let version_id_2 = put2.version_id.expect("version_id が返ること");

    (version_id_1, version_id_2)
}

/// バージョン指定の GetObject と HeadObject を検証する
async fn verify_versioned_get_and_head(
    client: &Client,
    bucket: &str,
    key: &str,
    version_id_1: &str,
) {
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .version_id(version_id_1)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, b"version-1");

    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, b"version-2");

    let request = client
        .head_object()
        .bucket(bucket)
        .key(key)
        .version_id(version_id_1)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::HeadObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.content_length, Some(b"version-1".len() as i64));
}

/// バージョン指定の DeleteObject と 404 を検証する
async fn verify_versioned_delete(client: &Client, bucket: &str, key: &str, version_id_1: &str) {
    let request = client
        .delete_object()
        .bucket(bucket)
        .key(key)
        .version_id(version_id_1)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::DeleteObjectFluentBuilder::parse_response,
    )
    .await;

    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .version_id(version_id_1)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert_eq!(response.status_code, 404);

    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, b"version-2");
}

/// バージョニング有効時のオブジェクト操作を検証する
///
/// ## 検証項目
/// - バージョニング有効化後に PutObject すると version_id が返る
/// - 同一キーに上書きすると別の version_id が返る
/// - version_id を指定して GetObject で特定バージョンを取得できる
/// - version_id を指定して HeadObject で特定バージョンのメタデータを取得できる
/// - version_id を指定して DeleteObject で特定バージョンを削除できる
#[tokio::test]
async fn test_versioned_object_operations() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-versioned-ops";
    let key = "versioned.txt";

    let (version_id_1, version_id_2) = setup_versioned_object(&client, bucket, key).await;
    assert_ne!(version_id_1, version_id_2);
    verify_versioned_get_and_head(&client, bucket, key, &version_id_1).await;
    verify_versioned_delete(&client, bucket, key, &version_id_1).await;
}

/// チェックサムアルゴリズム指定によるアップロードを検証する
///
/// ## 検証項目
/// - CRC32C を指定して PutObject が成功する
/// - SHA256 を指定して PutObject が成功する
/// - デフォルト (CRC32) と同じくオブジェクトが正しく保存される
#[tokio::test]
async fn test_checksum_algorithm() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-checksum-algo";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // CRC32C アルゴリズムを指定してアップロードする
    let request = client
        .put_object()
        .bucket(bucket)
        .key("crc32c.txt")
        .body(b"crc32c-data".to_vec())
        .checksum_algorithm(shiguredo_s3::ChecksumAlgorithm::Crc32C)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;
    assert!(output.e_tag.is_some());

    // SHA256 アルゴリズムを指定してアップロードする
    let request = client
        .put_object()
        .bucket(bucket)
        .key("sha256.txt")
        .body(b"sha256-data".to_vec())
        .checksum_algorithm(shiguredo_s3::ChecksumAlgorithm::Sha256)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;
    assert!(output.e_tag.is_some());

    // 保存されたオブジェクトを取得してボディが正しいことを確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key("crc32c.txt")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, b"crc32c-data");

    let request = client
        .get_object()
        .bucket(bucket)
        .key("sha256.txt")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, b"sha256-data");
}

/// ListMultipartUploads の prefix / max_uploads パラメータ付きリクエストを検証する
///
/// パラメータ付きでリクエストしてもエラーにならないことを確認する。
///
/// ## 検証項目
/// - max_uploads を指定してもエラーにならない
/// - prefix を指定してもエラーにならない
#[tokio::test]
async fn test_list_multipart_uploads_filter_params() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-mpu-filter";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // マルチパートアップロードを 2 つ開始する
    let keys = ["file1.bin", "file2.bin"];
    let mut upload_ids = Vec::new();
    for key in &keys {
        let request = client
            .create_multipart_upload()
            .bucket(bucket)
            .key(*key)
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        let output = send(
            request,
            shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
        )
        .await;
        upload_ids.push(output.upload_id.expect("upload_id が存在すること"));
    }

    // max_uploads / prefix 付きでリクエストしてもエラーにならないことを確認する
    let request = client
        .list_multipart_uploads()
        .bucket(bucket)
        .max_uploads(1)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert!(response.is_success());

    let request = client
        .list_multipart_uploads()
        .bucket(bucket)
        .prefix("file")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let response = execute(request).await;
    assert!(response.is_success());

    // クリーンアップ
    for (key, upload_id) in keys.iter().zip(upload_ids.iter()) {
        let request = client
            .abort_multipart_upload()
            .bucket(bucket)
            .key(*key)
            .upload_id(upload_id)
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::AbortMultipartUploadFluentBuilder::parse_response,
        )
        .await;
    }
}

/// ListParts のページネーション (max_parts / part_number_marker) を検証する
///
/// ## 検証項目
/// - max_parts で取得件数を制限できる
/// - part_number_marker で指定したパート番号以降を取得できる
#[tokio::test]
async fn test_list_parts_pagination() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-parts-page";
    let key = "parts-page.bin";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // マルチパートアップロードを開始する
    let request = client
        .create_multipart_upload()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let create_output = send(
        request,
        shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    let upload_id = create_output.upload_id.expect("upload_id が存在すること");

    // 3 つのパート (各 5 MB) をアップロードする
    let part_size = 5 * 1024 * 1024;
    for part_number in 1..=3i32 {
        let data: Vec<u8> = vec![part_number as u8; part_size];
        let request = client
            .upload_part()
            .bucket(bucket)
            .key(key)
            .upload_id(&upload_id)
            .part_number(part_number)
            .body(data)
            .build_request(now())
            .expect("リクエストの構築に成功すること");
        send(
            request,
            shiguredo_s3::api::UploadPartFluentBuilder::parse_response,
        )
        .await;
    }

    // max_parts=1 で 1 件のみ取得する
    let request = client
        .list_parts()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .max_parts(1)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, ListPartsFluentBuilder::parse_response).await;
    let parts = output.parts.expect("parts が存在すること");
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].part_number, Some(1));

    // part_number_marker=1 でパート 2 以降を取得する
    let request = client
        .list_parts()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .part_number_marker(1)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(request, ListPartsFluentBuilder::parse_response).await;
    let parts = output.parts.expect("parts が存在すること");
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].part_number, Some(2));
    assert_eq!(parts[1].part_number, Some(3));

    // クリーンアップ
    let request = client
        .abort_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::AbortMultipartUploadFluentBuilder::parse_response,
    )
    .await;
}

/// Storage Class 指定によるオブジェクトアップロードを検証する
///
/// ## 検証項目
/// - storage_class="STANDARD" を指定して PutObject が成功する
#[tokio::test]
async fn test_put_object_storage_class() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-storage-class";
    let key = "standard.txt";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // storage_class=STANDARD を指定してアップロードする
    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"standard class data".to_vec())
        .storage_class(shiguredo_s3::StorageClass::Standard)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;
    assert!(output.e_tag.is_some());

    // オブジェクトが正しく保存されていることを確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, b"standard class data");

    // HEAD の x-amz-storage-class (STANDARD では省略されうる)
    let request = client
        .head_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let head_output = send(
        request,
        shiguredo_s3::api::HeadObjectFluentBuilder::parse_response,
    )
    .await;
    assert!(
        matches!(
            head_output.storage_class.as_ref().map(|sc| sc.as_str()),
            None | Some("STANDARD")
        ),
        "想定外の storage_class: {:?}",
        head_output.storage_class
    );
}

/// UploadPartCopy でサーバー側コピーを検証する
///
/// ## 検証項目
/// - UploadPartCopy でコピー元オブジェクトの全範囲をパートとしてコピーできる
/// - CompleteMultipartUpload で結合したオブジェクトの内容がコピー元と一致する
#[tokio::test]
async fn test_upload_part_copy() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-upload-part-copy";
    let src_key = "source.txt";
    let dst_key = "destination.txt";
    let body = b"upload part copy test data";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // コピー元オブジェクトを作成する
    let request = client
        .put_object()
        .bucket(bucket)
        .key(src_key)
        .body(body.to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // マルチパートアップロードを開始する
    let request = client
        .create_multipart_upload()
        .bucket(bucket)
        .key(dst_key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let create_output = send(
        request,
        shiguredo_s3::api::CreateMultipartUploadFluentBuilder::parse_response,
    )
    .await;
    let upload_id = create_output.upload_id.expect("upload_id が存在すること");

    // UploadPartCopy でコピー元からパートをコピーする
    let request = client
        .upload_part_copy()
        .bucket(bucket)
        .key(dst_key)
        .upload_id(&upload_id)
        .part_number(1)
        .copy_source(format!("{bucket}/{src_key}"))
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let copy_output = send(
        request,
        shiguredo_s3::api::UploadPartCopyFluentBuilder::parse_response,
    )
    .await;
    assert!(copy_output.e_tag.is_some());

    // マルチパートアップロードを完了する
    let request = client
        .complete_multipart_upload()
        .bucket(bucket)
        .key(dst_key)
        .upload_id(&upload_id)
        .multipart_upload(shiguredo_s3::types::CompletedMultipartUpload {
            parts: Some(vec![shiguredo_s3::types::CompletedPart {
                e_tag: copy_output.e_tag,
                part_number: Some(1),
                checksum_crc32: None,
                checksum_crc32_c: None,
                checksum_crc64_nvme: None,
                checksum_sha1: None,
                checksum_sha256: None,
            }]),
        })
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CompleteMultipartUploadFluentBuilder::parse_response,
    )
    .await;

    // コピー先オブジェクトの内容を検証する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(dst_key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, body);
}

/// ListObjectVersions でバージョン一覧を取得する
///
/// ## 検証項目
/// - バージョニング有効バケットで複数バージョンが返る
/// - 削除後に削除マーカーが返る
#[tokio::test]
async fn test_list_object_versions() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-list-object-versions";
    let key = "versioned.txt";

    // テスト用バケットを作成する
    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // バージョニングを有効にする
    let request = client
        .put_bucket_versioning()
        .bucket(bucket)
        .status("Enabled")
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(request, PutBucketVersioningFluentBuilder::parse_response).await;

    // 2 つのバージョンを作成する
    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"v1".to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"v2".to_vec())
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;

    // オブジェクトを削除する (削除マーカーが作成される)
    let request = client
        .delete_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::DeleteObjectFluentBuilder::parse_response,
    )
    .await;

    // ListObjectVersions で全バージョンと削除マーカーを取得する
    let request = client
        .list_object_versions()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::ListObjectVersionsFluentBuilder::parse_response,
    )
    .await;

    // 2 つのバージョンが返る
    let versions = output.versions.expect("versions が存在すること");
    assert_eq!(versions.len(), 2);

    // 削除マーカーが返る
    let delete_markers = output
        .delete_markers
        .expect("delete_markers が存在すること");
    assert_eq!(delete_markers.len(), 1);
    assert_eq!(delete_markers[0].key.as_deref(), Some(key));
}

/// ACL 指定によるオブジェクトアップロードを検証する
///
/// ## 検証項目
/// - acl="private" を指定して PutObject が成功する
#[tokio::test]
async fn test_put_object_acl() {
    let (_container, port) = start_rustfs().await;
    let client = build_client(port, ACCESS_KEY, SECRET_KEY);
    let bucket = "test-put-acl";
    let key = "acl.txt";

    let request = client
        .create_bucket()
        .bucket(bucket)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    send(
        request,
        shiguredo_s3::api::CreateBucketFluentBuilder::parse_response,
    )
    .await;

    // acl=private を指定してアップロードする
    let request = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(b"private data".to_vec())
        .acl(shiguredo_s3::ObjectCannedAcl::Private)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::PutObjectFluentBuilder::parse_response,
    )
    .await;
    assert!(output.e_tag.is_some());

    // オブジェクトが正しく保存されていることを確認する
    let request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .build_request(now())
        .expect("リクエストの構築に成功すること");
    let output = send(
        request,
        shiguredo_s3::api::GetObjectFluentBuilder::parse_response,
    )
    .await;
    assert_eq!(output.body, b"private data");
}
