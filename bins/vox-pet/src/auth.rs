//! Who is calling.
//!
//! Production callers present a vox.directory OAuth 2.1 access token as
//! `Authorization: Bearer <jwt>` ([`Auth::Directory`]). The token is a JWT
//! signed with Ed25519 (`alg` EdDSA, `typ` at+jwt); it is checked offline
//! against the directory's published keys (JWKS at `{issuer}/api/oauth/jwks`):
//! signature, issuer, audience (this API's resource URL), expiry and the
//! [`SCOPE`] scope. The caller is the token's `sub`, a user URN.
//!
//! [`Auth::Dev`] trusts an `X-Dev-User` header and is only allowed on a
//! loopback address (see `main.rs`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, RwLock};

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ed25519_dalek::{Signature, VerifyingKey};
use pet_core::{HOUR, MINUTE, Millis};
use serde::Deserialize;

use crate::api::ApiError;

/// Header naming the caller in development mode.
pub const DEV_USER_HEADER: &str = "x-dev-user";

/// The scope a token needs for this API.
pub const SCOPE: &str = "pet";

/// Clock difference allowed between the directory and this server.
const LEEWAY: Millis = MINUTE;
/// An unknown key id fetches the keys again, at most this often.
const REFETCH_AFTER: Millis = MINUTE;
/// Keys are fetched again this often even when every key id is known, so a
/// key the directory withdrew stops working.
const KEYS_MAX_AGE: Millis = HOUR;
/// Tokens longer than this are refused before any parsing.
const MAX_TOKEN: usize = 8 * 1024;

/// How callers are identified.
#[derive(Clone)]
pub enum Auth {
    /// vox.directory access tokens.
    Directory(Arc<Directory>),
    /// Development only: the `X-Dev-User` header names the caller's user URN.
    Dev,
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Auth::Directory(d) => write!(f, "Directory({})", d.issuer),
            Auth::Dev => f.write_str("Dev"),
        }
    }
}

/// The calling person's vox.directory user URN (`urn:vox:user:<id>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner(pub String);

