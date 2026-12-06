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
| `bins/vox-pet` | API service (Rust/Axum, SQLite), same stack as vox-directory | Started |
| `api/openapi.json` | API spec, generated from the server's Rust types (`pet-core` included); app clients are generated from it | Started |
| `crates/pet-api` | API request and response types, shared by the server, the OpenAPI spec and the web app's TypeScript types | Started |
| `apps/web` | React + three.js SPA and PWA (Bun, Mantine, like the vox site) | Started |
| `apps/apple` | Swift app for iOS and watchOS, widgets, Live Activities | Later |
| `apps/android` | Kotlin app, Glance widgets | Later |

## Shared code rule

Anything that decides how a pet behaves lives in `pet-core`. Apps only render and call it.
The server is the authority; clients run the same rules to predict, then accept the server's snapshot.

## Run the server locally

```sh
cargo run -p vox-pet -- --dev-auth          # http://127.0.0.1:7710, X-Dev-User: urn:vox:user:<id>
cargo run -p vox-pet -- --openapi > api/openapi.json   # refresh the spec after API changes
```

`--dev-auth` trusts a header and only runs on loopback. Without it every call is refused
until vox.directory issues OAuth 2.1 access tokens (its phase 2).

## Run the web app locally

```sh
cargo run -p vox-pet -- --dev-auth        # API on :7710
cd apps/web && bun install && bun run wasm && bun run dev   # http://127.0.0.1:5173
```

Sign in with any user id (development stub). Pets are placeholder voxel models until the species packs exist.

## Develop

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
scripts/bindings.sh   # Swift, Kotlin and web bindings into target/bindings, with smoke tests
```

Types and rules are written once in `pet-core`; Swift, Kotlin and TypeScript types are generated from it, never written by hand. On the web, times are JS numbers (`Date.now()`); absent values are `null`, matching the API's JSON.
