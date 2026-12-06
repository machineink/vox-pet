import { beforeAll, describe, expect, test } from "bun:test";
import path from "node:path";
import { checkName, loadRules, speciesStarter } from "./rules";
import type { PetView, Species } from "./rules";
import { ServerClock } from "./clock";
import { DevSession } from "./session";
import { Api, ApiError, Refused } from "./api";
import { confirm, predict, statusAt, waitFor } from "./care";
import { petVoxels } from "./voxels";
import { wait } from "./PetScreen";

const T0 = 1_800_000_000_000;
const HOUR = 3_600_000;
let sprout: Species;

beforeAll(async () => {
  const bytes = await Bun.file(path.join(import.meta.dir, "../public/pkg/pet_wasm_bg.wasm")).arrayBuffer();
  await loadRules(bytes);
  sprout = speciesStarter("sprout");
});

/** A server double: answers like vox-pet would, using the same wasm rules. */
function view(snapshot: PetView["snapshot"], now: number, species = sprout): PetView {
  return {
    urn: "urn:vox:pet:abc",
    id: "abc",
    name: "Pip",
    name_state: "pending",
    species: "sprout",
    adopted_at: T0,
    snapshot,
    status: statusAtSnapshot(snapshot, species, now),
    server_time: now,
  };
}
function statusAtSnapshot(snapshot: PetView["snapshot"], species: Species, now: number) {
  return statusAt({ confirmed: { snapshot } as PetView }, species, now);
}
const egg = (): PetView["snapshot"] => ({
  stats: { food: 100_000, energy: 100_000, hygiene: 100_000, happiness: 100_000 },
  growth: 0,
  bond: 0,
  neglected_since: null,
  last_action: { feed: null, play: null, clean: null, rest: null, pet: null },
  updated_at: T0,
});

describe("care", () => {
  test("predicts with pet-core: eggs can only be petted", () => {
    const s = { confirmed: view(egg(), T0) };
    expect(predict(s, sprout, "feed", T0)).toEqual({ refused: "not_available" });
    const next = predict(s, sprout, "pet", T0);
    expect("refused" in next).toBe(false);
    if ("refused" in next) return;
    expect(next.predicted?.bond).toBe(1_000);
    expect(waitFor(next, sprout, "pet", T0 + 60_000)).toBe(4 * 60_000);
    expect(predict(next, sprout, "pet", T0 + 1)).toEqual({ refused: "cooldown" });
  });

  test("the server's answer replaces the prediction, refusals included", () => {
    const s = { confirmed: view(egg(), T0) };
    const next = predict(s, sprout, "pet", T0);
    if ("refused" in next) throw new Error("refused");
    const server = view(egg(), T0 + 5);
    const refused = new Refused({ error: "action_refused", refused: { reason: "before_snapshot" }, pet: server });
    expect(confirm(refused)).toEqual({ confirmed: server });
    expect(confirm(server).predicted).toBeUndefined();
  });

  test("stats decay on screen between requests", () => {
    const hatched = { ...egg(), growth: sprout.stage_growth.egg };
    const s = { confirmed: view(hatched, T0) };
    const later = statusAt(s, sprout, T0 + 2 * HOUR);
    expect(later.stage).toBe("baby");
    expect(later.stats.food).toBe(100_000 - 2 * sprout.decay_per_hour.food);
  });

  test("names are checked by the same rule as the server", () => {
    expect(checkName("  Pip ")).toBe("Pip");
    expect(() => checkName("")).toThrow("1 to 24");
    expect(() => checkName("x".repeat(25))).toThrow();
  });
});

describe("clock", () => {
  test("tracks the server's offset and smooths jitter", () => {
    let local = 1_000;
    const c = new ServerClock(() => local);
    c.observe(T0, 0);
    expect(c.now()).toBe(T0);
    local += 500;
    expect(c.now()).toBe(T0 + 500);
    c.observe(T0 + 600, 0); // 100 ms jitter: smoothed
    expect(c.now()).toBe(T0 + 520);
    c.observe(T0 + 60_000, 0); // big jump (device clock changed): taken at once
    expect(c.now()).toBe(T0 + 60_000);
  });
});

describe("session", () => {
  test("dev ids become user URNs", async () => {
    expect(DevSession.fromId(" john ")?.user).toBe("urn:vox:user:john");
    expect(DevSession.fromId("a b")).toBeUndefined();
    expect(DevSession.fromId("")).toBeUndefined();
    expect(await DevSession.fromId("john")?.headers()).toEqual({ "X-Dev-User": "urn:vox:user:john" });
  });
});

describe("api", () => {
  const json = (status: number, body: unknown) => Promise.resolve(new Response(JSON.stringify(body), { status }));

  test("sends the session, reads server time, maps refusals and errors", async () => {
    const seen: Array<{ url: string; init?: RequestInit }> = [];
    let reply: () => Promise<Response> = () => json(200, view(egg(), T0 + HOUR));
    const clock = new ServerClock(() => 0);
    const api = new Api(DevSession.fromId("john")!, clock, "http://x", (url, init) => {
      seen.push({ url, init });
      return reply();
    });

    const pet = await api.act("abc", "pet");
    expect(pet.id).toBe("abc");
    expect(seen[0]?.url).toBe("http://x/v1/pets/abc/actions");
    expect((seen[0]?.init?.headers as Record<string, string>)["X-Dev-User"]).toBe("urn:vox:user:john");
    expect(seen[0]?.init?.body).toBe('{"action":"pet"}');
    expect(Math.abs(clock.now() - (T0 + HOUR))).toBeLessThan(50);

    reply = () => json(409, { error: "action_refused", refused: { reason: "cooldown", ready_at: 5 }, pet: view(egg(), T0) });
    const refused = await api.act("abc", "pet").catch((e) => e);
    expect(refused).toBeInstanceOf(Refused);
    expect(refused.body.refused).toEqual({ reason: "cooldown", ready_at: 5 });

    reply = () => json(400, { error: "bad_name", message: "a name is 1 to 24 characters" });
    const bad = await api.adopt("sprout", "").catch((e) => e);
    expect(bad).toBeInstanceOf(ApiError);
    expect([bad.status, bad.code]).toEqual([400, "bad_name"]);

    reply = () => Promise.resolve(new Response(null, { status: 204 }));
    await expect(api.deleteMe()).resolves.toBeUndefined();
  });
});

describe("voxels", () => {
  test("pets grow with their stage and close their eyes when asleep", () => {
    const sizes = (["egg", "baby", "child", "teen", "adult"] as const).map((s) => petVoxels("sprout", s).length);
    for (let i = 2; i < sizes.length; i++) expect(sizes[i]!).toBeGreaterThan(sizes[i - 1]!);
    const awake = petVoxels("ember", "child");
    const asleep = petVoxels("ember", "child", true);
    const eye = 0x24181a;
    expect(awake.some((v) => v.color === eye)).toBe(true);
    expect(asleep.some((v) => v.color === eye)).toBe(false);
    expect(petVoxels("unknown", "adult").length).toBeGreaterThan(0);
  });
});

describe("cooldown text", () => {
  test("reads well at every scale", () => {
    expect([wait(1), wait(42_000), wait(300_000), wait(299_000), wait(2 * HOUR + 5 * 60_000)]).toEqual(["1s", "42s", "5:00", "4:59", "2h 05m"]);
  });
});
