//! 統合テスト共通ヘルパー
//!
//! RustFS / kikyo-local の各統合テストで共有する S3 クライアントと
//! `shiguredo_tokio_s3` の送信ヘルパーを提供する。
//!
//! コンテナ固有の起動処理 (`start_rustfs` 等) とアクセスキー / シークレットキーは
//! 各テストファイルに置き、このモジュールにはサーバーに依存しない共通処理のみを置く。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use shiguredo_s3::{
    Client, Config, Credentials, PresignedRequest, RequestBody, S3Request, S3Response,
};
use shiguredo_tokio_s3::{Client as TransportClient, Config as TransportConfig};

/// 接続先を識別するキー
type TransportKey = (String, u16, bool);
/// 接続先ごとのトランスポートのキャッシュ
type TransportCache = Mutex<HashMap<TransportKey, Arc<TransportClient>>>;

/// `SystemTime::now()` をテスト本体から呼び出すためのヘルパ
///
/// shiguredo_s3 は Sans I/O のため `build_request` / `presigned` に
/// 現在時刻を引数で渡す。テスト側で副作用を 1 箇所に閉じ込める目的。
pub fn now() -> std::time::SystemTime {
    std::time::SystemTime::now()
}

/// 外部の S3 サーバーを使う場合の接続先を返す
///
/// `S3_TEST_ENDPOINT` が設定されている場合は、コンテナを起動せずに
/// そのエンドポイントへ接続する。形式は `http://host:port` または
/// `https://host:port` とする。
fn external_endpoint() -> Option<(&'static str, String, u16)> {
    let endpoint = std::env::var("S3_TEST_ENDPOINT").ok()?;
    let (scheme, rest) = if let Some(rest) = endpoint.strip_prefix("https://") {
        ("https", rest)
    } else if let Some(rest) = endpoint.strip_prefix("http://") {
        ("http", rest)
    } else {
        ("http", endpoint.as_str())
    };
    let (host, port) = rest.rsplit_once(':')?;
    Some((scheme, host.to_string(), port.parse().ok()?))
}

/// 外部 S3 サーバーのポート番号を返す
pub fn external_server_port() -> Option<u16> {
    external_endpoint().map(|(_, _, port)| port)
}

/// テスト用の Sans I/O クライアントを構築する
///
/// - region: us-east-1 (CreateBucket で LocationConstraint を省略できる)
/// - endpoint: 127.0.0.1 のホストポートに接続する HTTP エンドポイント
/// - force_path_style: true (S3 互換サーバーはパススタイルが必要)
pub fn build_client(port: u16, access_key: &str, secret_key: &str) -> Client {
    let (scheme, host) = external_endpoint()
        .map(|(scheme, host, _)| (scheme, host))
        .unwrap_or_else(|| ("http", "127.0.0.1".to_string()));
    let config = Config::builder()
        .region("us-east-1")
        .credentials_provider(Credentials::new(access_key, secret_key, None, None, "test"))
        .endpoint(format!("{scheme}://{host}:{port}"))
        // 仮想ホストスタイルに対応していない S3 互換サーバーが多いためパススタイルを使う
        .force_path_style(true)
        .build()
        .expect("Config の構築に成功すること");
    Client::from_conf(config)
}

/// テスト用の Tokio トランスポートを構築する
pub fn build_transport(port: u16, access_key: &str, secret_key: &str) -> Arc<TransportClient> {
    let (scheme, host) = external_endpoint()
        .map(|(scheme, host, _)| (scheme, host))
        .unwrap_or_else(|| ("http", "127.0.0.1".to_string()));
    let core_config = Config::builder()
        .region("us-east-1")
        .credentials_provider(Credentials::new(access_key, secret_key, None, None, "test"))
        .endpoint(format!("{scheme}://{host}:{port}"))
        .force_path_style(true)
        .build()
        .expect("テスト用のコア設定の構築に成功すること");
    let config = TransportConfig::builder()
        .s3(core_config)
        .ignore_cert_check(true)
        .connect_timeout(Duration::from_secs(10))
        .request_timeout(Duration::from_secs(300))
        .build()
        .expect("テスト用のトランスポート設定の構築に成功すること");
    Arc::new(
        TransportClient::from_conf(config).expect("テスト用トランスポートの構築に成功すること"),
    )
}

