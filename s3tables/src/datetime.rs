//! 署名とレスポンスのタイムスタンプを扱うモジュール
//!
//! 署名は `YYYYMMDDTHHMMSSZ` を使う。レスポンスの timestamp は rest-json の
//! RFC 3339 文字列、または epoch 秒の数値である。
//! 形式はサービス側の変更で変わりうる。

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::Error;

struct CivilDateTime {
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
}

/// 署名に使う UTC 日時
pub(crate) struct UtcDateTime {
    civil: CivilDateTime,
}

impl UtcDateTime {
    /// `SystemTime` から UTC 日時を作る
    ///
    /// UNIX epoch より前のときは `Error::InvalidInput` を返す。
    pub(crate) fn from_system_time(now: SystemTime) -> Result<Self, Error> {
        let secs = now
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::InvalidInput("now is before UNIX epoch".to_string()))?
            .as_secs();
        Self::from_unix_timestamp(secs)
    }

    fn from_unix_timestamp(secs: u64) -> Result<Self, Error> {
        Ok(Self {
            civil: civil_from_unix_timestamp(secs)?,
        })
    }

    /// `YYYYMMDDTHHMMSSZ` を返す
    pub(crate) fn iso8601(&self) -> String {
        let c = &self.civil;
        format!(
            "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
            c.year, c.month, c.day, c.hour, c.minute, c.second
        )
    }

    /// `YYYYMMDD` を返す
    pub(crate) fn date_stamp(&self) -> String {
        let c = &self.civil;
        format!("{:04}{:02}{:02}", c.year, c.month, c.day)
    }
}

/// RFC 3339 の timestamp を `SystemTime` にする
///
/// `Z` と数値オフセット、小数秒を受け付ける。小数秒はナノ秒へ切り詰める。
pub(crate) fn parse_rfc3339(input: &str) -> Result<SystemTime, Error> {
    let bytes = input.as_bytes();
    if bytes.len() < 20 {
        return Err(Error::InvalidResponse(format!(
            "timestamp is too short: {input}"
        )));
    }
    let year = parse_u32(&input[0..4], "year")?;
    let month = parse_u32(&input[5..7], "month")?;
    let day = parse_u32(&input[8..10], "day")?;
    let hour = parse_u32(&input[11..13], "hour")?;
    let minute = parse_u32(&input[14..16], "minute")?;
    let second = parse_u32(&input[17..19], "second")?;
    expect_byte(bytes, 4, b'-', input)?;
    expect_byte(bytes, 7, b'-', input)?;
    if bytes[10] != b'T' && bytes[10] != b't' {
        return Err(Error::InvalidResponse(format!(
            "timestamp separator mismatch: {input}"
        )));
    }
    expect_byte(bytes, 13, b':', input)?;
    expect_byte(bytes, 16, b':', input)?;

    let mut index = 19;
    let mut nanos = 0u32;
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == start {
            return Err(Error::InvalidResponse(format!(
                "timestamp fraction is empty: {input}"
            )));
        }
        nanos = fraction_to_nanos(&input[start..index])?;
    }
    if index >= bytes.len() {
        return Err(Error::InvalidResponse(format!(
            "timestamp has no timezone: {input}"
        )));
    }

    let offset_secs = parse_offset(&input[index..])?;
    let local = unix_timestamp_from_civil(
        i32::try_from(year)
            .map_err(|_| Error::InvalidResponse(format!("year out of range: {year}")))?,
        month,
        day,
        hour,
        minute,
        second,
    )?;
    let utc = i64::try_from(local)
        .map_err(|_| Error::InvalidResponse(format!("timestamp overflow: {input}")))?
        - offset_secs;
    if utc < 0 {
        return Err(Error::InvalidResponse(format!(
            "timestamp is before UNIX epoch: {input}"
        )));
    }
    Ok(UNIX_EPOCH + Duration::new(utc as u64, nanos))
}

/// epoch 秒の数値文字列を `SystemTime` にする
///
/// 整数と、小数点以下をナノ秒へ切り詰めた小数を受け付ける。
pub(crate) fn parse_epoch_seconds(input: &str) -> Result<SystemTime, Error> {
    if input.is_empty()
        || input.starts_with('+')
        || input.starts_with('-')
        || input.contains(['e', 'E'])
    {
        return Err(Error::InvalidResponse(format!(
            "unsupported epoch timestamp: {input}"
        )));
    }
    let (seconds, fraction) = input.split_once('.').unwrap_or((input, ""));
    if seconds.is_empty() {
        return Err(Error::InvalidResponse(format!(
            "unsupported epoch timestamp: {input}"
        )));
    }
    let secs: u64 = seconds
        .parse()
        .map_err(|_| Error::InvalidResponse(format!("invalid epoch seconds: {input}")))?;
    let nanos = if fraction.is_empty() {
        0
    } else {
        fraction_to_nanos(fraction)?
    };
    Ok(UNIX_EPOCH + Duration::new(secs, nanos))
}

