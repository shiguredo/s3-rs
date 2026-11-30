# Sans I/O の境界

## 目的

`shiguredo_s3` はリクエストの構築、SigV4 署名、XML の解析、チェックサム計算だけを行い、
ソケット・TLS・非同期ランタイムに依存しない。`shiguredo_tokio_s3` が Tokio と rustls を使って
このコアクレートを駆動する。

この文書は、ストリーミング対応で必要になるコア側の型と責務を固定する。

## リクエスト

### `RequestBody`

```rust
pub enum RequestBody {
    Empty,
    Bytes(Vec<u8>),
    Stream(Box<ChunkedBody>),
}
```

- `Empty` はボディなしを表す。
- `Bytes` はバッファ済みのボディを表す。従来の `Vec<u8>` と同じ経路。
- `Stream` は aws-chunked で送るボディを表す。I/O 層が `ChunkedBody` を駆動する。

`S3Request` は `ChunkedBody` を含むため `Clone` を実装しない。`Debug` は署名鍵を伏せる。

### `ChunkedBody`

```rust
pub struct ChunkedBody { /* ... */ }

impl ChunkedBody {
    pub fn new(params: ChunkedBodyParams) -> Result<Self, Error>;
    pub fn encoded_content_length(&self) -> u64;
    pub fn content_length(&self) -> u64;
    pub fn update(&mut self, input: &[u8], out: &mut Vec<u8>) -> Result<(), Error>;
    pub fn finish(&mut self, out: &mut Vec<u8>) -> Result<(), Error>;
}
```

- `update` は入力を固定長チャンクに分割し、エンコード済みのバイト列を `out` に追記する。
- `finish` は最終チャンクとトレーラーを追記する。
- `encoded_content_length` はヘッダーの `Content-Length` に使う。署名対象のヘッダーを
  作る前に確定できるよう、`ChunkedBody::new` の時点で計算する。
- チャンク長は 8 KiB 以上とする。データ長がチャンク長の倍数でない場合、最後のデータ
  チャンクは短くなる。
- `content_length` と実際に渡されたデータ長が一致しない場合は `finish` がエラーを返す。

### 署名モード

1. 署名付きチャンク (`ChunkSigningKey` あり)
   - `x-amz-content-sha256` は `STREAMING-AWS4-HMAC-SHA256-PAYLOAD`、トレーラー付きなら
     `STREAMING-AWS4-HMAC-SHA256-PAYLOAD-TRAILER`。
   - チャンク署名は直前の署名を連鎖させる。
   - トレーラー付きの場合は `x-amz-trailer-signature` も付ける。
2. 署名なしチャンク (`ChunkSigningKey` なし)
   - CRC トレーラーが必須。`x-amz-content-sha256` は
     `STREAMING-UNSIGNED-PAYLOAD-TRAILER`。
   - チャンクには署名を付けず、最後にチェックサムのトレーラーを送る。

署名付きチャンクの string-to-sign、トレーラーの string-to-sign、`Content-Length` の
計算は AWS の仕様に従う。公式テストベクトルは `s3/src/chunked.rs` の単体テストに置く。

- <https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-streaming.html>
- <https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-streaming-trailers.html>

### チェックサム

- バッファ済みボディは従来どおり `PutObject` / `UploadPart` の構築時に CRC-32 を計算する。
- ストリーミングボディは、トレーラーで CRC-32 / CRC-32C / CRC-64/NVME のいずれかを送る。
- ストリーミングの SHA-1 / SHA-256 トレーラーは現時点では未対応とし、`ChunkedBody::new`
  が `Error::InvalidInput` を返す。必要になった時点で追加する。
- チェックサムを黙って無効化しない。ストリーミングでチェックサムを送らない構成は
  作らない。

## レスポンス

### `S3ResponseHead`

```rust
pub struct S3ResponseHead {
    pub status_code: u16,
    pub headers: Vec<(String, String)>,
}
```

ステータスコードとヘッダーだけを保持する。ストリーミングレスポンスでは、ボディを
読み込む前にこの型を構築し、エラー判定とメタデータの解析に使う。

### `S3Response`

```rust
pub struct S3Response {
    pub status_code: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}
```

バッファ済みレスポンスの便宜型である。`S3ResponseHead` から
`S3Response::from_head_and_body` で構築できる。既存の `parse_response` はこの型を受け取る。

### GetObject のストリーミング

- 2xx の場合は `S3ResponseHead` からメタデータだけを解析し、ボディは I/O 層が
  `ByteStream` として返す。
- 3xx / 4xx / 5xx の場合はエラー XML を上限付きでバッファし、既存の
  `parse_error_response` で解析する。
- `GetObjectFluentBuilder::parse_response_head` でヘッダーだけを解析する。
  I/O 層は `S3ResponseHead` を渡し、2xx のときだけボディをストリームとして返す。

## TLS と I/O の設定

`ignore_cert_check` はコアの `Config` と `S3Request` から削除した。TLS 証明書の検証は
I/O 層の責務であり、`shiguredo_tokio_s3::TlsConfig` に置く。コアは `https` の有無と
接続先ホスト・ポートだけを運ぶ。

## 駆動例

```rust
// コア: ヘッダーと署名を作る
let request = client
    .put_object()
    .bucket("examplebucket")
    .key("large.bin")
    .build_request(now)?;

// I/O 層: RequestBody::Stream なら ChunkedBody を駆動する
let mut out = Vec::new();
match &mut request.body {
    RequestBody::Empty => {}
    RequestBody::Bytes(bytes) => out.extend_from_slice(bytes),
    RequestBody::Stream(body) => {
        // ファイルやネットワークから読んだデータを渡す
        body.update(chunk, &mut out)?;
    }
}
```

## 決定事項

- コアは Tokio、rustls、`shiguredo_http11` に依存しない。
- コアは I/O の型 (`AsyncRead` など) を受け取らない。状態機械と `Vec<u8>` だけを扱う。
- `RequestBody` の `Stream` は `ChunkedBody` に限定する。任意のストリームをコアへ
  持ち込まない。
- `S3Request` は `Clone` を実装しない。
- `ignore_cert_check` は `shiguredo_tokio_s3` の設定に置く。
- `shiguredo_tokio_s3` は `shiguredo_s3` の型を re-export しない。
