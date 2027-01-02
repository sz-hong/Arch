import { useEffect, useState } from "react"
import { ArrowRight, CircleCheck, FlaskConical, RefreshCw, ShieldCheck } from "lucide-react"
import { call, money, type Project } from "./client"
import { useResume } from "./pages"
import { Experiments } from "./Experiments"
import "./autonomy.css"

type Mode = "workflow" | "prompt" | "skill" | "model"
type Item = {
  study_id: string
  session_id: string
  seq: number
  revision: number
  generation: number
  state: string
  employee: string
  model: string
  alternate_model: string | null
  contract: { name: string; kind: string }
  simulated: boolean
  signals: string[]
  mismatches: number
  metrics: { samples: number; cost: number; attempts: number }
  qa: string | null
  author: string | null
  fresh: boolean
  ready: boolean
  holdout: { passed: boolean; prompt: string; skill: string; sha256: string; suite: string } | null
  budgets: Partial<Record<Mode, number | null>>
  branches: Partial<Record<Mode, number>>
}
type Alert = {
  session_id: string
  profile_id: string
  employee: string
  model: string
  returns: number
  units: number
  cost: number
  signals: string[]
}
type Feed = { items: Item[]; alerts: Alert[]; available: number; before: number | null }
const tags: Record<string, string> = { quality: "品質缺口", cost: "費用偏高", repeat: "重複工作" }
const modes: Record<Mode, string> = {
  workflow: "本機流程",
  prompt: "工作指引",
  skill: "Skill 草稿",
  model: "跨模型",
}
const errors: Record<string, string> = {
  autonomy_stale: "研究或部署版本已更新，請重新整理。",
  autonomy_denied: "請核對公司暫停狀態、研究版本和三方派任。",
  experiment_budget: "預算與試次上限不符，請重新整理。",
  budget_exceeded: "本月可用預算不足，未建立分支。",
}
function explain(x: Item) {
  if (x.state === "manual") return "目前只辨識出文字格式。請先定義驗收條件，系統不會自行推測答案。"
  if (x.state === "queued" || x.state === "retry")
    return "等待空閒名額與同案的研發、QA 派任。來源、研發與 QA 必須分屬三個身分。"
  if (x.state === "dismiss" || x.state === "retire") return "此研究已擱置或停用。"
  if (!x.fresh) return "尚無合格的保留題證據，請到「研發與能力資產」核對版本或重新驗證。"
  if (!x.ready) return "派任或模型已失效，暫停新增實驗。"
  if (x.simulated) return "歷史模擬資料無法外送。外送比較須從原本使用 API 的研究建立。"
  return ""
}

