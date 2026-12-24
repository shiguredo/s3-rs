//! レスポンス JSON の読み取りと、エラーボディの解釈を行うモジュール
//!
//! フィールド名は s3-md の `api/API_s3Buckets_*.md` に合わせる。
//! サービスがフィールドを増やすことがあるため、未知のメンバーは無視する。

use std::collections::HashMap;
use std::time::SystemTime;

use nojson::{JsonValueKind, RawJson, RawJsonValue};

use crate::datetime::{parse_epoch_seconds, parse_rfc3339};
use crate::error::Error;
use crate::request::{S3TablesResponse, header_value};

/// 成功レスポンスの JSON オブジェクトを返す
///
/// 2xx でないときはサービスのエラーを返す。ボディが JSON オブジェクトでないときもエラーにする。
pub(crate) fn success_object(response: &S3TablesResponse) -> Result<RawJson<'_>, Error> {
    if !response.is_success() {
        return Err(parse_error_response(response));
    }
    parse_object(&response.body)
}

/// ボディを持たない成功レスポンスを確認する
pub(crate) fn success_empty(response: &S3TablesResponse) -> Result<(), Error> {
    if response.is_success() {
        Ok(())
    } else {
        Err(parse_error_response(response))
    }
}

/// 2xx 以外のレスポンスを `Error::Service` にする
///
/// rest-json は `x-amzn-errortype` と JSON の `message` でエラーを表す。
/// ヘッダーが無いときは JSON の `__type` を使う。
/// この形式はサービス側の変更で変わりうる。
pub(crate) fn parse_error_response(response: &S3TablesResponse) -> Error {
    let parsed = std::str::from_utf8(&response.body)
        .ok()
        .and_then(|text| RawJson::parse(text).ok());
    let code = response
        .header("x-amzn-errortype")
        .or_else(|| response.header("x-amzn-error-type"))
        .map(normalize_error_code)
        .or_else(|| {
            parsed
                .as_ref()
                .and_then(|json| string_member(json.value(), "__type").ok().flatten())
                .map(|value| normalize_error_code(&value))
        })
        .unwrap_or_else(|| "UnknownError".to_string());
    let message = parsed
        .as_ref()
        .and_then(|json| {
            string_member(json.value(), "message")
                .ok()
                .flatten()
                .or_else(|| string_member(json.value(), "Message").ok().flatten())
        })
        .or_else(|| header_value(&response.headers, "x-amzn-errormessage").map(str::to_string))
        .unwrap_or_else(|| "request failed".to_string());
    Error::Service {
        status_code: response.status_code,
        code,
        message,
    }
}

fn parse_object(body: &[u8]) -> Result<RawJson<'_>, Error> {
    if body.is_empty() {
        return Err(Error::InvalidResponse("response body is empty".to_string()));
    }
    let text = std::str::from_utf8(body)
        .map_err(|_| Error::InvalidResponse("response body is not UTF-8".to_string()))?;
    let json = RawJson::parse(text)
        .map_err(|error| Error::InvalidResponse(format!("invalid JSON: {error}")))?;
    if !json.value().kind().is_object() {
        return Err(Error::InvalidResponse(
            "response JSON must be an object".to_string(),
        ));
    }
    Ok(json)
}

/// 文字列メンバーを返す。無い、または JSON null のときは `None`
pub(crate) fn opt_string(value: RawJsonValue<'_, '_>, name: &str) -> Result<Option<String>, Error> {
    string_member(value, name)
}

/// 文字列配列を返す。無い、または JSON null のときは `None`
pub(crate) fn opt_string_array(
    value: RawJsonValue<'_, '_>,
    name: &str,
) -> Result<Option<Vec<String>>, Error> {
    let Some(member) = present_member(value, name)? else {
        return Ok(None);
    };
    let mut items = Vec::new();
    for element in member
        .to_array()
        .map_err(|error| member_error(name, error))?
    {
        let text = element
            .to_unquoted_string_str()
            .map_err(|error| member_error(name, error))?;
        items.push(text.into_owned());
    }
    Ok(Some(items))
}

/// 文字列から文字列への map メンバーを返す。無い、または JSON null のときは `None`
///
/// タグのようにキーも値も文字列のオブジェクトを読む。
pub(crate) fn opt_string_map(
    value: RawJsonValue<'_, '_>,
    name: &str,
) -> Result<Option<HashMap<String, String>>, Error> {
    let Some(member) = present_member(value, name)? else {
        return Ok(None);
    };
    let mut map = HashMap::new();
    for (key, element) in member
        .to_object()
        .map_err(|error| member_error(name, error))?
    {
        let key = key
            .to_unquoted_string_str()
            .map_err(|error| member_error(name, error))?
            .into_owned();
        let text = element
            .to_unquoted_string_str()
            .map_err(|error| member_error(name, error))?
            .into_owned();
        map.insert(key, text);
    }
    Ok(Some(map))
}

