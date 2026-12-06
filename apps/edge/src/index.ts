// The vox.pet Worker. Static files never reach this code (cloudflare.config.ts
// sends only /v1/* here): it passes the API to the server's container and, each
// minute, wakes the server so the reminder pass keeps running.
import { type Env, forward, isApi, SERVER_NAME } from "./route.ts";

export { PetServer } from "./container.ts";

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    if (!isApi(new URL(req.url).pathname)) return env.ASSETS.fetch(req);
    return server(env).fetch(forward(req));
  },

  // Every minute: a health request keeps the container from its idle stop, so
  // the server's own once-a-minute reminder pass runs on time.
  async scheduled(_event: unknown, env: Env, ctx: { waitUntil(p: Promise<unknown>): void }): Promise<void> {
    ctx.waitUntil(
      server(env)
        .fetch("http://vox-pet/v1/health")
        .then((r) => {
          if (!r.ok) console.error(`vox-pet: health ${r.status}`);
        })
        .catch((e) => console.error("vox-pet: health failed:", e)),
    );
  },
};

function server(env: Env) {
  return env.SERVER.get(env.SERVER.idFromName(SERVER_NAME));
}
