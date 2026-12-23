import { useEffect, useState } from "react"
import { BookOpen, RefreshCw, TrendingDown, TrendingUp } from "lucide-react"
import { bytes, call, money } from "./client"
import "./learning.css"

type Scope = { project_id: string; session_id: string }
type Batch = { count: number; passed: number; from: string; to: string; avg_cost: number | null }
type Sample = { run_id: string; revision: number; at: string; passed: boolean; causes: string[] }
type Evidence = { recent: Sample[]; previous: Sample[]; trend: string; practice?: string }
type Group = {
  config: string
  model: string
  reported: string
  task: string
  history_turns: number
  max_output_tokens: number
  release?: string
  total: number
  stamp: string
  history: Batch[]
  current: Batch
  prior: Batch
  tracking: boolean
  progress: Batch
  start: boolean
  complete: boolean
  share: boolean
  evidence: Evidence
}
type Entry = {
  revision: number
  created_at: string
  action: string
  note: string
  config: string
  source_id?: string
  evidence: Evidence
}
type Receipt = {
  seq: number
  at: string
  capability: string
  revision: number
  verdict?: string
  reason?: string
}
type Skill = {
  name: string
  version: string
  skill_id: string
  uses: number
  count: number
  passed: number
  level: string
  receipts: Receipt[]
}
type Report = {
  active: boolean
  groups: Group[]
  log: Entry[]
  skills: Skill[]
  assessments: {
    revision: number
    name: string
    version: string
    event_seq: number
    created_at: string
    verdict: string
    reason: string
  }[]
  plan?: Entry
  truncated: boolean
}
const words: Record<string, string> = {
  insufficient: "樣本不足",
  decline: "退化警示",
  growth: "成效提升",
  stable: "變化有限",
  consistent: "近期穩定",
  practice: "建議練習",
  start: "啟動再培訓",
  cancel: "停止追蹤",
  complete: "確認達標結案",
  share: "發布至部門記憶",
  pass: "通過",
  return: "退回",
  unknown: "證據不足",
  model: "模型",
  agent: "員工",
  knowledge: "知識",
  skill: "Skill",
  direct: "直接任務",
  collaboration: "協作",
  code: "程式修改",
}
const label = (s: string) => words[s] ?? s
const date = (s: string) => new Date(s).toLocaleDateString("zh-TW")
const score = (b: Batch) => (b.count ? b.passed + " / " + b.count : "—")
const avg = (b: Batch) => (b.avg_cost == null ? "—" : money(b.avg_cost))
const caption = (g: Group) =>
  (g.task === "agent" ? "多步工作" : label(g.task)) + " · " + g.reported + " · " + g.config.slice(0, 8)
const valid = (value: string) => !!value.trim() && bytes(value) <= 512
function Samples({ e }: { e: Evidence }) {
  return (
    <div className="learnSamples">
      {[...e.recent, ...e.previous].map((s, i) => (
        <div className="rdLine" key={s.run_id}>
          <small>
            {i < 5 ? "近期" : "前期"} · {date(s.at)}
          </small>
          <code title={s.run_id}>{s.run_id.slice(0, 10)}</code>
          <span>{s.passed ? "通過" : "退回 · " + s.causes.map(label).join("、")}</span>
          <small>複核 #{s.revision}</small>
        </div>
      ))}
    </div>
  )
}
function Chart({ group: g }: { group: Group }) {
  const delta = 20 * (g.current.passed - g.prior.passed)
  return (
    <div className="rdCard learnChart">
      <div className="rdLine">
        <b>實務通過率</b>
        <small>每組 5 件 · 由舊至新</small>
        <em
          className={
            g.evidence.trend === "decline" ? "rd-failed" : g.evidence.trend === "growth" ? "rd-adopt" : ""
          }
        >
          {g.evidence.trend === "decline" ? (
            <TrendingDown />
          ) : g.evidence.trend === "growth" ? (
            <TrendingUp />
          ) : null}
          {label(g.evidence.trend)}
          {g.total >= 10 && " · " + (delta > 0 ? "+" : "") + delta + " 個百分點"}
        </em>
      </div>
      {g.history.length > 0 && (
        <div className="learnBars">
          {g.history.map((w, i) => (
            <div key={i} title={date(w.from) + " – " + date(w.to) + " · 平均 " + avg(w)}>
              <b>{w.passed * 20}%</b>
              <i style={{ height: Math.max(w.passed * 11, 2) }} />
              <small>
                {i === g.history.length - 1
                  ? "近期"
                  : i === g.history.length - 2
                    ? "前期"
                    : "前 " + (g.history.length - i - 1) + " 組"}
              </small>
            </div>
          ))}
        </div>
      )}
      <div className="rdStats">
        <div>
          <small>累計複核</small>
          <b>{g.total} 件</b>
        </div>
        <div>
          <small>前期通過</small>
          <b>{score(g.prior)}</b>
        </div>
        <div>
          <small>近期通過</small>
          <b>{score(g.current)}</b>
        </div>
        <div>
          <small>近期每件均費</small>
          <b>{avg(g.current)}</b>
        </div>
      </div>
      <details>
        <summary>核對近期與前期證據</summary>
        <p>
          按排入順序，取同配置已完成、已結算且經 Owner
          複核的首次嘗試。排除模擬、實驗、管理與外部因素。退化警示需兩組完整樣本且下降至少 40 個百分點。
        </p>
        <Samples e={g.evidence} />
      </details>
    </div>
  )
}

