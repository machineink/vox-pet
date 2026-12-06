//! Native library for Swift and Kotlin. All types and functions come from
//! [`pet_core`] (the pet rules) and [`pet_api`] (the API's types and JSON);
//! this crate only links them into a `cdylib` (Android) and a `staticlib`
//! (Apple XCFramework). Generate bindings with `scripts/bindings.sh`.

pet_core::uniffi_reexport_scaffolding!();
pet_api::uniffi_reexport_scaffolding!();
