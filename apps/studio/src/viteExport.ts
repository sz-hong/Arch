import { strToU8, zipSync } from "fflate"
import { call } from "./client"
import type { Status } from "./CodeWorkspace"

// Export only the approved manifest's source paths. Project config files,
// install hooks, npm metadata and HTML are never copied into the toolchain.
export async function viteExport(
  project_id: string,
  head: string,
  report: string,
  read: (path: string) => Promise<string>,
) {
  const manifest = await read("arch.json")
  const { entry, modules, style, npm } = JSON.parse(manifest)
  if (!/^[a-zA-Z][a-zA-Z0-9_]*$/.test(entry)) throw Error("invalid_manifest")
  const files: Record<string, Uint8Array> = {}
  const names = new Set<string>()
  const sources: string[] = [...modules, ...(style ? [style] : [])]
  for (const path of sources) {
    if (!/^src\/[a-zA-Z][a-zA-Z0-9_]*\.(tsx?|css)$/.test(path) || names.has(path.toLowerCase()))
      throw Error("export_path")
    names.add(path.toLowerCase())
    files[path] = strToU8(await read(path))
  }
  const current = await call<Status>("workspace.status", { project_id })
  const latest = current.products.project_report
  if (
    current.head !== head ||
    latest?.oid !== head ||
    latest.report_id !== report ||
    !latest.passed ||
    latest.suite !== "react-vite-v1"
  )
    throw Error("workspace_stale")
  files["arch.json"] = strToU8(manifest)
  files["package.json"] = strToU8(
    JSON.stringify(
      {
        name: "arch-frontend",
        private: true,
        type: "module",
        scripts: { dev: "vite --host 127.0.0.1", build: "vite build" },
        dependencies: { react: "19.3.1", "react-dom": "19.3.1", ...(npm.clsx ? { clsx: "2.1.1" } : {}) },
        devDependencies: {
          vite: "7.3.8",
          typescript: "5.9.3",
          "@types/react": "19.3.0",
          "@types/react-dom": "19.3.1",
        },
      },
      null,
      2,
    ),
  )
  files["index.html"] = strToU8(
    '<!doctype html><html lang="zh-Hant"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Arch</title><div id="root"></div><script type="module" src="/main.tsx"></script></html>',
  )
  files["main.tsx"] = strToU8(
    [
      'import { createRoot } from "react-dom/client"',
      'import App from "./src/' + entry + '"',
      style ? 'import "./' + style + '"' : "",
      'createRoot(document.getElementById("root")!).render(<App />)',
    ].join("\n"),
  )
  files["tsconfig.json"] = strToU8(
    JSON.stringify(
      {
        compilerOptions: {
          jsx: "react-jsx",
          target: "ES2022",
          module: "ESNext",
          moduleResolution: "Bundler",
          noEmit: true,
          strict: true,
          skipLibCheck: true,
        },
        include: ["src", "main.tsx"],
      },
      null,
      2,
    ),
  )
  files["README.md"] = strToU8(
    "# Arch 前端專案\n\nOwner 版本 " +
      head +
      "\n\n請先審查全部原始碼。離開 Arch 後會以一般瀏覽器權限執行，隔離與網路限制不再適用。\n\n使用 Node.js 24，審核依賴後以 npm install --ignore-scripts 安裝。npm run dev 啟動本機 Vite，npm run build 建置至 dist。\n",
  )
  const url = URL.createObjectURL(new Blob([new Uint8Array(zipSync(files))], { type: "application/zip" }))
  const link = document.createElement("a")
  link.href = url
  link.download = "arch-vite-" + head.slice(0, 8) + ".zip"
  link.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 60000)
}
