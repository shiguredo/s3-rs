# Advanced Object Operation を追加する

- Priority: Medium
- Created: 2026-07-31
- Completed: {YYYY-MM-DD}
- Branch: feature/add-advanced-object-operations
- Polished: {YYYY-MM-DD}
- Refreshed: 2026-11-30
- Model: GPT-5

## 目的

aws-sdk-rust に存在する高度な object operation を追加し、S3 API の主要な object 操作を網羅する。

## 現状

以下の operation が src/api/ に存在しない。

- GetObjectAttributes
- GetObjectTorrent
- RestoreObject
- SelectObjectContent
- RenameObject
- UpdateObjectEncryption
- WriteGetObjectResponse

## 設計方針

- 各 operation の builder、入力型、出力型、URI、query、header を aws-sdk-rust と公式 API に合わせる。
- GetObjectAttributes は checksum、object parts、storage class、object size を失わずに返す。
- RestoreObject は restore request と tier / description / days を扱う（days は通常の restore では必須）。
- SelectObjectContent は event stream を Sans I/O で段階的にパースできる設計にする。
- RenameObject は S3 Express One Zone の directory bucket を対象とし、endpoint / session 前提（issue 0125 の CreateSession）を明確にする。UpdateObjectEncryption は general purpose bucket の SSE 種別更新であり、S3 Express 前提ではない。
- WriteGetObjectResponse は Object Lambda 用の response header と body を扱う。

## 完了条件

- 7 operation が client から利用できる。
- 通常レスポンスだけでなく、SelectObjectContent の event stream とエラー終端を処理できる。
- 各 operation の実レスポンスを使った Sans I/O テストが通る。

## AWS S3 API Reference

- GetObjectAttributes: https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetObjectAttributes.html

> Retrieves all of the metadata from an object without returning the object itself.

- GetObjectTorrent: https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetObjectTorrent.html

> Returns torrent files from a bucket.

- RestoreObject: https://docs.aws.amazon.com/AmazonS3/latest/API/API_RestoreObject.html

> Restores an archived copy of an object back into Amazon S3

- SelectObjectContent: https://docs.aws.amazon.com/AmazonS3/latest/API/API_SelectObjectContent.html

> This action filters the contents of an Amazon S3 object based on a simple structured query language (SQL) statement.

- RenameObject: https://docs.aws.amazon.com/AmazonS3/latest/API/API_RenameObject.html

> Renames an existing object in a directory bucket that uses the S3 Express One Zone storage class.

- UpdateObjectEncryption: https://docs.aws.amazon.com/AmazonS3/latest/API/API_UpdateObjectEncryption.html

> Updates the server-side encryption type of an existing encrypted object in a general purpose bucket.

- WriteGetObjectResponse: https://docs.aws.amazon.com/AmazonS3/latest/API/API_WriteGetObjectResponse.html

> Passes transformed objects to a GetObject operation when using Object Lambda access points.
