// Builds the vox.pet web app into dist/.
//
//   bun run build                 once
//   bun run dev                   rebuild on change and serve on http://127.0.0.1:7711 (the
//                                 redirect address vox.directory has registered for local sign-in),
//                                 proxying /v1 to the vox-pet server (VOX_PET_API, default
//                                 http://127.0.0.1:7710; run it with --dev-auth)
//
// Run `bun run wasm` first: it builds pet-core into src/pkg and public/pkg.
import { cp, rm } from "node:fs/promises";
import { existsSync, watch } from "node:fs";
import path from "node:path";

const root = import.meta.dir;
const out = path.join(root, "dist");

async function build(): Promise<boolean> {
  if (!existsSync(path.join(root, "src/pkg/pet_wasm.js"))) {
    console.error("missing src/pkg: run `bun run wasm` first");
    return false;
  }
  const started = performance.now();
  await rm(out, { recursive: true, force: true });
  const result = await Bun.build({
    entrypoints: [path.join(root, "src/index.html")],
    outdir: out,
    minify: true,
    // Absolute URLs: index.html is also served for deep links such as
    // /auth/callback, where "./chunks/…" would point at /auth/chunks/….
    publicPath: "/",
    sourcemap: "linked",
    naming: { entry: "[name].[ext]", chunk: "chunks/[name]-[hash].[ext]", asset: "static/[name]-[hash].[ext]" },
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
  });
  if (!result.success) {
    for (const log of result.logs) console.error(log);
    return false;
  }
  await cp(path.join(root, "public"), out, { recursive: true });
  // Links to files served from public/ as is; added here because the bundler resolves every link.
  const html = path.join(out, "index.html");
  const links = '<link rel="manifest" href="/manifest.webmanifest" /><link rel="icon" href="/icon.svg" type="image/svg+xml" />';
  await Bun.write(html, (await Bun.file(html).text()).replace("</head>", links + "</head>"));
  console.log(`built dist/ in ${Math.round(performance.now() - started)} ms`);
  return true;
}

const ok = await build();
if (process.argv.includes("--watch")) {
  let timer: Timer | undefined;
  watch(path.join(root, "src"), { recursive: true }, () => {
    clearTimeout(timer);
    timer = setTimeout(() => void build(), 100);
  });
  console.log("watching src/ …");
} else if (!ok) {
  process.exit(1);
}

if (process.argv.includes("--serve")) {
  const api = process.env.VOX_PET_API ?? "http://127.0.0.1:7710";
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: Number(process.env.PORT ?? 7711),
    async fetch(req) {
      const url = new URL(req.url);
      if (url.pathname.startsWith("/v1/")) {
        return fetch(api + url.pathname + url.search, { method: req.method, headers: req.headers, body: req.body });
      }
      const file = Bun.file(path.join(out, url.pathname === "/" ? "index.html" : url.pathname));
      return (await file.exists()) ? new Response(file) : new Response(Bun.file(path.join(out, "index.html")));
    },
  });
  console.log(`serving http://${server.hostname}:${server.port} (API ${api})`);
}
