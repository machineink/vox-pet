// Who is signed in. Today this is a development stub: the person types a
// user id and every request carries `X-Dev-User` (the server must run with
// --dev-auth on loopback). When vox.directory issues OAuth 2.1 tokens, a
// `DirectorySession` replaces it behind the same `Session` shape: sign in
// through the browser with PKCE, and `headers()` returns the bearer token.

export interface Session {
  /** The person's vox.directory user URN. */
  readonly user: string;
  /** Headers that identify the person to the API. */
  headers(): Record<string, string>;
}

const KEY = "vox-pet.dev-user";

export class DevSession implements Session {
  constructor(readonly user: string) {}

  headers(): Record<string, string> {
    return { "X-Dev-User": this.user };
  }

  /** Makes a URN from a typed id: letters, digits, - and _ only. */
  static fromId(id: string): DevSession | undefined {
    const clean = id.trim();
    return /^[A-Za-z0-9_-]{1,64}$/.test(clean) ? new DevSession(`urn:vox:user:${clean}`) : undefined;
  }

  static restore(storage: Storage = localStorage): DevSession | undefined {
    const user = storage.getItem(KEY);
    return user?.startsWith("urn:vox:user:") ? new DevSession(user) : undefined;
  }

  save(storage: Storage = localStorage): void {
    storage.setItem(KEY, this.user);
  }

  static clear(storage: Storage = localStorage): void {
    storage.removeItem(KEY);
  }
}
