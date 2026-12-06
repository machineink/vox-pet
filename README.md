# vox.pet

Private repository for vox.pet, Machine Ink's pet app on [vox.directory](https://vox.directory).
Plan: https://claude.ai/artifact/GsgEpAShMNs5a7b4NdYTqi

## Layout

| Path | What | Status |
|---|---|---|
| `crates/pet-core` | Pet rules: stat decay, care actions, cooldowns, growth, dormancy. Pure Rust, no clock, no I/O. The server and every client use this one crate. | Started |
| `crates/pet-ffi` | Native library of `pet-core` for Swift (iOS, watchOS) and Kotlin (Android), via UniFFI | Started |
| `crates/pet-wasm` | WebAssembly build of `pet-core` with TypeScript types for the web app | Started |
| `crates/uniffi-bindgen` | Pinned UniFFI generator | Started |
| `bins/vox-pet` | API service (Rust/Axum, SQLite + Litestream) | Next |
| `api/openapi.yaml` | One API spec; clients for TypeScript, Swift and Kotlin are generated from it | Next |
| `apps/web` | React + three.js SPA and PWA | Later |
| `apps/apple` | Swift app for iOS and watchOS, widgets, Live Activities | Later |
| `apps/android` | Kotlin app, Glance widgets | Later |

## Shared code rule

Anything that decides how a pet behaves lives in `pet-core`. Apps only render and call it.
The server is the authority; clients run the same rules to predict, then accept the server's snapshot.

## Develop

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
scripts/bindings.sh   # Swift, Kotlin and web bindings into target/bindings, with smoke tests
```

Types and rules are written once in `pet-core`; Swift, Kotlin and TypeScript types are generated from it, never written by hand. On the web, times are JS numbers (`Date.now()`); absent values are `null`, matching the API's JSON.
