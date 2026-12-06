//! "Your pet needs you" reminders.
//!
//! Every minute the scheduler looks at every pet (alpha scale). A pet needs a
//! reminder when one of its stats crossed [`REMINDER_BELOW`] since its last
//! snapshot. Each crossing is reminded once, a person gets at most
//! [`MAX_REMINDERS_PER_DAY`] in any 24 hours, nothing is sent in their quiet
//! hours (it waits until they end), and crossings older than
//! [`STALE_AFTER`] are let go rather than nagging about a pet left alone.
//!
//! The scan keeps no queue: whether a reminder is due is computed from the
//! stored snapshot and the record of reminders sent, so a restart loses
//! nothing and sends nothing twice.

use std::future::Future;
use std::sync::Arc;

use pet_api::{Device, MAX_REMINDERS_PER_DAY, REMINDER_BELOW, ReminderPrefs};
use pet_core::{HOUR, Millis, Pet, Species, Stat};

use crate::State;
use crate::db::{self, PetRow};

/// Crossings older than this are not reminded.
pub const STALE_AFTER: Millis = 24 * HOUR;

/// A reminder to deliver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reminder {
    /// Pet URN, for the app to open.
    pub pet_urn: String,
    /// Short title, such as "Pip is hungry".
    pub title: String,
    /// The stat that crossed.
    pub stat: Stat,
}

/// Delivers reminders. Implementations for APNs, FCM and Web Push come with
/// their keys; until then [`LogNotifier`] writes them to the log.
pub trait Notifier: Send + Sync + 'static {
    /// Sends one reminder to one device.
    fn send(
        &self,
        device: &Device,
        reminder: &Reminder,
    ) -> impl Future<Output = Result<(), SendError>> + Send;
}

/// Why a send failed.
#[derive(Debug, PartialEq, Eq)]
pub enum SendError {
    /// The push service says the device is gone: forget it.
    Gone,
    /// Anything else: try again on a later crossing.
    Failed(String),
}

/// Writes reminders to stderr.
pub struct LogNotifier;

impl Notifier for LogNotifier {
    async fn send(&self, device: &Device, reminder: &Reminder) -> Result<(), SendError> {
        eprintln!(
            "vox-pet: reminder via {} for {}: {}",
            device.platform.as_str(),
            reminder.pet_urn,
            reminder.title
        );
        Ok(())
    }
}

/// What to do about one pet now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Nothing is due.
    Nothing,
    /// Due, but held (quiet hours, daily cap, reminders off).
    Hold,
    /// Send a reminder about `stat`, which crossed at `crossing`.
    Send {
        /// When the stat crossed the threshold.
        crossing: Millis,
        /// Which stat.
        stat: Stat,
    },
}

/// Decides for one pet. Pure, so it is tested without a database.
pub fn decide(
    pet: &Pet,
    species: &Species,
    prefs: &ReminderPrefs,
    now: Millis,
    already_reminded: impl Fn(Millis) -> bool,
    sent_last_day: u32,
) -> Decision {
    let Some(crossing) = pet.next_below(species, REMINDER_BELOW, pet.updated_at) else {
        return Decision::Nothing;
    };
    if crossing > now || now - crossing > STALE_AFTER || already_reminded(crossing) {
        return Decision::Nothing;
    }
    if !prefs.enabled || prefs.is_quiet(now) || sent_last_day >= MAX_REMINDERS_PER_DAY {
        return Decision::Hold;
    }
    // The stat that crossed is the lowest one at the crossing.
    let at = pet.status(species, crossing).stats;
    let stat = Stat::ALL
        .into_iter()
        .min_by_key(|s| at.get(*s))
        .unwrap_or(Stat::Food);
    Decision::Send { crossing, stat }
}

/// The words for a reminder.
pub fn title(name: &str, stat: Stat) -> String {
    match stat {
        Stat::Food => format!("{name} is hungry"),
        Stat::Energy => format!("{name} is sleepy"),
        Stat::Hygiene => format!("{name} could use a wash"),
        Stat::Happiness => format!("{name} wants to play"),
    }
}

/// One pass over every pet. Returns how many reminders were sent.
pub async fn tick<N: Notifier>(state: &Arc<State>, notifier: &N) -> Result<usize, String> {
    let now = (state.clock)();
    // Decide under the database lock, deliver outside it.
    let due = with_db(state, move |conn| {
        let mut due: Vec<(PetRow, Stat, Millis, Vec<Device>)> = Vec::new();
        let mut owner_counts: std::collections::HashMap<String, u32> = Default::default();
        for row in db::all_pets(conn)? {
            let Some(species) = crate::api::species(&row.species) else {
                continue;
            };
            let prefs = db::reminder_prefs(conn, &row.owner)?;
            let sent = match owner_counts.get(&row.owner) {
                Some(n) => *n,
                None => db::reminders_since(conn, &row.owner, now - 24 * HOUR)?,
            };
            let reminded = |c: Millis| db::reminded(conn, &row.id, c).unwrap_or(true);
            if let Decision::Send { crossing, stat } =
                decide(&row.snapshot, &species, &prefs, now, reminded, sent)
            {
                let devices = db::devices(conn, &row.owner)?;
                // Recorded even without devices, so a device added later does
                // not get an old reminder.
                db::record_reminder(conn, &row.owner, &row.id, crossing, now)?;
                owner_counts.insert(row.owner.clone(), sent + 1);
                if !devices.is_empty() {
                    due.push((row, stat, crossing, devices));
                }
            } else {
                owner_counts.insert(row.owner.clone(), sent);
            }
        }
        Ok(due)
    })
    .await?;

    let mut sent = 0;
    for (row, stat, _crossing, devices) in due {
        let reminder = Reminder {
            pet_urn: format!("urn:vox:pet:{}", row.id),
            title: title(&row.name, stat),
            stat,
        };
        for device in devices {
            match notifier.send(&device, &reminder).await {
                Ok(()) => sent += 1,
                Err(SendError::Gone) => {
                    with_db(state, move |conn| db::forget_device(conn, &device)).await?;
                }
                Err(SendError::Failed(e)) => eprintln!(
                    "vox-pet: reminder to {} failed: {e}",
                    device.platform.as_str()
                ),
            }
        }
    }
    Ok(sent)
}

/// Runs [`tick`] every minute until the process ends.
pub async fn run<N: Notifier>(state: Arc<State>, notifier: N) {
    let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = tick(&state, &notifier).await {
            eprintln!("vox-pet: reminder pass failed: {e}");
        }
    }
}

async fn with_db<T: Send + 'static>(
    state: &Arc<State>,
    f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T> + Send + 'static,
) -> Result<T, String> {
    let state = state.clone();
    tokio::task::spawn_blocking(move || {
        let conn = state
            .db
            .lock()
            .map_err(|_| "database lock poisoned".to_string())?;
        f(&conn).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
