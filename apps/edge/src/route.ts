// What the Worker decides, apart from the runtime, so it is tested with plain Node.

/** The one server: a single container holds the database. */
export const SERVER_NAME = "vox-pet";

export interface Fetcher {
  fetch(input: Request | string, init?: RequestInit): Promise<Response>;
}

export interface Env {
  ASSETS: Fetcher;
  SERVER: { idFromName(name: string): unknown; get(id: unknown): Fetcher };
  VOX_PET_ISSUER?: string;
  VOX_PET_RESOURCE?: string;
  VOX_PET_VAPID_PRIVATE?: string;
  VOX_PET_VAPID_SUBJECT?: string;
  VOX_PET_R2_BUCKET?: string;
  VOX_PET_R2_ENDPOINT?: string;
  LITESTREAM_ACCESS_KEY_ID?: string;
  LITESTREAM_SECRET_ACCESS_KEY?: string;
}

/** Whether a path belongs to the API (the server) rather than the app. */
export function isApi(path: string): boolean {
  return path === "/v1" || path.startsWith("/v1/");
}

/**
 * The request as the server gets it. The dev sign-in header is dropped: the
 * server refuses it off loopback anyway, and it should never cross the edge.
 * The visitor's address goes along for the server's logs and limits.
 */
export function forward(req: Request): Request {
  // The container's port speaks plain HTTP: an https:// URL there would make
  // the container fetch try TLS and fail.
  const url = new URL(req.url);
  url.protocol = "http:";
  const out = new Request(url, req);
  out.headers.delete("x-dev-user");
  const ip = req.headers.get("cf-connecting-ip");
  if (ip) out.headers.set("x-forwarded-for", ip);
  return out;
}
