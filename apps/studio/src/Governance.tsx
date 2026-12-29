import { useState, useEffect } from "react"
import { bytes, call, money } from "./client"
import "./governance.css"

type Account = {
  department: string
  employee: string
  revision: number
  project_cap: number | null
  department_remaining: number | null
  cap: number | null
  period: string
  spent: number
  held: number
  eligible: boolean
  active: boolean
  route_revision: number
  profiles: string[]
  delegate: string | null
  delegate_session: string | null
  expires: string | null
  auto_limit: number
  reason: string | null
}
const messages: Record<string, string> = {
  governance_stale: "政策或月份已變更，請重新讀取。",
  delegation_denied: "請確認專案上限、派任與模型路由仍有效。",
  department_budget: "部門上限不可低於已結算與預留的總和。",
  sensitive_input: "理由可能含有機密，請移除後再試。",
  agent_suspended: "總經理遭凍結，無法新增自主授權。",
}
function amount(text: string) {
  return /^\d+$/.test(text) && Number.isSafeInteger(Number(text)) ? Number(text) : -1
}
export default function Governance({ project_id, session_id }: { project_id: string; session_id: string }) {
  const [data, update] = useState<Account>()
  const [cap, change] = useState("")
  const [enabled, toggle] = useState(false)
  const [limit, setLimit] = useState("")
  const [reason, explain] = useState("")
  const [feedback, show] = useState("")
  const [busy, lock] = useState(false)
  const [reload, refresh] = useState(0)
  useEffect(() => {
    let active = true
    lock(true)
    void call<Account>("governance.get", { project_id, session_id })
      .then((d) => {
        if (!active) return
        update(d)
        change(d.cap === null ? "" : String(d.cap))
        const on = d.active && d.delegate_session === session_id
        toggle(on)
        setLimit(on ? String(d.auto_limit) : "")
        explain("")
      })
      .catch(() => {
        if (active) show("無法讀取部門預算，請檢查專案狀態。")
      })
      .finally(() => {
        if (active) lock(false)
      })
    return () => {
      active = false
    }
  }, [project_id, session_id, reload])
  const target = cap === "" ? null : amount(cap)
  const single = enabled ? amount(limit) : 0
  async function save() {
    if (!data || busy) return
    lock(true)
    try {
      const result = await call<{ cancelled: number }>("governance.set", {
        project_id,
        session_id,
        revision: data.revision,
        period: data.period,
        cap: target,
        auto_limit: single,
        route_revision: enabled ? data.route_revision : 0,
        reason: reason.trim(),
      })
      show("已儲存部門政策。" + (result.cancelled ? "已取消 " + result.cancelled + " 項自主工作。" : ""))
      refresh((n) => n + 1)
    } catch (e) {
      show(messages[e instanceof Error ? e.message : String(e)] ?? "儲存失敗，請檢查金額與授權條件。")
      lock(false)
    }
  }
  if (!data) return <p>{feedback || "讀取部門政策…"}</p>
  const total = data.spent + data.held
  const eligible = data.eligible && data.route_revision > 0 && data.project_cap !== null
  const invalid =
    (target !== null && target < total) ||
    (enabled && (!eligible || single <= 0 || single > (target ?? 0))) ||
    !reason.trim() ||
    bytes(reason.trim()) > 512
  return (
    <section className="governance">
      <header>
        <b>{data.department} · 本案計畫</b>
        <small>政策 v{data.revision}</small>
      </header>
      <div className="govBalance">
        <div>
          <small>已結算</small>
          {money(data.spent)}
        </div>
        <div>
          <small>預留與待對帳</small>
          {money(data.held)}
        </div>
        <div>
          <small>部門可用</small>
          {data.department_remaining === null ? "未設限" : money(Math.max(0, data.department_remaining))}
        </div>
      </div>
      <small>累計包含本案子部門。可用額度取本部門與各上級部門剩餘額度的最低值。</small>
      {data.cap !== null && data.cap > 0 && (
        <progress max={data.cap} value={Math.min(total, data.cap)} aria-label="部門預算使用量" />
      )}
      <small>
        專案累計上限　{data.project_cap === null ? "未設定" : money(data.project_cap)}　·　金額以微美元輸入
      </small>
      <label>
        部門累計上限
        <input
          inputMode="numeric"
          value={cap}
          disabled={busy}
          placeholder="留空解除上限"
          onChange={(e) => change(e.target.value)}
        />
      </label>
      {target !== null && target < total && <small role="alert">請輸入至少 {total} 微美元的整數。</small>}
      <div className="govMandate">
        <b>
          {data.active
            ? `已授權 ${data.delegate} · ${data.expires} UTC`
            : data.auto_limit > 0
              ? "舊授權已失效"
              : "目前逐次核准"}
        </b>
        {data.active && (
          <small>每次最多 {money(data.auto_limit)}。此部門限一名員工，儲存會取代原授權。</small>
        )}
        {eligible ? (
          <>
            <label className="planCheck">
              <input
                type="checkbox"
                checked={enabled}
                disabled={busy}
                onChange={(e) => toggle(e.target.checked)}
              />
              本月授權 {data.employee} 自主派送
            </label>
            {enabled && (
              <>
                <small>
                  限新計畫的公開目標與首輪獨立工作。依路由 v{data.route_revision} 選用{" "}
                  {data.profiles.join("、")}，月底或路由改版失效。
                </small>
                <label>
                  單次預留上限
                  <input
                    value={limit}
                    inputMode="numeric"
                    disabled={busy}
                    placeholder="需設定部門上限"
                    onChange={(e) => setLimit(e.target.value)}
                  />
                </label>
                {single > 0 && <small>單次最多 {money(single)}，不得超過部門上限。</small>}
              </>
            )}
          </>
        ) : (
          <small>
            {!data.eligible
              ? "僅市場與研發的有效專員派任可自主派送。"
              : data.project_cap === null
                ? "請先到營運中心設定專案累計上限。"
                : "請先在模型路由設定候選模型。"}
          </small>
        )}
      </div>
      {data.reason && <small>上次變更　{data.reason}</small>}
      <label>
        政策理由
        <input
          value={reason}
          disabled={busy}
          placeholder="記錄預算與授權依據"
          onChange={(e) => explain(e.target.value)}
        />
      </label>
      <small>更新將取消此部門本案排隊與執行中的自主工作。已送出的請求可能收費。</small>
      <div className="planActions">
        <button
          disabled={busy}
          onClick={() => {
            show("")
            refresh((n) => n + 1)
          }}
        >
          重新讀取
        </button>
        <button className="primary" disabled={busy || invalid} onClick={save}>
          {enabled ? "儲存並授權" : data.auto_limit > 0 ? "儲存並關閉自主派送" : "儲存部門預算"}
        </button>
      </div>
      {feedback && <span role="status">{feedback}</span>}
    </section>
  )
}
