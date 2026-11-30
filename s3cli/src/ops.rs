//! ローカルファイルと S3 オブジェクト間の転送操作
//!
//! 単一ファイル / 再帰的なアップロード・ダウンロード・コピー・削除を実装する。

// -------------------------------------------------------
// ファイル操作
// -------------------------------------------------------

use std::sync::Arc;

use shiguredo_s3::Client;
use shiguredo_s3::types::ObjectIdentifier;
use shiguredo_tokio_s3::multipart::MultipartUploadOptions;

use crate::params::UploadParams;
use crate::transport::send;
use crate::util::{FilterRule, now, resolve_content_type, should_include};

/// S3 パートの最小サイズ (5 MB)
const MIN_PART_SIZE: usize = 5 * 1024 * 1024;
/// デフォルトパートサイズ (16 MB)
const DEFAULT_PART_SIZE: usize = 16 * 1024 * 1024;
/// デフォルト並行数
const DEFAULT_CONCURRENCY: usize = 12;

/// データサイズから最適なパートサイズを計算する
///
/// S3 の最大パート数 10000 に収まるよう調整する。
fn calculate_part_size(data_size: usize) -> usize {
    (data_size / 10000 + 1)
        .max(MIN_PART_SIZE)
        .max(DEFAULT_PART_SIZE)
}

/// 高水準 API 用のオプションを組み立てる
fn build_upload_options(
    part_size: usize,
    content_type: Option<&str>,
    sse: &UploadParams,
) -> MultipartUploadOptions {
    let options = MultipartUploadOptions::new()
        .part_size(part_size)
        .concurrency(DEFAULT_CONCURRENCY);
    let options = if let Some(content_type) = content_type {
        options.content_type(content_type)
    } else {
        options
    };
    sse.apply_to_upload_options(options)
}

/// 単一ファイルをアップロードする
#[expect(clippy::too_many_arguments)]
pub(crate) async fn upload_file(
    transport: &Arc<crate::transport::Transport>,
    local_path: &str,
    bucket: &str,
    key: &str,
    content_type: Option<&str>,
    sse: &UploadParams,
    quiet: bool,
    dryrun: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if dryrun {
        eprintln!("(dryrun) upload: {local_path} to s3://{bucket}/{key}");
        return Ok(());
    }

    let file_size = tokio::fs::metadata(local_path).await?.len();
    let part_size = calculate_part_size(file_size as usize);
    let options = build_upload_options(part_size, content_type, sse);
    let mut file = tokio::fs::File::open(local_path).await?;
    transport
        .upload_multipart(bucket, key, &mut file, file_size, &options)
        .await?;

    if !quiet {
        eprintln!("upload: {local_path} -> s3://{bucket}/{key}");
    }
    Ok(())
}

/// メモリ上のデータをアップロードする
#[expect(clippy::too_many_arguments)]
pub(crate) async fn upload_bytes(
    transport: &Arc<crate::transport::Transport>,
    bucket: &str,
    key: &str,
    data: &[u8],
    content_type: Option<&str>,
    sse: &UploadParams,
    quiet: bool,
    dryrun: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if dryrun {
        eprintln!("(dryrun) upload: (stdin) to s3://{bucket}/{key}");
        return Ok(());
    }

    let part_size = calculate_part_size(data.len());
    let options = build_upload_options(part_size, content_type, sse);
    let mut reader = data;
    transport
        .upload_multipart(bucket, key, &mut reader, data.len() as u64, &options)
        .await?;

    if !quiet {
        eprintln!("upload: (stdin) -> s3://{bucket}/{key}");
    }
    Ok(())
}

/// 単一ファイルをダウンロードする
#[expect(clippy::too_many_arguments)]
pub(crate) async fn download_file(
    client: &Client,
    transport: &Arc<crate::transport::Transport>,
    bucket: &str,
    key: &str,
    local_path: &str,
    sse: &UploadParams,
    quiet: bool,
    dryrun: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if dryrun {
        eprintln!("(dryrun) download: s3://{bucket}/{key} to {local_path}");
        return Ok(());
    }

    let request = sse
        .apply_to_get(client.get_object().bucket(bucket).key(key))
        .build_request(now())?;
    let mut response = transport.get_object_stream(request).await?;

    // ディレクトリなら key のファイル名部分を付与する
    let path = if std::path::Path::new(local_path).is_dir() {
        let filename = key.rsplit('/').next().unwrap_or(key);
        format!("{local_path}/{filename}")
    } else {
        local_path.to_string()
    };

    if let Some(parent) = std::path::Path::new(&path).parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let mut file = tokio::fs::File::create(&path).await?;
    tokio::io::copy(&mut response.body, &mut file).await?;
    if !quiet {
        eprintln!("download: s3://{bucket}/{key} -> {path}");
    }
    Ok(())
}

