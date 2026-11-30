//! アップロード時の追加パラメータ
//!
//! SSE / ACL / メタデータ / ストレージクラスなどを高水準 API のオプションに変換する。

use shiguredo_tokio_s3::multipart::MultipartUploadOptions;

// -------------------------------------------------------
// アップロードパラメータ
// -------------------------------------------------------

/// アップロード時の追加パラメータ (SSE, ACL, メタデータ等)
#[derive(Clone, Default)]
pub(crate) struct UploadParams {
    pub(crate) sse: Option<String>,
    pub(crate) sse_kms_key_id: Option<String>,
    pub(crate) sse_c: Option<String>,
    pub(crate) sse_c_key: Option<String>,
    pub(crate) sse_c_copy_source: Option<String>,
    pub(crate) sse_c_copy_source_key: Option<String>,
    pub(crate) acl: Option<String>,
    pub(crate) cache_control: Option<String>,
    pub(crate) content_disposition: Option<String>,
    pub(crate) content_encoding: Option<String>,
    pub(crate) content_language: Option<String>,
    pub(crate) expires: Option<String>,
    pub(crate) metadata_directive: Option<String>,
    pub(crate) metadata: Vec<(String, String)>,
    pub(crate) storage_class: Option<String>,
    pub(crate) checksum_algorithm: Option<String>,
}

impl UploadParams {
    /// 高水準マルチパート API のオプションへ変換する
    pub(crate) fn apply_to_upload_options(
        &self,
        mut options: MultipartUploadOptions,
    ) -> MultipartUploadOptions {
        if let Some(ref v) = self.acl {
            options = options.acl(shiguredo_s3::ObjectCannedAcl::from(v.as_str()));
        }
        if let Some(ref v) = self.cache_control {
            options = options.cache_control(v);
        }
        if let Some(ref v) = self.content_disposition {
            options = options.content_disposition(v);
        }
        if let Some(ref v) = self.content_encoding {
            options = options.content_encoding(v);
        }
        if let Some(ref v) = self.content_language {
            options = options.content_language(v);
        }
        if let Some(ref v) = self.expires {
            options = options.expires(v);
        }
        for (k, v) in &self.metadata {
            options = options.metadata(k, v);
        }
        if let Some(ref v) = self.storage_class {
            options = options.storage_class(shiguredo_s3::StorageClass::from(v.as_str()));
        }
        if let Some(ref v) = self.sse {
            options = options
                .server_side_encryption(shiguredo_s3::ServerSideEncryption::from(v.as_str()));
        }
        if let Some(ref v) = self.sse_kms_key_id {
            options = options.ssekms_key_id(v);
        }
        if let Some(ref v) = self.sse_c {
            options = options.sse_customer_algorithm(v);
        }
        if let Some(ref key) = self.sse_c_key {
            options = options.sse_customer_key(key);
        }
        if let Some(ref v) = self.checksum_algorithm {
            options = options.checksum_algorithm(shiguredo_s3::ChecksumAlgorithm::from(v.as_str()));
        }
        options
    }

    /// GetObject ビルダーに SSE-C パラメータを適用する
    pub(crate) fn apply_to_get<'a>(
        &self,
        mut builder: shiguredo_s3::api::GetObjectFluentBuilder<'a>,
    ) -> shiguredo_s3::api::GetObjectFluentBuilder<'a> {
        if let Some(ref v) = self.sse_c {
            builder = builder.sse_customer_algorithm(v);
        }
        if let Some(ref key) = self.sse_c_key {
            builder = builder.sse_customer_key(key);
        }
        builder
    }

    /// CopyObject ビルダーにパラメータを適用する
    pub(crate) fn apply_to_copy<'a>(
        &self,
        mut builder: shiguredo_s3::api::CopyObjectFluentBuilder<'a>,
    ) -> shiguredo_s3::api::CopyObjectFluentBuilder<'a> {
        if let Some(ref v) = self.acl {
            builder = builder.acl(shiguredo_s3::ObjectCannedAcl::from(v.as_str()));
        }
        if let Some(ref v) = self.storage_class {
            builder = builder.storage_class(shiguredo_s3::StorageClass::from(v.as_str()));
        }
        if let Some(ref v) = self.metadata_directive {
            builder = builder.metadata_directive(shiguredo_s3::MetadataDirective::from(v.as_str()));
        }
        if let Some(ref v) = self.cache_control {
            builder = builder.cache_control(v);
        }
        if let Some(ref v) = self.content_disposition {
            builder = builder.content_disposition(v);
        }
        if let Some(ref v) = self.content_encoding {
            builder = builder.content_encoding(v);
        }
        if let Some(ref v) = self.content_language {
            builder = builder.content_language(v);
        }
        if let Some(ref v) = self.expires {
            builder = builder.expires(v);
        }
        for (k, v) in &self.metadata {
            builder = builder.metadata(k, v);
        }
        // コピー先の SSE
        if let Some(ref v) = self.sse {
            builder = builder
                .server_side_encryption(shiguredo_s3::ServerSideEncryption::from(v.as_str()));
        }
        if let Some(ref v) = self.sse_kms_key_id {
            builder = builder.ssekms_key_id(v);
        }
        if let Some(ref v) = self.sse_c {
            builder = builder.sse_customer_algorithm(v);
        }
        if let Some(ref key) = self.sse_c_key {
            builder = builder.sse_customer_key(key);
        }
        // コピー元の SSE-C
        if let Some(ref v) = self.sse_c_copy_source {
            builder = builder.copy_source_sse_customer_algorithm(v);
        }
        if let Some(ref key) = self.sse_c_copy_source_key {
            builder = builder.copy_source_sse_customer_key(key);
        }
        builder
    }
}
