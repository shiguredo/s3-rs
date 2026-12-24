//! S3 Tables 管理 API の公開インターフェースを確認する
//!
//! 署名ベクトルは AWS SigV4 の手順をこのテストとは別に計算した値である。
//! サービス名は `s3tables`、Canonical URI はパスセグメントを 2 回エンコードする。

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use shiguredo_s3tables::{
    Client, Config, Credentials, EncryptionConfiguration, IcebergCompactionSettings,
    IcebergCompactionStrategy, IcebergMetadata, IcebergNullOrder, IcebergPartitionField,
    IcebergPartitionSpec, IcebergSchema, IcebergSchemaV2, IcebergSnapshotManagementSettings,
    IcebergSortDirection, IcebergSortField, IcebergSortOrder,
    IcebergUnreferencedFileRemovalSettings, JobStatus, MaintenanceStatus, OpenTableFormat,
    ReplicationDestination, ReplicationStatus, S3TablesResponse, SchemaField, SchemaV2Field,
    SchemaV2FieldType, SchemaV2FieldValue, SseAlgorithm, StorageClass, StorageClassConfiguration,
    TableBucketMaintenanceConfigurationValue, TableBucketMaintenanceSettings,
    TableBucketMaintenanceType, TableBucketReplicationConfiguration, TableBucketReplicationRule,
    TableBucketType, TableMaintenanceConfigurationValue, TableMaintenanceJobType,
    TableMaintenanceSettings, TableMaintenanceType, TableMetadata,
    TableRecordExpirationConfigurationValue, TableRecordExpirationJobStatus,
    TableRecordExpirationSettings, TableRecordExpirationStatus, TableReplicationConfiguration,
    TableReplicationRule,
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

/// ポリシー系 6 操作のパスとボディが仕様どおりであること
#[test]
fn policy_operations_use_documented_paths() {
    let s3tables = client("us-east-1", None);
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let encoded = "arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics";
    let policy = r#"{"Version":"2012-10-17","Statement":[]}"#;

    let get_bucket = s3tables
        .get_table_bucket_policy()
        .table_bucket_arn(arn)
        .build_request(fixed_now())
        .expect("GetTableBucketPolicy の構築に成功すること");
    assert_eq!(get_bucket.method, "GET");
    assert_eq!(get_bucket.uri, format!("/buckets/{encoded}/policy"));
    assert!(get_bucket.body.is_empty());

    let put_bucket = s3tables
        .put_table_bucket_policy()
        .table_bucket_arn(arn)
        .resource_policy(policy)
        .build_request(fixed_now())
        .expect("PutTableBucketPolicy の構築に成功すること");
    assert_eq!(put_bucket.method, "PUT");
    assert_eq!(put_bucket.uri, format!("/buckets/{encoded}/policy"));
    assert_eq!(
        std::str::from_utf8(&put_bucket.body).expect("ボディが UTF-8 であること"),
        format!(r#"{{"resourcePolicy":"{}"}}"#, policy.replace('"', "\\\""))
    );

    let delete_bucket = s3tables
        .delete_table_bucket_policy()
        .table_bucket_arn(arn)
        .build_request(fixed_now())
        .expect("DeleteTableBucketPolicy の構築に成功すること");
    assert_eq!(delete_bucket.method, "DELETE");
    assert_eq!(delete_bucket.uri, format!("/buckets/{encoded}/policy"));
    assert!(delete_bucket.body.is_empty());

    let get_table = s3tables
        .get_table_policy()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .build_request(fixed_now())
        .expect("GetTablePolicy の構築に成功すること");
    assert_eq!(get_table.method, "GET");
    assert_eq!(
        get_table.uri,
        format!("/tables/{encoded}/sales/orders/policy")
    );
    assert!(get_table.body.is_empty());

    let put_table = s3tables
        .put_table_policy()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .resource_policy(policy)
        .build_request(fixed_now())
        .expect("PutTablePolicy の構築に成功すること");
    assert_eq!(put_table.method, "PUT");
    assert_eq!(
        put_table.uri,
        format!("/tables/{encoded}/sales/orders/policy")
    );
    assert_eq!(
        std::str::from_utf8(&put_table.body).expect("ボディが UTF-8 であること"),
        format!(r#"{{"resourcePolicy":"{}"}}"#, policy.replace('"', "\\\""))
    );

    let delete_table = s3tables
        .delete_table_policy()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .build_request(fixed_now())
        .expect("DeleteTablePolicy の構築に成功すること");
    assert_eq!(delete_table.method, "DELETE");
    assert_eq!(
        delete_table.uri,
        format!("/tables/{encoded}/sales/orders/policy")
    );
    assert!(delete_table.body.is_empty());
}

/// ポリシーのレスポンスと空ボディの成功を解釈できること
#[test]
fn parses_policy_responses() {
    let bucket =
        shiguredo_s3tables::api::GetTableBucketPolicyFluentBuilder::parse_response(&response(
            200,
            vec![("content-type", "application/json")],
            r#"{"resourcePolicy":"{\"Version\":\"2012-10-17\"}"}"#,
        ))
        .expect("GetTableBucketPolicy の解析に成功すること");
    assert_eq!(bucket.resource_policy, r#"{"Version":"2012-10-17"}"#);

    let table = shiguredo_s3tables::api::GetTablePolicyFluentBuilder::parse_response(&response(
        200,
        vec![("content-type", "application/json")],
        r#"{"resourcePolicy":"{}"}"#,
    ))
    .expect("GetTablePolicy の解析に成功すること");
    assert_eq!(table.resource_policy, "{}");

    shiguredo_s3tables::api::PutTableBucketPolicyFluentBuilder::parse_response(&response(
        200,
        Vec::new(),
        "",
    ))
    .expect("PutTableBucketPolicy の 200 を成功として扱うこと");
    shiguredo_s3tables::api::DeleteTableBucketPolicyFluentBuilder::parse_response(&response(
        204,
        Vec::new(),
        "",
    ))
    .expect("DeleteTableBucketPolicy の 204 を成功として扱うこと");
    shiguredo_s3tables::api::PutTablePolicyFluentBuilder::parse_response(&response(
        200,
        Vec::new(),
        "",
    ))
    .expect("PutTablePolicy の 200 を成功として扱うこと");
    shiguredo_s3tables::api::DeleteTablePolicyFluentBuilder::parse_response(&response(
        204,
        Vec::new(),
        "",
    ))
    .expect("DeleteTablePolicy の 204 を成功として扱うこと");

    assert!(
        shiguredo_s3tables::api::GetTableBucketPolicyFluentBuilder::parse_response(&response(
            200,
            Vec::new(),
            "{}",
        ))
        .is_err()
    );
}

/// ポリシーの制約違反はリクエストを作る前に返すこと
#[test]
fn rejects_invalid_policy_input() {
    let s3tables = client("us-east-1", None);
    let now = fixed_now();
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";

    assert!(
        s3tables
            .put_table_bucket_policy()
            .table_bucket_arn(arn)
            .resource_policy("")
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .put_table_bucket_policy()
            .table_bucket_arn(arn)
            .resource_policy("x".repeat(20481))
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .put_table_policy()
            .table_bucket_arn(arn)
            .namespace("sales")
            .name("orders")
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .get_table_policy()
            .table_bucket_arn(arn)
            .name("orders")
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .get_table_bucket_policy()
            .build_request(now)
            .is_err()
    );
}

/// タグ系 3 操作のパス、ボディ、クエリが仕様どおりであること
#[test]
fn tag_operations_use_documented_paths() {
    let s3tables = client("us-east-1", None);
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let encoded = "arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics";

    let list = s3tables
        .list_tags_for_resource()
        .resource_arn(arn)
        .build_request(fixed_now())
        .expect("ListTagsForResource の構築に成功すること");
    assert_eq!(list.method, "GET");
    assert_eq!(list.uri, format!("/tag/{encoded}"));
    assert!(list.body.is_empty());

    let tag = s3tables
        .tag_resource()
        .resource_arn(arn)
        .tags("owner", "team")
        .tags("env", "prod")
        .build_request(fixed_now())
        .expect("TagResource の構築に成功すること");
    assert_eq!(tag.method, "POST");
    assert_eq!(tag.uri, format!("/tag/{encoded}"));
    assert_eq!(
        std::str::from_utf8(&tag.body).expect("ボディが UTF-8 であること"),
        r#"{"tags":{"env":"prod","owner":"team"}}"#
    );

    let untag = s3tables
        .untag_resource()
        .resource_arn(arn)
        .tag_keys("owner")
        .tag_keys("env")
        .build_request(fixed_now())
        .expect("UntagResource の構築に成功すること");
    assert_eq!(untag.method, "DELETE");
    assert_eq!(
        untag.uri,
        format!("/tag/{encoded}?tagKeys=env&tagKeys=owner")
    );
    assert!(untag.body.is_empty());

    // 空白を含むキーがクエリでパーセントエンコードされること
    let untag_space = s3tables
        .untag_resource()
        .resource_arn(arn)
        .tag_keys("team name")
        .tag_keys("env")
        .build_request(fixed_now())
        .expect("UntagResource の構築に成功すること");
    assert_eq!(
        untag_space.uri,
        format!("/tag/{encoded}?tagKeys=env&tagKeys=team%20name")
    );
}

/// タグのレスポンスと空ボディの成功を解釈できること
#[test]
fn parses_tag_responses() {
    let listed =
        shiguredo_s3tables::api::ListTagsForResourceFluentBuilder::parse_response(&response(
            200,
            vec![("content-type", "application/json")],
            r#"{"tags":{"env":"prod","owner":"team"}}"#,
        ))
        .expect("ListTagsForResource の解析に成功すること");
    let tags = listed.tags.expect("タグがあること");
    assert_eq!(tags.get("env").map(String::as_str), Some("prod"));
    assert_eq!(tags.get("owner").map(String::as_str), Some("team"));

    let without_tags = shiguredo_s3tables::api::ListTagsForResourceFluentBuilder::parse_response(
        &response(200, Vec::new(), "{}"),
    )
    .expect("タグが無いレスポンスの解析に成功すること");
    assert!(without_tags.tags.is_none());

    shiguredo_s3tables::api::TagResourceFluentBuilder::parse_response(&response(
        200,
        Vec::new(),
        "",
    ))
    .expect("TagResource の 200 を成功として扱うこと");
    shiguredo_s3tables::api::UntagResourceFluentBuilder::parse_response(&response(
        204,
        Vec::new(),
        "",
    ))
    .expect("UntagResource の 204 を成功として扱うこと");
}

/// タグの制約違反はリクエストを作る前に返すこと
#[test]
fn rejects_invalid_tag_input() {
    let s3tables = client("us-east-1", None);
    let now = fixed_now();
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";

    // 1 リソースあたり 50 タグの上限を超える
    let mut over_limit = s3tables.tag_resource().resource_arn(arn);
    for index in 0..=50 {
        over_limit = over_limit.tags(format!("key{index}"), "value");
    }
    assert!(over_limit.build_request(now).is_err());

    // タグキーの空文字列
    assert!(
        s3tables
            .tag_resource()
            .resource_arn(arn)
            .tags("", "value")
            .build_request(now)
            .is_err()
    );
    // タグが未指定
    assert!(
        s3tables
            .tag_resource()
            .resource_arn(arn)
            .build_request(now)
            .is_err()
    );
    // タグキーが 0 個
    assert!(
        s3tables
            .untag_resource()
            .resource_arn(arn)
            .build_request(now)
            .is_err()
    );
    // リソースの ARN が未指定
    assert!(
        s3tables
            .list_tags_for_resource()
            .build_request(now)
            .is_err()
    );
}

/// 暗号化とストレージクラス系 7 操作のパスとボディが仕様どおりであること
#[test]
fn encryption_and_storage_class_operations_use_documented_paths() {
    let s3tables = client("us-east-1", None);
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let encoded = "arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics";
    let kms = EncryptionConfiguration::builder()
        .sse_algorithm(SseAlgorithm::AwsKms)
        .kms_key_arn("arn:aws:kms:us-east-1:123456789012:key/example")
        .build()
        .expect("暗号化設定の構築に成功すること");
    let storage = StorageClassConfiguration::builder()
        .storage_class(StorageClass::IntelligentTiering)
        .build()
        .expect("ストレージクラス設定の構築に成功すること");

    let put_encryption = s3tables
        .put_table_bucket_encryption()
        .table_bucket_arn(arn)
        .encryption_configuration(kms.clone())
        .build_request(fixed_now())
        .expect("PutTableBucketEncryption の構築に成功すること");
    assert_eq!(put_encryption.method, "PUT");
    assert_eq!(put_encryption.uri, format!("/buckets/{encoded}/encryption"));
    assert_eq!(
        std::str::from_utf8(&put_encryption.body).expect("ボディが UTF-8 であること"),
        r#"{"encryptionConfiguration":{"kmsKeyArn":"arn:aws:kms:us-east-1:123456789012:key/example","sseAlgorithm":"aws:kms"}}"#
    );

    let get_bucket_encryption = s3tables
        .get_table_bucket_encryption()
        .table_bucket_arn(arn)
        .build_request(fixed_now())
        .expect("GetTableBucketEncryption の構築に成功すること");
    assert_eq!(get_bucket_encryption.method, "GET");
    assert_eq!(
        get_bucket_encryption.uri,
        format!("/buckets/{encoded}/encryption")
    );

    let delete_bucket_encryption = s3tables
        .delete_table_bucket_encryption()
        .table_bucket_arn(arn)
        .build_request(fixed_now())
        .expect("DeleteTableBucketEncryption の構築に成功すること");
    assert_eq!(delete_bucket_encryption.method, "DELETE");
    assert_eq!(
        delete_bucket_encryption.uri,
        format!("/buckets/{encoded}/encryption")
    );

    let get_table_encryption = s3tables
        .get_table_encryption()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .build_request(fixed_now())
        .expect("GetTableEncryption の構築に成功すること");
    assert_eq!(get_table_encryption.method, "GET");
    assert_eq!(
        get_table_encryption.uri,
        format!("/tables/{encoded}/sales/orders/encryption")
    );

    let put_storage = s3tables
        .put_table_bucket_storage_class()
        .table_bucket_arn(arn)
        .storage_class_configuration(storage.clone())
        .build_request(fixed_now())
        .expect("PutTableBucketStorageClass の構築に成功すること");
    assert_eq!(put_storage.method, "PUT");
    assert_eq!(put_storage.uri, format!("/buckets/{encoded}/storage-class"));
    assert_eq!(
        std::str::from_utf8(&put_storage.body).expect("ボディが UTF-8 であること"),
        r#"{"storageClassConfiguration":{"storageClass":"INTELLIGENT_TIERING"}}"#
    );

    let get_bucket_storage = s3tables
        .get_table_bucket_storage_class()
        .table_bucket_arn(arn)
        .build_request(fixed_now())
        .expect("GetTableBucketStorageClass の構築に成功すること");
    assert_eq!(get_bucket_storage.method, "GET");
    assert_eq!(
        get_bucket_storage.uri,
        format!("/buckets/{encoded}/storage-class")
    );

    let get_table_storage = s3tables
        .get_table_storage_class()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .build_request(fixed_now())
        .expect("GetTableStorageClass の構築に成功すること");
    assert_eq!(get_table_storage.method, "GET");
    assert_eq!(
        get_table_storage.uri,
        format!("/tables/{encoded}/sales/orders/storage-class")
    );
}

/// 暗号化とストレージクラスのレスポンスを解釈できること
#[test]
fn parses_encryption_and_storage_class_responses() {
    let bucket_encryption =
        shiguredo_s3tables::api::GetTableBucketEncryptionFluentBuilder::parse_response(&response(
            200,
            vec![("content-type", "application/json")],
            r#"{"encryptionConfiguration":{"sseAlgorithm":"AES256"}}"#,
        ))
        .expect("GetTableBucketEncryption の解析に成功すること");
    assert_eq!(
        bucket_encryption.encryption_configuration,
        Some(EncryptionConfiguration::new(SseAlgorithm::Aes256))
    );

    let table_encryption =
        shiguredo_s3tables::api::GetTableEncryptionFluentBuilder::parse_response(&response(
            200,
            vec![("content-type", "application/json")],
            r#"{"encryptionConfiguration":{"kmsKeyArn":"arn:aws:kms:us-east-1:123456789012:key/example","sseAlgorithm":"aws:kms"}}"#,
        ))
        .expect("GetTableEncryption の解析に成功すること");
    let parsed = table_encryption
        .encryption_configuration
        .expect("暗号化設定があること");
    assert_eq!(parsed.sse_algorithm, SseAlgorithm::AwsKms);
    assert_eq!(
        parsed.kms_key_arn.as_deref(),
        Some("arn:aws:kms:us-east-1:123456789012:key/example")
    );

    // 未知のアルゴリズムは Unknown に残す
    let future =
        shiguredo_s3tables::api::GetTableEncryptionFluentBuilder::parse_response(&response(
            200,
            Vec::new(),
            r#"{"encryptionConfiguration":{"sseAlgorithm":"future"}}"#,
        ))
        .expect("未知のアルゴリズムでも解析に成功すること");
    assert_eq!(
        future
            .encryption_configuration
            .expect("暗号化設定があること")
            .sse_algorithm,
        SseAlgorithm::Unknown("future".to_string())
    );

    let bucket_storage =
        shiguredo_s3tables::api::GetTableBucketStorageClassFluentBuilder::parse_response(
            &response(
                200,
                Vec::new(),
                r#"{"storageClassConfiguration":{"storageClass":"STANDARD"}}"#,
            ),
        )
        .expect("GetTableBucketStorageClass の解析に成功すること");
    assert_eq!(
        bucket_storage.storage_class_configuration,
        Some(
            StorageClassConfiguration::builder()
                .storage_class(StorageClass::Standard)
                .build()
                .expect("ストレージクラス設定の構築に成功すること")
        )
    );

    let table_storage =
        shiguredo_s3tables::api::GetTableStorageClassFluentBuilder::parse_response(&response(
            200,
            Vec::new(),
            r#"{"storageClassConfiguration":{"storageClass":"future"}}"#,
        ))
        .expect("未知のストレージクラスでも解析に成功すること");
    assert_eq!(
        table_storage
            .storage_class_configuration
            .expect("ストレージクラス設定があること")
            .storage_class,
        StorageClass::Unknown("future".to_string())
    );

    shiguredo_s3tables::api::PutTableBucketEncryptionFluentBuilder::parse_response(&response(
        200,
        Vec::new(),
        "",
    ))
    .expect("PutTableBucketEncryption の 200 を成功として扱うこと");
    shiguredo_s3tables::api::DeleteTableBucketEncryptionFluentBuilder::parse_response(&response(
        204,
        Vec::new(),
        "",
    ))
    .expect("DeleteTableBucketEncryption の 204 を成功として扱うこと");
    shiguredo_s3tables::api::PutTableBucketStorageClassFluentBuilder::parse_response(&response(
        200,
        Vec::new(),
        "",
    ))
    .expect("PutTableBucketStorageClass の 200 を成功として扱うこと");
}

/// 暗号化とストレージクラスの制約違反はリクエストを作る前に返すこと
#[test]
fn rejects_invalid_encryption_and_storage_class_input() {
    let s3tables = client("us-east-1", None);
    let now = fixed_now();
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";

    // aws:kms なのに KMS キーの ARN が無い
    assert!(
        s3tables
            .put_table_bucket_encryption()
            .table_bucket_arn(arn)
            .encryption_configuration(EncryptionConfiguration::new(SseAlgorithm::AwsKms))
            .build_request(now)
            .is_err()
    );
    // AES256 なのに KMS キーの ARN がある
    assert!(
        s3tables
            .put_table_bucket_encryption()
            .table_bucket_arn(arn)
            .encryption_configuration(
                EncryptionConfiguration::builder()
                    .sse_algorithm(SseAlgorithm::Aes256)
                    .kms_key_arn("arn:aws:kms:us-east-1:123456789012:key/example")
                    .build()
                    .expect("暗号化設定の構築に成功すること")
            )
            .build_request(now)
            .is_err()
    );
    // 暗号化設定が未指定
    assert!(
        s3tables
            .put_table_bucket_encryption()
            .table_bucket_arn(arn)
            .build_request(now)
            .is_err()
    );
    // ストレージクラス設定が未指定
    assert!(
        s3tables
            .put_table_bucket_storage_class()
            .table_bucket_arn(arn)
            .build_request(now)
            .is_err()
    );
    // テーブルの指定が足りない
    assert!(
        s3tables
            .get_table_encryption()
            .table_bucket_arn(arn)
            .name("orders")
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .get_table_storage_class()
            .table_bucket_arn(arn)
            .namespace("sales")
            .build_request(now)
            .is_err()
    );
}

/// CreateTable の metadata が Iceberg の JSON 名で出力されること
#[test]
fn create_table_writes_iceberg_metadata() {
    let s3tables = client("us-east-1", None);
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";

    let schema = IcebergSchema::builder()
        .fields(
            SchemaField::builder()
                .id(1)
                .name("id")
                .r#type("long")
                .required(true)
                .build()
                .expect("SchemaField の構築に成功すること"),
        )
        .build()
        .expect("IcebergSchema の構築に成功すること");
    let schema_v2 = IcebergSchemaV2::builder()
        .r#type(SchemaV2FieldType::Struct)
        .fields(
            SchemaV2Field::builder()
                .id(1)
                .name("payload")
                .required(true)
                .r#type(SchemaV2FieldValue::json(r#"{"type":"struct","fields":[]}"#))
                .doc("record")
                .build()
                .expect("SchemaV2Field の構築に成功すること"),
        )
        .schema_id(0)
        .identifier_field_ids(1)
        .build()
        .expect("IcebergSchemaV2 の構築に成功すること");
    let partition_spec = IcebergPartitionSpec::builder()
        .fields(
            IcebergPartitionField::builder()
                .name("ts")
                .source_id(1)
                .transform("identity")
                .field_id(1001)
                .build()
                .expect("IcebergPartitionField の構築に成功すること"),
        )
        .spec_id(0)
        .build()
        .expect("IcebergPartitionSpec の構築に成功すること");
    let write_order = IcebergSortOrder::builder()
        .order_id(1)
        .fields(
            IcebergSortField::builder()
                .source_id(1)
                .transform("identity")
                .direction(IcebergSortDirection::Asc)
                .null_order(IcebergNullOrder::NullsFirst)
                .build()
                .expect("IcebergSortField の構築に成功すること"),
        )
        .build()
        .expect("IcebergSortOrder の構築に成功すること");
    let metadata = IcebergMetadata::builder()
        .schema(schema)
        .schema_v2(schema_v2)
        .partition_spec(partition_spec)
        .write_order(write_order)
        .properties("format-version", "2")
        .properties("write.parquet.compression-codec", "zstd")
        .build()
        .expect("IcebergMetadata の構築に成功すること");

    let request = s3tables
        .create_table()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .format(OpenTableFormat::Iceberg)
        .metadata(TableMetadata::Iceberg(metadata))
        .build_request(fixed_now())
        .expect("CreateTable の構築に成功すること");

    let body = std::str::from_utf8(&request.body).expect("ボディが UTF-8 であること");
    assert_eq!(
        body,
        concat!(
            r#"{"format":"ICEBERG","metadata":{"iceberg":{"#,
            r#""schema":{"fields":[{"id":1,"name":"id","type":"long","required":true}]},"#,
            r#""schemaV2":{"type":"struct","fields":[{"id":1,"name":"payload","type":{"type":"struct","fields":[]},"required":true,"doc":"record"}],"schema-id":0,"identifier-field-ids":[1]},"#,
            r#""partitionSpec":{"fields":[{"source-id":1,"transform":"identity","name":"ts","field-id":1001}],"spec-id":0},"#,
            r#""writeOrder":{"order-id":1,"fields":[{"source-id":1,"transform":"identity","direction":"asc","null-order":"nulls-first"}]},"#,
            r#""properties":{"format-version":"2","write.parquet.compression-codec":"zstd"}"#,
            r#"}},"name":"orders"}"#
        )
    );
}

/// プリミティブ型のスキーマ v2 フィールドと required の既定値を扱えること
#[test]
fn create_table_writes_primitive_schema_v2_field() {
    let s3tables = client("us-east-1", None);
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";

    let schema_v2 = IcebergSchemaV2::builder()
        .r#type(SchemaV2FieldType::Struct)
        .fields(
            SchemaV2Field::builder()
                .id(1)
                .name("name")
                .required(false)
                .r#type(SchemaV2FieldValue::primitive("string"))
                .build()
                .expect("SchemaV2Field の構築に成功すること"),
        )
        .build()
        .expect("IcebergSchemaV2 の構築に成功すること");
    let metadata = IcebergMetadata::builder()
        .schema_v2(schema_v2)
        .build()
        .expect("IcebergMetadata の構築に成功すること");
    let request = s3tables
        .create_table()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .format(OpenTableFormat::Iceberg)
        .metadata(TableMetadata::Iceberg(metadata))
        .build_request(fixed_now())
        .expect("CreateTable の構築に成功すること");

    let body = std::str::from_utf8(&request.body).expect("ボディが UTF-8 であること");
    assert_eq!(
        body,
        r#"{"format":"ICEBERG","metadata":{"iceberg":{"schemaV2":{"type":"struct","fields":[{"id":1,"name":"name","type":"string","required":false}]}}},"name":"orders"}"#
    );

    // required を指定しない SchemaField は false として出力される
    let schema = IcebergSchema::builder()
        .fields(
            SchemaField::builder()
                .name("name")
                .r#type("string")
                .build()
                .expect("SchemaField の構築に成功すること"),
        )
        .build()
        .expect("IcebergSchema の構築に成功すること");
    let metadata = IcebergMetadata::builder()
        .schema(schema)
        .build()
        .expect("IcebergMetadata の構築に成功すること");
    let request = s3tables
        .create_table()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .format(OpenTableFormat::Iceberg)
        .metadata(TableMetadata::Iceberg(metadata))
        .build_request(fixed_now())
        .expect("CreateTable の構築に成功すること");
    let body = std::str::from_utf8(&request.body).expect("ボディが UTF-8 であること");
    assert_eq!(
        body,
        r#"{"format":"ICEBERG","metadata":{"iceberg":{"schema":{"fields":[{"name":"name","type":"string","required":false}]}}},"name":"orders"}"#
    );
}

/// 不正な metadata と必須フィールドの欠落を拒否すること
#[test]
fn rejects_invalid_iceberg_metadata() {
    let s3tables = client("us-east-1", None);
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let now = fixed_now();

    // TableMetadata::Unknown は送れない
    assert!(
        s3tables
            .create_table()
            .table_bucket_arn(arn)
            .namespace("sales")
            .name("orders")
            .format(OpenTableFormat::Iceberg)
            .metadata(TableMetadata::Unknown)
            .build_request(now)
            .is_err()
    );

    // 複合型を表す JSON が壊れている
    let broken = IcebergSchemaV2::builder()
        .r#type(SchemaV2FieldType::Struct)
        .fields(
            SchemaV2Field::builder()
                .id(1)
                .name("payload")
                .required(true)
                .r#type(SchemaV2FieldValue::json("{not json"))
                .build()
                .expect("SchemaV2Field の構築に成功すること"),
        )
        .build()
        .expect("IcebergSchemaV2 の構築に成功すること");
    let metadata = IcebergMetadata::builder()
        .schema_v2(broken)
        .build()
        .expect("IcebergMetadata の構築に成功すること");
    assert!(
        s3tables
            .create_table()
            .table_bucket_arn(arn)
            .namespace("sales")
            .name("orders")
            .format(OpenTableFormat::Iceberg)
            .metadata(TableMetadata::Iceberg(metadata))
            .build_request(now)
            .is_err()
    );

    // 必須フィールドの無いビルダー
    assert!(IcebergSchema::builder().build().is_err());
    assert!(IcebergSchemaV2::builder().build().is_err());
    assert!(SchemaField::builder().build().is_err());
    assert!(SchemaV2Field::builder().build().is_err());
    assert!(IcebergPartitionSpec::builder().build().is_err());
    assert!(IcebergPartitionField::builder().build().is_err());
    assert!(IcebergSortOrder::builder().build().is_err());
    assert!(IcebergSortField::builder().build().is_err());
}

/// メンテナンスとレコード有効期限の 8 操作のパス、クエリ、ボディが仕様どおりであること
#[test]
fn maintenance_and_record_expiration_operations_use_documented_paths() {
    let s3tables = client("us-east-1", None);
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let table_arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics/table/orders";
    let encoded = "arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics";
    let encoded_table =
        "arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics%2Ftable%2Forders";

    let get_bucket = s3tables
        .get_table_bucket_maintenance_configuration()
        .table_bucket_arn(arn)
        .build_request(fixed_now())
        .expect("GetTableBucketMaintenanceConfiguration の構築に成功すること");
    assert_eq!(get_bucket.method, "GET");
    assert_eq!(get_bucket.uri, format!("/buckets/{encoded}/maintenance"));

    let bucket_value = TableBucketMaintenanceConfigurationValue::builder()
        .status(MaintenanceStatus::Enabled)
        .settings(
            TableBucketMaintenanceSettings::IcebergUnreferencedFileRemoval(
                IcebergUnreferencedFileRemovalSettings::builder()
                    .unreferenced_days(7)
                    .non_current_days(3)
                    .build()
                    .expect("未参照ファイル削除設定の構築に成功すること"),
            ),
        )
        .build()
        .expect("メンテナンス設定の値の構築に成功すること");
    let put_bucket = s3tables
        .put_table_bucket_maintenance_configuration()
        .table_bucket_arn(arn)
        .r#type(TableBucketMaintenanceType::IcebergUnreferencedFileRemoval)
        .value(bucket_value)
        .build_request(fixed_now())
        .expect("PutTableBucketMaintenanceConfiguration の構築に成功すること");
    assert_eq!(put_bucket.method, "PUT");
    assert_eq!(
        put_bucket.uri,
        format!("/buckets/{encoded}/maintenance/icebergUnreferencedFileRemoval")
    );
    assert_eq!(
        std::str::from_utf8(&put_bucket.body).expect("ボディが UTF-8 であること"),
        r#"{"value":{"status":"enabled","settings":{"icebergUnreferencedFileRemoval":{"unreferencedDays":7,"nonCurrentDays":3}}}}"#
    );

    let get_table = s3tables
        .get_table_maintenance_configuration()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .build_request(fixed_now())
        .expect("GetTableMaintenanceConfiguration の構築に成功すること");
    assert_eq!(get_table.method, "GET");
    assert_eq!(
        get_table.uri,
        format!("/tables/{encoded}/sales/orders/maintenance")
    );

    let table_value = TableMaintenanceConfigurationValue::builder()
        .status(MaintenanceStatus::Enabled)
        .settings(TableMaintenanceSettings::IcebergCompaction(
            IcebergCompactionSettings::builder()
                .target_file_size_mb(512)
                .strategy(IcebergCompactionStrategy::Binpack)
                .build()
                .expect("コンパクション設定の構築に成功すること"),
        ))
        .build()
        .expect("メンテナンス設定の値の構築に成功すること");
    let put_table = s3tables
        .put_table_maintenance_configuration()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .r#type(TableMaintenanceType::IcebergCompaction)
        .value(table_value)
        .build_request(fixed_now())
        .expect("PutTableMaintenanceConfiguration の構築に成功すること");
    assert_eq!(put_table.method, "PUT");
    assert_eq!(
        put_table.uri,
        format!("/tables/{encoded}/sales/orders/maintenance/icebergCompaction")
    );
    assert_eq!(
        std::str::from_utf8(&put_table.body).expect("ボディが UTF-8 であること"),
        r#"{"value":{"status":"enabled","settings":{"icebergCompaction":{"targetFileSizeMB":512,"strategy":"binpack"}}}}"#
    );

    let get_job_status = s3tables
        .get_table_maintenance_job_status()
        .table_bucket_arn(arn)
        .namespace("sales")
        .name("orders")
        .build_request(fixed_now())
        .expect("GetTableMaintenanceJobStatus の構築に成功すること");
    assert_eq!(get_job_status.method, "GET");
    assert_eq!(
        get_job_status.uri,
        format!("/tables/{encoded}/sales/orders/maintenance-job-status")
    );

    let get_expiration = s3tables
        .get_table_record_expiration_configuration()
        .table_arn(table_arn)
        .build_request(fixed_now())
        .expect("GetTableRecordExpirationConfiguration の構築に成功すること");
    assert_eq!(get_expiration.method, "GET");
    assert_eq!(
        get_expiration.uri,
        format!("/table-record-expiration?tableArn={encoded_table}")
    );

    let record_value = TableRecordExpirationConfigurationValue::builder()
        .status(TableRecordExpirationStatus::Enabled)
        .settings(
            TableRecordExpirationSettings::builder()
                .days(365)
                .build()
                .expect("レコード有効期限設定の構築に成功すること"),
        )
        .build()
        .expect("レコード有効期限設定の値の構築に成功すること");
    let put_expiration = s3tables
        .put_table_record_expiration_configuration()
        .table_arn(table_arn)
        .value(record_value)
        .build_request(fixed_now())
        .expect("PutTableRecordExpirationConfiguration の構築に成功すること");
    assert_eq!(put_expiration.method, "PUT");
    assert_eq!(
        put_expiration.uri,
        format!("/table-record-expiration?tableArn={encoded_table}")
    );
    assert_eq!(
        std::str::from_utf8(&put_expiration.body).expect("ボディが UTF-8 であること"),
        r#"{"value":{"status":"enabled","settings":{"days":365}}}"#
    );

    let get_expiration_job = s3tables
        .get_table_record_expiration_job_status()
        .table_arn(table_arn)
        .build_request(fixed_now())
        .expect("GetTableRecordExpirationJobStatus の構築に成功すること");
    assert_eq!(get_expiration_job.method, "GET");
    assert_eq!(
        get_expiration_job.uri,
        format!("/table-record-expiration-job-status?tableArn={encoded_table}")
    );
}

/// メンテナンスとレコード有効期限のレスポンスを解釈できること
#[test]
fn parses_maintenance_and_record_expiration_responses() {
    let bucket = shiguredo_s3tables::api::GetTableBucketMaintenanceConfigurationFluentBuilder::parse_response(
        &response(
            200,
            vec![("content-type", "application/json")],
            r#"{"configuration":{"icebergUnreferencedFileRemoval":{"status":"enabled","settings":{"icebergUnreferencedFileRemoval":{"nonCurrentDays":3,"unreferencedDays":7}}},"futureMaintenance":{"status":"disabled","settings":{"futureSetting":{}}}},"tableBucketARN":"arn:bucket"}"#,
        ),
    )
    .expect("GetTableBucketMaintenanceConfiguration の解析に成功すること");
    assert_eq!(bucket.table_bucket_arn, "arn:bucket");
    let configured = bucket
        .configuration
        .get(&TableBucketMaintenanceType::IcebergUnreferencedFileRemoval)
        .expect("未参照ファイル削除の設定があること");
    assert_eq!(configured.status, Some(MaintenanceStatus::Enabled));
    match configured.settings.as_ref().expect("設定があること") {
        TableBucketMaintenanceSettings::IcebergUnreferencedFileRemoval(settings) => {
            assert_eq!(settings.non_current_days, Some(3));
            assert_eq!(settings.unreferenced_days, Some(7));
        }
        other => panic!("未参照ファイル削除の設定であること: {other:?}"),
    }
    // 未知のメンテナンス種別も Unknown として読む
    let unknown = bucket
        .configuration
        .get(&TableBucketMaintenanceType::Unknown(
            "futureMaintenance".to_string(),
        ))
        .expect("未知の設定があること");
    assert_eq!(
        unknown.settings,
        Some(TableBucketMaintenanceSettings::Unknown)
    );

    let table =
        shiguredo_s3tables::api::GetTableMaintenanceConfigurationFluentBuilder::parse_response(
            &response(
                200,
                Vec::new(),
                r#"{"configuration":{"icebergCompaction":{"status":"enabled","settings":{"icebergCompaction":{"targetFileSizeMB":512,"strategy":"z-order"}}},"icebergSnapshotManagement":{"settings":{"icebergSnapshotManagement":{"minSnapshotsToKeep":5,"maxSnapshotAgeHours":120}}}},"tableARN":"arn:table"}"#,
            ),
        )
        .expect("GetTableMaintenanceConfiguration の解析に成功すること");
    assert_eq!(table.table_arn, "arn:table");
    let compaction = table
        .configuration
        .get(&TableMaintenanceType::IcebergCompaction)
        .expect("コンパクション設定があること");
    assert_eq!(
        compaction.settings,
        Some(TableMaintenanceSettings::IcebergCompaction(
            IcebergCompactionSettings {
                target_file_size_mb: Some(512),
                strategy: Some(IcebergCompactionStrategy::Zorder),
            }
        ))
    );
    let snapshot = table
        .configuration
        .get(&TableMaintenanceType::IcebergSnapshotManagement)
        .expect("スナップショット管理設定があること");
    assert_eq!(
        snapshot.settings,
        Some(TableMaintenanceSettings::IcebergSnapshotManagement(
            IcebergSnapshotManagementSettings {
                min_snapshots_to_keep: Some(5),
                max_snapshot_age_hours: Some(120),
            }
        ))
    );

    let job = shiguredo_s3tables::api::GetTableMaintenanceJobStatusFluentBuilder::parse_response(
        &response(
            200,
            Vec::new(),
            r#"{"status":{"icebergCompaction":{"status":"Not_Yet_Run","lastRunTimestamp":"2024-01-15T12:30:45Z","failureMessage":"boom"},"icebergSnapshotManagement":{"status":"Successful"},"futureJob":{"status":"Failed"}},"tableARN":"arn:table"}"#,
        ),
    )
    .expect("GetTableMaintenanceJobStatus の解析に成功すること");
    let compaction_job = job
        .status
        .get(&TableMaintenanceJobType::IcebergCompaction)
        .expect("コンパクションのジョブ状態があること");
    assert_eq!(compaction_job.status, JobStatus::NotYetRun);
    assert_eq!(
        compaction_job.last_run_timestamp,
        Some(UNIX_EPOCH + Duration::from_secs(1_705_321_845))
    );
    assert_eq!(compaction_job.failure_message.as_deref(), Some("boom"));
    let unknown_job = job
        .status
        .get(&TableMaintenanceJobType::Unknown("futureJob".to_string()))
        .expect("未知のジョブ状態があること");
    assert_eq!(unknown_job.status, JobStatus::Failed);

    let expiration =
        shiguredo_s3tables::api::GetTableRecordExpirationConfigurationFluentBuilder::parse_response(
            &response(
                200,
                Vec::new(),
                r#"{"configuration":{"status":"enabled","settings":{"days":365}}}"#,
            ),
        )
        .expect("GetTableRecordExpirationConfiguration の解析に成功すること");
    assert_eq!(
        expiration.configuration,
        Some(TableRecordExpirationConfigurationValue {
            status: Some(TableRecordExpirationStatus::Enabled),
            settings: Some(TableRecordExpirationSettings { days: Some(365) }),
        })
    );
    let empty = shiguredo_s3tables::api::GetTableRecordExpirationConfigurationFluentBuilder::parse_response(
        &response(200, Vec::new(), "{}"),
    )
    .expect("設定が無いレスポンスの解析に成功すること");
    assert!(empty.configuration.is_none());

    let expiration_job =
        shiguredo_s3tables::api::GetTableRecordExpirationJobStatusFluentBuilder::parse_response(
            &response(
                200,
                Vec::new(),
                r#"{"status":"NotYetRun","lastRunTimestamp":1705321845,"failureMessage":"err","metrics":{"deletedDataFiles":1,"deletedRecords":2,"removedFilesSize":3}}"#,
            ),
        )
        .expect("GetTableRecordExpirationJobStatus の解析に成功すること");
    assert_eq!(
        expiration_job.status,
        TableRecordExpirationJobStatus::NotYetRun
    );
    assert_eq!(
        expiration_job.last_run_timestamp,
        Some(UNIX_EPOCH + Duration::from_secs(1_705_321_845))
    );
    assert_eq!(expiration_job.failure_message.as_deref(), Some("err"));
    let metrics = expiration_job.metrics.expect("メトリクスがあること");
    assert_eq!(metrics.deleted_data_files, Some(1));
    assert_eq!(metrics.deleted_records, Some(2));
    assert_eq!(metrics.removed_files_size, Some(3));

    // 未知のジョブ状態は Unknown に残す
    let future =
        shiguredo_s3tables::api::GetTableRecordExpirationJobStatusFluentBuilder::parse_response(
            &response(200, Vec::new(), r#"{"status":"future"}"#),
        )
        .expect("未知の状態でも解析に成功すること");
    assert_eq!(
        future.status,
        TableRecordExpirationJobStatus::Unknown("future".to_string())
    );

    shiguredo_s3tables::api::PutTableBucketMaintenanceConfigurationFluentBuilder::parse_response(
        &response(204, Vec::new(), ""),
    )
    .expect("PutTableBucketMaintenanceConfiguration の 204 を成功として扱うこと");
    shiguredo_s3tables::api::PutTableMaintenanceConfigurationFluentBuilder::parse_response(
        &response(204, Vec::new(), ""),
    )
    .expect("PutTableMaintenanceConfiguration の 204 を成功として扱うこと");
    shiguredo_s3tables::api::PutTableRecordExpirationConfigurationFluentBuilder::parse_response(
        &response(204, Vec::new(), ""),
    )
    .expect("PutTableRecordExpirationConfiguration の 204 を成功として扱うこと");
}

/// メンテナンスとレコード有効期限の制約違反はリクエストを作る前に返すこと
#[test]
fn rejects_invalid_maintenance_input() {
    let s3tables = client("us-east-1", None);
    let now = fixed_now();
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let table_arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics/table/orders";

    // テーブルバケットのメンテナンス設定: 数値が 0
    let zero_bucket = TableBucketMaintenanceConfigurationValue::builder()
        .settings(
            TableBucketMaintenanceSettings::IcebergUnreferencedFileRemoval(
                IcebergUnreferencedFileRemovalSettings::builder()
                    .unreferenced_days(0)
                    .build()
                    .expect("未参照ファイル削除設定の構築に成功すること"),
            ),
        )
        .build()
        .expect("メンテナンス設定の値の構築に成功すること");
    assert!(
        s3tables
            .put_table_bucket_maintenance_configuration()
            .table_bucket_arn(arn)
            .r#type(TableBucketMaintenanceType::IcebergUnreferencedFileRemoval)
            .value(zero_bucket)
            .build_request(now)
            .is_err()
    );

    // テーブルバケットのメンテナンス設定: union の Unknown
    let unknown_bucket = TableBucketMaintenanceConfigurationValue::builder()
        .settings(TableBucketMaintenanceSettings::Unknown)
        .build()
        .expect("メンテナンス設定の値の構築に成功すること");
    assert!(
        s3tables
            .put_table_bucket_maintenance_configuration()
            .table_bucket_arn(arn)
            .r#type(TableBucketMaintenanceType::IcebergUnreferencedFileRemoval)
            .value(unknown_bucket)
            .build_request(now)
            .is_err()
    );

    // テーブルバケットのメンテナンス設定: type と value が未指定
    assert!(
        s3tables
            .put_table_bucket_maintenance_configuration()
            .table_bucket_arn(arn)
            .build_request(now)
            .is_err()
    );

    // テーブルのメンテナンス設定: ターゲットファイルサイズが 0
    let zero_compaction = TableMaintenanceConfigurationValue::builder()
        .settings(TableMaintenanceSettings::IcebergCompaction(
            IcebergCompactionSettings::builder()
                .target_file_size_mb(0)
                .build()
                .expect("コンパクション設定の構築に成功すること"),
        ))
        .build()
        .expect("メンテナンス設定の値の構築に成功すること");
    assert!(
        s3tables
            .put_table_maintenance_configuration()
            .table_bucket_arn(arn)
            .namespace("sales")
            .name("orders")
            .r#type(TableMaintenanceType::IcebergCompaction)
            .value(zero_compaction)
            .build_request(now)
            .is_err()
    );

    // テーブルのメンテナンス設定: スナップショット数が 0
    let zero_snapshot = TableMaintenanceConfigurationValue::builder()
        .settings(TableMaintenanceSettings::IcebergSnapshotManagement(
            IcebergSnapshotManagementSettings {
                min_snapshots_to_keep: Some(0),
                max_snapshot_age_hours: None,
            },
        ))
        .build()
        .expect("メンテナンス設定の値の構築に成功すること");
    assert!(
        s3tables
            .put_table_maintenance_configuration()
            .table_bucket_arn(arn)
            .namespace("sales")
            .name("orders")
            .r#type(TableMaintenanceType::IcebergSnapshotManagement)
            .value(zero_snapshot)
            .build_request(now)
            .is_err()
    );

    // テーブルのメンテナンス設定: union の Unknown
    let unknown_table = TableMaintenanceConfigurationValue::builder()
        .settings(TableMaintenanceSettings::Unknown)
        .build()
        .expect("メンテナンス設定の値の構築に成功すること");
    assert!(
        s3tables
            .put_table_maintenance_configuration()
            .table_bucket_arn(arn)
            .namespace("sales")
            .name("orders")
            .r#type(TableMaintenanceType::IcebergCompaction)
            .value(unknown_table)
            .build_request(now)
            .is_err()
    );

    // レコード有効期限設定: days が 0、value が未指定
    let zero_days = TableRecordExpirationConfigurationValue::builder()
        .settings(
            TableRecordExpirationSettings::builder()
                .days(0)
                .build()
                .expect("レコード有効期限設定の構築に成功すること"),
        )
        .build()
        .expect("レコード有効期限設定の値の構築に成功すること");
    assert!(
        s3tables
            .put_table_record_expiration_configuration()
            .table_arn(table_arn)
            .value(zero_days)
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .put_table_record_expiration_configuration()
            .table_arn(table_arn)
            .build_request(now)
            .is_err()
    );
    // テーブルの ARN が未指定
    assert!(
        s3tables
            .get_table_record_expiration_configuration()
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .get_table_record_expiration_job_status()
            .build_request(now)
            .is_err()
    );
}

/// レプリケーション系 7 操作のパス、クエリ、ボディが仕様どおりであること
#[test]
fn replication_operations_use_documented_paths() {
    let s3tables = client("us-east-1", None);
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let table_arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics/table/orders";
    let destination_arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/backup";
    let role = "arn:aws:iam::123456789012:role/replication";
    let encoded = "arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics";
    let encoded_table =
        "arn%3Aaws%3As3tables%3Aus-east-1%3A123456789012%3Abucket%2Fanalytics%2Ftable%2Forders";

    let get_bucket = s3tables
        .get_table_bucket_replication()
        .table_bucket_arn(arn)
        .build_request(fixed_now())
        .expect("GetTableBucketReplication の構築に成功すること");
    assert_eq!(get_bucket.method, "GET");
    assert_eq!(
        get_bucket.uri,
        format!("/table-bucket-replication?tableBucketARN={encoded}")
    );

    let destination = ReplicationDestination::builder()
        .destination_table_bucket_arn(destination_arn)
        .build()
        .expect("レプリケーション先の構築に成功すること");
    let bucket_configuration = TableBucketReplicationConfiguration::builder()
        .role(role)
        .rules(
            TableBucketReplicationRule::builder()
                .destinations(destination)
                .build()
                .expect("テーブルバケットのルールの構築に成功すること"),
        )
        .build()
        .expect("テーブルバケットのレプリケーション設定の構築に成功すること");
    let put_bucket = s3tables
        .put_table_bucket_replication()
        .table_bucket_arn(arn)
        .version_token("v1")
        .configuration(bucket_configuration)
        .build_request(fixed_now())
        .expect("PutTableBucketReplication の構築に成功すること");
    assert_eq!(put_bucket.method, "PUT");
    assert_eq!(
        put_bucket.uri,
        format!("/table-bucket-replication?tableBucketARN={encoded}&versionToken=v1")
    );
    assert_eq!(
        std::str::from_utf8(&put_bucket.body).expect("ボディが UTF-8 であること"),
        format!(
            r#"{{"configuration":{{"role":"{role}","rules":[{{"destinations":[{{"destinationTableBucketARN":"{destination_arn}"}}]}}]}}}}"#
        )
    );

    let delete_bucket = s3tables
        .delete_table_bucket_replication()
        .table_bucket_arn(arn)
        .version_token("v1")
        .build_request(fixed_now())
        .expect("DeleteTableBucketReplication の構築に成功すること");
    assert_eq!(delete_bucket.method, "DELETE");
    assert_eq!(
        delete_bucket.uri,
        format!("/table-bucket-replication?tableBucketARN={encoded}&versionToken=v1")
    );
    assert!(delete_bucket.body.is_empty());

    let get_table = s3tables
        .get_table_replication()
        .table_arn(table_arn)
        .build_request(fixed_now())
        .expect("GetTableReplication の構築に成功すること");
    assert_eq!(get_table.method, "GET");
    assert_eq!(
        get_table.uri,
        format!("/table-replication?tableArn={encoded_table}")
    );

    let table_destination = ReplicationDestination::builder()
        .destination_table_bucket_arn(destination_arn)
        .build()
        .expect("レプリケーション先の構築に成功すること");
    let table_configuration = TableReplicationConfiguration::builder()
        .role(role)
        .rules(
            TableReplicationRule::builder()
                .destinations(table_destination)
                .build()
                .expect("テーブルのルールの構築に成功すること"),
        )
        .build()
        .expect("テーブルのレプリケーション設定の構築に成功すること");
    let put_table = s3tables
        .put_table_replication()
        .table_arn(table_arn)
        .version_token("v1")
        .configuration(table_configuration)
        .build_request(fixed_now())
        .expect("PutTableReplication の構築に成功すること");
    assert_eq!(put_table.method, "PUT");
    assert_eq!(
        put_table.uri,
        format!("/table-replication?tableArn={encoded_table}&versionToken=v1")
    );
    assert_eq!(
        std::str::from_utf8(&put_table.body).expect("ボディが UTF-8 であること"),
        format!(
            r#"{{"configuration":{{"role":"{role}","rules":[{{"destinations":[{{"destinationTableBucketARN":"{destination_arn}"}}]}}]}}}}"#
        )
    );

    let delete_table = s3tables
        .delete_table_replication()
        .table_arn(table_arn)
        .version_token("v1")
        .build_request(fixed_now())
        .expect("DeleteTableReplication の構築に成功すること");
    assert_eq!(delete_table.method, "DELETE");
    assert_eq!(
        delete_table.uri,
        format!("/table-replication?tableArn={encoded_table}&versionToken=v1")
    );
    assert!(delete_table.body.is_empty());

    let status = s3tables
        .get_table_replication_status()
        .table_arn(table_arn)
        .build_request(fixed_now())
        .expect("GetTableReplicationStatus の構築に成功すること");
    assert_eq!(status.method, "GET");
    assert_eq!(
        status.uri,
        format!("/replication-status?tableArn={encoded_table}")
    );
}

/// レプリケーションのレスポンスを解釈できること
#[test]
fn parses_replication_responses() {
    let role = "arn:aws:iam::123456789012:role/replication";
    let destination = "arn:aws:s3tables:us-east-1:123456789012:bucket/backup";

    let bucket = shiguredo_s3tables::api::GetTableBucketReplicationFluentBuilder::parse_response(
        &response(
            200,
            vec![("content-type", "application/json")],
            r#"{"configuration":{"role":"arn:aws:iam::123456789012:role/replication","rules":[{"destinations":[{"destinationTableBucketARN":"arn:aws:s3tables:us-east-1:123456789012:bucket/backup"}]}]},"versionToken":"v1"}"#,
        ),
    )
    .expect("GetTableBucketReplication の解析に成功すること");
    assert_eq!(bucket.version_token, "v1");
    let configuration = bucket.configuration.expect("設定があること");
    assert_eq!(configuration.role, role);
    assert_eq!(configuration.rules.len(), 1);
    assert_eq!(
        configuration.rules[0].destinations[0].destination_table_bucket_arn,
        destination
    );

    let table = shiguredo_s3tables::api::GetTableReplicationFluentBuilder::parse_response(
        &response(
            200,
            Vec::new(),
            r#"{"configuration":{"role":"arn:aws:iam::123456789012:role/replication","rules":[{"destinations":[{"destinationTableBucketARN":"arn:aws:s3tables:us-east-1:123456789012:bucket/backup"}]}]},"versionToken":"v2"}"#,
        ),
    )
    .expect("GetTableReplication の解析に成功すること");
    assert_eq!(table.version_token, "v2");
    assert_eq!(
        table.configuration.expect("設定があること").rules[0].destinations[0]
            .destination_table_bucket_arn,
        destination
    );

    let put_bucket =
        shiguredo_s3tables::api::PutTableBucketReplicationFluentBuilder::parse_response(&response(
            200,
            Vec::new(),
            r#"{"status":"Success","versionToken":"v3"}"#,
        ))
        .expect("PutTableBucketReplication の解析に成功すること");
    assert_eq!(put_bucket.status, "Success");
    assert_eq!(put_bucket.version_token, "v3");

    let put_table =
        shiguredo_s3tables::api::PutTableReplicationFluentBuilder::parse_response(&response(
            200,
            Vec::new(),
            r#"{"status":"Success","versionToken":"v4"}"#,
        ))
        .expect("PutTableReplication の解析に成功すること");
    assert_eq!(put_table.status, "Success");
    assert_eq!(put_table.version_token, "v4");

    let status = shiguredo_s3tables::api::GetTableReplicationStatusFluentBuilder::parse_response(
        &response(
            200,
            Vec::new(),
            r#"{"destinations":[{"replicationStatus":"completed","destinationTableBucketArn":"arn:aws:s3tables:us-east-1:123456789012:bucket/backup","destinationTableArn":"arn:aws:s3tables:us-east-1:123456789012:bucket/backup/table/orders","lastSuccessfulReplicatedUpdate":{"metadataLocation":"s3://warehouse/metadata/0001.json","timestamp":"2024-01-15T12:30:45Z"},"failureMessage":"none"},{"replicationStatus":"future","destinationTableBucketArn":"arn:aws:s3tables:us-east-1:123456789012:bucket/other"}],"sourceTableArn":"arn:src"}"#,
        ),
    )
    .expect("GetTableReplicationStatus の解析に成功すること");
    assert_eq!(status.source_table_arn, "arn:src");
    assert_eq!(status.destinations.len(), 2);
    let completed = &status.destinations[0];
    assert_eq!(completed.replication_status, ReplicationStatus::Completed);
    assert_eq!(
        completed.destination_table_arn.as_deref(),
        Some("arn:aws:s3tables:us-east-1:123456789012:bucket/backup/table/orders")
    );
    assert_eq!(completed.failure_message.as_deref(), Some("none"));
    let update = completed
        .last_successful_replicated_update
        .as_ref()
        .expect("更新があること");
    assert_eq!(
        update.metadata_location,
        "s3://warehouse/metadata/0001.json"
    );
    assert_eq!(
        update.timestamp,
        UNIX_EPOCH + Duration::from_secs(1_705_321_845)
    );
    assert_eq!(
        status.destinations[1].replication_status,
        ReplicationStatus::Unknown("future".to_string())
    );

    shiguredo_s3tables::api::DeleteTableBucketReplicationFluentBuilder::parse_response(&response(
        204,
        Vec::new(),
        "",
    ))
    .expect("DeleteTableBucketReplication の 204 を成功として扱うこと");
    shiguredo_s3tables::api::DeleteTableReplicationFluentBuilder::parse_response(&response(
        204,
        Vec::new(),
        "",
    ))
    .expect("DeleteTableReplication の 204 を成功として扱うこと");
}

/// レプリケーションの制約違反はリクエストを作る前に返すこと
#[test]
fn rejects_invalid_replication_input() {
    let s3tables = client("us-east-1", None);
    let now = fixed_now();
    let arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics";
    let table_arn = "arn:aws:s3tables:us-east-1:123456789012:bucket/analytics/table/orders";
    let destination = ReplicationDestination::builder()
        .destination_table_bucket_arn("arn:aws:s3tables:us-east-1:123456789012:bucket/backup")
        .build()
        .expect("レプリケーション先の構築に成功すること");

    // role が 20 文字未満
    let short_role = TableBucketReplicationConfiguration::builder()
        .role("arn:short")
        .rules(
            TableBucketReplicationRule::builder()
                .destinations(destination.clone())
                .build()
                .expect("テーブルバケットのルールの構築に成功すること"),
        )
        .build()
        .expect("テーブルバケットのレプリケーション設定の構築に成功すること");
    assert!(
        s3tables
            .put_table_bucket_replication()
            .table_bucket_arn(arn)
            .configuration(short_role)
            .build_request(now)
            .is_err()
    );

    // rules が 0 個
    let zero_rules = TableBucketReplicationConfiguration::builder()
        .role("arn:aws:iam::123456789012:role/replication")
        .set_rules(Some(Vec::new()))
        .build()
        .expect("テーブルバケットのレプリケーション設定の構築に成功すること");
    assert!(
        s3tables
            .put_table_bucket_replication()
            .table_bucket_arn(arn)
            .configuration(zero_rules)
            .build_request(now)
            .is_err()
    );

    // destinations が 0 個
    let zero_destinations = TableBucketReplicationConfiguration::builder()
        .role("arn:aws:iam::123456789012:role/replication")
        .rules(
            TableBucketReplicationRule::builder()
                .set_destinations(Some(Vec::new()))
                .build()
                .expect("テーブルバケットのルールの構築に成功すること"),
        )
        .build()
        .expect("テーブルバケットのレプリケーション設定の構築に成功すること");
    assert!(
        s3tables
            .put_table_bucket_replication()
            .table_bucket_arn(arn)
            .configuration(zero_destinations)
            .build_request(now)
            .is_err()
    );

    // configuration が未指定
    assert!(
        s3tables
            .put_table_bucket_replication()
            .table_bucket_arn(arn)
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .put_table_replication()
            .table_arn(table_arn)
            .build_request(now)
            .is_err()
    );

    // version token が空文字列
    let table_configuration = TableReplicationConfiguration::builder()
        .role("arn:aws:iam::123456789012:role/replication")
        .rules(
            TableReplicationRule::builder()
                .destinations(destination)
                .build()
                .expect("テーブルのルールの構築に成功すること"),
        )
        .build()
        .expect("テーブルのレプリケーション設定の構築に成功すること");
    assert!(
        s3tables
            .put_table_replication()
            .table_arn(table_arn)
            .version_token("")
            .configuration(table_configuration)
            .build_request(now)
            .is_err()
    );

    // テーブルの Delete は version token が必須
    assert!(
        s3tables
            .delete_table_replication()
            .table_arn(table_arn)
            .build_request(now)
            .is_err()
    );
    // テーブルバケットの Delete は version token が任意
    assert!(
        s3tables
            .delete_table_bucket_replication()
            .table_bucket_arn(arn)
            .build_request(now)
            .is_ok()
    );

    // ARN が未指定
    assert!(
        s3tables
            .get_table_bucket_replication()
            .build_request(now)
            .is_err()
    );
    assert!(
        s3tables
            .get_table_replication_status()
            .build_request(now)
            .is_err()
    );

    // ビルダーの必須フィールドの欠落
    assert!(ReplicationDestination::builder().build().is_err());
    assert!(TableBucketReplicationRule::builder().build().is_err());
    assert!(
        TableBucketReplicationConfiguration::builder()
            .build()
            .is_err()
    );
    assert!(TableReplicationRule::builder().build().is_err());
    assert!(TableReplicationConfiguration::builder().build().is_err());
}
