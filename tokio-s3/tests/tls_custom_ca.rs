//! カスタム CA を使った TLS 接続の試験。

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rcgen::{CertifiedKey, generate_simple_self_signed};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;

use shiguredo_s3::{Config as S3Config, Credentials};
use shiguredo_tokio_s3::{Client, Config, TlsConfig};

/// ListBuckets の最小レスポンス
const LIST_BUCKETS_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
    "<ListAllMyBucketsResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">",
    "<Buckets></Buckets></ListAllMyBucketsResult>"
);

/// 自己署名証明書の TLS サーバーを起動する
async fn start_tls_server() -> (u16, String, JoinHandle<()>) {
    let CertifiedKey { cert, signing_key } =
        generate_simple_self_signed(vec!["localhost".to_string()])
            .expect("テスト用証明書の生成に成功すること");
    let cert_pem = cert.pem();
    let cert_der = cert.der().clone();
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(signing_key.serialize_der()));

    let server_config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)
        .expect("テスト用 TLS サーバー設定の構築に成功すること");
    let acceptor = TlsAcceptor::from(Arc::new(server_config));
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("テスト用 TCP リスナーの作成に成功すること");
    let port = listener
        .local_addr()
        .expect("テスト用 TCP リスナーのアドレス取得に成功すること")
        .port();

    let handle = tokio::spawn(async move {
        let (stream, _) = listener
            .accept()
            .await
            .expect("テスト用 TCP 接続の受付に成功すること");
        let mut stream = acceptor
            .accept(stream)
            .await
            .expect("テスト用 TLS ハンドシェイクに成功すること");

        // リクエストヘッダーの終端まで読む
        let mut request = Vec::new();
        let mut buffer = [0u8; 1024];
        loop {
            let read = stream
                .read(&mut buffer)
                .await
                .expect("テスト用リクエストの読み取りに成功すること");
            if read == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..read]);
            if request.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }

        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            LIST_BUCKETS_XML.len(),
            LIST_BUCKETS_XML
        );
        stream
            .write_all(response.as_bytes())
            .await
            .expect("テスト用レスポンスの書き込みに成功すること");
        stream
            .shutdown()
            .await
            .expect("テスト用 TLS 接続の終了に成功すること");
    });

    (port, cert_pem, handle)
}

/// テスト用クライアントを作る
fn build_client(port: u16, tls: TlsConfig) -> Client {
    let s3 = S3Config::builder()
        .region("us-east-1")
        .credentials_provider(Credentials::new("access", "secret", None, None, "test"))
        .endpoint(format!("https://localhost:{port}"))
        .force_path_style(true)
        .build()
        .expect("テスト用 S3 設定の構築に成功すること");
    let config = Config::builder()
        .s3(s3)
        .tls(tls)
        .build()
        .expect("テスト用クライアント設定の構築に成功すること");
    Client::from_conf(config).expect("テスト用クライアントの作成に成功すること")
}

/// カスタム CA を指定すると自己署名証明書のサーバーへ接続できること
#[tokio::test]
async fn test_custom_ca_accepts_self_signed_certificate() {
    let (port, cert_pem, server) = start_tls_server().await;
    let client = build_client(
        port,
        TlsConfig::new().root_certificates_pem(cert_pem.into_bytes()),
    );
    let request = client
        .core()
        .list_buckets()
        .build_request(SystemTime::now())
        .expect("ListBuckets リクエストの構築に成功すること");
    let response = tokio::time::timeout(Duration::from_secs(5), client.execute(request))
        .await
        .expect("テスト用リクエストがタイムアウトしないこと")
        .expect("カスタム CA で TLS 接続に成功すること");
    assert_eq!(response.status_code, 200);
    server
        .await
        .expect("テスト用 TLS サーバーが正常終了すること");
}

/// カスタム CA を指定しない場合は自己署名証明書を拒否すること
#[tokio::test]
async fn test_without_custom_ca_rejects_self_signed_certificate() {
    let (port, _cert_pem, server) = start_tls_server().await;
    let client = build_client(port, TlsConfig::new());
    let request = client
        .core()
        .list_buckets()
        .build_request(SystemTime::now())
        .expect("ListBuckets リクエストの構築に成功すること");
    let result = tokio::time::timeout(Duration::from_secs(5), client.execute(request)).await;
    assert!(
        matches!(result, Ok(Err(_))),
        "自己署名証明書の検証は失敗するはず"
    );
    server.abort();
}
