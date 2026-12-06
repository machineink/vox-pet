//! Free functions for UniFFI. Records cannot carry methods across the FFI, so
//! each [`Pet`] and [`Species`] method has a function here with the same
//! behavior. Swift and Kotlin see them as top-level functions.

use crate::{Action, ActionError, Millis, Pet, Species, Stage, Status};

/// See [`Pet::adopt`].
#[uniffi::export]
pub fn pet_adopt(now: Millis) -> Pet {
    Pet::adopt(now)
}

/// See [`Pet::advance`].
#[uniffi::export]
pub fn pet_advance(pet: &Pet, species: &Species, now: Millis) -> Pet {
    pet.advance(species, now)
}

/// See [`Pet::status`].
#[uniffi::export]
pub fn pet_status(pet: &Pet, species: &Species, now: Millis) -> Status {
    pet.status(species, now)
}

/// See [`Pet::ready_at`].
#[uniffi::export]
pub fn pet_ready_at(pet: &Pet, species: &Species, action: Action) -> Option<Millis> {
    pet.ready_at(species, action)
}

/// See [`Pet::apply`].
#[uniffi::export]
pub fn pet_apply(
    pet: &Pet,
    species: &Species,
    action: Action,
    now: Millis,
) -> Result<Pet, ActionError> {
    pet.apply(species, action, now)
}

/// See [`Pet::next_below`].
#[uniffi::export]
pub fn pet_next_below(pet: &Pet, species: &Species, threshold: u32, now: Millis) -> Option<Millis> {
    pet.next_below(species, threshold, now)
}

/// See [`Species::starter`].
#[uniffi::export]
pub fn species_starter(id: String) -> Species {
    Species::starter(id)
}

/// See [`Species::stage_for`].
#[uniffi::export]
pub fn species_stage_for(species: &Species, growth: Millis) -> Stage {
    species.stage_for(growth)
}
