use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use pet_api::{Device, Platform, REMINDER_BELOW, ReminderPrefs};
use pet_core::{HOUR, MINUTE, Millis, Pet, Species, Stat};
use serde_json::{Value, json};
use tower::ServiceExt;
use vox_pet::reminders::{Decision, Notifier, Reminder, STALE_AFTER, SendError, decide, tick};
use vox_pet::{Auth, State, router};

/// A UTC noon, so default quiet hours (21:00 to 08:00 UTC) are not in the way.
const NOON: Millis = 1_800_000_000_000 - 1_800_000_000_000 % (24 * HOUR) + 12 * HOUR;
const ALICE: &str = "urn:vox:user:alice";

fn sprout() -> Species {
    Species::starter("sprout")
}

/// A hatched pet with full stats at `at`.
fn hatched(at: Millis) -> Pet {
    Pet {
        growth: sprout().stage_growth.egg,
        ..Pet::adopt(at)
    }
}

/// Food (5 points an hour) falls below 30 after exactly 14 h plus a hair.
fn food_crossing(from: Millis) -> Millis {
    hatched(from)
        .next_below(&sprout(), REMINDER_BELOW, from)
        .unwrap()
}

#[test]
fn decide_sends_once_per_crossing() {
    let s = sprout();
    let p = hatched(NOON);
    let prefs = ReminderPrefs {
        quiet_start: 0,
        quiet_end: 0,
        ..Default::default()
    };
    let crossing = food_crossing(NOON);
    assert_eq!(
        decide(&p, &s, &prefs, crossing - 1, |_| false, 0),
        Decision::Nothing
    );
    assert_eq!(
        decide(&p, &s, &prefs, crossing, |_| false, 0),
        Decision::Send {
            crossing,
            stat: Stat::Food
        }
    );
    assert_eq!(
        decide(&p, &s, &prefs, crossing + HOUR, |c| c == crossing, 0),
        Decision::Nothing
    );
}

#[test]
fn decide_holds_for_quiet_hours_cap_and_off() {
    let s = sprout();
    let p = hatched(NOON);
    let crossing = food_crossing(NOON);
    let open = ReminderPrefs {
        quiet_start: 0,
        quiet_end: 0,
        ..Default::default()
    };
    // Crossing lands around 02:00 UTC: inside the default quiet hours.
    assert_eq!(
        decide(&p, &s, &ReminderPrefs::default(), crossing, |_| false, 0),
        Decision::Hold
    );
    assert_eq!(
        decide(&p, &s, &open, crossing, |_| false, 2),
        Decision::Hold
    );
    assert_eq!(
        decide(
            &p,
            &s,
            &ReminderPrefs {
                enabled: false,
                ..open
            },
            crossing,
            |_| false,
            0
        ),
        Decision::Hold
    );
    // Held until quiet hours end, then sent.
    let morning = crossing - crossing % (24 * HOUR) + 8 * HOUR;
    assert!(matches!(
        decide(&p, &s, &ReminderPrefs::default(), morning, |_| false, 0),
        Decision::Send { .. }
    ));
    // Too old: let go.
    assert_eq!(
        decide(&p, &s, &open, crossing + STALE_AFTER + 1, |_| false, 0),
        Decision::Nothing
    );
}

#[test]
fn decide_ignores_eggs_until_they_hatch() {
    let s = sprout();
    let egg = Pet::adopt(NOON);
    let open = ReminderPrefs {
        quiet_start: 0,
        quiet_end: 0,
        ..Default::default()
    };
    let crossing = food_crossing(NOON) + s.stage_growth.egg;
    assert_eq!(
        decide(&egg, &s, &open, crossing - 1, |_| false, 0),
        Decision::Nothing
    );
    assert!(matches!(
        decide(&egg, &s, &open, crossing, |_| false, 0),
        Decision::Send { .. }
    ));
}

#[derive(Default)]
struct Collect {
    sent: Mutex<Vec<(Device, Reminder)>>,
    gone: Mutex<Vec<String>>,
}

impl Notifier for Collect {
    async fn send(&self, device: &Device, reminder: &Reminder) -> Result<(), SendError> {
        if self.gone.lock().unwrap().contains(&device.token) {
            return Err(SendError::Gone);
        }
        self.sent
            .lock()
            .unwrap()
            .push((device.clone(), reminder.clone()));
        Ok(())
    }
}

struct World {
    state: Arc<State>,
    now: Arc<AtomicI64>,
    out: Arc<Collect>,
}

impl World {
    fn new() -> Self {
        let now = Arc::new(AtomicI64::new(NOON));
        let n = now.clone();
        let state = State::open(
            ":memory:",
            Arc::new(move || n.load(Ordering::SeqCst)),
            Auth::Dev,
        )
        .unwrap();
        World {
            state,
            now,
            out: Arc::default(),
        }
    }

