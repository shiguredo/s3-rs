//! クライアント設定

use std::time::Duration;

use shiguredo_s3::Config as S3Config;

use crate::error::Error;
use crate::retry::{DEFAULT_INITIAL_BACKOFF, DEFAULT_MAX_ATTEMPTS, DEFAULT_MAX_BACKOFF};

/// 接続タイムアウトのデフォルト値 (秒)
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// リクエストタイムアウトのデフォルト値 (秒)
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
/// idle 接続の保持時間
const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// TLS の設定
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TlsConfig {
    /// 証明書の検証を無視する (テスト環境向け)
    pub(crate) ignore_cert_check: bool,
    /// カスタム CA の PEM 証明書
    pub(crate) root_certificates_pem: Option<Vec<u8>>,
}

impl TlsConfig {
    /// デフォルト設定を作る
    pub fn new() -> Self {
        Self::default()
    }

    /// 証明書の検証を無視するかを設定する
    pub fn ignore_cert_check(mut self, ignore_cert_check: bool) -> Self {
        self.ignore_cert_check = ignore_cert_check;
        self
    }

    /// 証明書の検証を無視するかを返す
    pub fn is_ignore_cert_check(&self) -> bool {
        self.ignore_cert_check
    }

    /// カスタム CA の PEM 証明書を設定する
    ///
    /// 指定した場合は OS の証明書ストアではなく、この証明書をルートとして
    /// サーバー証明書を検証する。`ignore_cert_check` が true の場合は無視される。
    pub fn root_certificates_pem(mut self, pem: impl Into<Vec<u8>>) -> Self {
        self.root_certificates_pem = Some(pem.into());
        self
    }

    /// カスタム CA の PEM 証明書を設定する
    pub fn set_root_certificates_pem(mut self, pem: Option<Vec<u8>>) -> Self {
        self.root_certificates_pem = pem;
        self
    }

    /// カスタム CA の PEM 証明書を返す
    pub fn root_certificates_pem_ref(&self) -> Option<&[u8]> {
        self.root_certificates_pem.as_deref()
    }
}

/// S3 クライアントの設定
///
/// Sans I/O コアの設定に、TLS とタイムアウトの設定を加えたもの。
#[derive(Debug, Clone)]
pub struct Config {
    pub(crate) s3: S3Config,
    pub(crate) tls: TlsConfig,
    pub(crate) connect_timeout: Duration,
    pub(crate) request_timeout: Duration,
    pub(crate) idle_timeout: Duration,
    pub(crate) max_attempts: usize,
    pub(crate) initial_backoff: Duration,
    pub(crate) max_backoff: Duration,
}

impl Config {
    /// `ConfigBuilder` を返す
    pub fn builder() -> ConfigBuilder {
        ConfigBuilder::default()
    }

    /// Sans I/O コアの設定を返す
    pub fn s3(&self) -> &S3Config {
        &self.s3
    }

    /// TLS の設定を返す
    pub fn tls(&self) -> &TlsConfig {
        &self.tls
    }

    /// 接続タイムアウトを返す
    pub fn connect_timeout(&self) -> Duration {
        self.connect_timeout
    }

    /// リクエストタイムアウトを返す
    pub fn request_timeout(&self) -> Duration {
        self.request_timeout
    }

    /// idle 接続の保持時間を返す
    pub fn idle_timeout(&self) -> Duration {
        self.idle_timeout
    }

    /// 最大試行回数を返す
    pub fn max_attempts(&self) -> usize {
        self.max_attempts
    }

    /// 初回バックオフを返す
    pub fn initial_backoff(&self) -> Duration {
        self.initial_backoff
    }

    /// 最大バックオフを返す
    pub fn max_backoff(&self) -> Duration {
        self.max_backoff
    }
}

/// `Config` のビルダー
#[derive(Debug, Clone)]
pub struct ConfigBuilder {
    s3: Option<S3Config>,
    tls: TlsConfig,
    connect_timeout: Duration,
    request_timeout: Duration,
    idle_timeout: Duration,
    max_attempts: usize,
    initial_backoff: Duration,
    max_backoff: Duration,
}

impl Default for ConfigBuilder {
    fn default() -> Self {
        Self {
            s3: None,
            tls: TlsConfig::default(),
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            max_attempts: DEFAULT_MAX_ATTEMPTS,
            initial_backoff: DEFAULT_INITIAL_BACKOFF,
            max_backoff: DEFAULT_MAX_BACKOFF,
        }
    }
}

impl ConfigBuilder {
    /// Sans I/O コアの設定を設定する (必須)
    pub fn s3(mut self, s3: S3Config) -> Self {
        self.s3 = Some(s3);
        self
    }

    /// Sans I/O コアの設定を `Option` で設定する (`set_*` バリアント)
    pub fn set_s3(mut self, s3: Option<S3Config>) -> Self {
        self.s3 = s3;
        self
    }

    /// TLS の設定を設定する
    pub fn tls(mut self, tls: TlsConfig) -> Self {
        self.tls = tls;
        self
    }

