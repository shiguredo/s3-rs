//! IMF-fixdate フォーマットのプロパティテスト
//!
//! 任意の有効な日時に対して、公開 API から生成される `if-modified-since`
//! ヘッダーが期待する IMF-fixdate と一致することを検証する。

use std::time::{Duration, UNIX_EPOCH};

use shiguredo_s3::{Client, Config, Credentials};

/// 曜日名 (IMF-fixdate 用)
const WEEKDAY_NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// 月名 (IMF-fixdate 用)
const MONTH_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// テスト用の Client を構築する
fn build_client() -> Client {
    let config = Config::builder()
        .region("us-east-1")
        .credentials_provider(Credentials::new(
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            None,
            None,
            "test",
        ))
        .build()
        .expect("テスト用の設定の構築に成功すること");
    Client::from_conf(config)
}

/// うるう年かどうかを返す
fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// 指定した年月の日数を返す
fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => unreachable!("月は 1 から 12 の範囲であること"),
    }
}

/// 1970-01-01 からの経過日数を素朴な暦計算で求める
///
/// ライブラリ内部の Howard Hinnant の算法とは独立した実装にして、
/// テスト側の期待値を別経路で計算する。
fn days_since_epoch(year: i32, month: u32, day: u32) -> u64 {
    let mut days = 0u64;
    for y in 1970..year {
        days += if is_leap_year(y) { 366 } else { 365 };
    }
    for m in 1..month {
        days += u64::from(days_in_month(year, m));
    }
    days + u64::from(day - 1)
}

/// 1970-01-01 からの経過秒数から IMF-fixdate を組み立てる
fn format_imf_fixdate_reference(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> String {
    // 1970-01-01 は木曜日 (Sun を 0 とした場合の 4)
    let days = days_since_epoch(year, month, day);
    let weekday = WEEKDAY_NAMES[((days + 4) % 7) as usize];
    format!(
        "{weekday}, {day:02} {} {year:04} {hour:02}:{minute:02}:{second:02} GMT",
        MONTH_NAMES[(month - 1) as usize]
    )
}

#[test]
fn if_modified_since_header_matches_reference_format() -> noprop::TestResult {
    let seed = noprop::seed_from_env_or_time("S3_PBT_SEED")?;
    let checked_count = std::cell::Cell::new(0usize);
    let mut runner = noprop::Runner::new(seed);
    let client = build_client();

    runner.run(256, |ctx| {
        // 境界値 (範囲の端・月の日数の端・うるう年の 2/29 相当) に 1/5 の確率を与える
        let year = noprop::sample_with_boundaries(
            ctx,
            &[1970i32, 9999i32],
            noprop::Ratio::one_nth(5),
            |ctx| noprop::sample_usize_in(ctx, 1970..=9999) as i32,
        );
        let month = noprop::sample_with_boundaries(
            ctx,
            &[1u32, 2u32, 12u32],
            noprop::Ratio::one_nth(5),
            |ctx| noprop::sample_usize_in(ctx, 1..=12) as u32,
        );
        let day = noprop::sample_with_boundaries(
            ctx,
            &[1u32, 28u32, 29u32, 30u32, 31u32],
            noprop::Ratio::one_nth(5),
            |ctx| noprop::sample_usize_in(ctx, 1..=31) as u32,
        );
        let hour =
            noprop::sample_with_boundaries(ctx, &[0u32, 23u32], noprop::Ratio::one_nth(5), |ctx| {
                noprop::sample_usize_in(ctx, 0..=23) as u32
            });
        let minute =
            noprop::sample_with_boundaries(ctx, &[0u32, 59u32], noprop::Ratio::one_nth(5), |ctx| {
                noprop::sample_usize_in(ctx, 0..=59) as u32
            });
        let second =
            noprop::sample_with_boundaries(ctx, &[0u32, 59u32], noprop::Ratio::one_nth(5), |ctx| {
                noprop::sample_usize_in(ctx, 0..=59) as u32
            });

        // 存在しない暦日 (例: 2/31) はライブラリ側の変換対象外なのでスキップする
        if day > days_in_month(year, month) {
            return Ok(());
        }

        let secs = days_since_epoch(year, month, day) * 86400
            + u64::from(hour) * 3600
            + u64::from(minute) * 60
            + u64::from(second);
        let target = UNIX_EPOCH + Duration::from_secs(secs);

        let request = client
            .get_object()
            .bucket("examplebucket")
            .key("test.txt")
            .if_modified_since(target)
            .build_request(UNIX_EPOCH + Duration::from_secs(1_700_000_000))
            .expect("リクエストの構築に成功すること");

        let actual = request
            .headers
            .iter()
            .find(|(name, _)| name == "if-modified-since")
            .map(|(_, value)| value.as_str())
            .expect("if-modified-since ヘッダーが含まれること");

        let expected = format_imf_fixdate_reference(year, month, day, hour, minute, second);
        assert_eq!(
            actual, expected,
            "IMF-fixdate が一致しない: {year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"
        );
        assert!(
            shiguredo_s3::validate_imf_fixdate(actual).is_ok(),
            "生成したヘッダーが IMF-fixdate として不正: {actual}"
        );

        checked_count.set(checked_count.get() + 1);
        Ok(())
    })?;

    assert!(
        checked_count.get() > 0,
        "検証が成功したケースがない\n{runner}"
    );
    Ok(())
}
