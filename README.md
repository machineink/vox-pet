# vox.pet

Private repository for vox.pet, Machine Ink's pet app on [vox.directory](https://vox.directory).
Plan: https://claude.ai/artifact/GsgEpAShMNs5a7b4NdYTqi

## Layout

| Path | What | Status |
|---|---|---|
| `crates/pet-core` | Pet rules: stat decay, care actions, cooldowns, growth, dormancy. Pure Rust, no clock, no I/O. The server and every client use this one crate. | Started |
| `crates/pet-ffi` | UniFFI bindings of `pet-core` for Swift (iOS, watchOS) and Kotlin (Android) | Next |
| `crates/pet-wasm` | WebAssembly build of `pet-core` for the web app | Next |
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
cargo test --all
cargo clippy --all-targets -- -D warnings
cargo build -p pet-core --target wasm32-unknown-unknown
```
