# S3 Metadata Configuration API を追加する

- Priority: Low
- Created: 2026-07-31
- Completed: {YYYY-MM-DD}
- Branch: feature/add-bucket-metadata-configuration
- Polished: {YYYY-MM-DD}
- Refreshed: 2026-11-30
- Model: GPT-5

## 目的

S3 Metadata の bucket configuration、metadata table configuration、annotation / inventory / journal table configuration を aws-sdk-rust 互換に扱えるようにする。

## 現状

以下の 9 operation が未実装である。

- CreateBucketMetadataConfiguration
- CreateBucketMetadataTableConfiguration
- DeleteBucketMetadataConfiguration
- DeleteBucketMetadataTableConfiguration
- GetBucketMetadataConfiguration
- GetBucketMetadataTableConfiguration
- UpdateBucketMetadataAnnotationTableConfiguration
- UpdateBucketMetadataInventoryTableConfiguration
- UpdateBucketMetadataJournalTableConfiguration

src/api/ に operation がなく、src/types/ に対応する XML モデルと output 型も存在しない。

## 設計方針

- aws-sdk-rust の型名、nested structure、optional field をそのまま反映する。
- 作成、取得、削除、更新で異なる URI と body を混同しない。
- metadata journal / inventory / annotation の設定をそれぞれ独立した型として扱う。
- 実装対象の S3 互換サーバーで利用可能かを確認し、未対応の場合も Sans I/O のレスポンス検証を追加する。
- V1 の CreateBucketMetadataTableConfiguration / DeleteBucketMetadataTableConfiguration / GetBucketMetadataTableConfiguration は AWS が非推奨としており、V2 の CreateBucketMetadataConfiguration / DeleteBucketMetadataConfiguration / GetBucketMetadataConfiguration を優先する。

## 完了条件

- 9 operation の builder と output が追加される。
- 正しい XML、query、header を構築・パースできる。
- AWS SDK の型名・フィールド名との比較テストが通る。

## AWS S3 API Reference

- CreateBucketMetadataConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_CreateBucketMetadataConfiguration.html

> Creates an S3 Metadata V2 metadata configuration for a general purpose bucket.

- CreateBucketMetadataTableConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_CreateBucketMetadataTableConfiguration.html

> Creates a V1 S3 Metadata configuration for a general purpose bucket.

- DeleteBucketMetadataConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_DeleteBucketMetadataConfiguration.html

> Deletes an S3 Metadata configuration from a general purpose bucket.

- DeleteBucketMetadataTableConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_DeleteBucketMetadataTableConfiguration.html

> Deletes a V1 S3 Metadata configuration from a general purpose bucket.

- GetBucketMetadataConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetBucketMetadataConfiguration.html

> Retrieves the S3 Metadata configuration for a general purpose bucket.

- GetBucketMetadataTableConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetBucketMetadataTableConfiguration.html

> Retrieves the V1 S3 Metadata configuration for a general purpose bucket.

- UpdateBucketMetadataAnnotationTableConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_UpdateBucketMetadataAnnotationTableConfiguration.html

> Updates the annotation table configuration for an Amazon S3 bucket's metadata configuration.

- UpdateBucketMetadataInventoryTableConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_UpdateBucketMetadataInventoryTableConfiguration.html

> Enables or disables a live inventory table for an S3 Metadata configuration on a general purpose bucket.

- UpdateBucketMetadataJournalTableConfiguration: https://docs.aws.amazon.com/AmazonS3/latest/API/API_UpdateBucketMetadataJournalTableConfiguration.html

> Enables or disables journal table record expiration for an S3 Metadata configuration on a general purpose bucket.
