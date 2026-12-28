import { useEffect, useRef, useState } from "react"
import { ArrowLeft, Database, Download, FileCode2, Play, ShoppingBag, Square } from "lucide-react"
import { strToU8, zipSync } from "fflate"
import { call } from "./client"
import catalog from "../../../examples/orders/shop.json?raw"
import "./orders.css"

const templates = import.meta.glob<string>(
  [
    "../../../examples/orders/Cargo.toml",
    "../../../examples/orders/Cargo.lock",
    "../../../examples/orders/README.md",
    "../../../examples/orders/render.yaml",
    "../../../examples/orders/public/*.{js,css,html}",
    "../../../examples/orders/public/_headers",
    "../../../examples/orders/public/_routes.json",
    "../../../examples/orders/functions/api/*.js",
    "../../../examples/orders/src/*.{rs,sql}",
  ],
  { eager: true, query: "?raw", import: "default" },
)
type Running = {
  running: true
  url: string
  head: string
  session_id: string
  remaining: number
  schema: number
}
type State = Running | { running: false }
type Props = {
  project_id: string
  head: string
  exists: boolean
  dirty: boolean
  busy: boolean
  paused: boolean
  work: (fn: () => Promise<void>) => Promise<void>
  refresh: () => Promise<void>
  back: () => void
  edit: (path: string, initial: string) => void
}
export default function Orders({
  project_id,
  head,
  exists,
  dirty,
  busy,
  paused,
  work,
  refresh,
  back,
  edit,
}: Props) {
  const [state, set] = useState<State>()
  const [ready, loaded] = useState(false)
  const [error, warn] = useState("")
  const frame = useRef<HTMLIFrameElement>(null)
  const app = state?.running ? state : undefined
  const origin = app ? new URL(app.url) : undefined
  const valid =
    app && origin?.protocol === "http:" && origin.hostname === "127.0.0.1" && app.head === head && !paused
  const status = () => call<State>("orders.status", { project_id })
  useEffect(() => {
    if (busy) return
    let active = true,
      timer: number
    async function poll() {
      try {
        const fresh = await status()
        if (!active) return
        set(fresh)
        if (fresh.running) timer = window.setTimeout(poll, 2000)
        else loaded(false)
      } catch {
        if (active) {
          set({ running: false })
          warn("無法確認服務狀態，請重新整理。")
        }
      }
    }
    void poll()
    return () => {
      active = false
      clearTimeout(timer)
    }
  }, [project_id, busy, head])
  function start() {
    void work(async () => {
      warn("")
      loaded(false)
      let oid = head
      if (!exists) {
        oid = (
          await call<{ oid: string }>("workspace.save", {
            project_id,
            head,
            path: "shop.json",
            content: catalog,
          })
        ).oid
        await refresh()
      }
      set(await call<State>("orders.start", { project_id, head: oid }))
    })
  }
  function stop() {
    if (!app) return
    void work(async () => {
      set(await call<State>("orders.stop", { project_id, session_id: app.session_id }))
      loaded(false)
    })
  }
  function login(account: string) {
    if (!valid || !ready) return
    void work(async () => {
      const { code } = await call<{ code: string }>("orders.ticket", {
        project_id,
        session_id: app.session_id,
        account,
      })
      frame.current?.contentWindow?.postMessage({ type: "orders.ticket", code }, origin.origin)
    })
  }
  function download() {
    if (!valid || dirty) return
    void work(async () => {
      const { content } = await call<{ content: string }>("workspace.read", {
        project_id,
        head,
        path: "shop.json",
      })
      const fresh = await status()
      if (!fresh.running || fresh.session_id !== app.session_id || fresh.head !== head)
        throw Error("orders_stale")
      const files: Record<string, Uint8Array> = { "shop.json": strToU8(content) }
      for (const [name, src] of Object.entries(templates)) files[name.split("/orders/")[1]] = strToU8(src)
      const url = URL.createObjectURL(new Blob([new Uint8Array(zipSync(files))], { type: "application/zip" }))
      const a = document.createElement("a")
      a.href = url
      a.download = "orders-" + head.slice(0, 8) + ".zip"
      a.click()
      window.setTimeout(() => URL.revokeObjectURL(url), 60000)
    })
  }
  return (
    <div className="os">
      <header>
        <button onClick={back} disabled={busy}>
          <ArrowLeft />
          返回建置
        </button>
        <b>全端訂單</b>
        <span>
          {app
            ? "執行中 · " + Math.floor(app.remaining / 60) + ":" + String(app.remaining % 60).padStart(2, "0")
            : state
              ? "已停止"
              : "檢查中"}
        </span>
        {app && (
          <>
            <button disabled={busy || !valid || dirty} onClick={download}>
              <Download />
              匯出全端 ZIP
            </button>
            <button disabled={busy} onClick={stop}>
              <Square />
              停止服務
            </button>
          </>
        )}
      </header>
      {valid ? (
        <>
          <div className="osTools">
            <span>試用身分</span>
            {(
              [
                ["customer", "顧客 A"],
                ["guest", "顧客 B"],
                ["manager", "門市管理員"],
              ] as const
            ).map(([key, title]) => (
              <button key={key} disabled={busy || !ready} onClick={() => login(key)}>
                {title}
              </button>
            ))}
            <small>切換會清空購物袋</small>
            <code>
              <Database />
              PostgreSQL · v{app.schema}　{head.slice(0, 8)}
            </code>
          </div>
          <iframe
            key={app.session_id}
            title="門市訂單系統"
            src={app.url}
            ref={frame}
            sandbox="allow-scripts allow-forms allow-same-origin"
            referrerPolicy="no-referrer"
            onLoad={() => loaded(true)}
          />
          <footer>僅限本機 · 每次啟動最多執行 10 分鐘。停止後保留訂單。匯出僅含程式、菜單與資料庫遷移。</footer>
        </>
      ) : (
        <section>
          <ShoppingBag />
          <h2>門市點餐與訂單管理</h2>
          <p>
            在同一個網站測試顧客下單和門市接單。每個專案都有獨立的 PostgreSQL 資料庫，服務重啟後仍保留訂單。
          </p>
          <div className="osMenu">
            <b>shop.json</b>
            <span>{dirty ? "有未儲存的草稿" : exists ? "Owner " + head.slice(0, 8) : "將新增範例菜單"}</span>
          </div>
          {!exists && !dirty && <pre>{catalog}</pre>}
          <div className="osLaunch">
            <button disabled={busy} onClick={() => edit("shop.json", catalog)}>
              <FileCode2 />
              編輯菜單
            </button>
            <button className="primary" disabled={busy || !state || paused || dirty || !!app} onClick={start}>
              <Play />
              {exists ? "啟動訂單服務" : "儲存範例並啟動"}
            </button>
          </div>
          <small>
            {error ||
              (dirty
                ? "請先在工作區儲存 shop.json。"
                : paused
                  ? "公司已暫停。"
                  : "啟動時將建立或升級此專案的訂單資料庫。請使用合成資料。")}
          </small>
        </section>
      )}
    </div>
  )
}
