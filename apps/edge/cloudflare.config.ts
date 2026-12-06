// vox.pet on Cloudflare, deployed with cf (https://developers.cloudflare.com/cf/).
//
// One Worker on vox.pet: the web app's files from its assets, /v1 to the vox-pet
// server in a Container behind the Durable Object PetServer (src/container.ts),
// and a cron every minute that keeps the server awake for the reminder pass.
// The Worker holds no data; the server keeps SQLite, streamed to R2 by Litestream
// (deploy/start.sh), so the same image runs anywhere else.
//
//   npm run build            needs apps/web/dist (cd ../web && bun run build)
//   npm run deploy           builds deploy/Dockerfile (needs Docker), pushes, deploys
//
// Secrets (set once with `cf deploy --secrets-file`, or the dashboard):
// LITESTREAM_ACCESS_KEY_ID, LITESTREAM_SECRET_ACCESS_KEY; VOX_PET_VAPID_PRIVATE (web push), which the
// deploy workflow makes on its first run.
import { bindings, defineConfig, defineContainer, defineWorker, exports, triggers } from "cf/config";

const server = defineContainer({
  name: "vox-pet-server",
  schedulingPolicy: "durable-object",
  images: {
    server: { dockerfile: "../../deploy/Dockerfile", buildContext: "../.." },
  },
  observability: { enabled: true },
});

export default defineConfig({
  worker: defineWorker({
    name: "vox-pet",
    compatibilityDate: "2026-11-01",
    entrypoint: "./src/index.ts",
    domains: ["vox.pet"],
    assets: {
      notFoundHandling: "single-page-application",
      // only the API reaches the Worker's code; every other path is a file or the app
      runWorkerFirst: ["/v1/*"],
    },
    env: {
      ASSETS: bindings.assets(),
      SERVER: bindings.durableObject({ worker: "vox-pet", exportName: "PetServer" }),
      // vox.directory, served from vox.fail for now (ISSUER in apps/web/src/session.ts must match)
      VOX_PET_ISSUER: bindings.text("https://vox.fail"),
      VOX_PET_RESOURCE: bindings.text("https://vox.pet/v1"),
      VOX_PET_R2_BUCKET: bindings.text("vox-pet-data"),
      VOX_PET_R2_ENDPOINT: bindings.text("https://428c739b016a3b9acc55d38057a0d5ed.r2.cloudflarestorage.com"),
      VOX_PET_VAPID_SUBJECT: bindings.text("https://vox.pet"),
      // web push's private key, made once by the deploy workflow and kept as a Worker secret
      VOX_PET_VAPID_PRIVATE: bindings.secret(),
      LITESTREAM_ACCESS_KEY_ID: bindings.secret(),
      LITESTREAM_SECRET_ACCESS_KEY: bindings.secret(),
    },
    exports: {
      PetServer: exports.durableObject({ storage: "sqlite", container: server }),
    },
    triggers: [triggers.scheduled({ schedule: "* * * * *" })],
    observability: { enabled: true },
  }),
  containers: [server],
});
