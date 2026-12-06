//! Storage. Pets keep their latest [`pet_core::Pet`] snapshot as JSON; reads
//! project it with the server clock and never write.

pub use pet_api::NameState;
use pet_core::{Action, Millis, Pet};
use rusqlite::{Connection, OptionalExtension, params};

/// How long the action log keeps entries.
pub const ACTION_LOG_DAYS: i64 = 90;

/// Creates or upgrades the schema.
pub fn migrate(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA busy_timeout = 5000;
         PRAGMA foreign_keys = ON;
         CREATE TABLE IF NOT EXISTS pets (
             id          TEXT PRIMARY KEY,
             owner       TEXT NOT NULL,
             species     TEXT NOT NULL,
             name        TEXT NOT NULL,
             name_state  TEXT NOT NULL,
             snapshot    TEXT NOT NULL,
             adopted_at  INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS pets_owner ON pets(owner);
         CREATE TABLE IF NOT EXISTS pet_actions (
             pet_id  TEXT NOT NULL REFERENCES pets(id) ON DELETE CASCADE,
             action  TEXT NOT NULL,
             at      INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS pet_actions_pet ON pet_actions(pet_id, at);
         CREATE TABLE IF NOT EXISTS devices (
             owner       TEXT NOT NULL,
             platform    TEXT NOT NULL,
             token       TEXT NOT NULL,
             added_at    INTEGER NOT NULL,
             PRIMARY KEY (platform, token)
         );
         CREATE INDEX IF NOT EXISTS devices_owner ON devices(owner);
         CREATE TABLE IF NOT EXISTS reminder_prefs (
             owner       TEXT PRIMARY KEY,
             prefs       TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS reminders_sent (
             owner       TEXT NOT NULL,
             pet_id      TEXT NOT NULL,
             crossing    INTEGER NOT NULL,
             at          INTEGER NOT NULL,
             PRIMARY KEY (pet_id, crossing)
         );
         CREATE INDEX IF NOT EXISTS reminders_sent_owner ON reminders_sent(owner, at);",
    )
}

/// A stored pet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PetRow {
    /// Random id; the URN is `urn:vox:pet:<id>`.
    pub id: String,
    /// Owner's user URN.
    pub owner: String,
    /// Species pack id.
    pub species: String,
    /// The name the owner chose.
    pub name: String,
    /// Moderation state of the name.
    pub name_state: NameState,
    /// Latest snapshot.
    pub snapshot: Pet,
    /// When it was adopted.
    pub adopted_at: Millis,
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PetRow> {
    let snapshot: String = r.get(5)?;
    let snapshot = serde_json::from_str(&snapshot).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(PetRow {
        id: r.get(0)?,
        owner: r.get(1)?,
        species: r.get(2)?,
        name: r.get(3)?,
        name_state: NameState::parse(&r.get::<_, String>(4)?),
        snapshot,
        adopted_at: r.get(6)?,
    })
}

const COLUMNS: &str = "id, owner, species, name, name_state, snapshot, adopted_at";

fn snapshot_json(p: &Pet) -> String {
    serde_json::to_string(p).expect("a pet snapshot always serializes")
}

/// Inserts a new pet.
pub fn insert(db: &Connection, pet: &PetRow) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO pets (id, owner, species, name, name_state, snapshot, adopted_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![pet.id, pet.owner, pet.species, pet.name, pet.name_state.as_str(), snapshot_json(&pet.snapshot), pet.adopted_at],
    )?;
    Ok(())
}

/// A pet by id, if `owner` owns it.
pub fn get_owned(db: &Connection, id: &str, owner: &str) -> rusqlite::Result<Option<PetRow>> {
    db.query_row(
        &format!("SELECT {COLUMNS} FROM pets WHERE id = ?1 AND owner = ?2"),
        params![id, owner],
        row,
    )
    .optional()
}

/// All of `owner`'s pets, oldest first.
pub fn list_owned(db: &Connection, owner: &str) -> rusqlite::Result<Vec<PetRow>> {
    let mut stmt = db.prepare(&format!(
        "SELECT {COLUMNS} FROM pets WHERE owner = ?1 ORDER BY adopted_at, rowid"
    ))?;
    stmt.query_map(params![owner], row)?.collect()
}

/// How many pets `owner` has.
pub fn count_owned(db: &Connection, owner: &str) -> rusqlite::Result<u32> {
    db.query_row(
        "SELECT COUNT(*) FROM pets WHERE owner = ?1",
        params![owner],
        |r| r.get(0),
    )
}

/// Stores a new snapshot after `action` at `at`, logs it, and prunes the log.
pub fn save_action(
    db: &Connection,
    id: &str,
    snapshot: &Pet,
    action: Action,
    at: Millis,
) -> rusqlite::Result<()> {
    let action = serde_json::to_value(action).expect("actions serialize");
    let action = action.as_str().expect("actions serialize as strings");
    db.execute(
        "UPDATE pets SET snapshot = ?1 WHERE id = ?2",
        params![snapshot_json(snapshot), id],
    )?;
    db.execute(
        "INSERT INTO pet_actions (pet_id, action, at) VALUES (?1, ?2, ?3)",
        params![id, action, at],
    )?;
    let cutoff = at - ACTION_LOG_DAYS * 24 * pet_core::HOUR;
    db.execute(
        "DELETE FROM pet_actions WHERE pet_id = ?1 AND at < ?2",
        params![id, cutoff],
    )?;
    Ok(())
}

/// Deletes everything stored for `owner`. Returns how many pets were removed.
pub fn delete_owner(db: &Connection, owner: &str) -> rusqlite::Result<usize> {
    db.execute("DELETE FROM devices WHERE owner = ?1", params![owner])?;
    db.execute(
        "DELETE FROM reminder_prefs WHERE owner = ?1",
        params![owner],
    )?;
    db.execute(
        "DELETE FROM reminders_sent WHERE owner = ?1",
        params![owner],
    )?;
    db.execute("DELETE FROM pets WHERE owner = ?1", params![owner])
}

/// Every pet, for the reminder scan (alpha scale: a few hundred).
pub fn all_pets(db: &Connection) -> rusqlite::Result<Vec<PetRow>> {
    let mut stmt = db.prepare(&format!(
        "SELECT {COLUMNS} FROM pets ORDER BY owner, adopted_at, rowid"
    ))?;
    stmt.query_map([], row)?.collect()
}

/// Registers a device for `owner`. A token moves to the newest owner that
/// registers it (a shared or reset device).
pub fn add_device(
    db: &Connection,
    owner: &str,
    device: &pet_api::Device,
    now: Millis,
) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO devices (owner, platform, token, added_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (platform, token) DO UPDATE SET owner = excluded.owner, added_at = excluded.added_at",
        params![owner, device.platform.as_str(), device.token, now],
    )?;
    Ok(())
}

