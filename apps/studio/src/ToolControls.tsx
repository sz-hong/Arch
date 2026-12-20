import { useEffect, useState, type ReactNode } from "react"
import type { Scope } from "@arch/protocol"
import { call } from "./client"

export interface Grant {
  grant_id: string
  capability: string
  expires_at: string
  snapshot_hash?: string
  file_sha256?: string
}
export const date = (at: string) => new Date(at).toLocaleString("zh-TW", { hour12: false })
export const short = (id: string) => id.slice(0, 8)
export const quote = "cost.quote"
export const kinds: Record<string, string> = {
  [quote]: "費用試算",
  "workspace.read": "文字快照",
  "workspace.file.read": "隔離單檔",
}
function expiresAt(item: unknown): number {
  return item && typeof item === "object" && "expires_at" in item && typeof item.expires_at === "string"
    ? Date.parse(item.expires_at)
    : Infinity
}

// Keep audit pages and registry pages independent. Ignore results from an old scope or query.
export function useListing<T>(method: string, params: object, revision: number | string, history = false) {
  const key = JSON.stringify([method, params, revision])
  const [page, set] = useState<{ key: string; items: T[]; next?: number | string; error?: string }>()
  const [more, loadMore] = useState<{ key: string; cursor: number | string }>()
  const cursor = more?.key === key ? more.cursor : undefined
  const current = page?.key === key ? page : undefined
  useEffect(() => {
    let live = true
    const [method, params] = JSON.parse(key)
    loadMore((old) => (old?.key === key ? old : undefined))
    const request = cursor === undefined ? params : { ...params, [history ? "before_seq" : "cursor"]: cursor }
    call<{ items: T[]; next_cursor?: string; next_before_seq?: number }>(method, request)
      .then((data) => {
        if (live)
          set((old) => ({
            key,
            items: [...(cursor !== undefined && old?.key === key ? old.items : []), ...data.items],
            next: data.next_cursor ?? data.next_before_seq,
          }))
      })
      .catch((e) => {
        if (live) set({ key, items: [], error: message(e) })
      })
    return () => {
      live = false
    }
  }, [key, cursor, history])
  // Drop expired grants and bindings even when the panel stays open.
  const [now, tick] = useState(Date.now)
  const items = current?.items.filter((item) => expiresAt(item) > now) ?? []
  const expiry = items.reduce((min, item) => Math.min(min, expiresAt(item)), Infinity)
  useEffect(() => {
    if (!Number.isFinite(expiry)) return
    const timer = window.setTimeout(() => tick(Date.now()), Math.max(1, expiry - Date.now()))
    return () => clearTimeout(timer)
  }, [expiry, now])
  const next = current?.next
  const footer = !current ? (
    <p>讀取中…</p>
  ) : current.error ? (
    <p role="alert">{current.error}</p>
  ) : next != null ? (
    <button type="button" disabled={next === cursor} onClick={() => loadMore({ key, cursor: next })}>
      {method === "tool.list" ? "載入更多授權" : "載入更多"}
    </button>
  ) : null
  return { items, footer, empty: !!current && !items.length && !current.error }
}

export function Expiry({ at }: { at: string }) {
  return <small>{Date.parse(at) <= Date.now() ? "已到期" : date(at) + " 到期"}</small>
}
export function Duration() {
  return (
    <label>
      有效期限
      <select name="ttl_seconds" defaultValue="3600">
        <option value="300">5 分鐘</option>
        <option value="900">15 分鐘</option>
        <option value="3600">1 小時</option>
        <option value="86400">24 小時</option>
      </select>
    </label>
  )
}
export function PickGrant({ grants, kind = quote, id }: { grants: Grant[]; kind?: string; id?: string }) {
  const [selection, change] = useState(id ?? "")
  const options = grants.filter((g) => g.capability === kind)
  return (
    <label>
      {kinds[kind]}授權
      <select
        name={kind}
        required
        value={options.some((g) => g.grant_id === selection) ? selection : ""}
        onChange={(e) => change(e.target.value)}
      >
        <option value="" disabled>
          {options.length
            ? "選擇有效授權"
            : kind === "workspace.file.read"
              ? "請用 CLI 建立單檔授權"
              : "請先到「工具授權」建立授權"}
        </option>
        {options.map((g) => (
          <option key={g.grant_id} value={g.grant_id}>
            {short(g.grant_id)} · {date(g.expires_at)} 到期
          </option>
        ))}
      </select>
    </label>
  )
}
export function Confirm({ label, reason, act }: { label: string; reason: string; act: () => void }) {
  const [open, show] = useState(false)
  return open ? (
    <div className="tcWarning">
      <span>{reason}</span>
      <button type="button" onClick={() => show(false)}>
        取消
      </button>
      <button
        type="button"
        className="tcDanger"
        onClick={() => {
          show(false)
          act()
        }}
      >
        確認{label}
      </button>
    </div>
  ) : (
    <button className="tcDanger" type="button" onClick={() => show(true)}>
      {label}
    </button>
  )
}
export function Empty({ children }: { children: ReactNode }) {
  return <div className="tcEmpty">{children}</div>
}

export interface Actions {
  scope: Scope
  grants: Grant[]
  revision: number
  run: (work: () => Promise<string>, options?: { refresh?: boolean }) => void
  paused: boolean
}
const errors: Record<string, string> = {
  invalid_skill: "請檢查 SKILL.md 的名稱、版本、摘要、工具宣告與正文。",
  version_conflict: "公司已有相同名稱及版本。請調整版本號再安裝。",
  skill_denied: "版本、綁定或相依授權已失效，請重新整理。",
  tool_denied: "此授權已不可用，請重新整理。",
  mcp_denied: "連線授權無效，請檢查公司狀態及授權期限。",
  mcp_mismatch: "對端的介面不符，已停止。",
  sandbox_unavailable: "此功能需要 Linux x86_64 的隔離執行環境。",
  invalid_request: "請檢查輸入內容與授權範圍。",
  paused: "公司已暫停派送。請先在工作區設定恢復派送。",
  busy: "目前無執行名額，請檢查資源設定或稍後再試。",
  not_found: "項目不存在或已被移除，請重新整理。",
  connection_failed: "連線中斷，請重新整理並核對紀錄後再操作。",
}
export function message(e: unknown) {
  const code = e instanceof Error ? e.message : String(e)
  return errors[code] ?? `操作失敗（${code}）`
}