/// 再帰アップロードのパラメータ
pub(crate) struct RecursiveUploadParams<'a> {
    pub(crate) transport: &'a Arc<crate::transport::Transport>,
    pub(crate) local_dir: &'a str,
    pub(crate) bucket: &'a str,
    pub(crate) prefix: &'a str,
    pub(crate) content_type: Option<&'a str>,
    pub(crate) no_guess_mime_type: bool,
    pub(crate) follow_symlinks: bool,
    pub(crate) sse: &'a UploadParams,
    pub(crate) filters: &'a [FilterRule],
    pub(crate) quiet: bool,
    pub(crate) dryrun: bool,
}

/// 再帰的にアップロードする
pub(crate) async fn upload_recursive(
    params: &RecursiveUploadParams<'_>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut stack = vec![std::path::PathBuf::from(params.local_dir)];
    let base = std::path::Path::new(params.local_dir);

    while let Some(dir) = stack.pop() {
        let mut entries = tokio::fs::read_dir(&dir).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            // シンボリックリンクの処理
            if path.is_symlink() && !params.follow_symlinks {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path.strip_prefix(base).unwrap_or(&path);
                let relative_str = relative.to_string_lossy();
                // フィルタで除外されたファイルはスキップする
                if !should_include(&relative_str, params.filters) {
                    continue;
                }
                let key = if params.prefix.is_empty() {
                    relative_str.to_string()
                } else {
                    let prefix = params.prefix.trim_end_matches('/');
                    format!("{prefix}/{relative_str}")
                };
                let path_str = path.to_string_lossy();
                let ct =
                    resolve_content_type(params.content_type, &path_str, params.no_guess_mime_type);
                upload_file(
                    params.transport,
                    &path_str,
                    params.bucket,
                    &key,
                    ct,
                    params.sse,
                    params.quiet,
                    params.dryrun,
                )
                .await?;
            }
        }
    }
    Ok(())
}

/// 再帰的にダウンロードする
#[expect(clippy::too_many_arguments)]
pub(crate) async fn download_recursive(
    client: &Client,
    transport: &Arc<crate::transport::Transport>,
    bucket: &str,
    prefix: &str,
    local_dir: &str,
    sse: &UploadParams,
    filters: &[FilterRule],
    quiet: bool,
    dryrun: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut continuation_token: Option<String> = None;

    loop {
        let mut builder = client.list_objects_v2().bucket(bucket).prefix(prefix);
        if let Some(ref token) = continuation_token {
            builder = builder.continuation_token(token);
        }
        let request = builder.build_request(now())?;
        let output = send(
            transport,
            request,
            shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
        )
        .await?;

        if let Some(ref contents) = output.contents {
            for object in contents {
                if let Some(ref key) = object.key {
                    let relative = key.strip_prefix(prefix).unwrap_or(key);
                    let relative = relative.trim_start_matches('/');
                    // フィルタで除外されたファイルはスキップする
                    if !should_include(relative, filters) {
                        continue;
                    }
                    // ディレクトリトラバーサルを防止する
                    if !is_safe_relative_path(relative) {
                        eprintln!("skipping unsafe key: {key}");
                        continue;
                    }
                    let local_path = format!("{local_dir}/{relative}");
                    download_file(
                        client,
                        transport,
                        bucket,
                        key,
                        &local_path,
                        sse,
                        quiet,
                        dryrun,
                    )
                    .await?;
                }
            }
        }

        if output.is_truncated == Some(true) {
            continuation_token = output.next_continuation_token;
        } else {
            break;
        }
    }

    Ok(())
}

