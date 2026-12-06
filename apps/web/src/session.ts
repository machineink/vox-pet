// Who is signed in, behind one `Session` shape:
//
// - `DirectorySession`: sign-in through vox.directory, OAuth 2.1 with PKCE
//   (S256) as a public client. The access token (a 10-minute JWT) lives in
//   memory; the refresh token, which works once and is replaced on each use,
//   is kept so a reload stays signed in. Reusing a refresh token makes the
//   directory revoke the whole sign-in, so refreshes are single-flight.
// - `DevSession`: development only. The person types a user id and every
//   request carries `X-Dev-User` (the server must run with --dev-auth on loopback).

export interface Session {
  /** The person's vox.directory user URN. */
  readonly user: string;
  /** Headers that identify the person to the API. */
  headers(): Promise<Record<string, string>>;
  /** Ends the session here (and at the directory, where there is one). */
  signOut(): Promise<void>;
}

/** Where vox.pet signs in, and as which client. Registered with vox.directory. */
export interface DirectoryConfig {
  issuer: string;
  clientId: string;
  redirectUri: string;
  resource: string;
  scope: string;
}

/**
 * The directory's URL, which is also its tokens' `iss`. vox.directory is served
 * from vox.fail until it gets its own domain; then this one value changes (and
 * VOX_PET_ISSUER in apps/edge/cloudflare.config.ts), and everyone signs in again.
 */
export const ISSUER = "https://vox.fail";

export function directoryConfig(origin: string = location.origin): DirectoryConfig {
  return {
    issuer: ISSUER,
    clientId: "vox-pet",
    redirectUri: `${origin}/auth/callback`,
    resource: "https://vox.pet/v1",
    scope: "pet",
  };
}

const DEV_KEY = "vox-pet.dev-user";
const REFRESH_KEY = "vox-pet.refresh";
const PENDING_KEY = "vox-pet.sign-in";
/** Refresh this long before the access token expires. */
const EARLY_MS = 30_000;

type Fetch = (url: string, init?: RequestInit) => Promise<Response>;

interface Tokens {
  access: string;
  expiresAt: number;
  refresh: string;
  user: string;
}

/** A sign-in that ended: the person must sign in again. */
export class SignedOut extends Error {}

export class DirectorySession implements Session {
  private refreshing?: Promise<Tokens>;

  private constructor(
    private tokens: Tokens,
    private readonly config: DirectoryConfig,
    private readonly storage: Storage,
    private readonly fetchFn: Fetch,
    private readonly now: () => number,
  ) {}

  get user(): string {
    return this.tokens.user;
  }

  /** Sends the browser to vox.directory to sign in. */
  static async begin(config = directoryConfig(), storage: Storage = sessionStorage, go = (url: string) => location.assign(url)): Promise<void> {
    const verifier = randomString(32);
    const state = randomString(16);
    storage.setItem(PENDING_KEY, JSON.stringify({ verifier, state }));
    const url = new URL(`${config.issuer}/auth/oauth/authorize`);
    url.search = new URLSearchParams({
      response_type: "code",
      client_id: config.clientId,
      redirect_uri: config.redirectUri,
      scope: config.scope,
      resource: config.resource,
      state,
      code_challenge: await challenge(verifier),
      code_challenge_method: "S256",
    }).toString();
    go(url.toString());
  }

  /** Finishes a sign-in on the redirect back (`/auth/callback?code=…&state=…`). */
  static async complete(
    callback: URL,
    config = directoryConfig(),
    pending: Storage = sessionStorage,
    storage: Storage = localStorage,
    fetchFn: Fetch = (u, i) => fetch(u, i),
    now = () => Date.now(),
  ): Promise<DirectorySession> {
    const saved = pending.getItem(PENDING_KEY);
    pending.removeItem(PENDING_KEY);
    const { verifier, state } = saved ? (JSON.parse(saved) as { verifier: string; state: string }) : { verifier: "", state: "" };
    const p = callback.searchParams;
    if (p.get("error")) throw new SignedOut(p.get("error_description") ?? p.get("error") ?? "sign-in failed");
    const code = p.get("code");
    if (!code || !verifier || p.get("state") !== state) throw new SignedOut("this sign-in link is stale; sign in again");
    const tokens = await tokenRequest(config, fetchFn, now, {
      grant_type: "authorization_code",
      code,
      redirect_uri: config.redirectUri,
      code_verifier: verifier,
    });
    storage.setItem(REFRESH_KEY, tokens.refresh);
    return new DirectorySession(tokens, config, storage, fetchFn, now);
  }

