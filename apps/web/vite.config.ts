import { cpSync } from "node:fs";
import { join } from "node:path";
import react from "@vitejs/plugin-react";
import { type Plugin, defineConfig } from "vite";

// Excalidraw asks a public server for its fonts unless they are here. Xiaolai, 12 MB of
// Chinese glyphs, is left out; that text falls back to a font of the system.
cpSync(
  join(import.meta.dirname, "node_modules/@excalidraw/excalidraw/dist/prod/fonts"),
  join(import.meta.dirname, "public/excalidraw/fonts"),
  { recursive: true, filter: (source) => !source.includes("Xiaolai") },
);

/** Excalidraw names a public server as the second place of each font. Name this one instead. */
function localFonts(): Plugin {
  let replaced = false;
  return {
    name: "local-fonts",
    apply: "build",
    transform(code, id) {
      if (!id.includes("@excalidraw/excalidraw")) return null;
      const next = code.replace(/`https:\/\/esm\.sh\/[\s\S]{0,200}?\/dist\/prod\/`/, "`${window.location.origin}/excalidraw/`");
      if (next === code) return null;
      replaced = true;
      return { code: next, map: null };
    },
    // A new version of Excalidraw may write the address in another way. Better to stop here.
    buildEnd(error) {
      if (!error && !replaced) this.error("The address of the fonts of Excalidraw was not found.");
    },
  };
}

const server = "http://127.0.0.1:4780";
// The wiki refuses a request that writes from another origin, so the screens in development
// speak to it as its own screens do.
const toServer = {
  target: server,
  changeOrigin: true,
  configure: (proxy: { on: (event: "proxyReq", listener: (request: { setHeader: (name: string, value: string) => void }) => void) => void }) =>
    proxy.on("proxyReq", (request) => request.setHeader("origin", server)),
};

export default defineConfig({
  root: import.meta.dirname,
  plugins: [react(), localFonts()],
  build: { chunkSizeWarningLimit: 4000 },
  server: { proxy: {
    // Preserve both Host and Origin for the WebSocket handshake.
    "^/api/(rooms|live/(read|edit))/[0-9]+/pointers$": { target: server, ws: true, changeOrigin: false },
    ...Object.fromEntries(["/api", "/render", "/raw", "/logo"].map((path) => [path, toServer])),
  } },
});
