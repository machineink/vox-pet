use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use pet_core::{HOUR, MINUTE, Millis, Mood, Stage};
use serde_json::{Value, json};
use tower::ServiceExt;
use utoipa::OpenApi;
use vox_pet::{ApiDoc, Auth, State, router};

const T0: Millis = 1_800_000_000_000;
const ALICE: &str = "urn:vox:user:alice";
const BOB: &str = "urn:vox:user:bob";

struct Harness {
    state: Arc<State>,
    now: Arc<AtomicI64>,
}

impl Harness {
    fn new(auth: Auth) -> Self {
        let now = Arc::new(AtomicI64::new(T0));
        let clock_now = now.clone();
        let state = State::open(
            ":memory:",
            Arc::new(move || clock_now.load(Ordering::SeqCst)),
            auth,
        )
        .unwrap();
        Harness { state, now }
    }

    fn dev() -> Self {
        Self::new(Auth::Dev)
    }

    fn advance(&self, by: Millis) {
        self.now.fetch_add(by, Ordering::SeqCst);
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        user: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(u) = user {
            req = req.header("x-dev-user", u);
        }
        let req = match body {
            Some(b) => req
                .header("content-type", "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = router(self.state.clone()).oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()))
        };
        (status, value)
    }

    async fn adopt(&self, user: &str, name: &str) -> Value {
        let (s, v) = self
            .call(
                Method::POST,
                "/v1/pets",
                Some(user),
                Some(json!({"species": "sprout", "name": name})),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
        v
    }

    async fn act(&self, user: &str, id: &str, action: &str) -> (StatusCode, Value) {
        self.call(
            Method::POST,
            &format!("/v1/pets/{id}/actions"),
            Some(user),
            Some(json!({"action": action})),
        )
        .await
    }
}

#[tokio::test]
async fn health_needs_no_caller() {
    let h = Harness::new(directory());
    let (s, v) = h.call(Method::GET, "/v1/health", None, None).await;
    assert_eq!((s, v), (StatusCode::OK, json!("ok")));
}

#[tokio::test]
async fn directory_auth_refuses_the_dev_header() {
    let h = Harness::new(directory());
    let (s, v) = h.call(Method::GET, "/v1/pets", Some(ALICE), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(v["error"], "unauthorized");
}

#[tokio::test]
async fn dev_auth_needs_a_user_urn() {
    let h = Harness::dev();
    assert_eq!(
        h.call(Method::GET, "/v1/pets", None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.call(Method::GET, "/v1/pets", Some("alice"), None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.call(Method::GET, "/v1/pets", Some("urn:vox:user:a b"), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.call(Method::GET, "/v1/pets", Some(ALICE), None).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn species_lists_rules() {
    let h = Harness::dev();
    let (s, v) = h.call(Method::GET, "/v1/species", Some(ALICE), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["species"].as_array().unwrap().len(), 3);
    assert!(v["species"][0]["decay_per_hour"]["food"].is_u64());
}

#[tokio::test]
async fn adopt_returns_an_egg_with_a_pending_name() {
    let h = Harness::dev();
    let v = h.adopt(ALICE, "  Pip  ").await;
    assert_eq!(v["name"], "Pip");
    assert_eq!(v["name_state"], "pending");
    assert_eq!(v["status"]["stage"], "egg");
    assert_eq!(v["server_time"], T0);
    let id = v["id"].as_str().unwrap();
    assert_eq!(id.len(), 32);
    assert_eq!(v["urn"], format!("urn:vox:pet:{id}"));
}

#[tokio::test]
async fn adopt_checks_species_name_and_limit() {
    let h = Harness::dev();
    let bad = |species: &str, name: &str| json!({"species": species, "name": name});
    let (s, v) = h
        .call(
            Method::POST,
            "/v1/pets",
            Some(ALICE),
            Some(bad("dragon", "Pip")),
        )
        .await;
    assert_eq!(
        (s, v["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("unknown_species"))
    );
    for name in ["", "   ", "abcdefghijklmnopqrstuvwxy", "a\nb"] {
        let (s, v) = h
            .call(
                Method::POST,
                "/v1/pets",
                Some(ALICE),
                Some(bad("sprout", name)),
            )
            .await;
        assert_eq!(
            (s, v["error"].as_str()),
            (StatusCode::BAD_REQUEST, Some("bad_name")),
            "{name:?}"
        );
    }
    // 24 characters, counted as characters not bytes.
    h.adopt(ALICE, "ÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄ").await;
    h.adopt(ALICE, "Two").await;
    h.adopt(ALICE, "Three").await;
    let (s, v) = h
        .call(
            Method::POST,
            "/v1/pets",
            Some(ALICE),
            Some(bad("sprout", "Four")),
        )
        .await;
    assert_eq!(
        (s, v["error"].as_str()),
        (StatusCode::CONFLICT, Some("pet_limit"))
    );
    // The limit is per owner.
    h.adopt(BOB, "Bob's").await;
}

#[tokio::test]
async fn pets_are_private_to_their_owner() {
    let h = Harness::dev();
    let id = h.adopt(ALICE, "Pip").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, _) = h
        .call(Method::GET, &format!("/v1/pets/{id}"), Some(BOB), None)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = h.act(BOB, &id, "pet").await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, list) = h.call(Method::GET, "/v1/pets", Some(BOB), None).await;
    assert_eq!(list["pets"], json!([]));
    let (s, v) = h
        .call(Method::GET, &format!("/v1/pets/{id}"), Some(ALICE), None)
        .await;
    assert_eq!((s, v["name"].as_str()), (StatusCode::OK, Some("Pip")));
}

#[tokio::test]
async fn actions_follow_pet_core_rules_on_server_time() {
    let h = Harness::dev();
    let id = h.adopt(ALICE, "Pip").await["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // An egg cannot eat; the refusal carries the pet so clients can correct.
    let (s, v) = h.act(ALICE, &id, "feed").await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(v["refused"], json!({"reason": "not_available"}));
    assert_eq!(v["pet"]["id"], id.as_str());

    let (s, v) = h.act(ALICE, &id, "pet").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["status"]["bond"], 1_000);

    h.advance(MINUTE);
    let (s, v) = h.act(ALICE, &id, "pet").await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(
        v["refused"],
        json!({"reason": "cooldown", "ready_at": T0 + 5 * MINUTE})
    );

    // Hatch, let it get hungry, feed it.
    h.advance(12 * HOUR + 4 * HOUR);
    let (_, v) = h
        .call(Method::GET, &format!("/v1/pets/{id}"), Some(ALICE), None)
        .await;
    assert_eq!(v["status"]["stage"], "baby");
    let hungry = v["status"]["stats"]["food"].as_u64().unwrap();
    assert!(hungry < 100_000);
    let (s, v) = h.act(ALICE, &id, "feed").await;
    assert_eq!(s, StatusCode::OK);
    assert!(v["status"]["stats"]["food"].as_u64().unwrap() > hungry);
    assert_eq!(v["snapshot"]["updated_at"], v["server_time"]);

    let logged = vox_pet::db::action_count(&h.state.db.lock().unwrap(), &id).unwrap();
    assert_eq!(logged, 2);
}

#[tokio::test]
async fn reading_never_writes_and_pets_go_dormant_not_dead() {
    let h = Harness::dev();
    let v = h.adopt(ALICE, "Pip").await;
    let id = v["id"].as_str().unwrap().to_owned();
    h.advance(30 * 24 * HOUR);
    let (_, v) = h
        .call(Method::GET, &format!("/v1/pets/{id}"), Some(ALICE), None)
        .await;
    assert_eq!(
        v["snapshot"]["updated_at"], T0,
        "a read must not store a snapshot"
    );
    let status: pet_core::Status = serde_json::from_value(v["status"].clone()).unwrap();
    assert_eq!(status.mood, Mood::Dormant);
    assert_ne!(status.stage, Stage::Adult, "dormant pets stop growing");

    let (s, v) = h.act(ALICE, &id, "feed").await;
    assert_eq!(s, StatusCode::OK);
    assert_ne!(v["status"]["mood"], "dormant");
}

#[tokio::test]
async fn delete_me_erases_only_the_callers_data() {
    let h = Harness::dev();
    let id = h.adopt(ALICE, "Pip").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    h.act(ALICE, &id, "pet").await;
    h.adopt(BOB, "Rex").await;

    let (s, _) = h.call(Method::DELETE, "/v1/me", Some(ALICE), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, list) = h.call(Method::GET, "/v1/pets", Some(ALICE), None).await;
    assert_eq!(list["pets"], json!([]));
    assert_eq!(
        vox_pet::db::action_count(&h.state.db.lock().unwrap(), &id).unwrap(),
        0
    );
    let (_, list) = h.call(Method::GET, "/v1/pets", Some(BOB), None).await;
    assert_eq!(list["pets"].as_array().unwrap().len(), 1);
}

/// `api/openapi.json` is generated; this fails when it is out of date.
/// Refresh with `cargo run -p vox-pet -- --openapi > api/openapi.json`.
#[test]
fn openapi_document_is_up_to_date() {
    let generated = ApiDoc::openapi().to_pretty_json().unwrap();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/openapi.json");
    let committed = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        committed.trim_end() == generated.trim_end(),
        "api/openapi.json is stale: run `cargo run -p vox-pet -- --openapi > api/openapi.json`"
    );
}

/// Directory sign-in with no keys: every token is refused.
fn directory() -> Auth {
    Auth::Directory(Arc::new(
        vox_pet::auth::Directory::with_jwks(
            "https://vox.directory",
            "https://vox.pet/v1",
            r#"{"keys":[]}"#,
        )
        .unwrap(),
    ))
}