/// Whether `urn` looks like a vox.directory user URN.
pub fn is_user_urn(urn: &str) -> bool {
    urn.strip_prefix("urn:vox:user:").is_some_and(|id| {
        !id.is_empty()
            && id.len() <= 64
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

/// vox.directory as this API's token issuer.
pub struct Directory {
    /// The `iss` tokens must carry, such as `https://vox.directory`.
    pub issuer: String,
    /// The `aud` tokens must carry: this API's resource URL.
    pub audience: String,
    /// Where the keys are fetched from; `None` keeps the keys given at start (tests).
    jwks_url: Option<String>,
    keys: RwLock<Keys>,
    /// When a fetch was last started, so an unknown key id cannot make every
    /// request fetch.
    last_attempt: AtomicI64,
    /// Held during a fetch. Requests that need keys wait for the fetch in
    /// flight instead of failing: after a start the first requests come
    /// together, and all but one would otherwise find no keys.
    fetching: tokio::sync::Mutex<()>,
}

#[derive(Default)]
struct Keys {
    by_kid: HashMap<String, VerifyingKey>,
    fetched_at: Option<Millis>,
}

impl Directory {
    /// Checks tokens from `issuer` for `audience`, fetching the issuer's keys
    /// when first needed.
    pub fn new(issuer: &str, audience: &str) -> Self {
        let issuer = issuer.trim_end_matches('/').to_owned();
        Directory {
            jwks_url: Some(format!("{issuer}/api/oauth/jwks")),
            issuer,
            audience: audience.to_owned(),
            keys: RwLock::default(),
            last_attempt: AtomicI64::new(Millis::MIN),
            fetching: tokio::sync::Mutex::new(()),
        }
    }

    /// Checks tokens against fixed keys (a JWKS document), never fetching.
    pub fn with_jwks(issuer: &str, audience: &str, jwks: &str) -> Result<Self, String> {
        Ok(Directory {
            issuer: issuer.trim_end_matches('/').to_owned(),
            audience: audience.to_owned(),
            jwks_url: None,
            keys: RwLock::new(Keys {
                by_kid: parse_jwks(jwks)?,
                fetched_at: Some(Millis::MAX),
            }),
            last_attempt: AtomicI64::new(Millis::MIN),
            fetching: tokio::sync::Mutex::new(()),
        })
    }

    fn key(&self, kid: &str) -> Option<VerifyingKey> {
        self.keys
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .by_kid
            .get(kid)
            .copied()
    }

    /// Fetches the keys again when `kid` is unknown or the keys are old,
    /// at most once per [`REFETCH_AFTER`].
    async fn refresh_if_needed(&self, kid: &str, now: Millis) {
        let Some(url) = &self.jwks_url else { return };
        let stale = || {
            let keys = self.keys.read().unwrap_or_else(|e| e.into_inner());
            !keys.by_kid.contains_key(kid)
                || keys
                    .fetched_at
                    .is_none_or(|t| now.saturating_sub(t) > KEYS_MAX_AGE)
        };
        if !stale() {
            return;
        }
        // One fetch at a time; whoever waited looks again once it is done.
        let _fetching = self.fetching.lock().await;
        if !stale() {
            return;
        }
        let last = self.last_attempt.load(Ordering::SeqCst);
        if now.saturating_sub(last) < REFETCH_AFTER {
            return;
        }
        self.last_attempt.store(now, Ordering::SeqCst);
        match fetch_jwks(url).await {
            Ok(by_kid) => {
                *self.keys.write().unwrap_or_else(|e| e.into_inner()) = Keys {
                    by_kid,
                    fetched_at: Some(now),
                };
            }
            // Keep the keys we have: a directory hiccup should not sign everyone out.
            Err(e) => eprintln!("vox-pet: fetching {url} failed: {e}"),
        }
    }

    /// Checks `token` and returns the caller.
    pub async fn owner(&self, token: &str, now: Millis) -> Result<Owner, TokenError> {
        let header = header(token)?;
        self.refresh_if_needed(&header.kid, now).await;
        let key = self.key(&header.kid).ok_or(TokenError::UnknownKey)?;
        let claims = verify(token, &key, &self.issuer, &self.audience, now)?;
        Ok(Owner(claims.sub))
    }
}

async fn fetch_jwks(url: &str) -> Result<HashMap<String, VerifyingKey>, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let res = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("status {}", res.status()));
    }
    let body = res.text().await.map_err(|e| e.to_string())?;
    if body.len() > 64 * 1024 {
        return Err("the key set is too large".into());
    }
    parse_jwks(&body)
}

/// Reads the Ed25519 keys of a JWKS document by key id. Other keys are skipped.
pub fn parse_jwks(json: &str) -> Result<HashMap<String, VerifyingKey>, String> {
    #[derive(Deserialize)]
    struct Set {
        keys: Vec<Jwk>,
    }
    #[derive(Deserialize)]
    struct Jwk {
        kty: String,
        crv: Option<String>,
        x: Option<String>,
        kid: Option<String>,
        #[serde(rename = "use")]
        usage: Option<String>,
    }
    let set: Set = serde_json::from_str(json).map_err(|e| format!("not a key set: {e}"))?;
    let mut out = HashMap::new();
    for k in set.keys {
        let (Some(kid), Some(x)) = (k.kid, k.x) else {
            continue;
        };
        if k.kty != "OKP"
            || k.crv.as_deref() != Some("Ed25519")
            || k.usage.as_deref().is_some_and(|u| u != "sig")
        {
            continue;
        }
        let Ok(bytes) = B64.decode(x) else { continue };
        let Ok(bytes) = <[u8; 32]>::try_from(bytes.as_slice()) else {
            continue;
        };
        if let Ok(key) = VerifyingKey::from_bytes(&bytes) {
            out.insert(kid, key);
        }
    }
    Ok(out)
}

/// Why a token was refused. Callers see only "invalid token"; this is for logs and tests.
#[derive(Debug, PartialEq, Eq)]
pub enum TokenError {
    /// Not three base64url parts, or parts that do not decode.
    Malformed,
    /// Not `alg` EdDSA with `typ` at+jwt.
    WrongType,
    /// No key with the token's `kid`.
    UnknownKey,
    /// The signature does not match.
    BadSignature,
    /// Another issuer.
    WrongIssuer,
    /// Not for this API.
    WrongAudience,
    /// Expired, or issued in the future.
    Expired,
    /// Missing the [`SCOPE`] scope.
    MissingScope,
    /// `sub` is not a user URN.
    BadSubject,
}

