//! 1 HTTP request through curl: its config, headers and body included, on stdin (0 token in
//! argv, where `ps` shows it).

use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command, Stdio};

/// An HTTP answer: status code, headers (names lower case), body.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Reply {
    /// The value of header NAME (lower case).
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// METHOD to URL with HEADERS (`Name: value`) and BODY, at most SECONDS long.
pub(crate) fn request(
    method: &str,
    url: &str,
    headers: &[String],
    body: Option<&str>,
    seconds: u64,
) -> Result<Reply, String> {
    let config = config(method, url, headers, body, seconds);
    let mut child = Command::new("curl")
        .args(["-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("curl: {error}"))?;

    child
        .stdin
        .take()
        .ok_or("curl: 0 stdin")?
        .write_all(config.as_bytes())
        .map_err(|error| format!("curl: {error}"))?;
    let out = child.wait_with_output().map_err(|error| format!("curl: {error}"))?;

    if !out.status.success() {
        return Err(format!("{url}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }

    Ok(parse(&String::from_utf8_lossy(&out.stdout)))
}

/// A form POST (`application/x-www-form-urlencoded`) of FIELDS: its JSON answer.
pub(crate) fn post_form(url: &str, fields: &[(&str, &str)]) -> Result<serde_json::Value, String> {
    let body = fields
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    let headers = [
        "Content-Type: application/x-www-form-urlencoded".to_string(),
        "Accept: application/json".to_string(),
    ];

    json_of(&request("POST", url, &headers, Some(&body), 30)?, url)
}

/// The JSON body of REPLY from URL; Err: a status other than 2xx, or 0 JSON.
pub(crate) fn json_of(reply: &Reply, url: &str) -> Result<serde_json::Value, String> {
    if !reply.ok() {
        let excerpt: String = reply.body.chars().take(300).collect();

        return Err(format!("{url}: HTTP {} {}", reply.status, excerpt.trim()));
    }

    serde_json::from_str(&reply.body).map_err(|error| format!("{url}: not JSON ({error})"))
}

fn config(method: &str, url: &str, headers: &[String], body: Option<&str>, seconds: u64) -> String {
    let quote = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let mut config = format!(
        "url = \"{}\"\nrequest = \"{method}\"\nsilent\nshow-error\ninclude\nmax-time = {seconds}\n",
        quote(url)
    );

    for header in headers {
        let _ = writeln!(config, "header = \"{}\"", quote(header));
    }

    if let Some(body) = body {
        let _ = writeln!(config, "data-binary = \"{}\"", quote(body));
    }

    config
}

/// curl's `--include` output: the last header block (a proxy's `200 Connection established`,
/// a `100 Continue` come first), then the body.
pub(crate) fn parse(text: &str) -> Reply {
    let mut rest = text;
    let mut head = "";

    while rest.starts_with("HTTP/") {
        let Some((block, after)) = rest.split_once("\r\n\r\n").or_else(|| rest.split_once("\n\n")) else {
            head = rest;
            rest = "";
            break;
        };

        head = block;
        rest = after;
    }

    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();

    Reply {
        status,
        headers,
        body: rest.to_string(),
    }
}

/// TEXT percent-encoded for a form or a query (unreserved characters stay).
pub(crate) fn encode(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }

        out
    })
}

/// The value of query parameter NAME in the request target TARGET (`/callback?code=…`).
pub(crate) fn query_param(target: &str, name: &str) -> Option<String> {
    let (_, query) = target.split_once('?')?;

    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| decode(value))
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|pair| std::str::from_utf8(pair).ok());

        match (bytes[i], hex.and_then(|pair| u8::from_str_radix(pair, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                i += 1;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }

    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[path = "mcp_bridge_http_tests.rs"]
mod tests;
