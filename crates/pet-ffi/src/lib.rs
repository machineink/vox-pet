//! Native library for Swift and Kotlin. All types and functions come from
//! [`pet_core`]; this crate only links them into a `cdylib` (Android) and a
//! `staticlib` (Apple XCFramework). Generate bindings with:
//!
//! ```sh
//! cargo build -p pet-ffi --release
//! cargo run -p uniffi-bindgen -- generate --library target/release/libpet_ffi.so \
//!     --language swift --out-dir bindings/swift
//! ```

pet_core::uniffi_reexport_scaffolding!();
