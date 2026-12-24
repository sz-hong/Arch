import { useEffect, useState } from "react"
import { bytes, call, money, type Profile } from "./client"
import "./routing.css"

const modes = { fixed: "沿用派任模型", economy: "成本優先", quality: "品質優先", locked: "指定單一模型" }
type Mode = keyof typeof modes
const reason: Record<string, string> = {
  disabled: "已停用",
  pending: "費用待核對",
  cooldown: "故障冷卻中",
  tier: "能力不足",
  quality: "近期品質偏低",
  budget_exceeded: "公司餘額不足",
  department_budget: "超過部門上限",
  project_budget: "超過專案上限",
  project_suspended: "專案暫停",
  context_limit: "超出視窗",
}
type Candidate = { profile_id: string; tier: number }
export type Decision = {
  mode: Mode
  revision: number
  tier: number
  selected: string | null
  candidates: (Candidate & {
    model: string
    kind: string
    origin: string
    reason: string | null
    reserved: number | null
    reported: string | null
    elapsed_ms: number | null
    passed: number
    reviewed: number
    mean_cost: number | null
    retry_at: string | null
  })[]
}
type Data = {
  policy: { mode: Mode; revision: number; candidates: Candidate[]; reason?: string }
  history: {
    run_id: string
    node: string
    decision: Decision
    reason: string
    actual: number | null
    state: string
  }[]
  skills: { name: string; version: string; passed: number; reviewed: number }[]
}
const protocol = (kind: string) => (kind === "responses" ? "Responses" : "Chat")
const tier = (n: number) => (n === 2 ? "進階" : "一般")
export function Evidence({ route }: { route: Decision }) {
  return (
    <section className="routeEvidence">
      <strong>
        {modes[route.mode]} · {tier(route.tier)}任務 · v{route.revision}
      </strong>
      {!route.selected && <p role="alert">沒有符合條件的模型，請返回調整授權或預算。</p>}
      {route.candidates.map((c) => (
        <article key={c.profile_id} data-selected={route.selected === c.profile_id}>
          <div>
            <b>
              {c.model} · {protocol(c.kind)}
            </b>
            <span>
              {c.reason
                ? (reason[c.reason] ?? c.reason)
                : c.profile_id === route.selected
                  ? "已選用"
                  : "備選"}
            </span>
          </div>
          <small>
            {c.origin} · {c.profile_id.slice(0, 8)} · {tier(c.tier)}
          </small>
          {c.reason === "cooldown" && c.retry_at && (
            <small>可重試時間 {new Date(c.retry_at).toLocaleTimeString()}</small>
          )}
          {c.reserved !== null && (
            <small>
              預留 {money(c.reserved)} · 同類首輪通過 {c.passed}/{c.reviewed}{" "}
              {c.reviewed < 3 && "（樣本不足）"}
            </small>
          )}
          {c.reported && (
            <small>
              {c.reported} · 平均 {c.elapsed_ms} ms {c.mean_cost !== null && money(c.mean_cost)}
            </small>
          )}
        </article>
      ))}
    </section>
  )
}