/// 再帰的に S3 → S3 コピーする
#[expect(clippy::too_many_arguments)]
pub(crate) async fn copy_recursive(
    client: &Client,
    transport: &Arc<crate::transport::Transport>,
    src_bucket: &str,
    src_prefix: &str,
    dst_bucket: &str,
    dst_prefix: &str,
    sse: &UploadParams,
    filters: &[FilterRule],
    quiet: bool,
    dryrun: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut continuation_token: Option<String> = None;

    loop {
        let mut builder = client
            .list_objects_v2()
            .bucket(src_bucket)
            .prefix(src_prefix);
        if let Some(ref token) = continuation_token {
            builder = builder.continuation_token(token);
        }
        let request = builder.build_request(now())?;
        let output = send(
            transport,
            request,
            shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
        )
        .await?;

        if let Some(ref contents) = output.contents {
            for object in contents {
                if let Some(ref src_key) = object.key {
                    let relative = src_key.strip_prefix(src_prefix).unwrap_or(src_key);
                    let relative = relative.trim_start_matches('/');
                    // フィルタで除外されたファイルはスキップする
                    if !should_include(relative, filters) {
                        continue;
                    }
                    let dst_key = if dst_prefix.is_empty() {
                        relative.to_string()
                    } else {
                        let dst_prefix = dst_prefix.trim_end_matches('/');
                        format!("{dst_prefix}/{relative}")
                    };
                    if dryrun {
                        eprintln!(
                            "(dryrun) copy: s3://{src_bucket}/{src_key} to s3://{dst_bucket}/{dst_key}"
                        );
                    } else {
                        let copy_source = format!("{src_bucket}/{src_key}");
                        let builder = client
                            .copy_object()
                            .bucket(dst_bucket)
                            .key(&dst_key)
                            .copy_source(&copy_source);
                        let request = sse.apply_to_copy(builder).build_request(now())?;
                        send(
                            transport,
                            request,
                            shiguredo_s3::api::CopyObjectFluentBuilder::parse_response,
                        )
                        .await?;
                        if !quiet {
                            eprintln!(
                                "copy: s3://{src_bucket}/{src_key} -> s3://{dst_bucket}/{dst_key}"
                            );
                        }
                    }
                }
            }
        }

        if output.is_truncated == Some(true) {
            continuation_token = output.next_continuation_token;
        } else {
            break;
        }
    }

    Ok(())
}

/// 相対パスが安全か検証する (ディレクトリトラバーサル防止)
///
/// `..` コンポーネントを含むパスを拒否する。
fn is_safe_relative_path(path: &str) -> bool {
    !std::path::Path::new(path)
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
}

/// 再帰的に削除する
pub(crate) async fn delete_recursive(
    client: &Client,
    transport: &Arc<crate::transport::Transport>,
    bucket: &str,
    prefix: &str,
    filters: &[FilterRule],
    quiet: bool,
    dryrun: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut continuation_token: Option<String> = None;

    loop {
        let mut builder = client.list_objects_v2().bucket(bucket).prefix(prefix);
        if let Some(ref token) = continuation_token {
            builder = builder.continuation_token(token);
        }
        let request = builder.build_request(now())?;
        let output = send(
            transport,
            request,
            shiguredo_s3::api::ListObjectsV2FluentBuilder::parse_response,
        )
        .await?;

        if let Some(ref contents) = output.contents {
            // 1000 件ずつ一括削除する
            let filtered: Vec<_> = contents
                .iter()
                .filter(|obj| {
                    obj.key.as_ref().is_some_and(|key| {
                        let relative = key.strip_prefix(prefix).unwrap_or(key);
                        let relative = relative.trim_start_matches('/');
                        should_include(relative, filters)
                    })
                })
                .collect();
            if dryrun {
                for object in &filtered {
                    if let Some(ref key) = object.key {
                        eprintln!("(dryrun) delete: s3://{bucket}/{key}");
                    }
                }
            } else {
                for chunk in filtered.chunks(1000) {
                    let mut object_ids: Vec<ObjectIdentifier> = Vec::with_capacity(chunk.len());
                    for object in chunk {
                        if let Some(ref key) = object.key {
                            object_ids.push(ObjectIdentifier {
                                key: key.clone(),
                                version_id: None,
                                e_tag: None,
                                last_modified_time: None,
                                size: None,
                            });
                            if !quiet {
                                eprintln!("delete: s3://{bucket}/{key}");
                            }
                        }
                    }
                    let delete = shiguredo_s3::Delete::builder()
                        .set_objects(object_ids)
                        .quiet(true)
                        .build();
                    let request = client
                        .delete_objects()
                        .bucket(bucket)
                        .delete(delete)
                        .build_request(now())?;
                    send(
                        transport,
                        request,
                        shiguredo_s3::api::DeleteObjectsFluentBuilder::parse_response,
                    )
                    .await?;
                }
            }
        }

        if output.is_truncated == Some(true) {
            continuation_token = output.next_continuation_token;
        } else {
            break;
        }
    }

    Ok(())
}