/// Removes one of `owner`'s devices. Returns whether it existed.
pub fn remove_device(
    db: &Connection,
    owner: &str,
    device: &pet_api::Device,
) -> rusqlite::Result<bool> {
    let n = db.execute(
        "DELETE FROM devices WHERE owner = ?1 AND platform = ?2 AND token = ?3",
        params![owner, device.platform.as_str(), device.token],
    )?;
    Ok(n > 0)
}

/// Removes a device the push service reports as gone.
pub fn forget_device(db: &Connection, device: &pet_api::Device) -> rusqlite::Result<()> {
    db.execute(
        "DELETE FROM devices WHERE platform = ?1 AND token = ?2",
        params![device.platform.as_str(), device.token],
    )?;
    Ok(())
}

/// `owner`'s devices.
pub fn devices(db: &Connection, owner: &str) -> rusqlite::Result<Vec<pet_api::Device>> {
    let mut stmt =
        db.prepare("SELECT platform, token FROM devices WHERE owner = ?1 ORDER BY added_at")?;
    let rows = stmt.query_map(params![owner], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for r in rows {
        let (platform, token) = r?;
        if let Some(platform) = pet_api::Platform::parse(&platform) {
            out.push(pet_api::Device { platform, token });
        }
    }
    Ok(out)
}

/// `owner`'s reminder settings, or the defaults.
pub fn reminder_prefs(db: &Connection, owner: &str) -> rusqlite::Result<pet_api::ReminderPrefs> {
    let stored: Option<String> = db
        .query_row(
            "SELECT prefs FROM reminder_prefs WHERE owner = ?1",
            params![owner],
            |r| r.get(0),
        )
        .optional()?;
    Ok(stored
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

/// Saves `owner`'s reminder settings.
pub fn set_reminder_prefs(
    db: &Connection,
    owner: &str,
    prefs: &pet_api::ReminderPrefs,
) -> rusqlite::Result<()> {
    let json = serde_json::to_string(prefs).expect("prefs serialize");
    db.execute(
        "INSERT INTO reminder_prefs (owner, prefs) VALUES (?1, ?2) ON CONFLICT (owner) DO UPDATE SET prefs = excluded.prefs",
        params![owner, json],
    )?;
    Ok(())
}

/// Whether a reminder was already sent for this pet's stat crossing at `crossing`.
pub fn reminded(db: &Connection, pet_id: &str, crossing: Millis) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT COUNT(*) FROM reminders_sent WHERE pet_id = ?1 AND crossing = ?2",
        params![pet_id, crossing],
        |r| r.get::<_, u32>(0),
    )
    .map(|n| n > 0)
}

/// Reminders sent to `owner` since `since`.
pub fn reminders_since(db: &Connection, owner: &str, since: Millis) -> rusqlite::Result<u32> {
    db.query_row(
        "SELECT COUNT(*) FROM reminders_sent WHERE owner = ?1 AND at >= ?2",
        params![owner, since],
        |r| r.get(0),
    )
}

/// Records a reminder and prunes records older than three days.
pub fn record_reminder(
    db: &Connection,
    owner: &str,
    pet_id: &str,
    crossing: Millis,
    at: Millis,
) -> rusqlite::Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO reminders_sent (owner, pet_id, crossing, at) VALUES (?1, ?2, ?3, ?4)",
        params![owner, pet_id, crossing, at],
    )?;
    db.execute(
        "DELETE FROM reminders_sent WHERE at < ?1",
        params![at - 3 * 24 * pet_core::HOUR],
    )?;
    Ok(())
}

/// Number of logged actions for a pet (for tests and support).
pub fn action_count(db: &Connection, id: &str) -> rusqlite::Result<u32> {
    db.query_row(
        "SELECT COUNT(*) FROM pet_actions WHERE pet_id = ?1",
        params![id],
        |r| r.get(0),
    )
}
