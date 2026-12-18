//! S3 Tables 管理 API の公開インターフェースを確認する
//!
//! 署名ベクトルは AWS SigV4 の手順をこのテストとは別に計算した値である。
//! サービス名は `s3tables`、Canonical URI はパスセグメントを 2 回エンコードする。

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use shiguredo_s3tables::{
    Client, Config, Credentials, EncryptionConfiguration, OpenTableFormat, S3TablesResponse,
    SseAlgorithm, StorageClass, StorageClassConfiguration, TableBucketType,
};

const ACCESS_KEY: &str = "AKIAIOSFODNN7EXAMPLE";
const SECRET_KEY: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";

fn fixed_now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_369_353_600)
}

fn client(region: &str, endpoint: Option<&str>) -> Client {
    let mut builder = Config::builder()
        .region(region)
        .credentials_provider(Credentials::new(ACCESS_KEY, SECRET_KEY, None, None, "test"));
    if let Some(endpoint) = endpoint {
        builder = builder.endpoint(endpoint);
    }
    Client::from_conf(builder.build().expect("設定の構築に成功すること"))
}

fn response(status: u16, headers: Vec<(&str, &str)>, body: &str) -> S3TablesResponse {
    S3TablesResponse::new(
        status,
        headers
            .into_iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect(),
        body.as_bytes().to_vec(),
    )
}

