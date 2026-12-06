// The little of the Workers runtime's types this package uses, so it needs no
// @cloudflare/workers-types (whose globals clash with the DOM's).
declare module "cloudflare:workers" {
  export abstract class DurableObject<Env = unknown> {
    protected ctx: { waitUntil(p: Promise<unknown>): void };
    protected env: Env;
    constructor(ctx: unknown, env: Env);
    fetch?(req: Request): Promise<Response>;
  }
}
