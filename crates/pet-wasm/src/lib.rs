//! WebAssembly build of [`pet_core`] for the web app.
//!
//! Values cross as plain JS objects in the same JSON shape the API uses
//! (`null` for absent values). TypeScript types for every record come from
//! `pet-core` itself, so the web app and the server agree on shapes.
//! Refused actions throw an `ActionError` object, such as
//! `{ reason: "cooldown", ready_at: 1800000000000 }`.

#![forbid(unsafe_code)]

use pet_core::{Action, Millis, Pet, Species};
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const MILLIS_TS: &str =
    "/** Unix epoch milliseconds, as from `Date.now()`. */\nexport type Millis = number;";

/// Converts a JS number of milliseconds, refusing fractions and unsafe integers.
fn millis(now: f64) -> Result<Millis, JsError> {
    const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
    if now.fract() != 0.0 || !(-MAX_SAFE..=MAX_SAFE).contains(&now) {
        return Err(JsError::new("time must be a whole number of milliseconds"));
    }
    // Whole and within the safe integer range, so the cast is exact.
    Ok(now as Millis)
}

fn from_js<T: DeserializeOwned>(value: JsValue) -> Result<T, JsError> {
    serde_wasm_bindgen::from_value(value).map_err(|e| JsError::new(&e.to_string()))
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsError> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| JsError::new(&e.to_string()))
}

/// A new egg adopted at `now`.
#[wasm_bindgen(js_name = petAdopt, unchecked_return_type = "Pet")]
pub fn pet_adopt(now: f64) -> Result<JsValue, JsError> {
    to_js(&Pet::adopt(millis(now)?))
}

/// The snapshot projected to `now`.
#[wasm_bindgen(js_name = petAdvance, unchecked_return_type = "Pet")]
pub fn pet_advance(
    #[wasm_bindgen(unchecked_param_type = "Pet")] pet: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Species")] species: JsValue,
    now: f64,
) -> Result<JsValue, JsError> {
    let (pet, species): (Pet, Species) = (from_js(pet)?, from_js(species)?);
    to_js(&pet.advance(&species, millis(now)?))
}

/// The pet as it is at `now`.
#[wasm_bindgen(js_name = petStatus, unchecked_return_type = "Status")]
pub fn pet_status(
    #[wasm_bindgen(unchecked_param_type = "Pet")] pet: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Species")] species: JsValue,
    now: f64,
) -> Result<JsValue, JsError> {
    let (pet, species): (Pet, Species) = (from_js(pet)?, from_js(species)?);
    to_js(&pet.status(&species, millis(now)?))
}

/// When `action` can next be used, or `null` for now.
#[wasm_bindgen(js_name = petReadyAt, unchecked_return_type = "number | null")]
pub fn pet_ready_at(
    #[wasm_bindgen(unchecked_param_type = "Pet")] pet: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Species")] species: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Action")] action: JsValue,
) -> Result<JsValue, JsError> {
    let (pet, species, action): (Pet, Species, Action) =
        (from_js(pet)?, from_js(species)?, from_js(action)?);
    to_js(&pet.ready_at(&species, action))
}

/// Applies a care action. Throws an `ActionError` object when refused.
#[wasm_bindgen(js_name = petApply, unchecked_return_type = "Pet")]
pub fn pet_apply(
    #[wasm_bindgen(unchecked_param_type = "Pet")] pet: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Species")] species: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Action")] action: JsValue,
    now: f64,
) -> Result<JsValue, JsValue> {
    let parsed = (|| -> Result<(Pet, Species, Action), JsError> {
        Ok((from_js(pet)?, from_js(species)?, from_js(action)?))
    })();
    let (pet, species, action) = parsed.map_err(JsValue::from)?;
    let now = millis(now).map_err(JsValue::from)?;
    match pet.apply(&species, action, now) {
        Ok(next) => to_js(&next).map_err(JsValue::from),
        Err(refused) => Err(to_js(&refused).map_err(JsValue::from)?),
    }
}

/// The first time after `now` any stat drops below `threshold`, or `null`.
#[wasm_bindgen(js_name = petNextBelow, unchecked_return_type = "number | null")]
pub fn pet_next_below(
    #[wasm_bindgen(unchecked_param_type = "Pet")] pet: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Species")] species: JsValue,
    threshold: u32,
    now: f64,
) -> Result<JsValue, JsError> {
    let (pet, species): (Pet, Species) = (from_js(pet)?, from_js(species)?);
    to_js(&pet.next_below(&species, threshold, millis(now)?))
}

/// Default rules for an alpha starter species.
#[wasm_bindgen(js_name = speciesStarter, unchecked_return_type = "Species")]
pub fn species_starter(id: String) -> Result<JsValue, JsError> {
    to_js(&Species::starter(id))
}

/// Alpha limits the server enforces, so the app can show them before asking.
#[derive(Serialize)]
struct Limits {
    max_pets_per_owner: u32,
    max_name_chars: usize,
    starter_species: Vec<&'static str>,
}

/// The server's alpha limits (also pulls the API types into the TypeScript
/// declarations).
#[wasm_bindgen(
    js_name = apiLimits,
    unchecked_return_type = "{ max_pets_per_owner: number; max_name_chars: number; starter_species: string[] }"
)]
pub fn api_limits() -> Result<JsValue, JsError> {
    to_js(&Limits {
        max_pets_per_owner: pet_api::MAX_PETS_PER_OWNER,
        max_name_chars: pet_api::MAX_NAME_CHARS,
        starter_species: pet_api::STARTER_SPECIES.to_vec(),
    })
}

/// Checks a pet name as the server will: returns it trimmed, or throws a
/// message to show. (Also links pet-api, which carries the API's TypeScript
/// declarations.)
#[wasm_bindgen(js_name = checkName)]
pub fn check_name(name: &str) -> Result<String, JsError> {
    pet_api::check_name(name).map_err(JsError::new)
}