fn fraction_to_nanos(fraction: &str) -> Result<u32, Error> {
    if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Error::InvalidResponse(format!(
            "invalid timestamp fraction: {fraction}"
        )));
    }
    let mut nanos = 0u32;
    let mut factor = 100_000_000u32;
    for byte in fraction.bytes() {
        if factor == 0 {
            break;
        }
        nanos += u32::from(byte - b'0') * factor;
        factor /= 10;
    }
    Ok(nanos)
}

fn parse_offset(input: &str) -> Result<i64, Error> {
    if input == "Z" || input == "z" {
        return Ok(0);
    }
    let bytes = input.as_bytes();
    if bytes.len() != 6 || (bytes[0] != b'+' && bytes[0] != b'-') || bytes[3] != b':' {
        return Err(Error::InvalidResponse(format!(
            "invalid timestamp offset: {input}"
        )));
    }
    let hour = parse_u32(&input[1..3], "offset hour")?;
    let minute = parse_u32(&input[4..6], "offset minute")?;
    if hour > 23 || minute > 59 {
        return Err(Error::InvalidResponse(format!(
            "invalid timestamp offset: {input}"
        )));
    }
    let secs = i64::from(hour) * 3600 + i64::from(minute) * 60;
    if bytes[0] == b'+' {
        Ok(secs)
    } else {
        Ok(-secs)
    }
}

fn expect_byte(bytes: &[u8], index: usize, expected: u8, input: &str) -> Result<(), Error> {
    if bytes.get(index) == Some(&expected) {
        Ok(())
    } else {
        Err(Error::InvalidResponse(format!(
            "timestamp separator mismatch: {input}"
        )))
    }
}

fn parse_u32(input: &str, name: &str) -> Result<u32, Error> {
    input
        .parse()
        .map_err(|_| Error::InvalidResponse(format!("invalid timestamp {name}: {input}")))
}

fn civil_from_unix_timestamp(secs: u64) -> Result<CivilDateTime, Error> {
    let days = (secs / 86400) as i64;
    let time_of_day = (secs % 86400) as u32;
    let hour = time_of_day / 3600;
    let minute = (time_of_day % 3600) / 60;
    let second = time_of_day % 60;

    // Howard Hinnant の civil_from_days
    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    Ok(CivilDateTime {
        year: i32::try_from(year)
            .map_err(|_| Error::InvalidInput(format!("year out of range: {year}")))?,
        month,
        day,
        hour,
        minute,
        second,
    })
}

fn unix_timestamp_from_civil(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> Result<u64, Error> {
    if !(1970..=9999).contains(&year) {
        return Err(Error::InvalidResponse(format!(
            "timestamp year out of range: {year}"
        )));
    }
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err(Error::InvalidResponse(format!(
            "invalid timestamp: {year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
        )));
    }

    // Howard Hinnant の days_from_civil
    let y = if month <= 2 {
        year as i64 - 1
    } else {
        year as i64
    };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe as i64 - 719468;
    if days < 0 {
        return Err(Error::InvalidResponse(
            "timestamp is before UNIX epoch".to_string(),
        ));
    }
    let secs = (days as u64)
        .checked_mul(86400)
        .and_then(|value| value.checked_add(u64::from(hour) * 3600))
        .and_then(|value| value.checked_add(u64::from(minute) * 60))
        .and_then(|value| value.checked_add(u64::from(second)))
        .ok_or_else(|| Error::InvalidResponse("timestamp overflow".to_string()))?;

    let civil = civil_from_unix_timestamp(secs)?;
    if civil.year != year || civil.month != month || civil.day != day {
        return Err(Error::InvalidResponse(format!(
            "invalid calendar date: {year:04}-{month:02}-{day:02}"
        )));
    }
    Ok(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_signing_timestamp() {
        let datetime = UtcDateTime::from_unix_timestamp(1_369_353_600)
            .expect("2013-05-24 の変換に成功すること");
        assert_eq!(datetime.iso8601(), "20130524T000000Z");
        assert_eq!(datetime.date_stamp(), "20130524");
    }

    #[test]
    fn parses_rfc3339_with_fraction_and_offset() {
        let utc = parse_rfc3339("2013-05-24T09:00:00.5+09:00")
            .expect("オフセット付きの解析に成功すること");
        assert_eq!(
            utc.duration_since(UNIX_EPOCH)
                .expect("epoch 以降")
                .as_nanos(),
            1_369_353_600_500_000_000
        );
    }

    #[test]
    fn rejects_impossible_calendar_date() {
        assert!(parse_rfc3339("2024-02-31T00:00:00Z").is_err());
    }
}