#[derive(Deserialize)]
struct Header {
    alg: String,
    typ: Option<String>,
    kid: String,
}

/// The claims this API reads.
#[derive(Debug, Deserialize)]
pub struct Claims {
    /// The user's URN.
    pub sub: String,
    iss: String,
    aud: Audience,
    /// Expiry, in Unix seconds.
    exp: i64,
    /// Issued at, in Unix seconds.
    iat: Option<i64>,
    #[serde(default)]
    scope: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

impl Audience {
    fn contains(&self, aud: &str) -> bool {
        match self {
            Audience::One(a) => a == aud,
            Audience::Many(all) => all.iter().any(|a| a == aud),
        }
    }
}

fn header(token: &str) -> Result<Header, TokenError> {
    if token.len() > MAX_TOKEN {
        return Err(TokenError::Malformed);
    }
    let part = token.split('.').next().ok_or(TokenError::Malformed)?;
    let bytes = B64.decode(part).map_err(|_| TokenError::Malformed)?;
    let header: Header = serde_json::from_slice(&bytes).map_err(|_| TokenError::Malformed)?;
    let typ_ok = header.typ.as_deref().is_some_and(|t| {
        t.eq_ignore_ascii_case("at+jwt") || t.eq_ignore_ascii_case("application/at+jwt")
    });
    if header.alg != "EdDSA" || !typ_ok {
        return Err(TokenError::WrongType);
    }
    Ok(header)
}

/// Checks a token's form, signature and claims with `key`. Pure, for tests.
pub fn verify(
    token: &str,
    key: &VerifyingKey,
    issuer: &str,
    audience: &str,
    now: Millis,
) -> Result<Claims, TokenError> {
    header(token)?;
    let mut parts = token.split('.');
    let (Some(h), Some(p), Some(s), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(TokenError::Malformed);
    };
    let sig = B64.decode(s).map_err(|_| TokenError::Malformed)?;
    let sig = Signature::from_slice(&sig).map_err(|_| TokenError::Malformed)?;
    key.verify_strict(format!("{h}.{p}").as_bytes(), &sig)
        .map_err(|_| TokenError::BadSignature)?;
    let claims: Claims = B64
        .decode(p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or(TokenError::Malformed)?;
    if claims.iss != issuer {
        return Err(TokenError::WrongIssuer);
    }
    if !claims.aud.contains(audience) {
        return Err(TokenError::WrongAudience);
    }
    let exp = claims.exp.saturating_mul(1000);
    let iat = claims.iat.unwrap_or(0).saturating_mul(1000);
    if now >= exp.saturating_add(LEEWAY) || iat > now.saturating_add(LEEWAY) {
        return Err(TokenError::Expired);
    }
    if !claims.scope.split(' ').any(|s| s == SCOPE) {
        return Err(TokenError::MissingScope);
    }
    if !is_user_urn(&claims.sub) {
        return Err(TokenError::BadSubject);
    }
    Ok(claims)
}

impl FromRequestParts<Arc<crate::State>> for Owner {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<crate::State>,
    ) -> Result<Self, Self::Rejection> {
        match &state.auth {
            Auth::Directory(dir) => {
                let token = parts
                    .headers
                    .get(axum::http::header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| {
                        v.strip_prefix("Bearer ")
                            .or_else(|| v.strip_prefix("bearer "))
                    })
                    .ok_or_else(|| ApiError::unauthorized("sign in with vox.directory"))?;
                dir.owner(token.trim(), (state.clock)())
                    .await
                    .map_err(|why| {
                        // The reason, never the token: enough to tell a key,
                        // issuer or audience mismatch from an expired token.
                        eprintln!("vox-pet: refused a token: {why:?}");
                        ApiError::unauthorized("invalid token")
                    })
            }
            Auth::Dev => {
                let urn = parts
                    .headers
                    .get(DEV_USER_HEADER)
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| ApiError::unauthorized("missing X-Dev-User header"))?;
                if !is_user_urn(urn) {
                    return Err(ApiError::unauthorized(
                        "X-Dev-User must be urn:vox:user:<id>",
                    ));
                }
                Ok(Owner(urn.to_owned()))
            }
        }
    }
}
