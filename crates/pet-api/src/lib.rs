//! The vox.pet API's request and response types, shared by the server
//! (`bins/vox-pet`, which also derives the OpenAPI document from them) and the
//! web app (TypeScript types through `pet-wasm`). Swift and Kotlin clients
//! decode the same JSON.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use pet_core::{Action, ActionError, Millis, Pet, Species, Status};
use serde::{Deserialize, Serialize};

/// Pets one person may own during alpha.
pub const MAX_PETS_PER_OWNER: u32 = 3;

/// Longest pet name, in characters.
pub const MAX_NAME_CHARS: usize = 24;

/// Species available in alpha. Placeholder ids until the species packs exist.
pub const STARTER_SPECIES: [&str; 3] = ["sprout", "ember", "ripple"];

/// Where a pet's name is in moderation. Names are private to the owner until
/// approved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[serde(rename_all = "snake_case")]
pub enum NameState {
    /// Waiting for the moderation agent.
    Pending,
    /// Approved: may be shown publicly.
    Approved,
    /// Rejected: shown to the owner with a prompt to rename.
    Rejected,
}

/// Body of an error response.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct ErrorBody {
    /// Stable code, such as `not_found` or `pet_limit`.
    pub error: String,
    /// Human-readable detail.
    pub message: String,
}

/// Body of a 409 when a care action is refused.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct ActionRefused {
    /// Always `action_refused`.
    pub error: String,
    /// Why, as pet-core decided.
    pub refused: ActionError,
    /// The pet now, so the client can correct its prediction.
    pub pet: PetView,
}

/// A pet as the API returns it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct PetView {
    /// `urn:vox:pet:<id>`.
    pub urn: String,
    /// Id used in paths.
    pub id: String,
    /// The owner's name for the pet.
    pub name: String,
    /// Moderation state of the name.
    pub name_state: NameState,
    /// Species pack id.
    pub species: String,
    /// When it was adopted.
    pub adopted_at: Millis,
    /// The stored snapshot. Clients project it with pet-core to animate
    /// between requests.
    pub snapshot: Pet,
    /// The pet at `server_time`.
    pub status: Status,
    /// The server's clock when this was produced. Clients use it to correct
    /// their own clock offset.
    pub server_time: Millis,
}

/// A species and its rules.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct SpeciesList {
    /// Every species available to adopt.
    pub species: Vec<Species>,
}

/// The caller's pets.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct PetList {
    /// Oldest first.
    pub pets: Vec<PetView>,
}

/// Adoption request.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct Adopt {
    /// Species pack id, from `/v1/species`.
    pub species: String,
    /// 1 to 24 characters. Private until the moderation agent approves it.
    pub name: String,
}

/// A care action request.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct Act {
    /// The action.
    pub action: Action,
}

/// Most reminders one person gets in any 24 hours.
pub const MAX_REMINDERS_PER_DAY: u32 = 2;

/// A reminder is due when a stat drops below this (milli-points).
pub const REMINDER_BELOW: u32 = 30_000;

/// Where a device gets notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub enum Platform {
    /// Apple Push Notification service (iOS, watchOS).
    Apns,
    /// Firebase Cloud Messaging (Android).
    Fcm,
    /// Web Push (the installed web app). The token is the subscription JSON.
    WebPush,
}

impl Platform {
    /// Storage form.
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Apns => "apns",
            Platform::Fcm => "fcm",
            Platform::WebPush => "web_push",
        }
    }

    /// Parses the storage form.
    pub fn parse(s: &str) -> Option<Platform> {
        match s {
            "apns" => Some(Platform::Apns),
            "fcm" => Some(Platform::Fcm),
            "web_push" => Some(Platform::WebPush),
            _ => None,
        }
    }
}

/// A device to notify. Registering one is the person's consent to reminders on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct Device {
    /// Push service.
    pub platform: Platform,
    /// The push service's token for this app on this device (at most 4096 bytes).
    pub token: String,
}

/// Longest device token accepted, in bytes.
pub const MAX_DEVICE_TOKEN: usize = 4096;

/// When and whether to send reminders. Times are minutes after local midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
pub struct ReminderPrefs {
    /// Reminders on or off.
    pub enabled: bool,
    /// Start of quiet hours (0..1440). Equal to `quiet_end` means no quiet hours.
    pub quiet_start: u16,
    /// End of quiet hours (0..1440). May be before `quiet_start` (overnight).
    pub quiet_end: u16,
    /// The person's offset from UTC in minutes, such as -300 for New York in winter.
    pub utc_offset_minutes: i16,
}

