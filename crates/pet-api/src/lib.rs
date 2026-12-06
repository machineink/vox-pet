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
}
