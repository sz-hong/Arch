// Only trusted, lockfile-pinned code enters this build. Never load a project config.
import { build } from "vite"
import { fileURLToPath } from "node:url"
const path = (p) => fileURLToPath(new URL(p, import.meta.url))
await build({
  configFile: false,
  envFile: false,
  publicDir: false,
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
  build: {
    lib: {
      entry: path("renderer.js"),
      name: "ArchRenderer",
      formats: ["iife"],
      fileName: () => "renderer.js",
    },
    outDir: path("../../../target/arch-frontend"),
    emptyOutDir: false,
    target: "es2022",
    minify: "esbuild",
  },
})
