# shiguredo_s3tables

[![crates.io](https://img.shields.io/crates/v/shiguredo_s3tables.svg)](https://crates.io/crates/shiguredo_s3tables)
[![docs.rs](https://docs.rs/shiguredo_s3tables/badge.svg)](https://docs.rs/shiguredo_s3tables)
[![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)
[![GitHub Actions](https://github.com/shiguredo/s3-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/shiguredo/s3-rs/actions/workflows/ci.yml)
[![Discord](https://img.shields.io/badge/Discord-%235865F2.svg?logo=discord&logoColor=white)](https://discord.gg/shiguredo)

## About Shiguredo's open source software

We will not respond to PRs or issues that have not been discussed on Discord. Also, Discord is only available in Japanese.

Please read <https://github.com/shiguredo/oss> before use.

## 時雨堂のオープンソースソフトウェアについて

利用前に <https://github.com/shiguredo/oss> をお読みください。

## 概要

テーブルバケット、namespace、テーブル、metadata location の管理 API だけを実装し、依存を小さく保った Sans I/O クライアントです。

Amazon S3 Tables は Amazon S3 とは別のサービスです。署名の service 名は `s3tables`、ボディは JSON、デフォルトのホストは `s3tables.{region}.amazonaws.com` です。

このクレートは Sans I/O です。`build_request` で署名済みリクエストを作り、`parse_response` でレスポンスを解釈します。HTTP の送受信は利用者が行います。

対応している操作は次のとおりです。

| 操作 | メソッド |
|---|---|
| CreateTableBucket | `client.create_table_bucket()` |
| GetTableBucket | `client.get_table_bucket()` |
| ListTableBuckets | `client.list_table_buckets()` |
| DeleteTableBucket | `client.delete_table_bucket()` |
| CreateNamespace | `client.create_namespace()` |
| GetNamespace | `client.get_namespace()` |
| ListNamespaces | `client.list_namespaces()` |
| DeleteNamespace | `client.delete_namespace()` |
| CreateTable | `client.create_table()` |
| GetTable | `client.get_table()` |
| ListTables | `client.list_tables()` |
| DeleteTable | `client.delete_table()` |
| RenameTable | `client.rename_table()` |
| GetTableMetadataLocation | `client.get_table_metadata_location()` |
| UpdateTableMetadataLocation | `client.update_table_metadata_location()` |
| GetTableBucketPolicy | `client.get_table_bucket_policy()` |
| PutTableBucketPolicy | `client.put_table_bucket_policy()` |
| DeleteTableBucketPolicy | `client.delete_table_bucket_policy()` |
| GetTablePolicy | `client.get_table_policy()` |
| PutTablePolicy | `client.put_table_policy()` |
| DeleteTablePolicy | `client.delete_table_policy()` |
| ListTagsForResource | `client.list_tags_for_resource()` |
| TagResource | `client.tag_resource()` |
| UntagResource | `client.untag_resource()` |
| PutTableBucketEncryption | `client.put_table_bucket_encryption()` |
| GetTableBucketEncryption | `client.get_table_bucket_encryption()` |
| DeleteTableBucketEncryption | `client.delete_table_bucket_encryption()` |
| GetTableEncryption | `client.get_table_encryption()` |
| PutTableBucketStorageClass | `client.put_table_bucket_storage_class()` |
| GetTableBucketStorageClass | `client.get_table_bucket_storage_class()` |
| GetTableStorageClass | `client.get_table_storage_class()` |
| GetTableBucketMaintenanceConfiguration | `client.get_table_bucket_maintenance_configuration()` |
| PutTableBucketMaintenanceConfiguration | `client.put_table_bucket_maintenance_configuration()` |
| GetTableMaintenanceConfiguration | `client.get_table_maintenance_configuration()` |
| PutTableMaintenanceConfiguration | `client.put_table_maintenance_configuration()` |
| GetTableMaintenanceJobStatus | `client.get_table_maintenance_job_status()` |
| GetTableRecordExpirationConfiguration | `client.get_table_record_expiration_configuration()` |
| PutTableRecordExpirationConfiguration | `client.put_table_record_expiration_configuration()` |
| GetTableRecordExpirationJobStatus | `client.get_table_record_expiration_job_status()` |
| GetTableBucketReplication | `client.get_table_bucket_replication()` |
| PutTableBucketReplication | `client.put_table_bucket_replication()` |
| DeleteTableBucketReplication | `client.delete_table_bucket_replication()` |
| GetTableReplication | `client.get_table_replication()` |
| GetTableReplicationStatus | `client.get_table_replication_status()` |
| PutTableReplication | `client.put_table_replication()` |
| DeleteTableReplication | `client.delete_table_replication()` |

`CreateTable` の Iceberg `metadata` (スキーマ、パーティション仕様、書き込み順序、プロパティ) に対応しています。
テーブルバケットのメトリクス設定、テーブル移行、Storage Lens for Tables、PutRows などはまだ実装していません。

kikyo-local のようにパス配下で提供されるサービスには、エンドポイントへベースパスを含めます。

```text
http://127.0.0.1:9000/s3tables
```

このとき操作パス `/buckets` は `/s3tables/buckets` として署名されます。
