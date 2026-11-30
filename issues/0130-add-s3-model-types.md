# S3 model の enum と nested structure を aws-sdk-rust 互換にする

- Priority: Medium
- Created: 2026-07-31
- Completed: {YYYY-MM-DD}
- Branch: feature/add-s3-model-types
- Polished: {YYYY-MM-DD}
- Refreshed: 2026-11-30
- Model: GPT-5

## 目的

aws-sdk-rust が typed enum または nested structure で表現している S3 model を String や flat field のままにせず、API 名・型名・フィールド構造を互換にする。

## 現状

src/types/enums.rs、src/types/model.rs、src/types/output.rs では以下の model が不足、または String / flat structure になっている。

- ObjectLockMode、ObjectLockLegalHoldStatus、ObjectLockRetentionMode、ObjectLockEventHold
- ReplicationStatus、ArchiveStatus、TransitionDefaultMinimumObjectSize
- BucketVersioningStatus、MfaDeleteStatus
- ObjectStorageClass、Initiator、RequestCharged
- GetBucketOwnershipControlsOutput の OwnershipControls nested structure
- GetPublicAccessBlockOutput / PutPublicAccessBlock の PublicAccessBlockConfiguration
- UploadPartCopyOutput の CopyPartResult nested structure

request_payer は既存の共通対応 issue、checksum type は Flexible Checksum issue と重複させない。BucketCannedAcl は 0113 が担当するため対象外とする。

## 設計方針

- aws-sdk-rust の enum 名、variant、unknown value の扱いを確認して実装する。
- String から enum へ変更するフィールドは builder、output、XML parser の全経路を同時に更新する。
- flat な公開構造体は SDK の nested structure に合わせる。ただし既存 API からの移行方法を issue 内で明記する。
- 未知の値は既存の enum 方針どおり Unknown(String) で保持し、文脈上不正な値のみ InvalidInput または InvalidResponse として明示的に扱う。

## 完了条件

- 対象 model が aws-sdk-rust と同じ型名、variant、nested field を持つ。
- XML の往復、未知値、欠落値を検証するテストが通る。
- 外部公開型の変更内容が docs/AWS_SDK_RUST.md に記載される。

## AWS S3 API Reference

- GetBucketVersioning: https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetBucketVersioning.html

> The versioning state of the bucket.

- GetBucketOwnershipControls: https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetBucketOwnershipControls.html

> Retrieves OwnershipControls for an Amazon S3 bucket.

- GetPublicAccessBlock: https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetPublicAccessBlock.html

> Retrieves the PublicAccessBlock configuration for an Amazon S3 bucket.

- UploadPartCopy: https://docs.aws.amazon.com/AmazonS3/latest/API/API_UploadPartCopy.html

> Uploads a part by copying data from an existing object as data source.
