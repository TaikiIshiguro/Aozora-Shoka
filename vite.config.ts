import { defineConfig, type Plugin } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import pkg from "./package.json" with { type: "json" };

const host = process.env.TAURI_DEV_HOST;

/** ブラウザでの開発時だけ dev-books/（変換済みの本文、git 管理外）を /dev-books/ で配信する */
function devBooks(): Plugin {
  return {
    name: "dev-books",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use("/dev-books", async (req, res, next) => {
        const name = decodeURIComponent((req.url ?? "").split("?")[0]).replace(/^\/+/, "");
        if (!/^[\w.-]+$/.test(name)) return next();
        try {
          const body = await readFile(resolve("dev-books", name));
          res.setHeader("Content-Type", name.endsWith(".json") ? "application/json" : "text/html; charset=utf-8");
          res.end(body);
        } catch {
          res.statusCode = 404;
          res.end();
        }
      });
    },
  };
}

export default defineConfig({
  plugins: [svelte(), devBooks()],
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || "127.0.0.1",
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**", "**/dev-books/**"] },
  },
  build: {
    target: "chrome120",
    outDir: "dist",
  },
});
