// Build the sibling binary in the same Cargo profile before Tauri starts.
import { spawnSync } from "node:child_process"
import { fileURLToPath } from "node:url"
import { createRequire } from "node:module"
const require = createRequire(import.meta.url)
const args = process.argv.slice(2)
const profile = args.includes("--release") || (args[0] === "build" && !args.includes("--debug"))
if (["dev", "build"].includes(args[0])) {
  const build = spawnSync("cargo", ["build", "--locked", "-p", "arch-core", ...(profile ? ["--release"] : [])], { stdio: "inherit" })
  if (build.status !== 0) process.exit(build.status ?? 1)
}
const tauri = spawnSync(process.execPath, [require.resolve("@tauri-apps/cli/tauri.js"), ...args], {
  stdio: "inherit", cwd: fileURLToPath(new URL("../apps/desktop/", import.meta.url))
})
process.exitCode = tauri.status ?? 1
