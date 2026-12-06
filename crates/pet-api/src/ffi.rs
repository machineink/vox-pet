//! The API's JSON for Swift and Kotlin. The apps read and write request and
//! response bodies through these functions, so the wire format has one
//! implementation: the serde attributes on the types in this crate.

use crate::{
    Act, ActionRefused, Adopt, Device, ErrorBody, PetList, PetView, PushConfig, PushMessage,
    ReminderPrefs, SpeciesList, check_name,
};
use pet_core::{ActionError, Millis};

/// A body that is not what the API sends.
#[derive(Debug, uniffi::Error)]
pub enum JsonError {
    /// The JSON does not match the type.
    Malformed {
        /// serde's description, for logs.
        detail: String,
    },
}

impl core::fmt::Display for JsonError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            JsonError::Malformed { detail } => write!(f, "unexpected JSON: {detail}"),
        }
    }
}

impl std::error::Error for JsonError {}

fn read<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, JsonError> {
    serde_json::from_str(json).map_err(|e| JsonError::Malformed {
        detail: e.to_string(),
    })
}

fn write<T: serde::Serialize>(value: &T) -> String {
    // These types are plain records of strings, numbers and enums.
    serde_json::to_string(value).expect("API types always serialize")
}

macro_rules! decoders {
    ($($(#[$doc:meta])* $name:ident -> $ty:ty;)*) => {$(
        $(#[$doc])*
        #[uniffi::export]
        pub fn $name(json: String) -> Result<$ty, JsonError> {
            read(&json)
        }
    )*};
}

macro_rules! encoders {
    ($($(#[$doc:meta])* $name:ident($ty:ty);)*) => {$(
        $(#[$doc])*
        #[uniffi::export]
        pub fn $name(value: $ty) -> String {
            write(&value)
        }
    )*};
}

decoders! {
    /// Reads `GET /v1/pets`.
    decode_pet_list -> PetList;
    /// Reads one pet (`GET /v1/pets/{id}`, adopt, a care action).
    decode_pet_view -> PetView;
    /// Reads `GET /v1/species`.
    decode_species_list -> SpeciesList;
    /// Reads `GET /v1/me/reminders`.
    decode_reminder_prefs -> ReminderPrefs;
    /// Reads `GET /v1/push`.
    decode_push_config -> PushConfig;
    /// Reads an error response.
    decode_error_body -> ErrorBody;
    /// Reads a reminder notification's payload.
    decode_push_message -> PushMessage;
}

encoders! {
    /// Writes `POST /v1/pets`.
    encode_adopt(Adopt);
    /// Writes `POST /v1/pets/{id}/actions`.
    encode_act(Act);
    /// Writes `PUT /v1/me/reminders`.
    encode_reminder_prefs(ReminderPrefs);
    /// Writes `POST` and `DELETE /v1/devices`.
    encode_device(Device);
}

/// A refused care action (`409` from `POST /v1/pets/{id}/actions`), flattened
/// for Swift and Kotlin, where an error type cannot be a field.
#[derive(Debug, uniffi::Record)]
pub struct Refusal {
    /// When the action can be used again, if it is cooling down.
    pub ready_at: Option<Millis>,
    /// Why, in words.
    pub message: String,
    /// The pet now, to replace the app's prediction.
    pub pet: PetView,
}

/// Reads the body of a `409` from a care action.
#[uniffi::export]
pub fn decode_refusal(json: String) -> Result<Refusal, JsonError> {
    let r: ActionRefused = read(&json)?;
    Ok(Refusal {
        ready_at: match r.refused {
            ActionError::Cooldown { ready_at } => Some(ready_at),
            _ => None,
        },
        message: r.refused.to_string(),
        pet: r.pet,
    })
}

/// A pet name the API would refuse.
#[derive(Debug, uniffi::Error)]
pub enum NameError {
    /// Why.
    Invalid {
        /// The reason, in words.
        reason: String,
    },
}

impl core::fmt::Display for NameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            NameError::Invalid { reason } => f.write_str(reason),
        }
    }
}

impl std::error::Error for NameError {}

/// The server's name check, so the app can say what is wrong before sending.
/// Returns the name as it will be stored (trimmed).
#[uniffi::export]
pub fn pet_name_check(name: String) -> Result<String, NameError> {
    check_name(&name).map_err(|reason| NameError::Invalid {
        reason: reason.to_owned(),
    })
}

/// Reminder settings for someone who has not chosen any yet.
#[uniffi::export]
pub fn reminder_prefs_default() -> ReminderPrefs {
    ReminderPrefs::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NameState;
    use pet_core::{Action, Pet, Species};

    #[test]
    fn apps_read_what_the_server_writes() {
        let t0 = 1_800_000_000_000;
        let species = Species::starter("sprout");
        let pet = Pet::adopt(t0);
        let view = PetView {
            urn: "urn:vox:pet:p1".into(),
            id: "p1".into(),
            name: "Pip".into(),
            name_state: NameState::Approved,
            species: "sprout".into(),
            adopted_at: t0,
            status: pet.status(&species, t0),
            snapshot: pet,
            server_time: t0,
        };
        let json = serde_json::to_string(&view).unwrap();
        let back = decode_pet_view(json.clone()).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), json);

        let refused = ActionRefused {
            error: "action_refused".into(),
            refused: ActionError::Cooldown { ready_at: t0 + 5 },
            pet: view,
        };
        let r = decode_refusal(serde_json::to_string(&refused).unwrap()).unwrap();
        assert_eq!(r.ready_at, Some(t0 + 5));
        assert_eq!(
            encode_act(Act {
                action: Action::Feed
            }),
            r#"{"action":"feed"}"#
        );
        assert!(matches!(
            decode_pet_list("[]".into()),
            Err(JsonError::Malformed { .. })
        ));
        assert!(pet_name_check(" ".into()).is_err());
    }
}