  /** Signs in again from a kept refresh token, if there is one. */
  static async restore(
    config = directoryConfig(),
    storage: Storage = localStorage,
    fetchFn: Fetch = (u, i) => fetch(u, i),
    now = () => Date.now(),
  ): Promise<DirectorySession | undefined> {
    const refresh = storage.getItem(REFRESH_KEY);
    if (!refresh) return undefined;
    // Take it out first: a refresh token works once, and a second tab using
    // the same one would end the sign-in for both.
    storage.removeItem(REFRESH_KEY);
    try {
      const tokens = await tokenRequest(config, fetchFn, now, { grant_type: "refresh_token", refresh_token: refresh });
      storage.setItem(REFRESH_KEY, tokens.refresh);
      return new DirectorySession(tokens, config, storage, fetchFn, now);
    } catch (e) {
      if (e instanceof SignedOut) return undefined;
      // Offline or the directory is down: keep the token for the next try.
      storage.setItem(REFRESH_KEY, refresh);
      throw e;
    }
  }

  async headers(): Promise<Record<string, string>> {
    if (this.now() >= this.tokens.expiresAt - EARLY_MS) await this.refresh();
    return { Authorization: `Bearer ${this.tokens.access}` };
  }

  private refresh(): Promise<Tokens> {
    this.refreshing ??= tokenRequest(this.config, this.fetchFn, this.now, {
      grant_type: "refresh_token",
      refresh_token: this.tokens.refresh,
    })
      .then(
        (t) => {
          this.tokens = t;
          this.storage.setItem(REFRESH_KEY, t.refresh);
          return t;
        },
        (e) => {
          if (e instanceof SignedOut) this.storage.removeItem(REFRESH_KEY);
          throw e;
        },
      )
      .finally(() => {
        this.refreshing = undefined;
      });
    return this.refreshing;
  }

  async signOut(): Promise<void> {
    this.storage.removeItem(REFRESH_KEY);
    const body = new URLSearchParams({ token: this.tokens.refresh, token_type_hint: "refresh_token", client_id: this.config.clientId });
    // Best effort: the sign-in ends here either way.
    await this.fetchFn(`${this.config.issuer}/api/oauth/revoke`, { method: "POST", body }).catch(() => undefined);
  }
}

async function tokenRequest(config: DirectoryConfig, fetchFn: Fetch, now: () => number, params: Record<string, string>): Promise<Tokens> {
  const body = new URLSearchParams({ ...params, client_id: config.clientId, resource: config.resource });
  const res = await fetchFn(`${config.issuer}/api/oauth/token`, { method: "POST", body });
  const data = (await res.json().catch(() => ({}))) as {
    access_token?: string;
    refresh_token?: string;
    expires_in?: number;
    error?: string;
    error_description?: string;
  };
  if (!res.ok) {
    // invalid_grant: the code or refresh token is spent, expired or revoked
    if (res.status === 400 || res.status === 401) throw new SignedOut(data.error_description ?? data.error ?? "signed out");
    throw new Error(`vox.directory answered ${res.status}`);
  }
  if (!data.access_token || !data.refresh_token || typeof data.expires_in !== "number") throw new Error("vox.directory sent an odd token answer");
  return {
    access: data.access_token,
    refresh: data.refresh_token,
    expiresAt: now() + data.expires_in * 1000,
    user: subject(data.access_token),
  };
}

/** The token's `sub`, read without checking (the API checks; this is for display). */
export function subject(jwt: string): string {
  const part = jwt.split(".")[1] ?? "";
  const json = atob(part.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(part.length / 4) * 4, "="));
  const sub = (JSON.parse(json) as { sub?: unknown }).sub;
  if (typeof sub !== "string" || !sub.startsWith("urn:vox:user:")) throw new Error("the token names no user");
  return sub;
}

function base64url(bytes: Uint8Array): string {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function randomString(bytes: number): string {
  return base64url(crypto.getRandomValues(new Uint8Array(bytes)));
}

/** PKCE S256: base64url(SHA-256(verifier)). */
export async function challenge(verifier: string): Promise<string> {
  return base64url(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier))));
}

export class DevSession implements Session {
  constructor(readonly user: string) {}

  headers(): Promise<Record<string, string>> {
    return Promise.resolve({ "X-Dev-User": this.user });
  }

  signOut(): Promise<void> {
    DevSession.clear();
    return Promise.resolve();
  }

  /** Makes a URN from a typed id: letters, digits, - and _ only. */
  static fromId(id: string): DevSession | undefined {
    const clean = id.trim();
    return /^[A-Za-z0-9_-]{1,64}$/.test(clean) ? new DevSession(`urn:vox:user:${clean}`) : undefined;
  }

  static restore(storage: Storage = localStorage): DevSession | undefined {
    const user = storage.getItem(DEV_KEY);
    return user?.startsWith("urn:vox:user:") ? new DevSession(user) : undefined;
  }

  save(storage: Storage = localStorage): void {
    storage.setItem(DEV_KEY, this.user);
  }

  static clear(storage: Storage = localStorage): void {
    storage.removeItem(DEV_KEY);
  }
}

/** Dev sign-in is offered only where the dev server runs. */
export function isLoopback(hostname: string = location.hostname): boolean {
  return hostname === "127.0.0.1" || hostname === "localhost" || hostname === "[::1]";
}
