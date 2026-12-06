//! Web push: the request a browser's push service gets, and device checks.

use std::sync::Arc;
use std::sync::atomic::AtomicI64;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use http_body_util::BodyExt;
use pet_api::{PushConfig, PushMessage};
use pet_core::Stat;
use serde_json::{Value, json};
use tower::ServiceExt;
use vox_pet::push::{Vapid, web_push_request};
use vox_pet::reminders::Reminder;
use vox_pet::{Auth, State, router};
use web_push_native::p256::SecretKey;
use web_push_native::{Auth as UaAuth, decrypt};

fn browser() -> (SecretKey, [u8; 16], String) {
    let secret = SecretKey::from_slice(&[7u8; 32]).unwrap();
    let auth = [3u8; 16];
    let p256dh = B64.encode(secret.public_key().to_sec1_bytes());
    let token = json!({
        "endpoint": "https://fcm.googleapis.com/fcm/send/abc",
        "expirationTime": null,
        "keys": {"p256dh": p256dh, "auth": B64.encode(auth)}
    })
    .to_string();
    (secret, auth, token)
}

#[test]
fn the_browser_can_read_the_reminder() {
    let vapid = Vapid::new(&Vapid::generate(), "https://vox.pet").unwrap();
    assert_eq!(B64.decode(&vapid.public_key).unwrap().len(), 65);
    let (secret, auth, token) = browser();
    let reminder = Reminder {
        pet_urn: "urn:vox:pet:p1".into(),
        title: "Pip is hungry".into(),
        stat: Stat::Food,
    };
    let req = web_push_request(&vapid, &token, &reminder).unwrap();
    assert_eq!(req.uri(), "https://fcm.googleapis.com/fcm/send/abc");
    assert_eq!(req.headers()["content-encoding"], "aes128gcm");
    let authz = req.headers()["authorization"].to_str().unwrap();
    assert!(authz.starts_with("vapid t="), "{authz}");
    assert!(
        authz.contains(&format!("k={}", vapid.public_key)),
        "{authz}"
    );

    let plain = decrypt(req.into_body(), &secret, &UaAuth::from(auth)).unwrap();
    let msg: PushMessage = serde_json::from_slice(&plain).unwrap();
    assert_eq!(msg.title, "Pip is hungry");
    assert_eq!(msg.pet_urn, "urn:vox:pet:p1");
}

#[test]
fn bad_vapid_settings_are_refused() {
    assert!(Vapid::new("not a key", "https://vox.pet").is_err());
    assert!(Vapid::new(&Vapid::generate(), "vox.pet").is_err());
}

async fn call(state: &Arc<State>, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("x-dev-user", "urn:vox:user:alice")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = router(state.clone()).oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn web_push_devices_must_be_real_subscriptions() {
    let state = State::open(
        ":memory:",
        Arc::new(|| AtomicI64::new(0).into_inner()),
        Auth::Dev,
    )
    .unwrap();
    let (s, v) = call(&state, Method::GET, "/v1/push", Value::Null).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        serde_json::from_value::<PushConfig>(v)
            .unwrap()
            .web_push_key,
        None
    );
    state.web_push_key.set("KEY".into()).unwrap();
    let (_, v) = call(&state, Method::GET, "/v1/push", Value::Null).await;
    assert_eq!(v["web_push_key"], "KEY");

    let (_, _, token) = browser();
    let ok = call(
        &state,
        Method::POST,
        "/v1/devices",
        json!({"platform": "web_push", "token": token}),
    )
    .await;
    assert_eq!(ok.0, StatusCode::NO_CONTENT);
    let evil = token.replace("fcm.googleapis.com", "169.254.169.254");
    let (s, v) = call(
        &state,
        Method::POST,
        "/v1/devices",
        json!({"platform": "web_push", "token": evil}),
    )
    .await;
    assert_eq!(
        (s, v["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad_device"))
    );
}
