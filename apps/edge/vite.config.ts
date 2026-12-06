// cf builds through Vite. The Worker's static files are the web app's build
// (apps/web/dist, made by `bun run build` there first), served as Vite's public folder.
import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";

export default defineConfig({
  publicDir: "../web/dist",
  plugins: [cloudflare()],
});
