//! IMF-fixdate バリデーションの fuzz ターゲット
//!
//! 任意の文字列を `validate_imf_fixdate` に渡し、パニックしないことを検証する。
#![no_main]

use libfuzzer_sys::fuzz_target;
use shiguredo_s3::validate_imf_fixdate;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        // バリデーション関数がパニックしないことを検証する
        let _ = validate_imf_fixdate(s);
    }
});
