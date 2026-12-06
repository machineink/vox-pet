import { describe, expect, test } from "bun:test";
import { challenge, DirectorySession, directoryConfig, SignedOut, subject } from "./session";

class Mem implements Storage {
  private m = new Map<string, string>();
  get length() {
    return this.m.size;
  }
  clear() {
    this.m.clear();
  }
  getItem(k: string) {
    return this.m.get(k) ?? null;
  }
  key(i: number) {
    return [...this.m.keys()][i] ?? null;
  }
  removeItem(k: string) {
    this.m.delete(k);
  }
  setItem(k: string, v: string) {
    this.m.set(k, v);
  }
}

const config = directoryConfig("https://vox.pet");
const b64 = (o: unknown) => btoa(JSON.stringify(o)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const jwt = (sub: string) => `${b64({ alg: "EdDSA", typ: "at+jwt" })}.${b64({ sub })}.sig`;
const USER = "urn:vox:user:01jabcdefghjkmnpqrstvwxyz0";

/** A fake token endpoint that hands out numbered refresh tokens, each good once. */
function directory() {
  const calls: Array<{ url: string; body: URLSearchParams }> = [];
  let n = 0;
  const live = new Set<string>();
  const fetchFn = async (url: string, init?: RequestInit) => {
    const body = init?.body as URLSearchParams;
    calls.push({ url, body });
    if (url.endsWith("/revoke")) return new Response(null, { status: 200 });
    const grant = body.get("grant_type");
    if (grant === "refresh_token" && !live.delete(body.get("refresh_token") ?? "")) {
      return Response.json({ error: "invalid_grant" }, { status: 400 });
    }
    const refresh = `vr1_${++n}`;
    live.add(refresh);
    return Response.json({ access_token: jwt(USER), refresh_token: refresh, expires_in: 600, token_type: "Bearer" });
  };
  return { calls, fetchFn };
}

describe("directory sign-in", () => {
  test("PKCE S256 is base64url(SHA-256(verifier))", async () => {
    expect(await challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r7W5gFuKXmTYKE")).toBe("8ymyN2Nr7EQSOHIS9Ssi7v5OvCGAU6y-RMAzkdtHmJQ") // computed with Python hashlib;
  });

  test("begin, complete, refresh once at a time, restore and sign out", async () => {
    const pending = new Mem();
    const kept = new Mem();
    let went = "";
    await DirectorySession.begin(config, pending, (u) => (went = u));
    const auth = new URL(went);
    expect(auth.origin + auth.pathname).toBe("https://vox.directory/auth/oauth/authorize");
    const q = auth.searchParams;
    expect([q.get("client_id"), q.get("redirect_uri"), q.get("scope"), q.get("resource"), q.get("code_challenge_method")]).toEqual([
      "vox-pet",
      "https://vox.pet/auth/callback",
      "pet",
      "https://vox.pet/v1",
      "S256",
    ]);

    const d = directory();
    let now = 1_000_000;
    // a callback with the wrong state is refused
    const forged = new URL(`https://vox.pet/auth/callback?code=c&state=nope`);
    const saved = pending.getItem("vox-pet.sign-in")!;
    await expect(DirectorySession.complete(forged, config, pending, kept, d.fetchFn, () => now)).rejects.toBeInstanceOf(SignedOut);

    pending.setItem("vox-pet.sign-in", saved);
    const back = new URL(`https://vox.pet/auth/callback?code=c1&state=${q.get("state")}`);
    const s = await DirectorySession.complete(back, config, pending, kept, d.fetchFn, () => now);
    expect(s.user).toBe(USER);
    const verifier = JSON.parse(saved).verifier as string;
    expect(d.calls[0]!.body.get("code_verifier")).toBe(verifier);
    expect(await challenge(verifier)).toBe(q.get("code_challenge")!);
    expect(kept.getItem("vox-pet.refresh")).toBe("vr1_1");

    // fresh token: no refresh
    expect((await s.headers()).Authorization).toBe(`Bearer ${jwt(USER)}`);
    expect(d.calls.length).toBe(1);
    // near expiry, two requests at once share one refresh
    now += 590_000;
    await Promise.all([s.headers(), s.headers()]);
    expect(d.calls.length).toBe(2);
    expect(kept.getItem("vox-pet.refresh")).toBe("vr1_2");

    // a reload signs in again from the kept token
    const again = await DirectorySession.restore(config, kept, d.fetchFn, () => now);
    expect(again?.user).toBe(USER);
    expect(kept.getItem("vox-pet.refresh")).toBe("vr1_3");

    // the old session's token was spent by the restore: it is signed out
    now += 600_000;
    await expect(s.headers()).rejects.toBeInstanceOf(SignedOut);

    await again!.signOut();
    expect(kept.getItem("vox-pet.refresh")).toBeNull();
    expect(d.calls.at(-1)!.url).toBe("https://vox.directory/api/oauth/revoke");
    expect(await DirectorySession.restore(config, kept, d.fetchFn)).toBeUndefined();
  });

  test("the user comes from the token's sub", () => {
    expect(subject(jwt(USER))).toBe(USER);
    expect(() => subject(jwt("alice"))).toThrow();
  });
});
