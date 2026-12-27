import { useEffect, useState } from "react"
import { ClipboardCheck, ShieldCheck, Target } from "lucide-react"
import { bytes, call, money } from "./client"

type Strategy = {
  revision: number
  objective?: string
  interval_hours?: number
  auto_balance?: boolean
  current_goal: boolean
  due?: string
  reason?: string
}
type Team = {
  key: string
  total: number
  verified: number
  blocked: number
  approval: number
  unavailable: number
  review: number
  issue?: string
}
type Snapshot = {
  work: Omit<Team, "key"> & {
    plans: number
    acceptance: number
    overloaded: number
    build_failures: string[]
    teams: Team[]
  }
  cost: {
    spent: number
    held: number
    forecast: number | null
    cap: number | null
    available: number
    suspended: boolean
  }
  risk: string | null
  proposal:
    | { action: "suspend" }
    | {
        action: "rebalance"
        title: string
        from: string
        to: string
        model: string
        new_model: string
        load: number
        new_load: number
        state: string
        attempt: number
      }
    | null
}
type Report = {
  id: number
  strategy: number
  scheduled: boolean
  created_at: string
  latest: boolean
  review: string
  goal: string
  objective: string
  snapshot: Snapshot
  decision: { actor: string; approved: boolean; reason: string } | null
}
type View = {
  mission: { revision: number; goal: string; reason: string }
  strategy: Strategy
  reports: Report[]
  before: number | null
  frozen: boolean
}
type Props = { project: string; paused: boolean; save: (method: string, params: object) => void }
const labels: Record<string, string> = {
  market: "市場研究",
  research: "技術研發",
  product: "產品",
  engineering: "工程",
  marketing: "行銷",
  qa: "品質保證",
}
const risks: Record<string, string> = {
  company: "預估超過公司本月可用額度",
  project: "預估超過專案累計上限",
  pending: "有費用待對帳",
  unknown: "無法估算剩餘費用",
}
const checks: Record<string, string> = {
  observe: "持續追蹤",
  declined: "Owner 已退回相同建議，手動巡檢可重新評估",
  owner_required: "需 Owner 裁決",
  oversight_hold: "監察已攔下自動改派，請先查核未結案事件或暫扣",
  cleared: "已通過自動改派檢查，請至監察中心複查",
}
const valid = (s: string) => !!s.trim() && bytes(s) <= 512
const time = (s: string) => new Date(s).toLocaleString("zh-TW", { hour12: false })
function Editor({
  view,
  company,
  close,
  save,
  project,
}: Props & { view: View; company: boolean; close: () => void }) {
  const s = view.strategy
  const [text, write] = useState(company ? view.mission.goal : (s.objective ?? ""))
  const [note, explain] = useState("")
  const [hours, setHours] = useState(s.interval_hours ?? 0)
  const [auto, setAuto] = useState(s.current_goal && !!s.auto_balance)
  const submit = () =>
    company
      ? save("management.goal", { revision: view.mission.revision, goal: text, reason: note })
      : save("management.strategy", {
          project_id: project,
          revision: s.revision,
          goal_revision: view.mission.revision,
          objective: text,
          interval_hours: hours,
          auto_balance: auto,
          reason: note,
        })
  return (
    <div className="rdCard gmEditor">
      <label>
        {company ? "公司目標" : "專案策略"}
        <textarea
          aria-label={company ? "公司目標" : "專案策略"}
          value={text}
          onChange={(e) => write(e.target.value)}
        />
      </label>
      {company ? (
        <p>儲存後所有專案的舊策略停止生效，須逐案重新授權。</p>
      ) : (
        <>
          <div className="rdLine">
            <label>
              巡檢頻率{" "}
              <select
                value={hours}
                onChange={(e) => {
                  setHours(Number(e.target.value))
                  setAuto(false)
                }}
              >
                {[0, 1, 6, 24].map((n) => (
                  <option key={n} value={n}>
                    {n ? "每 " + n + " 小時" : "僅手動"}
                  </option>
                ))}
              </select>
            </label>
            <label>
              <input
                type="checkbox"
                disabled={!hours}
                checked={auto}
                onChange={(e) => setAuto(e.target.checked)}
              />{" "}
              授權自動改派
            </label>
          </div>
          <p>
            開啟定期巡檢後，恢復派送時即可首巡。每輪最多改派一件未嘗試的等待工作，限同部門、同模型設定且負載相差至少兩件。費用仍須另行核准。
          </p>
        </>
      )}
      <label>
        設定理由
        <textarea aria-label="設定理由" value={note} onChange={(e) => explain(e.target.value)} />
      </label>
      <div className="rdLine">
        <small>每欄限 512 位元組</small>
        <button onClick={close}>取消</button>
        <button className="primary" disabled={!valid(text) || !valid(note)} onClick={submit}>
          {company ? "儲存公司目標" : "儲存專案策略"}
        </button>
      </div>
    </div>
  )
}

