// The vox.pet API. Types are generated from the server's Rust types (pet-api)
// through the wasm build, so a server change that breaks the app breaks the
// typecheck.
import type { Action, ActionRefused, Device, PetList, PetView, PushConfig, ReminderPrefs, SpeciesList } from "./rules";
import type { ServerClock } from "./clock";
import type { Session } from "./session";

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

/** A care action was refused; `body.pet` is the pet as the server sees it. */
export class Refused extends Error {
  constructor(readonly body: ActionRefused) {
    super(body.refused.reason);
  }
}

export class Api {
  constructor(
    private readonly session: Session,
    private readonly clock: ServerClock,
    private readonly base = "",
    private readonly fetchFn: (url: string, init?: RequestInit) => Promise<Response> = (u, i) => fetch(u, i),
  ) {}

  private async call<T>(method: string, path: string, body?: unknown): Promise<T> {
    const auth = await this.session.headers();
    const sent = performance.now();
    const res = await this.fetchFn(this.base + path, {
      method,
      headers: { ...auth, ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const rtt = performance.now() - sent;
    const text = await res.text();
    const data: unknown = text ? JSON.parse(text) : undefined;
    if (data && typeof data === "object" && "server_time" in data && typeof data.server_time === "number") {
      this.clock.observe(data.server_time, rtt);
    }
    if (res.status === 409 && data && typeof data === "object" && "refused" in data) {
      const refused = data as ActionRefused;
      this.clock.observe(refused.pet.server_time, rtt);
      throw new Refused(refused);
    }
    if (!res.ok) {
      const err = (data ?? {}) as { error?: string; message?: string };
      throw new ApiError(res.status, err.error ?? "http_" + res.status, err.message ?? res.statusText);
    }
    return data as T;
  }

  species(): Promise<SpeciesList> {
    return this.call("GET", "/v1/species");
  }

  pets(): Promise<PetList> {
    return this.call<PetList>("GET", "/v1/pets").then((list) => {
      for (const p of list.pets) this.clock.observe(p.server_time);
      return list;
    });
  }

  pet(id: string): Promise<PetView> {
    return this.call("GET", `/v1/pets/${encodeURIComponent(id)}`);
  }

  adopt(species: string, name: string): Promise<PetView> {
    return this.call("POST", "/v1/pets", { species, name });
  }

  act(id: string, action: Action): Promise<PetView> {
    return this.call("POST", `/v1/pets/${encodeURIComponent(id)}/actions`, { action });
  }

  deleteMe(): Promise<void> {
    return this.call("DELETE", "/v1/me");
  }

  pushConfig(): Promise<PushConfig> {
    return this.call("GET", "/v1/push");
  }

  reminders(): Promise<ReminderPrefs> {
    return this.call("GET", "/v1/me/reminders");
  }

  setReminders(prefs: ReminderPrefs): Promise<ReminderPrefs> {
    return this.call("PUT", "/v1/me/reminders", prefs);
  }

  addDevice(device: Device): Promise<void> {
    return this.call("POST", "/v1/devices", device);
  }

  removeDevice(device: Device): Promise<void> {
    return this.call("DELETE", "/v1/devices", device);
  }
}
