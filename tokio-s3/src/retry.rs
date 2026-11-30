//! 再試行の方針

use std::time::Duration;

use crate::error::Error;

/// デフォルトの最大試行回数
pub(crate) const DEFAULT_MAX_ATTEMPTS: usize = 3;
/// デフォルトの初回バックオフ
pub(crate) const DEFAULT_INITIAL_BACKOFF: Duration = Duration::from_millis(100);
/// デフォルトの最大バックオフ
pub(crate) const DEFAULT_MAX_BACKOFF: Duration = Duration::from_secs(5);

/// ステータスコードが再試行対象かを返す
pub(crate) fn is_retryable_status(status_code: u16) -> bool {
    matches!(status_code, 429 | 500 | 502 | 503 | 504)
}

/// エラーが再試行対象かを返す
pub(crate) fn is_retryable_error(error: &Error) -> bool {
    matches!(
        error,
        Error::Io(_) | Error::Timeout(_) | Error::UnexpectedEof
    )
}

/// 試行回数に応じたバックオフ時間を返す
///
/// 初回を `initial_backoff` とし、試行ごとに 2 倍にして
/// `max_backoff` で頭打ちにする。
pub(crate) fn backoff(initial: Duration, max: Duration, attempt: usize) -> Duration {
    let factor = 1u32.checked_shl(attempt as u32).unwrap_or(u32::MAX);
    initial.saturating_mul(factor).min(max)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 再試行対象のステータスコードを判定できること
    #[test]
    fn test_is_retryable_status() {
        assert!(is_retryable_status(429));
        assert!(is_retryable_status(500));
        assert!(is_retryable_status(503));
        assert!(!is_retryable_status(400));
        assert!(!is_retryable_status(404));
        assert!(!is_retryable_status(200));
    }

    /// バックオフが指数関数的に増えて上限で止まること
    #[test]
    fn test_backoff() {
        let initial = Duration::from_millis(100);
        let max = Duration::from_millis(500);
        assert_eq!(backoff(initial, max, 0), Duration::from_millis(100));
        assert_eq!(backoff(initial, max, 1), Duration::from_millis(200));
        assert_eq!(backoff(initial, max, 2), Duration::from_millis(400));
        assert_eq!(backoff(initial, max, 3), Duration::from_millis(500));
        assert_eq!(backoff(initial, max, 64), Duration::from_millis(500));
    }
}