function Findings({ record: r, view, save, project }: { record: Report; view: View } & Props) {
  const [reason, set] = useState("")
  const { work: w, cost: c, proposal: p, risk } = r.snapshot
  const current = r.latest && view.strategy.current_goal && r.strategy === view.strategy.revision
  const decide = (approve: boolean) =>
    save("management.decide", { project_id: project, report_id: r.id, reason, approve })
  if (r.review === "inspection_failed")
    return <p className="rdError">巡檢失敗，未執行調整。請至監察中心查核。</p>
  return (
    <>
      {!current && (
        <p className="gmArchive">
          歷史快照 · {r.goal} ／ {r.objective}
        </p>
      )}
      <div className="rdStats">
        {[
          ["已核對節點", w.verified + " / " + w.total],
          ["在手 ≥ 2 件", w.overloaded + " 人"],
          ["受阻節點", w.blocked],
          ["待驗收計畫", w.acceptance],
        ].map(([name, v]) => (
          <div key={name}>
            <small>{name}</small>
            <b>{v}</b>
          </div>
        ))}
      </div>
      <section className="rdCard gmResult">
        <div className="rdLine">
          <ShieldCheck />
          <b>監察檢查</b>
          <span>{checks[r.review]}</span>
        </div>
        {w.build_failures.length > 0 && (
          <p className="gmWarning">目前版本驗證失敗 · {w.build_failures.join("、")}，請至開發工作區核對。</p>
        )}
        {risk && <p className="gmWarning">{risks[risk]}</p>}
        {p?.action === "suspend" && <p>建議暫停本案計畫派送。保留既有排隊與預留金，執行中的工作可完成。</p>}
        {p?.action === "rebalance" && (
          <>
            <p>
              <b>{p.title}</b>　{p.from} → {p.to}
            </p>
            <p>
              原負責人 {p.model} · 在手 {p.load} 件　候選人 {p.new_model} · 在手 {p.new_load} 件
            </p>
            {p.state === "blocked" && p.attempt > 0 && <p className="gmWarning">改派會消耗一次返工。</p>}
          </>
        )}
        {!p && (
          <p>
            {c.suspended ? "專案已暫停派送。" : "本輪無調度建議。"}
            {w.unavailable > 0 && "請核對失效派任或停用的模型。"}
            {w.blocked > 0 && "請至計畫檢視受阻原因。"}
          </p>
        )}
        <p>
          已結算 {money(c.spent)} · 預留 {money(c.held)} · 後續估算{" "}
          {c.forecast == null ? "未知" : money(c.forecast)}
        </p>
        <p>
          公司可用 {money(c.available)} · 專案上限 {c.cap == null ? "未設定" : money(c.cap)}
        </p>
        {r.decision ? (
          <p>
            <b>
              {r.decision.actor === "gm"
                ? "總經理已自動改派"
                : r.decision.approved
                  ? "Owner 已核准"
                  : "Owner 未採用"}
            </b>{" "}
            · {r.decision.reason}
          </p>
        ) : (
          p &&
          current && (
            <>
              <textarea
                aria-label="裁決理由"
                placeholder="記錄採用或退回建議的理由"
                value={reason}
                onChange={(e) => set(e.target.value)}
              />
              <div className="rdLine">
                <small>{bytes(reason)} / 512 bytes</small>
                <button disabled={!valid(reason)} onClick={() => decide(false)}>
                  不採用
                </button>
                <button
                  className="primary"
                  disabled={view.frozen || !valid(reason)}
                  onClick={() => decide(true)}
                >
                  {p.action === "suspend" ? "核准暫停" : "核准改派"}
                </button>
              </div>
            </>
          )
        )}
      </section>
      <div className="rdLine">
        <b>部門進度</b>
        <small>
          {w.plans} 份計畫 · {w.approval} 待核准 · {w.review} 待複核
        </small>
      </div>
      {w.teams.map((t) => (
        <div key={t.key} className="gmTeam">
          <b>{labels[t.key] ?? t.key}</b>
          <span>
            {t.verified} / {t.total} 已核對
          </span>
          <small>
            {t.blocked
              ? t.blocked + " 受阻 · " + (t.issue ?? "")
              : t.unavailable
                ? t.unavailable + " 派任或模型失效"
                : t.approval
                  ? t.approval + " 待核准"
                  : t.review
                    ? t.review + " 待複核"
                    : t.verified === t.total
                      ? "完成"
                      : "進行中"}
          </small>
        </div>
      ))}
    </>
  )
}
export function Management(props: Props) {
  const { project, paused, save } = props
  const [view, show] = useState<View>()
  const [error, fail] = useState(false)
  const [mode, edit] = useState<"company" | "project">()
  const [index, pick] = useState(0)
  const [before, cursor] = useState<number>()
  useEffect(() => {
    let active = true
    show(undefined)
    fail(false)
    pick(0)
    call<View>("management.get", { project_id: project, before })
      .then((v) => {
        if (active) show(v)
      })
      .catch(() => {
        if (active) fail(true)
      })
    return () => {
      active = false
    }
  }, [project, before])
  if (!view) return <p>{error ? "無法載入營運報告，請重新整理。" : "正在讀取報告…"}</p>
  const s = view.strategy,
    r = view.reports[index]
  return (
    <div className="gmReport">
      <section className="gmGoal">
        <div className="rdLine">
          <Target />
          <b>公司目標</b>
          <button onClick={() => edit("company")}>設定公司目標</button>
        </div>
        <p>{view.mission.goal || "請先設定公司目標，再逐案指定策略。"}</p>
        <div className="rdLine">
          <b>專案策略</b>
          <button disabled={!view.mission.revision} onClick={() => edit("project")}>
            設定專案策略
          </button>
        </div>
        <p>{s.objective ?? "此專案尚未授權巡檢"}</p>
        {s.current_goal ? (
          <small>
            {s.interval_hours
              ? "每 " +
                s.interval_hours +
                " 小時 · " +
                (s.auto_balance ? "可自動改派" : "僅提案") +
                (s.due ? " · 下次 " + time(s.due) : "")
              : "僅手動巡檢"}
          </small>
        ) : (
          !!s.revision && <span className="gmWarning">公司目標已更新，請重新確認策略。</span>
        )}
      </section>
      {mode ? (
        <Editor
          key={mode}
          {...props}
          view={view}
          company={mode === "company"}
          close={() => edit(undefined)}
        />
      ) : (
        <>
          {view.frozen && <p className="rdError">總經理已遭凍結，暫停巡檢及核准。</p>}
          {paused && <p>公司已暫停，仍可手動巡檢。手動巡檢只產生報告與建議。</p>}
          <div className="rdLine gmBar">
            <ClipboardCheck />
            <b>營運報告</b>
            {r && (
              <select aria-label="報告紀錄" value={index} onChange={(e) => pick(Number(e.target.value))}>
                {view.reports.map((v, i) => (
                  <option value={i} key={v.id}>
                    #{v.id} · {time(v.created_at)} · {v.scheduled ? "定期" : "手動"}
                  </option>
                ))}
              </select>
            )}
            <button
              className="primary"
              disabled={!s.current_goal || view.frozen}
              onClick={() => save("management.run", { project_id: project, revision: s.revision })}
            >
              立即巡檢
            </button>
          </div>
          {r ? (
            <Findings key={r.id} {...props} record={r} view={view} />
          ) : (
            <p>尚無報告。完成設定後，可立即巡檢各部門進度與費用。</p>
          )}
          {(before || view.before) && (
            <div className="rdLine">
              <button disabled={!before} onClick={() => cursor(undefined)}>
                最新報告
              </button>
              <button disabled={!view.before} onClick={() => cursor(view.before!)}>
                更早報告
              </button>
            </div>
          )}
          <details>
            <summary>目前設定依據</summary>
            <p>公司目標 · {view.mission.reason ?? "尚未設定"}</p>
            <p>專案策略 · {s.reason ?? "尚未設定"}</p>
          </details>
        </>
      )}
    </div>
  )
}