export function Autonomy({ project, projects }: { project: Project; projects: Project[] }) {
  const [pid, choose] = useState(project.project_id)
  const [feed, setFeed] = useState<Feed>()
  const [selected, select] = useState("")
  const [branch, view] = useState<number>()
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  const [before, page] = useState<number>()
  const item = feed?.items.find((x) => x.study_id === selected)
  async function work(f: () => Promise<void>) {
    lock(true)
    report("")
    try {
      await f()
    } catch (e) {
      report(errors[e instanceof Error ? e.message : String(e)] ?? "無法核對狀態，請重新整理。")
    } finally {
      lock(false)
    }
  }
  async function load(project_id: string, cursor?: number, keep?: string) {
    const data = await call<Feed>("autonomy.list", { project_id, before: cursor })
    setFeed(data)
    choose(project_id)
    page(cursor)
    view(undefined)
    select(data.items.find((x) => x.study_id === keep)?.study_id ?? data.items[0]?.study_id ?? "")
  }
  useEffect(() => {
    void work(() => load(pid))
  }, [])
  useResume(() => {
    void work(async () => {
      if (!item) return load(pid, before)
      setFeed(await call<Feed>("autonomy.list", { project_id: pid, before }))
    })
  })
  function open(x: Item, mode: Mode) {
    if (x.branches[mode]) {
      view(x.branches[mode])
      return
    }
    void work(async () => {
      const r = await call<{ branch_id: number }>("autonomy.open", {
        project_id: pid,
        study_id: x.study_id,
        mode,
        revision: x.revision,
        generation: x.generation,
        budget_usd_micro: x.budgets[mode],
      })
      view(r.branch_id)
    })
  }
  return (
    <div className="rd pf auto">
      <fieldset className="rdTop rdLine" disabled={busy}>
        <select aria-label="自主研發專案" value={pid} onChange={(e) => void work(() => load(e.target.value))}>
          {projects.map((p) => (
            <option key={p.project_id} value={p.project_id}>
              {p.name}
              {p.archived ? " · 封存" : ""}
            </option>
          ))}
        </select>
        <span>
          <ShieldCheck />
          本機自動驗證
        </span>
        <small>外送逐次核准 · 本月可用 {feed ? money(feed.available) : "—"}</small>
        <button title="重新整理候選" onClick={() => void work(() => load(pid, before, selected))}>
          <RefreshCw />
        </button>
      </fieldset>
      {error && (
        <div role="alert" className="rdError">
          {error}
        </div>
      )}
      <div className="rdGrid">
        <fieldset className="rdRail" disabled={busy}>
          <div className="rdCaption">
            <FlaskConical /> 研究題目 <small>最新在前</small>
          </div>
          <div className="rdRows">
            {feed?.items.map((x) => (
              <button
                key={x.study_id}
                aria-pressed={x === item}
                onClick={() => {
                  select(x.study_id)
                  view(undefined)
                  report("")
                }}
              >
                <span>
                  <b>{x.contract.name}</b>
                  <em className={x.ready ? "rd-adopt" : ""}>{x.ready ? "已驗證" : "待查核"}</em>
                </span>
                <small>
                  {x.employee} · {x.metrics.samples} 組輸入 · {x.simulated ? "模擬" : x.model}
                </small>
              </button>
            ))}
            {feed?.items.length === 0 && <p>尚無重複工作</p>}
          </div>
          <div className="rdLine">
            <button disabled={!before} onClick={() => void work(() => load(pid))}>
              最新
            </button>
            <button
              disabled={!feed?.before}
              onClick={() => void work(() => load(pid, feed?.before ?? undefined))}
            >
              更多題目
              <ArrowRight />
            </button>
          </div>
        </fieldset>
        <div className="rdBody" key={pid + selected + branch}>
          {branch && item ? (
            <Experiments
              project_id={pid}
              session_id={item.session_id}
              active
              inbox={[]}
              initial={branch}
              back={() => void work(() => load(pid, before, selected))}
            />
          ) : (
            <>
              {feed && feed.alerts.length > 0 && (
                <details className="autoSignals">
                  <summary>實務改善線索 · {feed.alerts.length} 組派任與模型</summary>
                  <small>已結算的直接工作。累計費用達 $0.01 或相關退回達兩件。按費用列出前 20 組。</small>
                  {feed.alerts.map((a) => (
                    <p key={a.session_id + a.profile_id}>
                      <b>
                        {a.employee} · {a.model}
                      </b>
                      　{a.units} 件 · 退回 {a.returns} · {money(a.cost)}　
                      {a.signals.map((s) => tags[s]).join("、")}
                    </p>
                  ))}
                </details>
              )}
              {item && feed ? (
                <fieldset disabled={busy}>
                  <div className="rdLine rdTitle">
                    {item.signals.map((s) => (
                      <span key={s}>{tags[s]}</span>
                    ))}
                    <small>
                      研究 #{item.seq} · {item.simulated ? "模擬" : item.model}
                    </small>
                  </div>
                  <h2>{item.contract.name}</h2>
                  <p>
                    {item.employee} · {item.metrics.samples} 組不同輸入，{item.metrics.attempts}{" "}
                    次嘗試，已完成但答案不符 {item.mismatches} 次。
                  </p>
                  <div className="rdStats">
                    <div>
                      <small>歷史費用</small>
                      <b>{money(item.metrics.cost)}</b>
                    </div>
                    <div>
                      <small>研發承辦</small>
                      <b>{item.author ?? "待派任"}</b>
                    </div>
                    <div>
                      <small>獨立 QA</small>
                      <b>{item.qa ?? "待派任"}</b>
                    </div>
                    <div>
                      <small>保留題</small>
                      <b className={item.fresh ? "rd-adopt" : ""}>{item.fresh ? "3 / 3" : "待驗證"}</b>
                    </div>
                  </div>
                  {item.fresh && (
                    <p className="autoVerified">
                      <CircleCheck />
                      已通過兩題數值驗證與一題範圍檢查 · 0 Token
                    </p>
                  )}
                  {explain(item) && <p>{explain(item)}</p>}
                  {item.holdout && (
                    <>
                      <h3>候選方案</h3>
                      <p>建立分支不會呼叫模型。每次外送需預覽確認，表列費用為整組預留上限。</p>
                      <div className="autoChoices">
                        {(Object.keys(modes) as Mode[]).map((mode) => {
                          const cap = item.budgets[mode]
                          const id = item.branches[mode]
                          const enough = cap != null && cap <= feed.available
                          const note =
                            mode === "workflow"
                              ? "沿用隔離結果，只測原模型"
                              : mode === "model"
                                ? item.alternate_model
                                  ? item.model + " → " + item.alternate_model
                                  : "研發須派任另一個 API 模型"
                                : mode === "prompt"
                                  ? "同一模型，僅變更指引"
                                  : "測試無工具草稿的正文"
                          return (
                            <section key={mode}>
                              <div className="rdLine">
                                <b>{modes[mode]}</b>
                                <small>{cap != null ? money(cap) : "—"}</small>
                              </div>
                              <p>{note}</p>
                              <button
                                disabled={!id && !enough}
                                aria-label={(id ? "查看" : "建立") + modes[mode] + "比較"}
                                onClick={() => open(item, mode)}
                              >
                                {id
                                  ? "查看分支 #" + id
                                  : cap == null
                                    ? "暫不可用"
                                    : !enough
                                      ? "預算不足"
                                      : "建立比較 · " + (mode === "workflow" ? 3 : 6) + " 次"}
                                <ArrowRight />
                              </button>
                            </section>
                          )
                        })}
                      </div>
                      <details>
                        <summary>檢視工作指引與 SKILL.md 草稿</summary>
                        <p>{item.holdout.prompt}</p>
                        <pre>{item.holdout.skill}</pre>
                        <small>
                          {item.holdout.suite} · {item.holdout.sha256}
                        </small>
                      </details>
                    </>
                  )}
                </fieldset>
              ) : (
                <div className="rdEmpty">
                  <FlaskConical />
                  <h2>等待可驗證的工作</h2>
                  <p>同一派任與模型完成三組不同的庫存、加總或報價輸入後，研發與 QA 會在空閒時自動驗證。</p>
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  )
}
