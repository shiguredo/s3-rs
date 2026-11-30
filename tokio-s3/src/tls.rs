//! rustls のクライアント設定を構築するモジュール

use std::io::BufReader;
use std::sync::Arc;

use rustls::RootCertStore;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};

use crate::config::TlsConfig;
use crate::error::Error;

/// rustls のクライアント設定を構築する
///
/// `ignore_cert_check` が true の場合は証明書の検証を無視する。
/// この設定はテスト環境でのみ使うこと。
pub(crate) fn build_client_config(tls: &TlsConfig) -> Result<rustls::ClientConfig, Error> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let builder = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|error| Error::Config(format!("failed to set TLS protocol versions: {error}")))?;

    if tls.ignore_cert_check {
        Ok(builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoVerifier))
            .with_no_client_auth())
    } else if let Some(pem) = tls.root_certificates_pem_ref() {
        let mut roots = RootCertStore::empty();
        let mut reader = BufReader::new(pem);
        for certificate in rustls_pemfile::certs(&mut reader) {
            let certificate = certificate.map_err(|error| {
                Error::Config(format!("failed to parse root certificate: {error}"))
            })?;
            roots.add(certificate).map_err(|error| {
                Error::Config(format!("failed to add root certificate: {error}"))
            })?;
        }
        if roots.is_empty() {
            return Err(Error::Config(
                "no root certificates found in PEM data".to_string(),
            ));
        }
        let verifier =
            rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider)
                .build()
                .map_err(|error| {
                    Error::Config(format!("failed to build certificate verifier: {error}"))
                })?;
        Ok(builder
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth())
    } else {
        let verifier =
            rustls_platform_verifier::Verifier::new(Arc::clone(&provider)).map_err(|error| {
                Error::Config(format!("failed to create platform verifier: {error}"))
            })?;
        Ok(builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth())
    }
}

/// 証明書検証を無視する検証器 (テスト環境向け)
#[derive(Debug)]
struct NoVerifier;

impl ServerCertVerifier for NoVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::aws_lc_rs::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 不正な PEM をカスタム CA として拒否すること
    #[test]
    fn test_invalid_root_certificate_pem() {
        let tls = TlsConfig::new().root_certificates_pem(b"not a certificate".to_vec());
        assert!(build_client_config(&tls).is_err());
    }

    /// 証明書を含まない PEM を拒否すること
    #[test]
    fn test_empty_root_certificate_pem() {
        let tls = TlsConfig::new().root_certificates_pem(Vec::new());
        assert!(build_client_config(&tls).is_err());
    }
}
