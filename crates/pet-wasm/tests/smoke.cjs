const pc = require(process.argv[2] + "/pet_wasm.js");
const assert = require("assert");
const HOUR = 3_600_000, T0 = 1_800_000_000_000;
const s = pc.speciesStarter("test");
const egg = pc.petAdopt(T0);
assert.equal(pc.petStatus(egg, s, T0).stage, "egg");
assert.throws(() => pc.petApply(egg, s, "feed", T0), (e) => e.reason === "not_available");
const p = pc.petApply(egg, s, "pet", T0);
assert.throws(() => pc.petApply(p, s, "pet", T0 + 1), (e) => e.reason === "cooldown" && e.ready_at === T0 + 300_000);
assert.equal(pc.petReadyAt(p, s, "feed"), null);
const st = pc.petStatus(p, s, T0 + s.stage_growth.egg + 2 * HOUR);
assert.equal(st.stage, "baby");
assert.equal(st.stats.food, 100_000 - 2 * s.decay_per_hour.food);
assert.throws(() => pc.petAdvance({}, s, T0), /missing field/);
// Same JSON shape as the server: round-trips through JSON unchanged.
assert.deepEqual(pc.petAdvance(JSON.parse(JSON.stringify(p)), s, T0), p);
console.log("wasm smoke ok", st);