/// オブジェクトのメンバーを名前と値の組で返す
///
/// union のメンバー名を調べるときのように、メンバーを 1 個ずつ見たい場合に使う。
pub(crate) fn object_members<'text, 'raw>(
    value: RawJsonValue<'text, 'raw>,
) -> Result<Vec<(String, RawJsonValue<'text, 'raw>)>, Error> {
    let mut members = Vec::new();
    for (key, member) in value
        .to_object()
        .map_err(|error| Error::InvalidResponse(format!("invalid JSON object: {error}")))?
    {
        let key = key
            .to_unquoted_string_str()
            .map_err(|error| Error::InvalidResponse(format!("invalid JSON object key: {error}")))?
            .into_owned();
        members.push((key, member));
    }
    Ok(members)
}

/// 列挙値をキーにする map メンバーを返す
///
/// キーは文字列から列挙値へ変換し、値は `parse_value` でパースする。
/// メンバーが無い、または JSON null のときはエラーにする。
pub(crate) fn req_map<'text, 'raw, K, V>(
    value: RawJsonValue<'text, 'raw>,
    name: &str,
    parse_key: impl Fn(&str) -> K,
    mut parse_value: impl FnMut(RawJsonValue<'text, 'raw>) -> Result<V, Error>,
) -> Result<HashMap<K, V>, Error>
where
    K: Eq + std::hash::Hash,
{
    let Some(member) = present_member(value, name)? else {
        return Err(missing_member(name));
    };
    let mut map = HashMap::new();
    for (key, element) in member
        .to_object()
        .map_err(|error| member_error(name, error))?
    {
        let key = key
            .to_unquoted_string_str()
            .map_err(|error| member_error(name, error))?;
        map.insert(parse_key(&key), parse_value(element)?);
    }
    Ok(map)
}

/// 整数メンバーを返す。無い、または JSON null のときは `None`
pub(crate) fn opt_i32(value: RawJsonValue<'_, '_>, name: &str) -> Result<Option<i32>, Error> {
    let Some(member) = present_member(value, name)? else {
        return Ok(None);
    };
    let text = member
        .as_integer_str()
        .map_err(|error| member_error(name, error))?;
    text.parse::<i32>()
        .map(Some)
        .map_err(|error| Error::InvalidResponse(format!("invalid integer {name}: {error}")))
}

/// 64 ビット整数メンバーを返す。無い、または JSON null のときは `None`
pub(crate) fn opt_i64(value: RawJsonValue<'_, '_>, name: &str) -> Result<Option<i64>, Error> {
    let Some(member) = present_member(value, name)? else {
        return Ok(None);
    };
    let text = member
        .as_integer_str()
        .map_err(|error| member_error(name, error))?;
    text.parse::<i64>()
        .map(Some)
        .map_err(|error| Error::InvalidResponse(format!("invalid integer {name}: {error}")))
}

/// timestamp メンバーを返す
///
/// 文字列は RFC 3339、数値は epoch 秒として読む。
pub(crate) fn opt_timestamp(
    value: RawJsonValue<'_, '_>,
    name: &str,
) -> Result<Option<SystemTime>, Error> {
    let Some(member) = present_member(value, name)? else {
        return Ok(None);
    };
    let timestamp = match member.kind() {
        JsonValueKind::String => {
            let text = member
                .to_unquoted_string_str()
                .map_err(|error| member_error(name, error))?;
            parse_rfc3339(&text).map_err(|error| {
                Error::InvalidResponse(format!("invalid timestamp {name}: {error}"))
            })?
        }
        JsonValueKind::Integer | JsonValueKind::Float => {
            let text = member
                .as_number_str()
                .map_err(|error| member_error(name, error))?;
            parse_epoch_seconds(text).map_err(|error| {
                Error::InvalidResponse(format!("invalid timestamp {name}: {error}"))
            })?
        }
        _ => {
            return Err(Error::InvalidResponse(format!(
                "timestamp {name} must be a string or number"
            )));
        }
    };
    Ok(Some(timestamp))
}

