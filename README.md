# vox.pet

vox.pet, Machine Ink's pet app, signed in through vox.directory.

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
| `apps/edge` | Cloudflare Worker on vox.pet: serves the web app, passes `/v1` to the server's container, wakes it each minute (deployed with `cf`) | Started |
| `deploy` | The server's container image: vox-pet under Litestream, SQLite streamed to R2 | Started |
| `apps/apple` | Swift app for iOS and watchOS, widgets, Live Activities | Later |
| `apps/android` | Kotlin + Jetpack Compose app. Pet rules and API types come from `pet-core` and `pet-api` through UniFFI; signs in with vox.directory. Glance widgets later | Started |

## Shared code rule

Anything that decides how a pet behaves lives in `pet-core`. Apps only render and call it.
The server is the authority; clients run the same rules to predict, then accept the server's snapshot.

## Run the server locally

```sh
cargo run -p vox-pet -- --dev-auth          # http://127.0.0.1:7710, X-Dev-User: urn:vox:user:<id>
cargo run -p vox-pet -- --openapi > api/openapi.json   # refresh the spec after API changes
```

`--dev-auth` trusts a header and only runs on loopback. Without it the server takes
vox.directory access tokens: `--issuer https://vox.fail` (vox.directory is served from vox.fail
until it has its own domain) and `--resource https://vox.pet/v1`.

## Run the web app locally

```sh
cargo run -p vox-pet -- --dev-auth        # API on :7710
cd apps/web && bun install && bun run wasm && bun run dev   # http://127.0.0.1:7711
```

On loopback the sign-in page also offers a development sign-in with any user id. Pets are placeholder voxel models until the species packs exist.

## Deploy

vox.pet runs on Cloudflare, set up so it can move (the same image runs on Kubernetes or a VM):

- `apps/edge` is a thin Worker, configured in `cloudflare.config.ts` and deployed with [`cf`](https://developers.cloudflare.com/cf/). It serves the web app's files, passes `/v1` to the server, and pings the server every minute so the reminder pass keeps running.
- `deploy/Dockerfile` is the server's image. The server runs in a Cloudflare Container behind the Worker's Durable Object `PetServer`. `deploy/start.sh` restores `pet.db` from R2, then runs the server under Litestream, which streams every change back to R2.
- The `deploy` workflow builds the web app, the Worker and the image, then runs `cf deploy`. It runs on a `v*` tag or by hand. It needs these repository secrets: `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`, `LITESTREAM_ACCESS_KEY_ID` and `LITESTREAM_SECRET_ACCESS_KEY`.

To try the image locally without R2: `docker build -f deploy/Dockerfile -t vox-pet . && docker run -e VOX_PET_LOCAL=1 -p 7710:7710 vox-pet`.

## Run the Android app

Needs the Android SDK and NDK, `cargo install cargo-ndk`, and Rust targets
`aarch64-linux-android` and `x86_64-linux-android`. Gradle builds the Rust library and
the Kotlin bindings itself.

```sh
cargo run -p vox-pet -- --dev-auth        # API on :7710, reached from the emulator at 10.0.2.2
cd apps/android && ./gradlew installDebug  # debug builds offer the development sign-in
./gradlew testDebugUnitTest                # unit tests call pet-core through the host library
```

## Develop

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
scripts/bindings.sh   # Swift, Kotlin and web bindings into target/bindings, with smoke tests
```

Types and rules are written once in `pet-core`; Swift, Kotlin and TypeScript types are generated from it, never written by hand. On the web, times are JS numbers (`Date.now()`); absent values are `null`, matching the API's JSON.