/// 接続先ごとに `shiguredo_tokio_s3::Client` をキャッシュする
///
/// 統合テストはコンテナごとにポートが変わるため、接続先をキーにする。
/// ロック内では HashMap の参照と挿入だけを行い、await をまたがない。
fn transport_for(request: &S3Request) -> Arc<TransportClient> {
    static CLIENTS: OnceLock<TransportCache> = OnceLock::new();

    let key = (request.host.clone(), request.port, request.https);
    let clients = CLIENTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut clients = clients
        .lock()
        .expect("テスト用トランスポートのロックに成功すること");
    if let Some(client) = clients.get(&key) {
        return Arc::clone(client);
    }

    let scheme = if request.https { "https" } else { "http" };
    let core_config = Config::builder()
        .region("us-east-1")
        .credentials_provider(Credentials::new("test", "test", None, None, "test"))
        .endpoint(format!("{scheme}://{}:{}", request.host, request.port))
        .force_path_style(true)
        .build()
        .expect("テスト用のコア設定の構築に成功すること");
    let config = TransportConfig::builder()
        .s3(core_config)
        // テスト用の S3 互換サーバーは自己署名証明書を使うため検証を無視する
        .ignore_cert_check(true)
        .connect_timeout(Duration::from_secs(10))
        .request_timeout(Duration::from_secs(300))
        .build()
        .expect("テスト用のトランスポート設定の構築に成功すること");
    let client = Arc::new(
        TransportClient::from_conf(config).expect("テスト用トランスポートの構築に成功すること"),
    );
    clients.insert(key, Arc::clone(&client));
    client
}

/// S3Request を shiguredo_tokio_s3 で送信して S3Response を返す
pub async fn execute(s3_request: S3Request) -> S3Response {
    let transport = transport_for(&s3_request);
    transport
        .execute(s3_request)
        .await
        .expect("HTTP リクエストの送信に成功すること")
}

/// ストリーミングボディ付きの S3Request を送信して S3Response を返す
pub async fn execute_streaming<R: tokio::io::AsyncRead + Unpin>(
    s3_request: S3Request,
    reader: &mut R,
) -> S3Response {
    let transport = transport_for(&s3_request);
    transport
        .execute_streaming(s3_request, reader)
        .await
        .expect("ストリーミング HTTP リクエストの送信に成功すること")
}

/// build_request + execute + parse_response をまとめた便利関数
///
/// レスポンスのパースに失敗した場合はパニックする。
/// エラーレスポンスを直接検査したい場合は execute() を直接使うこと。
pub async fn send<T>(
    request: S3Request,
    parse: impl FnOnce(&S3Response) -> Result<T, shiguredo_s3::Error>,
) -> T {
    let response = execute(request).await;
    parse(&response).expect("レスポンスのパースに成功すること")
}

/// PresignedRequest を shiguredo_tokio_s3 で送信して S3Response を返す
///
/// presigned URL をパースして S3Request に変換し、共通の execute() で送信する。
/// presigned リクエストは署名済みのため、そのままの method / uri / headers を使う。
pub async fn execute_presigned(presigned: &PresignedRequest) -> S3Response {
    // "http://127.0.0.1:PORT/path?query" をパースする
    let url = &presigned.url;
    let (https, without_scheme) = if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else {
        panic!("presigned URL が http(s) スキームを持つこと");
    };
    let (authority, path_and_query) = without_scheme
        .split_once('/')
        .expect("presigned URL がパスを持つこと");
    let (host, port) = authority
        .rsplit_once(':')
        .expect("presigned URL が host:port を持つこと");
    let uri = format!("/{path_and_query}");

    // Host ヘッダーを presigned ヘッダーの先頭に追加する
    // (execute は S3Request の headers をそのまま送信する)
    let mut headers = vec![("host".to_string(), authority.to_string())];
    headers.extend(presigned.headers.iter().cloned());

    let request = S3Request {
        method: presigned.method.clone(),
        uri,
        headers,
        body: RequestBody::Bytes(presigned.body.clone()),
        host: host.to_string(),
        port: port.parse().expect("presigned のポートが数値であること"),
        https,
        expect_no_body: false,
    };
    execute(request).await
}