/// 配列メンバーをパースする。無い、または JSON null のときは `None`
pub(crate) fn opt_array<T>(
    value: RawJsonValue<'_, '_>,
    name: &str,
    mut parse: impl FnMut(RawJsonValue<'_, '_>) -> Result<T, Error>,
) -> Result<Option<Vec<T>>, Error> {
    let Some(member) = opt_value(value, name)? else {
        return Ok(None);
    };
    let mut items = Vec::new();
    for element in member
        .to_array()
        .map_err(|error| member_error(name, error))?
    {
        items.push(parse(element)?);
    }
    Ok(Some(items))
}

/// オブジェクトのメンバーを返す。無い、または JSON null のときは `None`
pub(crate) fn opt_value<'text, 'raw>(
    value: RawJsonValue<'text, 'raw>,
    name: &str,
) -> Result<Option<RawJsonValue<'text, 'raw>>, Error> {
    present_member(value, name)
}

/// 必須の文字列を返す。無い、または JSON null のときはエラー
pub(crate) fn req_string(value: RawJsonValue<'_, '_>, name: &str) -> Result<String, Error> {
    opt_string(value, name)?.ok_or_else(|| missing_member(name))
}

/// 必須の文字列配列を返す。無い、または JSON null のときはエラー
pub(crate) fn req_string_array(
    value: RawJsonValue<'_, '_>,
    name: &str,
) -> Result<Vec<String>, Error> {
    opt_string_array(value, name)?.ok_or_else(|| missing_member(name))
}

/// 必須の timestamp を返す。無い、または JSON null のときはエラー
pub(crate) fn req_timestamp(value: RawJsonValue<'_, '_>, name: &str) -> Result<SystemTime, Error> {
    opt_timestamp(value, name)?.ok_or_else(|| missing_member(name))
}

/// 必須の列挙値を返す。無い、または JSON null のときはエラー
pub(crate) fn req_enum<T>(
    value: RawJsonValue<'_, '_>,
    name: &str,
    parse: fn(&str) -> T,
) -> Result<T, Error> {
    opt_enum(value, name, parse)?.ok_or_else(|| missing_member(name))
}

/// 必須の配列をパースする。無い、または JSON null のときはエラー
pub(crate) fn req_array<T>(
    value: RawJsonValue<'_, '_>,
    name: &str,
    parse: impl FnMut(RawJsonValue<'_, '_>) -> Result<T, Error>,
) -> Result<Vec<T>, Error> {
    opt_array(value, name, parse)?.ok_or_else(|| missing_member(name))
}

fn missing_member(name: &str) -> Error {
    Error::InvalidResponse(format!("{name} is required"))
}

/// 列挙値の文字列をパースする。無い、または JSON null のときは `None`
pub(crate) fn opt_enum<T>(
    value: RawJsonValue<'_, '_>,
    name: &str,
    parse: fn(&str) -> T,
) -> Result<Option<T>, Error> {
    Ok(opt_string(value, name)?.map(|text| parse(&text)))
}

fn string_member(value: RawJsonValue<'_, '_>, name: &str) -> Result<Option<String>, Error> {
    let Some(member) = present_member(value, name)? else {
        return Ok(None);
    };
    let text = member
        .to_unquoted_string_str()
        .map_err(|error| member_error(name, error))?;
    Ok(Some(text.into_owned()))
}

fn present_member<'text, 'raw>(
    value: RawJsonValue<'text, 'raw>,
    name: &str,
) -> Result<Option<RawJsonValue<'text, 'raw>>, Error> {
    let member = value
        .to_member(name)
        .map_err(|error| member_error(name, error))?
        .optional();
    match member {
        Some(member) if member.kind().is_null() => Ok(None),
        other => Ok(other),
    }
}

fn member_error(name: &str, error: nojson::JsonParseError) -> Error {
    Error::InvalidResponse(format!("invalid JSON member {name}: {error}"))
}

/// `x-amzn-errortype` の値から例外名だけを取り出す
///
/// `shape#BadRequestException` や `BadRequestException:http://...` のどちらも
/// `BadRequestException` にする。形式は rest-json の実装に依存し、変わりうる。
fn normalize_error_code(raw: &str) -> String {
    let after_hash = raw.rsplit('#').next().unwrap_or(raw);
    after_hash
        .split(':')
        .next()
        .unwrap_or(after_hash)
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_smithy_error_code() {
        assert_eq!(
            normalize_error_code("com.amazonaws.s3tables#BadRequestException"),
            "BadRequestException"
        );
        assert_eq!(
            normalize_error_code("BadRequestException:http://internal.amazon.com/"),
            "BadRequestException"
        );
    }
}
