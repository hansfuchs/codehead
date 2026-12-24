//! The HTTP framing codehead's proxies need: 1 message head, its body, the reply of a refusal.

use std::io::{BufRead, Read, Write};

/// Max. bytes of a body the proxy reads to check it (a container's config).
pub(super) const BODY_MAX: usize = 8 * 1024 * 1024;

/// 1 request head: its method, its target, its HTTP version, its headers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Head {
    pub method: String,
    /// The path (or URL) as sent: `/v1.47/containers/create`.
    pub target: String,
    pub version: String,
    pub headers: Vec<(String, String)>,
}

impl Head {
    /// The head of BYTES (through the blank line). None: 0 request line, or a line another parser reads differently.
    pub(super) fn parse(bytes: &[u8]) -> Option<Head> {
        let (first, headers) = lines(bytes)?;
        let mut words = first.split(' ');
        let (method, target, version) = (words.next()?, words.next()?, words.next()?);

        if words.next().is_some() {
            return None;
        }

        Some(Head {
            method: method.to_string(),
            target: target.to_string(),
            version: version.to_string(),
            headers,
        })
    }

    /// The head of an answer (BYTES): its status code, its headers in a head without a method.
    pub(super) fn answer(bytes: &[u8]) -> Option<(u16, Head)> {
        let (first, headers) = lines(bytes)?;
        let (version, status) = first.split_once(' ')?;
        let code = status.split(' ').next()?.parse().ok()?;

        Some((
            code,
            Head {
                method: String::new(),
                target: String::new(),
                version: version.to_string(),
                headers,
            },
        ))
    }

    /// The value of header NAME (any case).
    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The path less its query and its API version (`/v1.47`): `containers/create`.
    pub(super) fn path(&self) -> &str {
        let path = self
            .target
            .split('?')
            .next()
            .unwrap_or_default()
            .trim_start_matches('/');

        match path.split_once('/') {
            Some((version, rest)) if api_version(version) => rest,
            None if api_version(path) => "",
            _ => path,
        }
    }

    /// The value of query parameter NAME, decoded: each one, a repeated name too.
    pub(super) fn query(&self, name: &str) -> Vec<String> {
        let form = |text: &str| String::from_utf8_lossy(&percent_decode(&text.replace('+', " "))).into_owned();
        let query = self.target.split_once('?').map_or_default(|(_, query)| query);

        query
            .split('&')
            .map(|pair| pair.split_once('=').unwrap_or((pair, "")))
            .filter(|(key, _)| form(key) == name)
            .map(|(_, value)| form(value))
            .collect()
    }

    /// The body's length. None: 0 body. Err: a chunked body.
    pub(super) fn length(&self) -> Result<Option<usize>, ()> {
        if self
            .header("transfer-encoding")
            .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"))
        {
            return Err(());
        }

        Ok(self.header("content-length").and_then(|value| value.parse().ok()))
    }

    /// The head as bytes, LENGTH as its body's length. `Connection: close`: each request is checked, 0 2nd one on it.
    pub(super) fn bytes(&self, length: Option<usize>) -> Vec<u8> {
        use std::fmt::Write;

        let dropped = |name: &str| {
            ["connection", "keep-alive", "upgrade"]
                .iter()
                .any(|hop| name.eq_ignore_ascii_case(hop))
                || (length.is_some() && name.eq_ignore_ascii_case("content-length"))
        };

        let mut out = format!("{} {} {}\r\n", self.method, self.target, self.version);

        for (name, value) in self.headers.iter().filter(|(name, _)| !dropped(name)) {
            let _ = write!(out, "{name}: {value}\r\n");
        }

        if let Some(length) = length {
            let _ = write!(out, "Content-Length: {length}\r\n");
        }

        out.push_str("Connection: close\r\n\r\n");

        out.into_bytes()
    }
}