function Assessment({ row, save }: { row: Receipt; save: (v: string, n: string) => void }) {
  const [note, edit] = useState("")
  const [verdict, choose] = useState(row.verdict ?? "unknown")
  return (
    <details className="learnReceipt">
      <summary>
        #{row.seq} · {date(row.at)} · {row.capability} · {row.verdict ? label(row.verdict) : "待複核"}
      </summary>
      {row.reason && (
        <p>
          複核 #{row.revision} · {row.reason}
        </p>
      )}
      <div className="rdLine">
        <select aria-label="使用成效" value={verdict} onChange={(e) => choose(e.target.value)}>
          {["pass", "return", "unknown"].map((v) => (
            <option key={v} value={v}>
              {label(v)}
            </option>
          ))}
        </select>
        <input
          aria-label="使用複核依據"
          placeholder="填寫驗收依據"
          value={note}
          onChange={(e) => edit(e.target.value)}
        />
        <button disabled={!valid(note)} onClick={() => save(verdict, note)}>
          記錄使用成效
        </button>
      </div>
    </details>
  )
}

export function Learning({ scope }: { scope: Scope }) {
  const [data, set] = useState<Report>()
  const [choice, select] = useState("")
  const [comparison, compare] = useState("")
  const [busy, lock] = useState(false)
  const [action, pick] = useState("")
  const [note, edit] = useState("")
  const [error, report] = useState("")
  const [notice, notify] = useState("")
  async function load(method?: string, params?: object) {
    lock(true)
    report("")
    notify("")
    try {
      if (method) {
        await call(method, { scope, ...params })
        notify(method === "learning.assess" ? "已記錄 Skill 使用成效" : "已記錄決策 · " + label(action))
      }
      const next = await call<Report>("learning.get", scope)
      set(next)
      edit("")
      pick("")
    } catch (e) {
      const code = e instanceof Error ? e.message : ""
      report(
        (
          {
            learning_stale: "證據已變更，請重新整理再確認。",
            learning_denied: "請核對派任狀態與達標條件。",
            sensitive_input: "請移除疑似機密內容。",
          } as Record<string, string>
        )[code] ?? "無法確認操作，請重新整理核對紀錄。",
      )
    } finally {
      lock(false)
    }
  }
  useEffect(() => {
    void load()
  }, [])
  const g = data?.groups.find((x) => x.config === choice) ?? data?.groups[0]
  const others = data?.groups.filter((x) => x.task === g?.task && x.config !== g?.config) ?? []
  const other = others.find((x) => x.config === comparison) ?? others[0]
  const actions = g
    ? [
        ...(g.start ? ["start"] : []),
        ...(g.complete ? ["complete"] : []),
        ...(g.tracking ? ["cancel"] : []),
        ...(g.share ? ["share"] : []),
      ]
    : []
  return (
    <fieldset className="learn" disabled={busy}>
      <div className="rdLine">
        <b>長期學習</b>
        <small>實務、Skill 與培訓分開評估</small>
        <button aria-label="重新整理學習紀錄" onClick={() => void load()}>
          <RefreshCw />
        </button>
      </div>
      {error && (
        <p role="alert" className="rdError">
          {error}
        </p>
      )}
      {notice && <p role="status">{notice}</p>}
      {data && (
        <>
          {!data.active && <p>歷史派任僅供查核，無法新增決策。</p>}
          {g ? (
            <>
              <div className="rdLine learnSelect">
                <select
                  aria-label="追蹤配置"
                  value={g.config}
                  onChange={(e) => {
                    select(e.target.value)
                    compare("")
                    pick("")
                    edit("")
                    notify("")
                  }}
                >
                  {data.groups.map((x) => (
                    <option key={x.config} value={x.config}>
                      {x.tracking
                        ? "追蹤中 · "
                        : x.evidence.trend === "decline"
                          ? "退化警示 · "
                          : x.start
                            ? "建議再培訓 · "
                            : ""}
                      {caption(x)}
                    </option>
                  ))}
                </select>
                <small>{data.truncated ? "最多 16 組，追蹤中優先" : data.groups.length + " 組配置"}</small>
              </div>
              <Chart group={g} />
              {other && (
                <details className="learnCompare">
                  <summary>比較同類任務的不同配置</summary>
                  <select
                    aria-label="對照配置"
                    value={other.config}
                    onChange={(e) => compare(e.target.value)}
                  >
                    {others.map((x) => (
                      <option key={x.config} value={x.config}>
                        {caption(x)}
                      </option>
                    ))}
                  </select>
                  {[g, other].map((x) => (
                    <div key={x.config} className="rdLine">
                      <code>{x.config.slice(0, 8)}</code>
                      <span>
                        {x.model} → {x.reported}
                      </span>
                      <small>
                        {x.release ? "工作指引 #" + x.release : "原始指引"} · 歷史 {x.history_turns} 輪 ·
                        輸出上限 {x.max_output_tokens} Token
                      </small>
                      <small>
                        {date(x.current.from)} – {date(x.current.to)}
                      </small>
                      <b>通過 {score(x.current)}</b>
                      <span>均費 {avg(x.current)}</span>
                    </div>
                  ))}
                  <small>各取最近最多 5 件。任務難度與時間可能不同，無法單憑此結果判定改善原因。</small>
                </details>
              )}
              <fieldset disabled={!data.active}>
                {(g.tracking || g.evidence.practice || g.share) && (
                  <div className="rdCard learnPractice">
                    <div className="rdLine">
                      <BookOpen />
                      <b>{g.tracking ? "再培訓追蹤" : g.evidence.practice ? "建議再培訓" : "可傳承經驗"}</b>
                      {g.tracking && (
                        <em>
                          新工作 {g.progress.count} / 5 · 通過 {g.progress.passed} 件
                        </em>
                      )}
                    </div>
                    <p>
                      {g.tracking
                        ? data.plan?.evidence.practice
                        : (g.evidence.practice ??
                          "近期 5 件均通過。可將經過查核的方法整理給本案同部門成員。")}
                    </p>
                    {g.tracking && <p>啟動依據 · {data.plan?.note}</p>}
                    {!g.tracking && data.plan && g.evidence.practice && (
                      <small>已有另一組配置在追蹤中。</small>
                    )}
                    <div className="rdLine">
                      {actions.map((a) => (
                        <button
                          key={a}
                          className={a === "cancel" ? "" : "primary"}
                          onClick={() => {
                            pick(a)
                            edit("")
                          }}
                        >
                          {label(a)}
                        </button>
                      ))}
                    </div>
                    {actions.includes(action) && (
                      <div>
                        <p>
                          {action === "share"
                            ? "僅發布下方文字。請移除私人資料，可在記憶管理撤回。"
                            : "只更新追蹤紀錄。請自行安排練習與複核，不會自動花費或變更權限。"}
                        </p>
                        <textarea
                          aria-label="學習決策內容"
                          placeholder={action === "share" ? "可供同部門重用的方法" : "決策理由與安排"}
                          value={note}
                          onChange={(e) => edit(e.target.value)}
                        />
                        <div className="rdLine">
                          <small>{bytes(note)} / 512 bytes</small>
                          <button onClick={() => pick("")}>取消</button>
                          <button
                            className="primary"
                            disabled={!valid(note)}
                            onClick={() =>
                              void load("learning.decide", { config: g.config, stamp: g.stamp, action, note })
                            }
                          >
                            {action === "share" ? "確認分享摘要" : "確認記錄"}
                          </button>
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </fieldset>
            </>
          ) : (
            <p>尚無符合條件的實務複核。請在「工作履歷」核對已結算的 API 工作。</p>
          )}
          <h3>Skill 使用成效</h3>
          <p>依版本統計本機工具收據。最近 5 次複核中，至少 4 次通過才標示穩定。</p>
          {!data.skills.length && <small>尚無可複核的 Skill 工具收據。</small>}
          <fieldset disabled={!data.active}>
            {data.skills.map((s) => (
              <details className="rdCard" key={s.skill_id}>
                <summary>
                  {s.name} · {s.version}　使用 {s.uses} 次 · 通過 {s.passed} / {s.count} · {label(s.level)}
                </summary>
                {s.receipts.map((row) => (
                  <Assessment
                    key={row.seq + "-" + row.revision}
                    row={row}
                    save={(verdict, reason) =>
                      void load("learning.assess", { seq: row.seq, revision: row.revision, verdict, reason })
                    }
                  />
                ))}
              </details>
            ))}
          </fieldset>
          {data.assessments.length > 0 && (
            <details className="learnSamples">
              <summary>Skill 複核歷程 · 最近 {data.assessments.length} 筆</summary>
              {data.assessments.map((a) => (
                <div key={a.revision}>
                  <small>
                    複核 #{a.revision} · {date(a.created_at)} · 收據 #{a.event_seq} · {a.name} {a.version}
                  </small>
                  <p>
                    {label(a.verdict)} · {a.reason}
                  </p>
                </div>
              ))}
            </details>
          )}
          <h3>學習決策紀錄 · {data.log.length}</h3>
          {data.log.map((l) => (
            <details key={l.revision} className="rdCard">
              <summary>
                #{l.revision} · {date(l.created_at)} · {label(l.action)} · {l.config.slice(0, 8)}
              </summary>
              <p>{l.note}</p>
              {l.source_id && <p>發布時來源 · {l.source_id}</p>}
              <Samples e={l.evidence} />
            </details>
          ))}
        </>
      )}
    </fieldset>
  )
}
