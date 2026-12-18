//! エンドポイントの解決を行うモジュール
//!
//! デフォルトは `https://s3tables.{region}.amazonaws.com` である。
//! `endpoint` にパスを含めると、そのパスを操作パスの前に付ける。
//! kikyo-local は `http://127.0.0.1:9000/s3tables` のようにマウントする。

use crate::credential::Credentials;
use crate::error::Error;

/// 署名と接続に使う設定
pub(crate) struct ClientConfig<'a> {
    pub(crate) region: &'a str,
    pub(crate) credentials: &'a Credentials,
    pub(crate) endpoint: Option<&'a str>,
}

/// 解決済みの接続先
pub(crate) struct ResolvedEndpoint {
    pub(crate) https: bool,
    /// `Host` ヘッダーの値。非標準ポートは含める
    pub(crate) host_header: String,
    /// TCP の接続先。IPv6 は括弧付き
    pub(crate) connect_host: String,
    pub(crate) port: u16,
    /// エンドポイント URL のパスを、デコードしたセグメントにしたもの
    pub(crate) base_segments: Vec<String>,
}

/// リージョンと任意のエンドポイントから接続先を決める
pub(crate) fn resolve(region: &str, endpoint: Option<&str>) -> Result<ResolvedEndpoint, Error> {
    match endpoint {
        None => {
            let host = format!("s3tables.{region}.amazonaws.com");
            Ok(ResolvedEndpoint {
                https: true,
                connect_host: host.clone(),
                host_header: host,
                port: 443,
                base_segments: Vec::new(),
            })
        }
        Some(endpoint) => parse_endpoint(endpoint),
    }
}

fn parse_endpoint(endpoint: &str) -> Result<ResolvedEndpoint, Error> {
    if endpoint.contains(['?', '#', '@']) {
        return Err(Error::InvalidInput(
            "endpoint must not contain a query, fragment, or userinfo".to_string(),
        ));
    }
    let (https, rest) = if let Some(rest) = endpoint.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = endpoint.strip_prefix("http://") {
        (false, rest)
    } else {
        (true, endpoint)
    };
    if rest.is_empty() {
        return Err(Error::InvalidInput("endpoint host is empty".to_string()));
    }
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err(Error::InvalidInput("endpoint host is empty".to_string()));
    }
    let (connect_host, explicit_port) = split_host_port(authority)?;
    let port = explicit_port.unwrap_or(if https { 443 } else { 80 });
    let host_header = match explicit_port {
        Some(port) => format!("{connect_host}:{port}"),
        None => connect_host.clone(),
    };
    Ok(ResolvedEndpoint {
        https,
        host_header,
        connect_host,
        port,
        base_segments: decode_path_segments(path)?,
    })
}

fn split_host_port(authority: &str) -> Result<(String, Option<u16>), Error> {
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']').ok_or_else(|| {
            Error::InvalidInput("endpoint IPv6 address is missing ']'".to_string())
        })?;
        let host = format!("[{}]", &rest[..end]);
        let after = &rest[end + 1..];
        if after.is_empty() {
            return Ok((host, None));
        }
        let port = after.strip_prefix(':').ok_or_else(|| {
            Error::InvalidInput("endpoint has trailing characters after IPv6 address".to_string())
        })?;
        return Ok((host, Some(parse_port(port)?)));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => {
            if host.is_empty() || port.is_empty() {
                return Err(Error::InvalidInput(
                    "endpoint host or port is empty".to_string(),
                ));
            }
            Ok((host.to_string(), Some(parse_port(port)?)))
        }
        None => Ok((authority.to_string(), None)),
    }
}

fn parse_port(port: &str) -> Result<u16, Error> {
    port.parse()
        .map_err(|_| Error::InvalidInput(format!("invalid endpoint port: {port}")))
}

fn decode_path_segments(path: &str) -> Result<Vec<String>, Error> {
    let mut segments = Vec::new();
    for segment in path.split('/') {
        if segment.is_empty() {
            continue;
        }
        let decoded = percent_decode(segment)?;
        if decoded == "." || decoded == ".." {
            return Err(Error::InvalidInput(
                "endpoint path must not contain '.' or '..'".to_string(),
            ));
        }
        segments.push(decoded);
    }
    Ok(segments)
}

fn percent_decode(input: &str) -> Result<String, Error> {
    let bytes = input.as_bytes();
    let mut decoded = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err(Error::InvalidInput(
                    "endpoint path has a truncated percent escape".to_string(),
                ));
            }
            let high = hex_value(bytes[index + 1])?;
            let low = hex_value(bytes[index + 2])?;
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded)
        .map_err(|_| Error::InvalidInput("endpoint path is not UTF-8".to_string()))
}

fn hex_value(byte: u8) -> Result<u8, Error> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(Error::InvalidInput(
            "endpoint path has an invalid percent escape".to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_default_aws_endpoint() {
        let resolved = resolve("ap-northeast-1", None).expect("デフォルトの解決に成功すること");
        assert!(resolved.https);
        assert_eq!(resolved.port, 443);
        assert_eq!(
            resolved.host_header,
            "s3tables.ap-northeast-1.amazonaws.com"
        );
        assert!(resolved.base_segments.is_empty());
    }

    #[test]
    fn keeps_base_path_and_explicit_port() {
        let resolved = resolve("us-east-1", Some("http://127.0.0.1:9000/s3tables/"))
            .expect("カスタムエンドポイントの解決に成功すること");
        assert!(!resolved.https);
        assert_eq!(resolved.port, 9000);
        assert_eq!(resolved.connect_host, "127.0.0.1");
        assert_eq!(resolved.host_header, "127.0.0.1:9000");
        assert_eq!(resolved.base_segments, vec!["s3tables".to_string()]);
    }

    #[test]
    fn parses_ipv6_authority() {
        let resolved = resolve("us-east-1", Some("http://[::1]:9000/s3tables"))
            .expect("IPv6 エンドポイントの解決に成功すること");
        assert_eq!(resolved.connect_host, "[::1]");
        assert_eq!(resolved.host_header, "[::1]:9000");
        assert_eq!(resolved.port, 9000);
    }
}