    fn set(&self, t: Millis) {
        self.now.store(t, Ordering::SeqCst);
    }

    async fn call(&self, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header("x-dev-user", ALICE)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let res = router(self.state.clone()).oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            if bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&bytes).unwrap()
            },
        )
    }

    async fn tick(&self) -> usize {
        tick(&self.state, &*self.out).await.unwrap()
    }
}

#[tokio::test]
async fn reminders_reach_registered_devices_once_and_respect_the_cap() {
    let w = World::new();
    let (s, _) = w
        .call(
            Method::PUT,
            "/v1/me/reminders",
            json!({"enabled": true, "quiet_start": 0, "quiet_end": 0, "utc_offset_minutes": -300}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let phone = json!({"platform": "apns", "token": "phone"});
    assert_eq!(
        w.call(Method::POST, "/v1/devices", phone.clone()).await.0,
        StatusCode::NO_CONTENT
    );
    for name in ["Pip", "Rex", "Ash"] {
        let (s, v) = w
            .call(
                Method::POST,
                "/v1/pets",
                json!({"species": "sprout", "name": name}),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
    }

    // Eggs hatch after 12 h, food crosses 14 h later.
    let crossing = food_crossing(NOON) + sprout().stage_growth.egg;
    w.set(crossing - MINUTE);
    assert_eq!(w.tick().await, 0);
    w.set(crossing);
    // Three pets cross at once; the daily cap allows two.
    assert_eq!(w.tick().await, 2);
    assert_eq!(w.tick().await, 0, "each crossing is reminded once");
    {
        let sent = w.out.sent.lock().unwrap();
        assert_eq!(
            sent[0].0,
            Device {
                platform: Platform::Apns,
                token: "phone".into()
            }
        );
        assert_eq!(sent[0].1.title, "Pip is hungry");
        assert!(sent[0].1.pet_urn.starts_with("urn:vox:pet:"));
    }
    // The third waits out the 24-hour window, but by then its crossing is stale.
    w.set(crossing + 24 * HOUR + MINUTE);
    assert_eq!(w.tick().await, 0);
}

#[tokio::test]
async fn devices_can_be_removed_and_gone_devices_are_forgotten() {
    let w = World::new();
    w.call(
        Method::PUT,
        "/v1/me/reminders",
        json!({"enabled": true, "quiet_start": 0, "quiet_end": 0, "utc_offset_minutes": 0}),
    )
    .await;
    let a = json!({"platform": "fcm", "token": "a"});
    let b = json!({"platform": "web_push", "token": "b"});
    w.call(Method::POST, "/v1/devices", a.clone()).await;
    w.call(Method::POST, "/v1/devices", b.clone()).await;
    assert_eq!(
        w.call(Method::DELETE, "/v1/devices", b.clone()).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        w.call(Method::DELETE, "/v1/devices", b).await.0,
        StatusCode::NOT_FOUND
    );
    w.call(
        Method::POST,
        "/v1/pets",
        json!({"species": "sprout", "name": "Pip"}),
    )
    .await;

    w.out.gone.lock().unwrap().push("a".into());
    w.set(food_crossing(NOON) + sprout().stage_growth.egg);
    assert_eq!(w.tick().await, 0);
    let left = vox_pet::db::devices(&w.state.db.lock().unwrap(), ALICE).unwrap();
    assert!(
        left.is_empty(),
        "a device the push service reports gone is removed"
    );
}

#[tokio::test]
async fn prefs_are_validated_and_erased_with_the_account() {
    let w = World::new();
    let (s, v) = w.call(Method::GET, "/v1/me/reminders", Value::Null).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        serde_json::from_value::<ReminderPrefs>(v).unwrap(),
        ReminderPrefs::default()
    );
    let (s, v) = w
        .call(
            Method::PUT,
            "/v1/me/reminders",
            json!({"enabled": true, "quiet_start": 1440, "quiet_end": 0, "utc_offset_minutes": 0}),
        )
        .await;
    assert_eq!(
        (s, v["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad_prefs"))
    );
    let (s, _) = w
        .call(
            Method::POST,
            "/v1/devices",
            json!({"platform": "apns", "token": ""}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    w.call(
        Method::PUT,
        "/v1/me/reminders",
        json!({"enabled": false, "quiet_start": 0, "quiet_end": 0, "utc_offset_minutes": 0}),
    )
    .await;
    w.call(
        Method::POST,
        "/v1/devices",
        json!({"platform": "apns", "token": "t"}),
    )
    .await;
    assert_eq!(
        w.call(Method::DELETE, "/v1/me", Value::Null).await.0,
        StatusCode::NO_CONTENT
    );
    let db = w.state.db.lock().unwrap();
    assert!(vox_pet::db::devices(&db, ALICE).unwrap().is_empty());
    assert_eq!(
        vox_pet::db::reminder_prefs(&db, ALICE).unwrap(),
        ReminderPrefs::default()
    );
}
