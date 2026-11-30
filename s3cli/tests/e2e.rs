//! s3cli の E2E テスト
//!
//! `shiguredo_container` で RustFS / kikyo-local を起動し、実際の `s3cli`
//! バイナリを使ってマルチパートアップロード、stdin アップロード、
//! ダウンロードの往復を検証する。

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shiguredo_container::core::IntoContainerPort;
use shiguredo_container::core::wait::HttpWaitStrategy;
use shiguredo_container::{AsyncRunner, ContainerAsync, GenericImage, ImageExt, WaitFor};

/// RustFS のアクセスキー
const RUSTFS_ACCESS_KEY: &str = "devadmin";
/// RustFS のシークレットキー
const RUSTFS_SECRET_KEY: &str = "devadmin";
/// kikyo-local のアクセスキー
const KIKYO_ACCESS_KEY: &str = "admin";
/// kikyo-local のシークレットキー
const KIKYO_SECRET_KEY: &str = "admin";

/// RustFS コンテナを起動する
async fn start_rustfs() -> (Option<ContainerAsync<GenericImage>>, u16) {
    let container = GenericImage::new("rustfs/rustfs", "latest")
        .with_exposed_port(9000.tcp())
        .with_wait_for(WaitFor::http(
            HttpWaitStrategy::new("/health")
                .with_port(9000.tcp())
                .with_expected_status_code(200_u16),
        ))
        // ヘルスチェック通過後も S3 API の初期化に時間がかかる
        .with_wait_for(WaitFor::seconds(2))
        .with_startup_timeout(Duration::from_secs(120))
        .with_env_var("RUSTFS_ACCESS_KEY", RUSTFS_ACCESS_KEY)
        .with_env_var("RUSTFS_SECRET_KEY", RUSTFS_SECRET_KEY)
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

/// kikyo-local コンテナを起動する
async fn start_kikyo() -> (Option<ContainerAsync<GenericImage>>, u16) {
    let container = GenericImage::new("ghcr.io/shiguredo/kikyo-local", "latest")
        .with_exposed_port(9000.tcp())
        .with_wait_for(WaitFor::message_on_either_std(
            "S3 compatible server started",
        ))
        .with_startup_timeout(Duration::from_secs(120))
        .with_env_var("KIKYO_LOCAL_ACCESS_KEY", KIKYO_ACCESS_KEY)
        .with_env_var("KIKYO_LOCAL_SECRET_KEY", KIKYO_SECRET_KEY)
        .with_env_var("KIKYO_LOCAL_DATA_DIR", "/data")
        .start()
        .await
        .expect("kikyo-local コンテナの起動に成功すること");

    let port = container
        .get_host_port_ipv4(9000)
        .await
        .expect("コンテナの 9000 ポート番号の取得に成功すること");
    (Some(container), port)
}

/// テスト用の一時ファイルパスを作る
fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("s3cli-e2e-{}-{name}", std::process::id()))
}

/// s3cli を実行する
fn run(
    port: u16,
    access_key: &str,
    secret_key: &str,
    args: &[&str],
    stdin: Option<&[u8]>,
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_s3cli"));
    command
        .args(args)
        .env("AWS_ACCESS_KEY_ID", access_key)
        .env("AWS_SECRET_ACCESS_KEY", secret_key)
        .env("AWS_DEFAULT_REGION", "us-east-1")
        .env("AWS_ENDPOINT_URL_S3", format!("http://127.0.0.1:{port}"))
        .env("S3CLI_PATH_STYLE", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }

    let mut child = command.spawn().expect("s3cli の起動に成功すること");
    if let Some(input) = stdin {
        child
            .stdin
            .take()
            .expect("s3cli の標準入力が開いていること")
            .write_all(input)
            .expect("s3cli の標準入力への書き込みに成功すること");
    }
    child
        .wait_with_output()
        .expect("s3cli の終了待機に成功すること")
}

