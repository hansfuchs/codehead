//! The OAuth grant codehead holds per server, in the keychain; a file lock guards its refresh across hosts.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use super::http;
use crate::engine::servers::Server;

const SERVICE: &str = "codehead-mcp";

/// A token this close to its end counts as expired: a refresh comes before the server says 401.
const MARGIN_MS: u64 = 60_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Grant {
    pub client_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub client_secret: String,
    pub token_endpoint: String,
    pub access_token: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub refresh_token: String,
    /// ms since the epoch; 0: the server named 0 end.
    #[serde(default)]
    pub expires_at: u64,
    /// The server URL the token is for (RFC 8707 `resource`).
    #[serde(default)]
    pub resource: String,
    /// The server's URL at the sign-in ("": a grant from before this field).
    #[serde(default)]
    pub server_url: String,
}

impl Grant {
    fn fresh(&self, now: u64) -> bool {
        !self.access_token.is_empty() && (self.expires_at == 0 || self.expires_at > now + MARGIN_MS)
    }

    /// The sign-in was for SERVER's URL: its token never goes to another host.
    fn belongs_to(&self, server: &Server) -> bool {
        self.server_url.is_empty() || Some(self.server_url.as_str()) == server.url.as_deref()
    }

    /// A refresh keeps the old refresh token when ANSWER has 0 new one.
    pub(crate) fn with_tokens(mut self, answer: &serde_json::Value, now: u64) -> Result<Grant, String> {
        let access = answer["access_token"]
            .as_str()
            .filter(|token| !token.is_empty())
            .ok_or_else(|| format!("token endpoint: 0 access_token ({})", error_of(answer)))?;

        self.access_token = access.to_string();

        if let Some(refresh) = answer["refresh_token"].as_str().filter(|token| !token.is_empty()) {
            self.refresh_token = refresh.to_string();
        }

        self.expires_at = answer["expires_in"].as_u64().map_or(0, |seconds| now + seconds * 1000);
        Ok(self)
    }
}

fn error_of(answer: &serde_json::Value) -> String {
    answer["error_description"]
        .as_str()
        .or_else(|| answer["error"].as_str())
        .unwrap_or("0 error text")
        .to_string()
}

fn account(name: &str) -> String {
    format!("{name}/oauth")
}

/// The grants this process read, by server, each with the stamp it was read at: 1 keychain read per token life.
fn cache() -> &'static Mutex<BTreeMap<String, (String, Grant)>> {
    static CACHE: OnceLock<Mutex<BTreeMap<String, (String, Grant)>>> = OnceLock::new();

    CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn stamp_path(name: &str) -> std::path::PathBuf {
    crate::engine::data_dir().join(format!("mcp-oauth-{name}.stamp"))
}

/// Changes with each sign-in, sign-out and refresh of server NAME, in any process.
fn stamp(name: &str) -> String {
    std::fs::read_to_string(stamp_path(name)).unwrap_or_default()
}

fn renew_stamp(name: &str) {
    let text = format!("{}-{}", crate::engine::now_ms(), std::process::id());
    let _ = crate::engine::write_atomic(&stamp_path(name), text.as_bytes());
}

/// SERVER's grant in this process, unless another process changed it since.
fn cached(server: &Server) -> Option<Grant> {
    let (read_at, grant) = cache().lock().ok()?.get(&server.name).cloned()?;

    (read_at == stamp(&server.name) && grant.belongs_to(server)).then_some(grant)
}

/// The stored grant of server NAME.
pub(crate) fn load(name: &str) -> Option<Grant> {
    let text = crate::infra::keychain::read(SERVICE, &account(name))?;

    serde_json::from_str(&text).ok()
}

pub(crate) fn save(name: &str, grant: &Grant) -> Result<(), String> {
    let text = serde_json::to_string(grant).map_err(|error| error.to_string())?;

    crate::infra::keychain::write(SERVICE, &account(name), &text)?;
    renew_stamp(name);
    remember(name, grant);
    Ok(())
}

fn remember(name: &str, grant: &Grant) {
    if let Ok(mut grants) = cache().lock() {
        grants.insert(name.to_string(), (stamp(name), grant.clone()));
    }
}

/// The grant of server NAME gone (sign-out, server deleted).
pub(crate) fn forget(name: &str) {
    let _ = crate::infra::keychain::delete(SERVICE, &account(name));

    renew_stamp(name);

    if let Ok(mut grants) = cache().lock() {
        grants.remove(name);
    }
}

/// The grant of server OLD under the name NEW. A keychain that fails: the owner signs in again.
pub(crate) fn rename(old: &str, new: &str) {
    if load(old).is_some_and(|grant| save(new, &grant).is_ok()) {
        forget(old);
    }
}

/// SERVER has a grant.
pub(crate) fn signed_in(server: &Server) -> bool {
    load(&server.name).is_some_and(|grant| grant.belongs_to(server))
}

/// STALE: a token the server refused (401); a refresh replaces it even before its end.
pub(crate) fn access_token(server: &Server, stale: Option<&str>) -> Result<String, String> {
    let now = crate::engine::now_ms();
    let usable = |grant: &Grant| grant.fresh(now) && Some(grant.access_token.as_str()) != stale;
    if let Some(grant) = cached(server).filter(usable) {
        return Ok(grant.access_token);
    }

    let lock = crate::engine::data_dir().join(format!("mcp-oauth-{}.lock", server.name));

    crate::engine::locked(&lock, || {
        // another host may have refreshed while this one waited for the lock
        let grant = cached(server)
            .or_else(|| load(&server.name).filter(|grant| grant.belongs_to(server)))
            .ok_or_else(|| not_signed_in(server))?;

        if usable(&grant) {
            remember(&server.name, &grant);
            return Ok(grant.access_token);
        }

        let renewed = refresh(server, &grant)?;

        // the old refresh token may be spent: a keychain that fails never loses the new one for this process
        remember(&server.name, &renewed);

        if let Err(error) = save(&server.name, &renewed) {
            eprintln!("{}: the renewed sign-in is not in the keychain ({error})", server.name);
        }

        Ok(renewed.access_token)
    })
    .map_err(|error| format!("{}: lock {}: {error}", server.name, lock.display()))?
}

fn not_signed_in(server: &Server) -> String {
    format!(
        "{0}: not signed in. Run `codehead mcp-login {0}` in a terminal (or l on its row in settings › mcp servers)",
        server.name
    )
}

fn refresh(server: &Server, grant: &Grant) -> Result<Grant, String> {
    if grant.refresh_token.is_empty() {
        return Err(format!(
            "{}: token expired, 0 refresh token. {}",
            server.name,
            not_signed_in(server)
        ));
    }

    let mut fields = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", grant.refresh_token.as_str()),
        ("client_id", grant.client_id.as_str()),
    ];

    if !grant.client_secret.is_empty() {
        fields.push(("client_secret", grant.client_secret.as_str()));
    }

    if !grant.resource.is_empty() {
        fields.push(("resource", grant.resource.as_str()));
    }

    let answer = http::post_form(&grant.token_endpoint, &fields)
        .map_err(|error| format!("{}: refresh failed ({error}). {}", server.name, not_signed_in(server)))?;

    grant.clone().with_tokens(&answer, crate::engine::now_ms())
}

#[cfg(test)]
#[path = "mcp_bridge_oauth_tests.rs"]
mod tests;