export default function Routing({
  project_id,
  session_id,
  profiles,
  saved,
}: {
  project_id: string
  session_id: string
  profiles: Profile[]
  saved: () => void
}) {
  const [data, update] = useState<Data>()
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  const [mode, change] = useState<Mode>("fixed")
  const [candidates, pick] = useState<Candidate[]>([])
  const [note, write] = useState("")
  const [reload, refresh] = useState(0)
  useEffect(() => {
    let active = true
    report("")
    void call<Data>("routing.get", { project_id, session_id })
      .then((d) => {
        if (!active) return
        update(d)
        change(d.policy.mode)
        pick(d.policy.candidates)
        write("")
      })
      .catch(() => {
        if (active) report("無法取得此派任的授權，請確認員工仍在職且未凍結。")
      })
    return () => {
      active = false
    }
  }, [project_id, session_id, reload])
  const valid = mode === "fixed" || (mode === "locked" ? candidates.length === 1 : candidates.length > 0)
  async function save() {
    if (!data || busy) return
    lock(true)
    try {
      await call("routing.set", {
        project_id,
        session_id,
        revision: data.policy.revision,
        mode,
        candidates,
        reason: note.trim(),
      })
      saved()
    } catch (e) {
      report(
        String(e).includes("routing_stale")
          ? "規則已有新版，請重新載入。"
          : "無法更新，請檢查模型、總經理狀態與理由。",
      )
    } finally {
      lock(false)
    }
  }
  return (
    <section className="routeEditor">
      {error && (
        <p role="alert">
          {error} <button onClick={() => refresh((n) => n + 1)}>重新載入</button>
        </p>
      )}
      {data && (
        <>
          <strong>派任授權 · v{data.policy.revision}</strong>
          <small>適用這名員工在本專案的所有計畫。路由改版會使自主派送授權失效。</small>
          {data.policy.reason && <small>上次變更　{data.policy.reason}</small>}
          <label>
            選擇策略
            <select
              disabled={busy}
              value={mode}
              onChange={(e) => {
                const next = e.target.value as Mode
                change(next)
                if (next === "fixed") pick([])
                if (next === "locked") pick(candidates.slice(0, 1))
              }}
            >
              {Object.entries(modes).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
            </select>
          </label>
          {mode !== "fixed" && (
            <>
              <small>
                {mode === "locked" ? "僅允許一個模型，故障時停止。" : "最多六個模型。排名相同時依勾選順序。"}{" "}
                QA、多份上游、長輸入或已完成後重做需進階能力。
              </small>
              {profiles.map((p) => {
                const id = p.profile_id
                const index = candidates.findIndex((c) => c.profile_id === id)
                const c = candidates[index]
                return (
                  <article key={id}>
                    <label>
                      <input
                        type="checkbox"
                        checked={!!c}
                        disabled={busy || (!c && (p.disabled || candidates.length >= 6))}
                        onChange={() => {
                          const next = { profile_id: id, tier: 1 }
                          pick(
                            c
                              ? candidates.filter((x) => x !== c)
                              : mode === "locked"
                                ? [next]
                                : [...candidates, next],
                          )
                        }}
                      />
                      {c && `${index + 1}. `}
                      {p.model} · {protocol(p.kind)} {p.disabled && "已停用"}
                    </label>
                    {c && (
                      <select
                        aria-label={`${p.model} 能力`}
                        disabled={busy}
                        value={c.tier}
                        onChange={(e) =>
                          pick(candidates.map((x) => (x === c ? { ...x, tier: Number(e.target.value) } : x)))
                        }
                      >
                        <option value="1">一般</option>
                        <option value="2">進階</option>
                      </select>
                    )}
                    <small>
                      {p.origin} · {id.slice(0, 8)} · 視窗 {p.limits.context_tokens}
                    </small>
                    <small>
                      每百萬 tokens　輸入 {money(p.limits.input_micro_per_million)}　輸出{" "}
                      {money(p.limits.output_micro_per_million)}
                    </small>
                  </article>
                )
              })}
            </>
          )}
          <label>
            變更理由
            <input
              value={note}
              disabled={busy}
              onChange={(e) => write(e.target.value)}
              placeholder="說明模型選擇與授權範圍"
            />
          </label>
          <small>儲存會取消此派任排隊及執行中的計畫工作。已送出的請求可能產生費用。</small>
          <button
            className="primary"
            disabled={busy || !valid || !note.trim() || bytes(note.trim()) > 512}
            onClick={save}
          >
            儲存路由
          </button>
          {data.history.length > 0 && (
            <details>
              <summary>最近路由紀錄 · {data.history.length}</summary>
              {data.history.map((h) => (
                <details key={h.run_id}>
                  <summary>
                    {h.node} · {h.state} · {h.actual === null ? "未結算" : money(h.actual)}
                  </summary>
                  <code>{h.run_id}</code>
                  <p>{h.reason}</p>
                  <Evidence route={h.decision} />
                </details>
              ))}
            </details>
          )}
          {data.skills.length > 0 && (
            <details>
              <summary>本機 Skill 通過紀錄 · 獨立評估</summary>
              {data.skills.map((s, i) => (
                <p key={i}>
                  {s.name} v{s.version} · {s.passed}/{s.reviewed}
                </p>
              ))}
            </details>
          )}
        </>
      )}
    </section>
  )
}
