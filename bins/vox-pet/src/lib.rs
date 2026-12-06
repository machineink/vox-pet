//! vox.pet API service.
//!
//! Owns pets, their snapshots and an action log, keyed by pet URN
//! (`urn:vox:pet:<id>`). Every rule comes from [`pet_core`]: this service
//! stores snapshots, applies actions with its own clock, and returns the
//! pet's status at that time. People are vox.directory URNs; nothing else
//! about a person is stored here.
//!
//! The OpenAPI document is generated from these types ([`ApiDoc`]) and
//! checked into `api/openapi.json`; clients are generated from it.

#![forbid(unsafe_code)]

pub mod api;
pub mod auth;
pub mod db;
pub mod push;
pub mod reminders;

use std::sync::{Arc, Mutex};

use pet_core::Millis;

pub use api::{ApiDoc, router};
pub use auth::Auth;

/// Source of server time. Tests pass a fixed clock.
pub type Clock = Arc<dyn Fn() -> Millis + Send + Sync>;

/// The system clock, in Unix milliseconds.
pub fn system_clock() -> Clock {
    Arc::new(|| {
        let d = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock is after 1970");
        Millis::try_from(d.as_millis()).expect("time fits in i64 milliseconds")
    })
}

/// Shared state of the service.
pub struct State {
    /// The database. One connection behind a lock: alpha traffic is small and
    /// every write is a short read-modify-write, so serializing them keeps
    /// actions atomic.
    pub db: Mutex<rusqlite::Connection>,
    /// Server time.
    pub clock: Clock,
    /// How callers are identified.
    pub auth: Auth,
    /// The VAPID public key browsers subscribe with, when web push is on.
    pub web_push_key: std::sync::OnceLock<String>,
}

impl State {
    /// Opens (or creates) the database at `path` (`:memory:` for tests).
    pub fn open(path: &str, clock: Clock, auth: Auth) -> Result<Arc<State>, rusqlite::Error> {
        let conn = rusqlite::Connection::open(path)?;
        db::migrate(&conn)?;
        Ok(Arc::new(State {
            db: Mutex::new(conn),
            clock,
            auth,
            web_push_key: std::sync::OnceLock::new(),
        }))
    }
}
