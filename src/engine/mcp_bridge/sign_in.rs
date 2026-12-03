//! `codehead mcp-login <server>`: the OAuth sign-in of an MCP server (OAuth 2.1 as the MCP spec
//! asks: protected resource metadata, authorization server metadata, dynamic client
//! registration, PKCE S256, a loopback redirect). Runs on the owner's terminal, outside the
//! sandbox; the grant goes into the keychain (`oauth`).

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};

use super::{http, oauth};
use crate::engine::servers::Server;

/// The owner has this long to finish the sign-in in the browser.
const WAIT: Duration = Duration::from_secs(300);

/// Where the server's OAuth lives: from its metadata.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Endpoints {
    pub authorization: String,
    pub token: String,
    pub registration: String,
    pub resource: String,
    pub scopes: Vec<String>,
}

/// `codehead mcp-login <server> [--remove]`.
pub(crate) fn main(args: &[String]) -> ! {
    let fail = crate::infra::terminal::fail;
    let name = args.first().map_or("", String::as_str);

    let Some(server) = crate::engine::servers::all()
        .into_iter()
        .find(|server| server.name == name)
    else {
        fail(
            &format!("usage: codehead mcp-login <server> [--remove]; {name:?}: 0 such codehead server"),
            2,
        );
    };

    if !server.oauth {
        fail(
            &format!("{name}: 0 OAuth sign-in by codehead (settings › mcp servers: type oauth)"),
            2,
        );
    }

    if args.iter().any(|arg| arg == "--remove") {
        oauth::forget(name);
        eprintln!("{name}: signed out (keychain codehead-mcp/{name}/oauth gone)");
        std::process::exit(0);
    }

    match sign_in(&server) {
        Ok(()) => eprintln!("{name}: signed in. Agents get it at their next session start."),
        Err(error) => fail(&format!("{name}: {error}"), 1),
    }

    std::process::exit(0)
}

/// The whole sign-in of SERVER: the grant stored.
pub(crate) fn sign_in(server: &Server) -> Result<(), String> {
    let url = server.url.clone().ok_or("0 URL")?;
    let endpoints = discover(&url);
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| format!("loopback: {error}"))?;
    let port = listener.local_addr().map_err(|error| error.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}/callback");
    let (client_id, client_secret) = register(&endpoints, &redirect)?;
    let verifier = random()? + &random()?;
    let state = random()?;
    let link = authorize_url(&endpoints, &client_id, &redirect, &challenge(&verifier), &state);

    eprintln!(
        "{}: sign in in the browser. Link, if 0 browser opens:\n{link}",
        server.name
    );
    crate::infra::browser::open_url(&link);

    let code = wait_for_code(listener, &state)?;
    let mut fields = vec![
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("client_id", client_id.as_str()),
        ("code_verifier", verifier.as_str()),
        ("resource", endpoints.resource.as_str()),
    ];

    if !client_secret.is_empty() {
        fields.push(("client_secret", client_secret.as_str()));
    }

    let answer = http::post_form(&endpoints.token, &fields)?;
    let grant = oauth::Grant {
        client_id,
        client_secret,
        token_endpoint: endpoints.token.clone(),
        resource: endpoints.resource.clone(),
        ..Default::default()
    }
    .with_tokens(&answer, crate::engine::now_ms())?;

    oauth::save(&server.name, &grant)
}

fn random() -> Result<String, String> {
    crate::engine::auth::random_hex().ok_or_else(|| "0 random bytes (/dev/urandom)".to_string())
}

/// The OAuth endpoints of the MCP server at URL.
fn discover(url: &str) -> Endpoints {
    let resource_meta = resource_metadata(url);
    let resource = resource_meta["resource"].as_str().unwrap_or(url).to_string();
    let issuer = resource_meta["authorization_servers"][0]
        .as_str()
        .map_or_else(|| origin(url), String::from);
    let meta = server_metadata(&issuer);
    let base = origin(&issuer);

    let pick = |key: &str, fallback: &str| {
        meta[key]
            .as_str()
            .map_or_else(|| format!("{base}{fallback}"), String::from)
    };

    let scopes = resource_meta["scopes_supported"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect();

    Endpoints {
        authorization: pick("authorization_endpoint", "/authorize"),
        token: pick("token_endpoint", "/token"),
        registration: pick("registration_endpoint", "/register"),
        resource,
        scopes,
    }
}

/// RFC 9728 metadata of the resource at URL: from the 401's `WWW-Authenticate`
/// (`resource_metadata="…"`), else the well-known paths. 0 found: `null`.
fn resource_metadata(url: &str) -> Value {
    let probe = http::request(
        "POST",
        url,
        &[
            "Content-Type: application/json".into(),
            "Accept: application/json, text/event-stream".into(),
        ],
        Some(&initialize().to_string()),
        20,
    );
    let named = probe
        .ok()
        .and_then(|reply| reply.header("www-authenticate").and_then(metadata_link));
    let (base, path) = split_url(url);
    let candidates = named.into_iter().chain([
        format!("{base}/.well-known/oauth-protected-resource{path}"),
        format!("{base}/.well-known/oauth-protected-resource"),
    ]);

    first_json(candidates)
}

/// RFC 8414 / `OpenID` metadata of authorization server ISSUER. 0 found: `null`.
fn server_metadata(issuer: &str) -> Value {
    let (base, path) = split_url(issuer);

    first_json([
        format!("{base}/.well-known/oauth-authorization-server{path}"),
        format!("{base}/.well-known/openid-configuration{path}"),
        format!("{}/.well-known/openid-configuration", issuer.trim_end_matches('/')),
    ])
}

fn first_json(urls: impl IntoIterator<Item = String>) -> Value {
    urls.into_iter()
        .find_map(|url| {
            let reply = http::request("GET", &url, &["Accept: application/json".into()], None, 20).ok()?;

            http::json_of(&reply, &url).ok().filter(Value::is_object)
        })
        .unwrap_or(Value::Null)
}

/// The `resource_metadata` URL of a `WWW-Authenticate` header.
pub(crate) fn metadata_link(header: &str) -> Option<String> {
    let (_, after) = header.split_once("resource_metadata=")?;
    let value = after.trim_start_matches('"');
    let end = value.find(['"', ',', ' ']).unwrap_or(value.len());

    Some(value[..end].to_string()).filter(|link| link.starts_with("http"))
}

/// URL as (scheme + host, path without a trailing `/`).
pub(crate) fn split_url(url: &str) -> (String, String) {
    let after_scheme = url.find("://").map_or(0, |at| at + 3);
    let path_at = url[after_scheme..].find('/').map_or(url.len(), |at| after_scheme + at);
    let path = url[path_at..].split(['?', '#']).next().unwrap_or_default();

    (url[..path_at].to_string(), path.trim_end_matches('/').to_string())
}

fn origin(url: &str) -> String {
    split_url(url).0
}

fn initialize() -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "codehead", "version": env!("CARGO_PKG_VERSION")},
    }})
}