impl Default for ReminderPrefs {
    /// On, quiet from 21:00 to 08:00, UTC until the app sends the real offset.
    fn default() -> Self {
        ReminderPrefs {
            enabled: true,
            quiet_start: 21 * 60,
            quiet_end: 8 * 60,
            utc_offset_minutes: 0,
        }
    }
}

impl ReminderPrefs {
    /// Whether the values are in range.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.quiet_start >= 1440 || self.quiet_end >= 1440 {
            return Err("quiet hours are minutes after midnight, 0 to 1439");
        }
        if !(-14 * 60..=14 * 60).contains(&self.utc_offset_minutes) {
            return Err("utc_offset_minutes is -840 to 840");
        }
        Ok(())
    }

    /// Whether `now` (Unix ms) falls in quiet hours for this person.
    pub fn is_quiet(&self, now: Millis) -> bool {
        if self.quiet_start == self.quiet_end {
            return false;
        }
        let minute = (now.div_euclid(60_000) + i64::from(self.utc_offset_minutes)).rem_euclid(1440);
        let (s, e) = (i64::from(self.quiet_start), i64::from(self.quiet_end));
        if s < e {
            (s..e).contains(&minute)
        } else {
            minute >= s || minute < e
        }
    }
}

impl NameState {
    /// Storage form.
    pub fn as_str(self) -> &'static str {
        match self {
            NameState::Pending => "pending",
            NameState::Approved => "approved",
            NameState::Rejected => "rejected",
        }
    }

    /// Parses the storage form; unknown values are pending.
    pub fn parse(s: &str) -> NameState {
        match s {
            "approved" => NameState::Approved,
            "rejected" => NameState::Rejected,
            _ => NameState::Pending,
        }
    }
}

/// Checks a pet name and returns it trimmed, or why it is not allowed.
/// The server and the apps run this same check. Moderation happens after.
pub fn check_name(name: &str) -> Result<String, &'static str> {
    let name = name.trim();
    let chars = name.chars().count();
    if chars == 0 || chars > MAX_NAME_CHARS {
        return Err("a name is 1 to 24 characters");
    }
    if name.chars().any(char::is_control) {
        return Err("a name cannot contain control characters");
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(check_name("  Pip "), Ok("Pip".into()));
        assert!(check_name("").is_err());
        assert!(check_name("a\u{7}").is_err());
        assert_eq!(
            check_name(&"Ä".repeat(MAX_NAME_CHARS)).map(|n| n.chars().count()),
            Ok(MAX_NAME_CHARS)
        );
        assert!(check_name(&"a".repeat(MAX_NAME_CHARS + 1)).is_err());
        // The message states the limit; keep them in step.
        assert_eq!(MAX_NAME_CHARS, 24);
    }

    #[test]
    fn quiet_hours() {
        const MIN: Millis = 60_000;
        let day = 1_800_000_000_000 - 1_800_000_000_000 % (1440 * MIN); // a UTC midnight
        let p = ReminderPrefs::default(); // 21:00 to 08:00 UTC
        assert!(p.is_quiet(day + 7 * 60 * MIN + 59 * MIN));
        assert!(!p.is_quiet(day + 8 * 60 * MIN));
        assert!(!p.is_quiet(day + 20 * 60 * MIN + 59 * MIN));
        assert!(p.is_quiet(day + 21 * 60 * MIN));
        // New York (UTC-5): 13:00 UTC is 08:00 there.
        let ny = ReminderPrefs {
            utc_offset_minutes: -300,
            ..p
        };
        assert!(ny.is_quiet(day + 12 * 60 * MIN + 59 * MIN));
        assert!(!ny.is_quiet(day + 13 * 60 * MIN));
        // Daytime window, and none.
        let day_quiet = ReminderPrefs {
            quiet_start: 9 * 60,
            quiet_end: 17 * 60,
            ..p
        };
        assert!(
            day_quiet.is_quiet(day + 12 * 60 * MIN) && !day_quiet.is_quiet(day + 18 * 60 * MIN)
        );
        assert!(
            !ReminderPrefs {
                quiet_start: 0,
                quiet_end: 0,
                ..p
            }
            .is_quiet(day)
        );
        assert!(
            ReminderPrefs {
                quiet_start: 1440,
                ..p
            }
            .check()
            .is_err()
        );
        assert!(
            ReminderPrefs {
                utc_offset_minutes: 900,
                ..p
            }
            .check()
            .is_err()
        );
    }
}