    /// 証明書の検証を無視するかを設定する
    pub fn ignore_cert_check(mut self, ignore_cert_check: bool) -> Self {
        self.tls.ignore_cert_check = ignore_cert_check;
        self
    }

    /// 接続タイムアウトを設定する
    pub fn connect_timeout(mut self, connect_timeout: Duration) -> Self {
        self.connect_timeout = connect_timeout;
        self
    }

    /// リクエストタイムアウトを設定する
    pub fn request_timeout(mut self, request_timeout: Duration) -> Self {
        self.request_timeout = request_timeout;
        self
    }

    /// idle 接続の保持時間を設定する
    pub fn idle_timeout(mut self, idle_timeout: Duration) -> Self {
        self.idle_timeout = idle_timeout;
        self
    }

    /// 最大試行回数を設定する (1 以上)
    pub fn max_attempts(mut self, max_attempts: usize) -> Self {
        self.max_attempts = max_attempts;
        self
    }

    /// 初回バックオフを設定する
    pub fn initial_backoff(mut self, initial_backoff: Duration) -> Self {
        self.initial_backoff = initial_backoff;
        self
    }

    /// 最大バックオフを設定する
    pub fn max_backoff(mut self, max_backoff: Duration) -> Self {
        self.max_backoff = max_backoff;
        self
    }

    /// `Config` を構築する
    pub fn build(self) -> Result<Config, Error> {
        let s3 = self
            .s3
            .ok_or_else(|| Error::Config("s3 config is required".to_string()))?;
        if self.connect_timeout.is_zero() {
            return Err(Error::Config(
                "connect_timeout must be greater than zero".to_string(),
            ));
        }
        if self.request_timeout.is_zero() {
            return Err(Error::Config(
                "request_timeout must be greater than zero".to_string(),
            ));
        }
        if self.idle_timeout.is_zero() {
            return Err(Error::Config(
                "idle_timeout must be greater than zero".to_string(),
            ));
        }
        if self.max_attempts == 0 {
            return Err(Error::Config(
                "max_attempts must be greater than zero".to_string(),
            ));
        }
        if self.initial_backoff.is_zero() {
            return Err(Error::Config(
                "initial_backoff must be greater than zero".to_string(),
            ));
        }
        if self.max_backoff < self.initial_backoff {
            return Err(Error::Config(
                "max_backoff must be greater than or equal to initial_backoff".to_string(),
            ));
        }
        Ok(Config {
            s3,
            tls: self.tls,
            connect_timeout: self.connect_timeout,
            request_timeout: self.request_timeout,
            idle_timeout: self.idle_timeout,
            max_attempts: self.max_attempts,
            initial_backoff: self.initial_backoff,
            max_backoff: self.max_backoff,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shiguredo_s3::Credentials;

    /// テスト用のコア設定を作る
    fn test_s3_config() -> S3Config {
        S3Config::builder()
            .region("us-east-1")
            .credentials_provider(Credentials::new("access", "secret", None, None, "test"))
            .build()
            .expect("コア設定の構築に成功すること")
    }

    /// コア設定がない場合はエラーになること
    #[test]
    fn test_requires_s3_config() {
        assert!(Config::builder().build().is_err());
    }

    /// タイムアウトのデフォルト値が設定されること
    #[test]
    fn test_default_timeouts() {
        let config = Config::builder()
            .s3(test_s3_config())
            .build()
            .expect("設定の構築に成功すること");
        assert_eq!(config.connect_timeout(), DEFAULT_CONNECT_TIMEOUT);
        assert_eq!(config.request_timeout(), DEFAULT_REQUEST_TIMEOUT);
        assert_eq!(config.idle_timeout(), DEFAULT_IDLE_TIMEOUT);
        assert_eq!(config.max_attempts(), DEFAULT_MAX_ATTEMPTS);
        assert_eq!(config.initial_backoff(), DEFAULT_INITIAL_BACKOFF);
        assert_eq!(config.max_backoff(), DEFAULT_MAX_BACKOFF);
    }

    /// 0 秒のタイムアウトは拒否すること
    #[test]
    fn test_rejects_zero_timeout() {
        let result = Config::builder()
            .s3(test_s3_config())
            .connect_timeout(Duration::ZERO)
            .build();
        assert!(result.is_err());
    }

    /// 試行回数 0 は拒否すること
    #[test]
    fn test_rejects_zero_attempts() {
        let result = Config::builder()
            .s3(test_s3_config())
            .max_attempts(0)
            .build();
        assert!(result.is_err());
    }

    /// 最大バックオフが初回バックオフより小さい場合は拒否すること
    #[test]
    fn test_rejects_invalid_backoff() {
        let result = Config::builder()
            .s3(test_s3_config())
            .initial_backoff(Duration::from_secs(2))
            .max_backoff(Duration::from_secs(1))
            .build();
        assert!(result.is_err());
    }

    /// TLS の証明書検証無視を設定できること
    #[test]
    fn test_ignore_cert_check() {
        let config = Config::builder()
            .s3(test_s3_config())
            .ignore_cert_check(true)
            .build()
            .expect("設定の構築に成功すること");
        assert!(config.tls().is_ignore_cert_check());
    }
}