/// The 1st line and the headers of BYTES. None: a line another parser splits differently (a bare LF, a folded header).
fn lines(bytes: &[u8]) -> Option<(&str, Vec<(String, String)>)> {
    let text = std::str::from_utf8(bytes).ok()?;
    if text.replace("\r\n", "").contains(['\r', '\n', '\0']) {
        return None;
    }

    let mut lines = text.split("\r\n");
    let first = lines.next()?;

    let headers = lines
        .take_while(|line| !line.is_empty())
        .map(|line| {
            let (name, value) = line.split_once(':')?;

            (!name.contains(char::is_whitespace)).then(|| (name.to_string(), value.trim().to_string()))
        })
        .collect::<Option<Vec<_>>>()?;

    Some((first, headers))
}

/// TEXT with each `%XX` as its byte.
pub(crate) fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|pair| std::str::from_utf8(pair).ok());

        if let (b'%', Some(byte)) = (bytes[i], hex.and_then(|pair| u8::from_str_radix(pair, 16).ok())) {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }

    out
}

/// WORD is an API version: `v1.47`, `v1`.
fn api_version(word: &str) -> bool {
    word.strip_prefix('v')
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|letter| letter.is_ascii_digit() || letter == '.'))
}

/// Copies the body of HEAD raw, 0 byte past it: a 2nd request never goes through unchecked.
pub(super) fn copy_body(head: &Head, reader: &mut impl BufRead, writer: &mut impl Write) -> std::io::Result<()> {
    match head.length() {
        Ok(None) => Ok(()),
        Ok(Some(length)) => {
            let copied = std::io::copy(&mut reader.take(length as u64), writer)?;

            if copied == length as u64 {
                Ok(())
            } else {
                Err(std::io::ErrorKind::UnexpectedEof.into())
            }
        }
        Err(()) => copy_chunks(reader, writer),
    }
}

/// A chunked body from READER to WRITER: each chunk, the last one, its trailers.
fn copy_chunks(reader: &mut impl BufRead, writer: &mut impl Write) -> std::io::Result<()> {
    loop {
        let line = read_line(reader)?;
        let size = line.split(';').next().unwrap_or_default().trim();
        let size = u64::from_str_radix(size, 16).map_err(|_| std::io::Error::other("bad chunk size"))?;

        writer.write_all(line.as_bytes())?;

        if size == 0 {
            break;
        }

        let copied = std::io::copy(&mut reader.take(size + 2), writer)?;
        if copied != size + 2 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
    }

    // the trailers, through the blank line
    loop {
        let line = read_line(reader)?;

        writer.write_all(line.as_bytes())?;

        if line == "\r\n" {
            return Ok(());
        }
    }
}

/// 1 line of READER with its line end, max. 4 KiB.
fn read_line(reader: &mut impl BufRead) -> std::io::Result<String> {
    let mut line = String::new();

    reader.take(4096).read_line(&mut line)?;

    if line.ends_with('\n') {
        Ok(line)
    } else {
        Err(std::io::ErrorKind::UnexpectedEof.into())
    }
}

/// The body of HEAD (Content-Length, max. `BODY_MAX`). Err: the refusal's text.
pub(super) fn read_body(head: &Head, reader: &mut impl Read) -> Result<Vec<u8>, String> {
    let length = match head.length() {
        Ok(length) => length.unwrap_or(0),
        Err(()) => return Err("a chunked body: send its length".into()),
    };
    if length > BODY_MAX {
        return Err(format!("a body of {length} bytes: max. {BODY_MAX}"));
    }

    let mut body = vec![0_u8; length];

    reader.read_exact(&mut body).map_err(|error| format!("body: {error}"))?;

    Ok(body)
}

/// The reply of a refusal: CODE, the Docker API's error JSON with TEXT.
pub(super) fn refusal(code: u16, text: &str) -> Vec<u8> {
    let reason = match code {
        400 => "Bad Request",
        403 => "Forbidden",
        411 => "Length Required",
        _ => "Bad Gateway",
    };

    let body = serde_json::json!({ "message": format!("codehead sandbox: {text}") }).to_string();

    format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}