/// RFC 7591: codehead as a public client of the server, REDIRECT its callback. (client id,
/// client secret: empty for a public client).
fn register(endpoints: &Endpoints, redirect: &str) -> Result<(String, String), String> {
    let body = json!({
        "client_name": "codehead",
        "redirect_uris": [redirect],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let reply = http::request(
        "POST",
        &endpoints.registration,
        &[
            "Content-Type: application/json".into(),
            "Accept: application/json".into(),
        ],
        Some(&body.to_string()),
        30,
    )?;
    let answer = http::json_of(&reply, &endpoints.registration)
        .map_err(|error| format!("client registration refused ({error}): the server needs a client set up by hand"))?;
    let id = answer["client_id"].as_str().ok_or("client registration: 0 client_id")?;

    Ok((
        id.to_string(),
        answer["client_secret"].as_str().unwrap_or_default().to_string(),
    ))
}

/// PKCE S256: base64url(SHA-256(VERIFIER)), 0 padding.
pub(crate) fn challenge(verifier: &str) -> String {
    use sha2::Digest;

    base64url(&sha2::Sha256::digest(verifier.as_bytes()))
}

fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();

    for chunk in bytes.chunks(3) {
        let bits = chunk
            .iter()
            .enumerate()
            .fold(0u32, |all, (i, byte)| all | (u32::from(*byte) << (16 - 8 * i)));

        for i in 0..=chunk.len() {
            out.push(char::from(ALPHABET[((bits >> (18 - 6 * i)) & 63) as usize]));
        }
    }

    out
}

pub(crate) fn authorize_url(
    endpoints: &Endpoints,
    client: &str,
    redirect: &str,
    challenge: &str,
    state: &str,
) -> String {
    let mut pairs = vec![
        ("response_type", "code".to_string()),
        ("client_id", client.to_string()),
        ("redirect_uri", redirect.to_string()),
        ("code_challenge", challenge.to_string()),
        ("code_challenge_method", "S256".to_string()),
        ("state", state.to_string()),
        ("resource", endpoints.resource.clone()),
    ];

    if !endpoints.scopes.is_empty() {
        pairs.push(("scope", endpoints.scopes.join(" ")));
    }

    let query: Vec<String> = pairs
        .iter()
        .map(|(key, value)| format!("{key}={}", http::encode(value)))
        .collect();

    let joiner = if endpoints.authorization.contains('?') {
        '&'
    } else {
        '?'
    };

    format!("{}{joiner}{}", endpoints.authorization, query.join("&"))
}

/// The code of the browser's redirect to LISTENER (its STATE checked), within `WAIT`.
fn wait_for_code(listener: TcpListener, state: &str) -> Result<String, String> {
    let (tx, rx) = mpsc::channel();
    let expected = state.to_string();

    std::thread::spawn(move || {
        let first = listener
            .incoming()
            .map_while(Result::ok)
            .find_map(|stream| answer_callback(stream, &expected));

        if let Some(result) = first {
            let _ = tx.send(result);
        }
    });

    rx.recv_timeout(WAIT)
        .map_err(|_| format!("0 sign-in within {} min.", WAIT.as_secs() / 60))?
}

/// 1 browser request: Some(code or why) for the callback, None for anything else (a favicon).
fn answer_callback(mut stream: std::net::TcpStream, state: &str) -> Option<Result<String, String>> {
    let mut line = String::new();

    BufReader::new(&stream).read_line(&mut line).ok()?;
    let target = line.split_whitespace().nth(1).unwrap_or_default();

    if !target.starts_with("/callback") {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");

        return None;
    }

    let result = callback_result(target, state);

    let page = match &result {
        Ok(_) => "Signed in. Back to codehead: this tab can close.".to_string(),
        Err(error) => format!("Sign-in failed: {error}"),
    };

    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );

    Some(result)
}

/// The code of callback TARGET, when its state is STATE.
pub(crate) fn callback_result(target: &str, state: &str) -> Result<String, String> {
    if let Some(error) = http::query_param(target, "error") {
        let detail = http::query_param(target, "error_description").unwrap_or_default();

        return Err(format!("{error} {detail}").trim().to_string());
    }

    if http::query_param(target, "state").as_deref() != Some(state) {
        return Err("state mismatch: not the sign-in codehead started".into());
    }

    http::query_param(target, "code").ok_or_else(|| "0 code in the redirect".into())
}

#[cfg(test)]
#[path = "mcp_bridge_sign_in_tests.rs"]
mod tests;
