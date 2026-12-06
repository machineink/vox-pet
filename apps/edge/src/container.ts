// The Durable Object that runs the vox-pet server in its container. It starts the
// container on the first request (deploy/start.sh: restore from R2, then the
// server under Litestream), waits until the server answers, and passes requests
// to it. Cloudflare stops the container after IDLE_MS without requests; the
// Worker's cron sends one every minute, so in practice it stays up.
import { DurableObject } from "cloudflare:workers";
import type { Env } from "./route.ts";

const PORT = 7710;
const IDLE_MS = 10 * 60 * 1000;
const READY_MS = 90 * 1000; // restore from R2 and start
const PROBE_MS = 5 * 1000;

/** The Worker's settings and secrets the container gets as its environment. */
const CONTAINER_ENV = [
  "VOX_PET_ISSUER",
  "VOX_PET_RESOURCE",
  "VOX_PET_VAPID_PRIVATE",
  "VOX_PET_VAPID_SUBJECT",
  "VOX_PET_R2_BUCKET",
  "VOX_PET_R2_ENDPOINT",
  "LITESTREAM_ACCESS_KEY_ID",
  "LITESTREAM_SECRET_ACCESS_KEY",
] as const;

interface Container {
  readonly running: boolean;
  readonly images: Record<string, string>;
  start(options: { image?: string; instance?: string; enableInternet?: boolean; env?: Record<string, string> }): void;
  monitor(): Promise<void>;
  getTcpPort(port: number): { fetch(input: Request | string): Promise<Response> };
  setInactivityTimeout(ms: number): Promise<void>;
}

export class PetServer extends DurableObject<Env> {
  private ready: Promise<void> | undefined;

  override async fetch(req: Request): Promise<Response> {
    try {
      await this.ensureReady();
    } catch (e) {
      console.error("vox-pet: the server didn't start:", String(e), e);
      return Response.json({ error: "unavailable" }, { status: 503, headers: { "retry-after": "30" } });
    }
    try {
      return await this.container().getTcpPort(PORT).fetch(req);
    } catch (e) {
      console.error("vox-pet: the server can't be reached:", String(e), e);
      return Response.json({ error: "unavailable" }, { status: 502 });
    }
  }

  private container(): Container {
    return (this.ctx as unknown as { container: Container }).container;
  }

  /** One start at a time; requests during a start wait for it. */
  private ensureReady(): Promise<void> {
    if (this.ready && !this.container().running) this.ready = undefined;
    this.ready ??= this.start().catch((e) => {
      this.ready = undefined;
      throw e;
    });
    return this.ready;
  }

  private async start(): Promise<void> {
    const c = this.container();
    if (!c.running) {
      const env: Record<string, string> = {};
      for (const k of CONTAINER_ENV) {
        const v = this.env[k];
        if (v) env[k] = v;
      }
      // enableInternet: Litestream reaches R2
      c.start({ image: c.images.server, instance: "basic", enableInternet: true, env });
      this.ctx.waitUntil(
        c.monitor()
          .then(() => console.log("vox-pet: the container stopped"))
          .catch((e) => console.error("vox-pet: the container failed:", e))
          .finally(() => {
            this.ready = undefined;
          }),
      );
    }
    await c.setInactivityTimeout(IDLE_MS);
    const began = Date.now();
    for (;;) {
      const r = await Promise.race([
        c.getTcpPort(PORT).fetch("http://vox-pet/v1/health").catch(() => undefined),
        new Promise<undefined>((ok) => setTimeout(ok, PROBE_MS)),
      ]);
      if (r?.ok) return;
      if (Date.now() - began > READY_MS) throw new Error(`no answer on ${PORT} within ${READY_MS / 1000} s`);
      await new Promise((ok) => setTimeout(ok, 500));
    }
  }
}
