//! Storage. Pets keep their latest [`pet_core::Pet`] snapshot as JSON; reads
//! project it with the server clock and never write.

use pet_core::{Action, Millis, Pet};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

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
         CREATE INDEX IF NOT EXISTS pet_actions_pet ON pet_actions(pet_id, at);",
    )
}

/// Where a pet's name is in moderation. Names are private to the owner until
/// approved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NameState {
    /// Waiting for the moderation agent.
    Pending,
    /// Approved: may be shown publicly.
    Approved,
    /// Rejected: shown to the owner with a prompt to rename.
    Rejected,
}

impl NameState {
    fn as_str(self) -> &'static str {
        match self {
            NameState::Pending => "pending",
            NameState::Approved => "approved",
            NameState::Rejected => "rejected",
        }
    }

    fn parse(s: &str) -> NameState {
        match s {
            "approved" => NameState::Approved,
            "rejected" => NameState::Rejected,
            _ => NameState::Pending,
        }
    }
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
        "SELECT {COLUMNS} FROM pets WHERE owner = ?1 ORDER BY adopted_at, id"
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
    db.execute("DELETE FROM pets WHERE owner = ?1", params![owner])
}

/// Number of logged actions for a pet (for tests and support).
pub fn action_count(db: &Connection, id: &str) -> rusqlite::Result<u32> {
    db.query_row(
        "SELECT COUNT(*) FROM pet_actions WHERE pet_id = ?1",
        params![id],
        |r| r.get(0),
    )
}