/// CreateTableBucket の署名が、独立に計算した SigV4 と一致すること
#[test]
fn create_table_bucket_matches_sigv4_vector() {
    let request = client("us-east-1", None)
        .create_table_bucket()
        .name("analytics")
        .build_request(fixed_now())
        .expect("リクエストの構築に成功すること");

    assert_eq!(request.method, "PUT");
    assert_eq!(request.uri, "/buckets");
    assert_eq!(request.host, "s3tables.us-east-1.amazonaws.com");
    assert_eq!(request.port, 443);
    assert!(request.https);
    assert_eq!(request.body, br#"{"name":"analytics"}"#);
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert!(request.header("x-amz-content-sha256").is_none());
    assert_eq!(
        request.header("authorization"),
        Some(
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3tables/aws4_request, SignedHeaders=content-type;host;x-amz-date, Signature=2a2386c76372424095a93df5ec07bd661d52935d9f866207dfa8e8b17ff0f0d3"
        )
    );
}

/// ARN は送信用 URI では 1 回だけエンコードし、署名は 2 回エンコードしたパスで行うこと
#[test]
fn get_table_bucket_encodes_arn_once_on_the_wire() {
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let request = client("ap-northeast-1", Some("http://127.0.0.1:9000/s3tables"))
        .get_table_bucket()
        .table_bucket_arn(arn)
        .build_request(fixed_now())
        .expect("リクエストの構築に成功すること");

    assert_eq!(request.method, "GET");
    assert_eq!(
        request.uri,
        "/s3tables/buckets/arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics"
    );
    assert!(!request.uri.contains("%252F"));
    assert_eq!(request.host, "127.0.0.1");
    assert_eq!(request.port, 9000);
    assert!(!request.https);
    assert!(request.body.is_empty());
    assert!(request.header("content-type").is_none());
    assert_eq!(
        request.header("authorization"),
        Some(
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/ap-northeast-1/s3tables/aws4_request, SignedHeaders=host;x-amz-date, Signature=54012d6e067a2273949058b3c22f57ca795588267cfcf3dfcf3fdaf28396b5e8"
        )
    );
}

/// ListTableBuckets のクエリ名が API の camelCase であること
#[test]
fn list_table_buckets_uses_documented_query_names() {
    let request = client("us-east-1", None)
        .list_table_buckets()
        .prefix("ana")
        .max_buckets(10)
        .r#type(TableBucketType::Customer)
        .build_request(fixed_now())
        .expect("リクエストの構築に成功すること");

    assert_eq!(
        request.uri,
        "/buckets?maxBuckets=10&prefix=ana&type=customer"
    );
    assert_eq!(
        request.header("authorization"),
        Some(
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3tables/aws4_request, SignedHeaders=host;x-amz-date, Signature=99ddc8f09c06168e77286ac37f647e240b3f69267eb32b39ee6600c0aef52291"
        )
    );
}

/// セッショントークンを署名対象に含めること
#[test]
fn signs_session_token() {
    let config = Config::builder()
        .region("us-east-1")
        .credentials_provider(Credentials::new(
            ACCESS_KEY,
            SECRET_KEY,
            Some("session-token".to_string()),
            None,
            "test",
        ))
        .build()
        .expect("設定の構築に成功すること");
    let request = Client::from_conf(config)
        .list_table_buckets()
        .build_request(fixed_now())
        .expect("リクエストの構築に成功すること");

    assert_eq!(
        request.header("x-amz-security-token"),
        Some("session-token")
    );
    let authorization = request
        .header("authorization")
        .expect("Authorization があること");
    assert!(authorization.contains("x-amz-security-token"));
}

/// CreateTableBucket の任意フィールドを API の JSON 名で送ること
#[test]
fn create_table_bucket_writes_optional_json_fields() {
    let request = client("us-east-1", None)
        .create_table_bucket()
        .name("analytics")
        .encryption_configuration(
            EncryptionConfiguration::builder()
                .sse_algorithm(SseAlgorithm::AwsKms)
                .kms_key_arn("arn:aws:kms:us-east-1:123456789012:key/example")
                .build()
                .expect("暗号化設定の構築に成功すること"),
        )
        .storage_class_configuration(
            StorageClassConfiguration::builder()
                .storage_class(StorageClass::IntelligentTiering)
                .build()
                .expect("ストレージクラスの構築に成功すること"),
        )
        .tags("env", "prod")
        .build_request(fixed_now())
        .expect("リクエストの構築に成功すること");

    let body = std::str::from_utf8(&request.body).expect("ボディが UTF-8 であること");
    assert_eq!(
        body,
        r#"{"encryptionConfiguration":{"kmsKeyArn":"arn:aws:kms:us-east-1:123456789012:key/example","sseAlgorithm":"aws:kms"},"name":"analytics","storageClassConfiguration":{"storageClass":"INTELLIGENT_TIERING"},"tags":{"env":"prod"}}"#
    );
}

/// namespace は要素 1 個の配列で、パスには ARN を載せる
#[test]
fn create_namespace_uses_single_element_array() {
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let request = client("us-east-1", None)
        .create_namespace()
        .table_bucket_arn(arn)
        .namespace("sales")
        .build_request(fixed_now())
        .expect("リクエストの構築に成功すること");

    assert_eq!(
        request.uri,
        "/namespaces/arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics"
    );
    assert_eq!(request.body, br#"{"namespace":["sales"]}"#);
}

/// テーブル操作のパスと GetTable のクエリ名が仕様どおりであること
#[test]
fn table_operations_use_documented_paths() {
    let s3tables = client("us-east-1", None);
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let encoded = "arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics";

    let create = s3tables
        .create_table()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .format(OpenTableFormat::Iceberg)
        .build_request(fixed_now())
        .expect("CreateTable の構築に成功すること");
    assert_eq!(create.method, "PUT");
    assert_eq!(create.uri, format!("/tables/{encoded}/sales"));
    assert_eq!(create.body, br#"{"format":"ICEBERG","name":"orders"}"#);

    let get = s3tables
        .get_table()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .build_request(fixed_now())
        .expect("GetTable の構築に成功すること");
    assert_eq!(
        get.uri,
        "/get-table?name=orders&namespace=sales&tableBucketARN=arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics"
    );

    let rename = s3tables
        .rename_table()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .new_namespace_name("billing")
        .build_request(fixed_now())
        .expect("RenameTable の構築に成功すること");
    assert_eq!(rename.uri, format!("/tables/{encoded}/sales/orders/rename"));
    assert_eq!(rename.body, br#"{"newNamespaceName":"billing"}"#);

    let update = s3tables
        .update_table_metadata_location()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .metadata_location("s3://warehouse/metadata/0001.metadata.json")
        .version_token("v1")
        .build_request(fixed_now())
        .expect("UpdateTableMetadataLocation の構築に成功すること");
    assert_eq!(
        update.uri,
        format!("/tables/{encoded}/sales/orders/metadata-location")
    );
    assert_eq!(
        update.body,
        br#"{"metadataLocation":"s3://warehouse/metadata/0001.metadata.json","versionToken":"v1"}"#
    );
}

/// 成功レスポンスの timestamp と未知の列挙値を読めること
#[test]
fn parses_table_bucket_and_table_responses() {
    let created = shiguredo_s3tables::api::GetTableBucketFluentBuilder::parse_response(&response(
        200,
        vec![("content-type", "application/json")],
        r#"{"arn":"arn:aws:s3tables:us-east-1:123456789012:bucket/analytics","createdAt":"2024-01-15T12:30:45.123Z","name":"analytics","ownerAccountId":"123456789012","tableBucketId":"id","type":"future"}"#,
    ))
    .expect("GetTableBucket の解析に成功すること");
    assert_eq!(
        created.arn,
        "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics"
    );
    assert_eq!(
        created.created_at,
        UNIX_EPOCH + Duration::new(1_705_321_845, 123_000_000)
    );
    assert_eq!(
        created.r#type,
        Some(TableBucketType::Unknown("future".to_string()))
    );

    let table = shiguredo_s3tables::api::GetTableFluentBuilder::parse_response(&response(
        200,
        Vec::new(),
        r#"{"createdAt":1705321845,"createdBy":"123456789012","format":"ICEBERG","managedTableInformation":{"replicationInformation":{"sourceTableARN":"arn:source"}},"modifiedAt":"2024-01-15T12:30:45Z","modifiedBy":"123456789012","name":"orders","namespace":["sales"],"ownerAccountId":"123456789012","tableARN":"arn:table","type":"customer","versionToken":"v1","warehouseLocation":"s3://warehouse/"}"#,
    ))
    .expect("GetTable の解析に成功すること");
    assert_eq!(table.format, OpenTableFormat::Iceberg);
    assert_eq!(table.namespace, vec!["sales".to_string()]);
    assert_eq!(table.r#type, shiguredo_s3tables::TableType::Customer);
    assert_eq!(
        table
            .managed_table_information
            .expect("管理情報があること")
            .replication_information
            .expect("複製情報があること")
            .source_table_arn,
        "arn:source"
    );
    assert_eq!(
        table.created_at,
        UNIX_EPOCH + Duration::from_secs(1_705_321_845)
    );
}

/// rest-json のエラーヘッダーと message を読むこと
#[test]
fn parses_service_error() {
    let error = shiguredo_s3tables::api::DeleteTableBucketFluentBuilder::parse_response(&response(
        409,
        vec![(
            "x-amzn-errortype",
            "com.amazonaws.s3tables#ConflictException:http://internal.amazon.com/",
        )],
        r#"{"message":"bucket already exists"}"#,
    ))
    .expect_err("衝突はエラーであること");

    match error {
        shiguredo_s3tables::Error::Service {
            status_code,
            code,
            message,
        } => {
            assert_eq!(status_code, 409);
            assert_eq!(code, "ConflictException");
            assert_eq!(message, "bucket already exists");
        }
        other => panic!("Service エラーであること: {other}"),
    }
}

/// 空の成功レスポンスを受け付けること
#[test]
fn parses_empty_delete_success() {
    shiguredo_s3tables::api::DeleteNamespaceFluentBuilder::parse_response(&response(
        204,
        Vec::new(),
        "",
    ))
    .expect("204 を成功として扱うこと");
}

/// 制約違反はリクエストを作る前に返すこと
#[test]
fn rejects_invalid_input() {
    let s3tables = client("us-east-1", None);
    let now = fixed_now();

    assert!(s3tables.create_table_bucket().build_request(now).is_err());
    assert!(
        s3tables
            .create_table_bucket()
            .name("A")
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .create_namespace()
            .table_bucket_arn("arn:aws:s3tables:us-east-1:123456789012:bucket/analytics")
            .namespace("sales")
            .namespace("extra")
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .create_table_bucket()
            .name("analytics")
            .encryption_configuration(EncryptionConfiguration::new(SseAlgorithm::AwsKms))
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .get_table()
            .name("orders")
            .build_request(now)
            .is_err()
    );
    assert!(
        shiguredo_s3tables::api::CreateTableBucketFluentBuilder::parse_response(&response(
            200,
            Vec::new(),
            "{}",
        ))
        .is_err()
    );
    assert_eq!(SseAlgorithm::from("AES256"), SseAlgorithm::Aes256);
    assert_eq!(
        SseAlgorithm::from("future"),
        SseAlgorithm::Unknown("future".to_string())
    );
    assert!(SseAlgorithm::try_parse("future").is_err());
    assert!(
        s3tables
            .rename_table()
            .table_bucket_arn("arn:aws:s3tables:us-east-1:123456789012:bucket/analytics")
            .namespace("sales")
            .name("orders")
            .build_request(now)
            .is_err()
    );
    assert!(
        Config::builder()
            .region("")
            .credentials_provider(Credentials::new(ACCESS_KEY, SECRET_KEY, None, None, "test"))
            .build()
            .is_err()
    );
}
