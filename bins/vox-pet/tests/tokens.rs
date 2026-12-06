//! vox.directory access tokens: what the server accepts and refuses.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ed25519_dalek::{Signer, SigningKey};
use http_body_util::BodyExt;
use pet_core::{MINUTE, Millis};
use serde_json::{Value, json};
use tower::ServiceExt;
use vox_pet::auth::{Directory, TokenError, parse_jwks, verify};
use vox_pet::{Auth, State, router};

const ISS: &str = "https://vox.directory";
const AUD: &str = "https://vox.pet/v1";
const SUB: &str = "urn:vox:user:01jabcdefghjkmnpqrstvwxyz0";
const NOW: Millis = 1_800_000_000_000;

fn key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

fn jwks(k: &SigningKey, kid: &str) -> String {
    json!({"keys": [
        {"kty": "RSA", "kid": "rsa", "n": "AQAB", "e": "AQAB"},
        {"kty": "OKP", "crv": "Ed25519", "kid": kid, "use": "sig", "alg": "EdDSA",
         "x": B64.encode(k.verifying_key().as_bytes())}
    ]})
    .to_string()
}

fn claims() -> Value {
    json!({
        "iss": ISS, "sub": SUB, "aud": AUD, "client_id": "vox-pet", "scope": "pet",
        "iat": NOW / 1000, "exp": NOW / 1000 + 600, "jti": "j1"
    })
}

fn sign(k: &SigningKey, header: Value, claims: Value) -> String {
    let h = B64.encode(header.to_string());
    let p = B64.encode(claims.to_string());
    let sig = k.sign(format!("{h}.{p}").as_bytes());
    format!("{h}.{p}.{}", B64.encode(sig.to_bytes()))
}

fn token(claims: Value) -> String {
    sign(
        &key(1),
        json!({"alg": "EdDSA", "typ": "at+jwt", "kid": "k1"}),
        claims,
    )
}

fn check(t: &str) -> Result<String, TokenError> {
    verify(t, &key(1).verifying_key(), ISS, AUD, NOW).map(|c| c.sub)
}

#[test]
fn a_good_token_names_its_user() {
    assert_eq!(check(&token(claims())), Ok(SUB.to_string()));
    // the audience may be a list
    let mut c = claims();
    c["aud"] = json!(["https://other.example", AUD]);
    assert_eq!(check(&token(c)), Ok(SUB.to_string()));
}

#[test]
fn bad_tokens_are_refused() {
    let with = |k: &str, v: Value| {
        let mut c = claims();
        c[k] = v;
        check(&token(c))
    };
    assert_eq!(
        with("iss", json!("https://evil.example")),
        Err(TokenError::WrongIssuer)
    );
    assert_eq!(
        with("aud", json!("https://vox.directory/api")),
        Err(TokenError::WrongAudience)
    );
    assert_eq!(
        with("exp", json!(NOW / 1000 - 61)),
        Err(TokenError::Expired)
    );
    assert_eq!(
        with("iat", json!(NOW / 1000 + 120)),
        Err(TokenError::Expired)
    );
    assert_eq!(
        with("scope", json!("vox:profile")),
        Err(TokenError::MissingScope)
    );
    assert_eq!(with("scope", json!("petx")), Err(TokenError::MissingScope));
    assert_eq!(with("sub", json!("alice")), Err(TokenError::BadSubject));

    // signed by another key
    let forged = sign(
        &key(2),
        json!({"alg": "EdDSA", "typ": "at+jwt", "kid": "k1"}),
        claims(),
    );
    assert_eq!(check(&forged), Err(TokenError::BadSignature));
    // a changed payload
    let t = token(claims());
    let mut parts: Vec<&str> = t.split('.').collect();
    let mut c = claims();
    c["sub"] = json!("urn:vox:user:mallory");
    let other = B64.encode(c.to_string());
    parts[1] = &other;
    assert_eq!(check(&parts.join(".")), Err(TokenError::BadSignature));
    // wrong algorithm or type
    for h in [
        json!({"alg": "none", "typ": "at+jwt", "kid": "k1"}),
        json!({"alg": "EdDSA", "typ": "JWT", "kid": "k1"}),
        json!({"alg": "EdDSA", "kid": "k1"}),
    ] {
        assert_eq!(
            check(&sign(&key(1), h, claims())),
            Err(TokenError::WrongType)
        );
    }
    assert_eq!(check("not.a.token"), Err(TokenError::Malformed));
    assert_eq!(check(""), Err(TokenError::Malformed));
}

#[test]
fn jwks_keeps_only_ed25519_signing_keys() {
    let keys = parse_jwks(&jwks(&key(1), "k1")).unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys["k1"], key(1).verifying_key());
    assert!(parse_jwks("{}").is_err());
}

async fn get(auth: Auth, now: Millis, bearer: Option<&str>) -> StatusCode {
    let clock = Arc::new(AtomicI64::new(now));
    let state = State::open(
        ":memory:",
        Arc::new(move || clock.load(Ordering::SeqCst)),
        auth,
    )
    .unwrap();
    let mut req = Request::builder().method(Method::GET).uri("/v1/pets");
    if let Some(t) = bearer {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    let res = router(state)
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let _ = res.into_body().collect().await;
    status
}

#[tokio::test]
async fn the_api_takes_directory_tokens() {
    let auth = || {
        Auth::Directory(Arc::new(
            Directory::with_jwks(ISS, AUD, &jwks(&key(1), "k1")).unwrap(),
        ))
    };
    assert_eq!(
        get(auth(), NOW, Some(&token(claims()))).await,
        StatusCode::OK
    );
    assert_eq!(get(auth(), NOW, None).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        get(auth(), NOW + 11 * MINUTE + 1, Some(&token(claims()))).await,
        StatusCode::UNAUTHORIZED
    );
    let other_kid = sign(
        &key(1),
        json!({"alg": "EdDSA", "typ": "at+jwt", "kid": "k9"}),
        claims(),
    );
    assert_eq!(
        get(auth(), NOW, Some(&other_kid)).await,
        StatusCode::UNAUTHORIZED
    );
}

/// After a start the app's first requests arrive together, before any keys
/// are known. They must all wait for the one key fetch, not fail.
#[tokio::test]
async fn requests_during_the_first_key_fetch_wait_for_it() {
    use std::sync::atomic::AtomicUsize;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let fetches = Arc::new(AtomicUsize::new(0));
    let served = fetches.clone();
    let body = jwks(&key(1), "k1");
    let app = axum::Router::new().route(
        "/api/oauth/jwks",
        axum::routing::get(move || {
            let (served, body) = (served.clone(), body.clone());
            async move {
                served.fetch_add(1, Ordering::SeqCst);
                // A slow directory: the other requests arrive mid-fetch.
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                body
            }
        }),
    );
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let dir = Arc::new(Directory::new(&issuer, AUD));
    let mut c = claims();
    c["iss"] = json!(issuer);
    let t = token(c);
    let calls: Vec<_> = (0..4)
        .map(|_| {
            let (dir, t) = (dir.clone(), t.clone());
            tokio::spawn(async move { dir.owner(&t, NOW).await })
        })
        .collect();
    for call in calls {
        assert_eq!(call.await.unwrap().unwrap().0, SUB);
    }
    assert_eq!(fetches.load(Ordering::SeqCst), 1);
}