/// s3cli が成功したことを検証する
fn assert_success(output: &Output, description: &str) {
    assert!(
        output.status.success(),
        "{description} に失敗しました: stdout={}, stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// アップロードしたファイルをダウンロードして内容を比較する
fn assert_roundtrip(
    port: u16,
    access_key: &str,
    secret_key: &str,
    bucket: &str,
    key: &str,
    expected: &[u8],
) {
    let downloaded = temp_path(&format!("download-{key}"));
    let uri = format!("s3://{bucket}/{key}");
    let path = downloaded.to_str().expect("一時パスが UTF-8 であること");
    let output = run(port, access_key, secret_key, &["cp", &uri, path], None);
    assert_success(&output, "ダウンロード");
    let actual =
        std::fs::read(&downloaded).expect("ダウンロードしたファイルの読み込みに成功すること");
    assert_eq!(actual, expected);
    let _ = std::fs::remove_file(&downloaded);
}

/// RustFS で s3cli のマルチパートと stdin の往復を検証する
#[tokio::test]
async fn test_s3cli_rustfs() {
    let (_container, port) = start_rustfs().await;
    let bucket = "s3cli-e2e-rustfs";
    let key = "large.bin";
    let local = temp_path("rustfs-large.bin");
    let data = vec![0x5a; 17 * 1024 * 1024];
    std::fs::write(&local, &data).expect("テスト用ファイルの書き込みに成功すること");
    let local_path = local.to_str().expect("一時パスが UTF-8 であること");

    let output = run(
        port,
        RUSTFS_ACCESS_KEY,
        RUSTFS_SECRET_KEY,
        &["mb", &format!("s3://{bucket}")],
        None,
    );
    assert_success(&output, "バケット作成");

    let uri = format!("s3://{bucket}/{key}");
    let output = run(
        port,
        RUSTFS_ACCESS_KEY,
        RUSTFS_SECRET_KEY,
        &[
            "cp",
            local_path,
            &uri,
            "--content-type",
            "application/octet-stream",
            "--metadata",
            "foo=bar",
            "--checksum-algorithm",
            "CRC32",
            "--storage-class",
            "STANDARD",
            "--acl",
            "private",
        ],
        None,
    );
    assert_success(&output, "マルチパートアップロード");
    assert_roundtrip(
        port,
        RUSTFS_ACCESS_KEY,
        RUSTFS_SECRET_KEY,
        bucket,
        key,
        &data,
    );

    let stdin_data = b"stdin upload from s3cli\n";
    let stdin_uri = format!("s3://{bucket}/stdin.txt");
    let output = run(
        port,
        RUSTFS_ACCESS_KEY,
        RUSTFS_SECRET_KEY,
        &[
            "cp",
            "-",
            &stdin_uri,
            "--content-type",
            "text/plain",
            "--metadata",
            "source=stdin",
        ],
        Some(stdin_data),
    );
    assert_success(&output, "stdin アップロード");
    assert_roundtrip(
        port,
        RUSTFS_ACCESS_KEY,
        RUSTFS_SECRET_KEY,
        bucket,
        "stdin.txt",
        stdin_data,
    );

    let _ = std::fs::remove_file(local);
}

/// kikyo-local で s3cli のマルチパートと stdin の往復を検証する
#[tokio::test]
async fn test_s3cli_kikyo() {
    let (_container, port) = start_kikyo().await;
    let bucket = "s3cli-e2e-kikyo";
    let key = "large.bin";
    let local = temp_path("kikyo-large.bin");
    let data = vec![0xa5; 17 * 1024 * 1024];
    std::fs::write(&local, &data).expect("テスト用ファイルの書き込みに成功すること");
    let local_path = local.to_str().expect("一時パスが UTF-8 であること");

    let output = run(
        port,
        KIKYO_ACCESS_KEY,
        KIKYO_SECRET_KEY,
        &["mb", &format!("s3://{bucket}")],
        None,
    );
    assert_success(&output, "バケット作成");

    let uri = format!("s3://{bucket}/{key}");
    let output = run(
        port,
        KIKYO_ACCESS_KEY,
        KIKYO_SECRET_KEY,
        &[
            "cp",
            local_path,
            &uri,
            "--content-type",
            "application/octet-stream",
        ],
        None,
    );
    assert_success(&output, "マルチパートアップロード");
    assert_roundtrip(port, KIKYO_ACCESS_KEY, KIKYO_SECRET_KEY, bucket, key, &data);

    let stdin_data = b"stdin upload from s3cli to kikyo\n";
    let stdin_uri = format!("s3://{bucket}/stdin.txt");
    let output = run(
        port,
        KIKYO_ACCESS_KEY,
        KIKYO_SECRET_KEY,
        &["cp", "-", &stdin_uri, "--content-type", "text/plain"],
        Some(stdin_data),
    );
    assert_success(&output, "stdin アップロード");
    assert_roundtrip(
        port,
        KIKYO_ACCESS_KEY,
        KIKYO_SECRET_KEY,
        bucket,
        "stdin.txt",
        stdin_data,
    );

    let _ = std::fs::remove_file(local);
}
