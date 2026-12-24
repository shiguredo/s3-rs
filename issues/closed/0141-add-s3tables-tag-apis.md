# S3 Tables のタグ付け API を追加する

- Priority: Medium
- Created: 2026-12-23
- Completed: 2026-12-23
- Branch: feature/add-s3tables-tags
- Polished: {YYYY-MM-DD}

## 目的

`shiguredo_s3tables` は `CreateTableBucket` と `CreateTable` でタグを付与できるが、作成後のタグの一覧・追加・削除を行う API がない。コスト配分や ABAC のためにテーブルバケットとテーブルのタグを管理する手段がなく、aws-sdk-rust からの移行先として API 表面が不足する。本 issue では `ListTagsForResource`、`TagResource`、`UntagResource` の 3 操作を追加する。

## 現状

- `s3tables/src/api.rs` の `validate_tags` はキーを 1 文字以上 128 文字以下、値を 0 文字以上 256 文字以下として検証する。タグ数の上限は検証していない。
- `s3tables/src/api.rs` の `sorted_tags` はタグをキー名の昇順に並べ、同じタグ集合なら JSON と署名が同じになるようにしている。
- `s3tables/src/signing.rs` の `build_signed_request` はクエリパラメータを `&[(String, String)]` で受け取り、同じキーを複数回含められる。`canonical_query` はエンコードした組をソートして `key=value` を `&` で連結する。
- `s3tables/src/client.rs` の `Client` にタグ系のメソッドはない。

## 設計方針

- 新規モジュール `s3tables/src/api/tags.rs` に 3 操作の Fluent Builder を実装する。
- 操作、メソッド、パス、成功ステータスは次のとおり。

| 操作 | メソッドとパス | 成功 |
|---|---|---|
| ListTagsForResource | `GET /tag/{resourceArn}` | 200 JSON |
| TagResource | `POST /tag/{resourceArn}` | 200 空ボディ |
| UntagResource | `DELETE /tag/{resourceArn}?tagKeys={tagKeys}` | 204 空ボディ |

- `resource_arn` は長さ 1 以上 2048 以下として `validate_bounded` で検証する。仕様の Pattern は `arn:aws[-a-z0-9]*:[a-z0-9]+:[-a-z0-9]*:[0-9]{12}:(bucket|storage-lens)/.+` である。既存実装は ARN の形式検証を行わず長さだけを見ているため、本 issue でも形式検証は行わない。
- `TagResource` の `tags` は必須で、`validate_tags` で各キーと値を検証する。あわせて、仕様の「1 リソースあたり最大 50 タグ」を `validate_tags` に追加して検証する。この上限は `CreateTableBucket` と `CreateTable` のタグにも同じく適用される。
- `TagResource` のリクエストボディは `{"tags":{...}}` で、既存の `sorted_tags` を使ってキー順を固定する。
- `UntagResource` の `tag_keys` は 1 個以上必須で、各キーは 1 文字以上 128 文字以下とする。クエリは aws-sdk-rust と同じく `tagKeys` を要素数だけ繰り返す (`?tagKeys=env&tagKeys=owner`)。`build_signed_request` の `query` に `(tagKeys, キー)` を要素数だけ積む。
- 出力型は aws-sdk-s3tables 1.86.0 の形に合わせる。
  - `ListTagsForResourceOutput { tags: Option<HashMap<String, String>> }`
  - `TagResourceOutput {}`、`UntagResourceOutput {}`
- `Client` に 3 メソッドを追加し、`api.rs`、`types.rs`、`lib.rs` で公開する。
- README の対応表と未実装の説明、`lib.rs` のモジュール doc を更新する。
- `CHANGES.md` は更新しない。CODEBASE.md の指示に従う。

## 変更対象ファイル

- `s3tables/src/api/tags.rs` (新規)
- `s3tables/src/api.rs` (モジュール宣言、再エクスポート、`validate_tags` のタグ数上限)
- `s3tables/src/client.rs` (3 メソッド)
- `s3tables/src/types/output.rs` (出力型)
- `s3tables/src/types.rs` (再エクスポート)
- `s3tables/src/lib.rs` (公開とモジュール doc)
- `s3tables/README.md` (対応表と未実装の説明)
- `s3tables/tests/test_api.rs` (テスト)

## テスト方針

- 3 操作それぞれのメソッド、URI、ボディ、成功レスポンスの解釈をテストする。
- `UntagResource` で複数のキーを指定したとき、クエリが `tagKeys` の繰り返しになり、キー順が決定的になることを確認する。キーに空白や `/` などが含まれる場合にパーセントエンコードされることも確認する。
- `ListTagsForResource` で `tags` がある場合と無い場合を解釈できることを確認する。
- タグが 51 個のとき、およびタグキーが空のとき、`TagResource` が `Error::InvalidInput` になることを確認する。`UntagResource` でキーが 0 個のときも `Error::InvalidInput` になることを確認する。
- モックやスタブは使わない。S3 Tables を実装する S3 互換サーバーが手元にないため、実サーバーに対する統合テストは行わない。これは既存の s3tables のテスト方針と同じである。

## 完了条件

- 3 操作が `Client` から Fluent Builder で呼び出せ、署名済みリクエストを構築できる
- タグの一覧を `HashMap` として解釈できる
- 不正入力のテストと成功レスポンスのテストがある
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通る
- README と `lib.rs` の未対応リストが現状に合っている

## AWS S3 API Reference

- ListTagsForResource: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_ListTagsForResource.html

> Lists all of the tags applied to a specified Amazon S3 Tables resource. Each tag is a label consisting of a key and value pair.

- TagResource: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_TagResource.html

> Applies one or more user-defined tags to an Amazon S3 Tables resource or updates existing tags. Each tag is a label consisting of a key and value pair. Tags can help you organize, track costs for, and control access to your resources. You can add up to 50 tags for each S3 resource.

- UntagResource: https://docs.aws.amazon.com/AmazonS3/latest/API/API_s3Buckets_UntagResource.html

> Removes the specified user-defined tags from an Amazon S3 Tables resource. You can pass one or more tag keys.

## 解決方法

- `s3tables/src/api/tags.rs` に ListTagsForResource、TagResource、UntagResource の Fluent Builder を追加した
- `json.rs` に文字列から文字列への map を読む `opt_string_map` を追加し、ListTagsForResource の `tags` を解釈できるようにした
- `TagResource` のタグは必須とし、`validate_tags` でキーと値の長さ、および 1 リソースあたり 50 タグの上限を検証した。上限は `CreateTableBucket` と `CreateTable` のタグにも適用される
- `UntagResource` のタグキーは 1 個以上必要とし、各キーを 1 文字以上 128 文字以下で検証した。クエリは `tagKeys` をキーの数だけ繰り返す
- `ListTagsForResourceOutput`、`TagResourceOutput`、`UntagResourceOutput` を追加し、`Client` に 3 メソッドを追加した。README と `lib.rs` の未対応リストを更新した
- `s3tables/tests/test_api.rs` にパス、ボディ、クエリ、成功レスポンス、不正入力のテストを追加した
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p shiguredo_s3tables --tests`、`cargo test -p shiguredo_s3tables --doc` が通ることを確認した
