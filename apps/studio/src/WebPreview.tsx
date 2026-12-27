import { useEffect, useRef, useState } from "react"
import { ArrowLeft, Box, Globe, Monitor, Play, RotateCw, Smartphone, Square, Terminal } from "lucide-react"
import { call } from "./client"
import "./webPreview.css"

type Service =
  | { running: false }
  | {
      running: true
      head: string
      report_id: string
      session_id: string
      url: string
      runtime: string
      remaining: number
      dependencies: number
      modules: number
      logs: { status: string; elapsed_ms: number }[]
    }
type Props = {
  project_id: string
  head: string
  report_id: string
  busy: boolean
  paused: boolean
  back: () => void
  work: (action: () => Promise<void>) => Promise<void>
}
const help = "help · start · stop · status · logs · clear"
export default function WebPreview({ project_id, head, report_id, busy, paused, back, work }: Props) {
  const [state, update] = useState<Service>()
  const [phone, narrow] = useState(false)
  const [nonce, reload] = useState(0)
  const [command, type] = useState("")
  const [lines, record] = useState(["本機指令", help])
  const end = useRef<HTMLPreElement>(null)
  const service = state?.running ? state : undefined
  const info = service ? new URL(service.url) : undefined
  const valid =
    service &&
    service.head === head &&
    service.report_id === report_id &&
    info?.protocol === "http:" &&
    info.hostname === "127.0.0.1"
  const logs = service?.logs.map((l) => "POST /run   " + l.status + "   " + l.elapsed_ms + " ms") ?? []
  const append = (...text: string[]) => record((old) => [...old, ...text].slice(-36))
  useEffect(() => {
    if (busy) return
    let live = true
    let timer: number
    async function refresh() {
      try {
        const fresh = await call<Service>("web.status", { project_id })
        if (!live) return
        update(fresh)
        if (fresh.running) timer = window.setTimeout(refresh, 1200)
        else if (service) append("服務已停止，請核對版本與執行限制。")
      } catch {
        if (live) {
          update({ running: false })
          append("無法取得服務狀態。")
        }
      }
    }
    void refresh()
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [project_id, busy, service?.session_id])
  useEffect(() => {
    if (end.current) end.current.scrollTop = end.current.scrollHeight
  }, [lines])
  function execute(raw: string) {
    if (busy) return
    const cmd = raw.trim()
    type("")
    if (cmd === "clear") {
      record([])
      return
    }
    if (!["help", "status", "logs", "start", "stop"].includes(cmd)) {
      append("僅接受以下指令", help)
      return
    }
    append("$ " + cmd)
    if (cmd === "help") return append(help)
    if (cmd === "logs") return append(...(logs.length ? logs : ["尚無試用紀錄"]))
    if (cmd === "status")
      return append(
        service ? service.runtime + " · " + info?.host + " · " + service.remaining + " 秒" : "已停止",
      )
    if (cmd === "start" && (paused || service)) return append(paused ? "公司已暫停" : "服務已啟動")
    if (cmd === "stop" && !service) return append("已停止")
    void work(async () => {
      const fresh =
        cmd === "start"
          ? await call<Service>("web.start", { project_id, head, report_id })
          : await call<Service>("web.stop", { project_id, session_id: service?.session_id })
      update(fresh)
      if (fresh.running)
        append(
          "啟動 " + fresh.runtime,
          "載入 " + fresh.modules + " 個模組與 " + fresh.dependencies + " 個依賴",
          "就緒 · " + new URL(fresh.url).host,
        )
      else append("服務已停止")
    })
  }
  return (
    <div className="wp">
      <header>
        <button disabled={busy} onClick={back}>
          <ArrowLeft />
          返回專案
        </button>
        <b>Web 預覽</b>
        <span data-ok={!!service}>
          {service
            ? "執行中 · " +
              Math.floor(service.remaining / 60) +
              ":" +
              String(service.remaining % 60).padStart(2, "0")
            : state
              ? "已停止"
              : "讀取中"}
        </span>
        {service ? (
          <button className="wpStop" disabled={busy} onClick={() => execute("stop")}>
            <Square />
            停止服務
          </button>
        ) : (
          <button className="primary" disabled={busy || paused || !state} onClick={() => execute("start")}>
            <Play />
            啟動服務
          </button>
        )}
      </header>
      <div className="wpBody">
        <div className="wpBrowser">
          <div className="wpBar">
            <Globe />
            <code>{info?.host ?? "僅限本機"}</code>
            <button title="桌面寬度" aria-pressed={!phone} onClick={() => narrow(false)}>
              <Monitor />
            </button>
            <button title="手機寬度" aria-pressed={phone} onClick={() => narrow(true)}>
              <Smartphone />
            </button>
            <button title="重新載入應用程式" disabled={!valid} onClick={() => reload((n) => n + 1)}>
              <RotateCw />
            </button>
          </div>
          {valid ? (
            <iframe
              key={nonce}
              className={phone ? "wpPhone" : ""}
              title="應用程式預覽"
              referrerPolicy="no-referrer"
              sandbox="allow-scripts allow-same-origin allow-forms"
              src={service.url}
            />
          ) : (
            <div className="wpEmpty">
              <Globe />
              <b>{service ? "目前版本已過期" : "等待啟動本機服務"}</b>
              <small>只提供已通過測試的版本。請使用合成資料。</small>
            </div>
          )}
        </div>
        <aside>
          <h3>
            <Box />
            執行環境
          </h3>
          <div className="wpInfo">
            <span>Owner 版本</span>
            <code>{head.slice(0, 8)}</code>
            <span>執行引擎</span>
            <b>{service?.runtime.split("-")[0] ?? "待啟動"}</b>
            <span>依賴快取</span>
            <b>{service ? service.dependencies + " 個 · 記憶體" : "未載入"}</b>
            <span>磁碟寫入</span>
            <b>禁止</b>
            <span>程式對外連線</span>
            <b>禁止</b>
          </div>
          <small>離開此頁仍會執行，最多 10 分鐘。版本變更或公司暫停時關閉。</small>
          <h3>
            <Terminal />
            受控終端機
          </h3>
          <form
            onSubmit={(e) => {
              e.preventDefault()
              execute(command)
            }}
          >
            <pre ref={end} aria-live="polite">
              {lines.join("\n")}
            </pre>
            <label>
              $
              <input
                disabled={busy}
                value={command}
                onChange={(e) => type(e.target.value)}
                autoComplete="off"
                spellCheck={false}
                aria-label="預覽指令"
                maxLength={32}
                placeholder="輸入 help 查看指令"
              />
            </label>
          </form>
          <small>{logs.at(-1) ?? "尚無執行請求"}</small>
        </aside>
      </div>
    </div>
  )
}
