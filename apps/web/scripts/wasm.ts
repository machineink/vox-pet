// Builds pet-core for the browser: the JS glue and types go to src/pkg (imported by the app),
// the .wasm goes to public/pkg (fetched at start). Both are generated, never edited.
//
//   bun run wasm
//
// Needs wasm-bindgen-cli at the version in Cargo.lock (see scripts/bindings.sh at the root).
import { mkdir, rename, rm } from "node:fs/promises";
import path from "node:path";

const web = path.join(import.meta.dir, "..");
const repo = path.join(web, "../..");
const run = (cmd: string[]) => {
  const r = Bun.spawnSync(cmd, { cwd: repo, stdout: "inherit", stderr: "inherit" });
  if (!r.success) process.exit(r.exitCode ?? 1);
};

run(["cargo", "build", "-p", "pet-wasm", "--release", "--target", "wasm32-unknown-unknown"]);
const pkg = path.join(web, "src/pkg");
await rm(pkg, { recursive: true, force: true });
run(["wasm-bindgen", "--target", "web", "--out-dir", pkg, "target/wasm32-unknown-unknown/release/pet_wasm.wasm"]);
await mkdir(path.join(web, "public/pkg"), { recursive: true });
await rename(path.join(pkg, "pet_wasm_bg.wasm"), path.join(web, "public/pkg/pet_wasm_bg.wasm"));
console.log("pet-core wasm: src/pkg (glue, types), public/pkg (wasm)");
