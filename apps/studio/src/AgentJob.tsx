import { useEffect, useState } from "react"
import { call } from "./client"
import { useResume } from "./pages"

export type JobState = "assigned" | "working" | "waiting" | "submitted"
export type Worker = { session_id: string; name: string; title: string }
type Note = {
  id: number
  attempt: number
  kind: "progress" | "question" | "finding" | "submission" | "message" | "return"
  body: { text?: string; summary?: string; tests?: string; risks?: string }
  remembered: boolean
  at: string
}
type Log = {
  job: {
    goal: string
    acceptance: string
    reworks: number
    attempt: number
    state: JobState
    name: string
    title: string
    live: boolean
  }
  notes: Note[]
}
type Props = {
  scope: { project_id: string; workspace_id: string }
  explain: (code: string) => string
  locked: boolean
}

export const jobStates = {
  assigned: "等待開始",
  working: "進行中",
  waiting: "等待你的回覆",
  submitted: "已交付",
}
const kinds = {
  progress: "進度",
  question: "提問",
  finding: "建議記住",
  submission: "交付",
  message: "你的訊息",
  return: "退回",
}
const size = (text: string) => new TextEncoder().encode(text).length
const fits = (text: string) => !!text.trim() && size(text) <= 8192
const reason = (e: unknown) => (e instanceof Error ? e.message : String(e))

export function AssignJob({
  scope,
  explain,
  workers,
  done,
  results,
  cancel,
}: Omit<Props, "locked"> & {
  workers: Worker[]
  results: { workspace_id: string; title: string }[]
  done: () => void
  cancel: () => void
}) {
  const [session_id, choose] = useState("")
  const [goal, setGoal] = useState("")
  const [acceptance, accept] = useState("")
  const [needs, need] = useState<string[]>([])
  const [reworks, limit] = useState(2)
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  return (
    <form
      className="localJob"
      aria-label="交辦工作"
      onSubmit={async (e) => {
        e.preventDefault()
        lock(true)
        report("")
        try {
          await call("local.assign", { ...scope, session_id, goal, acceptance, needs, reworks })
          done()
        } catch (e) {
          report(explain(reason(e)))
          lock(false)
        }
      }}
    >
      {error && <p role="alert">{error}</p>}
      <label>
        負責員工
        <select required value={session_id} onChange={(e) => choose(e.target.value)}>
          <option value="">請選擇</option>
          {workers.map((w) => (
            <option key={w.session_id} value={w.session_id}>
              {w.name} · {w.title}
            </option>
          ))}
        </select>
      </label>
      {!workers.length && <p>這個專案還沒有員工。請先到「組織與員工」派任。</p>}
      <label>
        工作目標
        <textarea rows={3} value={goal} onChange={(e) => setGoal(e.target.value)} />
      </label>
      <label>
        驗收條件
        <textarea rows={3} value={acceptance} onChange={(e) => accept(e.target.value)} />
      </label>
      {!!results.length && (
        <fieldset>
          <legend>提供已交付的成果</legend>
          {results.map((r) => (
            <label key={r.workspace_id}>
              <input
                type="checkbox"
                checked={needs.includes(r.workspace_id)}
                onChange={(e) =>
                  need(
                    e.target.checked
                      ? [...needs, r.workspace_id]
                      : needs.filter((id) => id !== r.workspace_id),
                  )
                }
              />
              {r.title}
            </label>
          ))}
        </fieldset>
      )}
      <label>
        最多退回次數
        <select value={reworks} onChange={(e) => limit(Number(e.target.value))}>
          {[0, 1, 2, 3, 4, 5].map((n) => (
            <option key={n}>{n}</option>
          ))}
        </select>
      </label>
      <div className="localBar">
        <small>工具與 Skill 依員工的職位提供。</small>
        <button type="button" onClick={cancel}>
          取消
        </button>
        <button className="primary" disabled={busy || !session_id || !fits(goal) || !fits(acceptance)}>
          確認交辦
        </button>
      </div>
    </form>
  )
}

export function AgentJob({ scope, explain, locked, changed }: Props & { changed: () => void }) {
  const [log, setLog] = useState<Log>()
  const [text, write] = useState("")
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  const load = async () => setLog(await call<Log>("local.log", scope))
  const refresh = () => void load().catch((e) => report(explain(reason(e))))
  const visible = useResume(refresh)
  useEffect(refresh, [])
  useEffect(() => {
    if (!visible) return
    const timer = setInterval(() => void load().catch(() => {}), 2000)
    return () => clearInterval(timer)
  }, [visible])
  async function act(method: string, params: object) {
    lock(true)
    report("")
    try {
      await call(method, params)
      write("")
      await load()
      changed()
    } catch (e) {
      report(explain(reason(e)))
    } finally {
      lock(false)
    }
  }
  if (!log) return <p role={error ? "alert" : undefined}>{error || "讀取中…"}</p>
  const { job, notes } = log
  const submitted = job.state === "submitted"
  const spent = job.attempt > job.reworks
  return (
    <div className="localJob">
      <div className="localBar">
        <b>
          {job.name} · {job.title}
        </b>
        <small>
          第 {job.attempt} 次 · {jobStates[job.state]}
        </small>
      </div>
      {!job.live && <p role="alert">這位員工的派任已結束，無法繼續這項工作。</p>}
      <details>
        <summary>目標與驗收條件</summary>
        <p>{job.goal}</p>
        <p>{job.acceptance}</p>
      </details>
      {error && <p role="alert">{error}</p>}
      <ol aria-label="工作紀錄">
        {notes.map((n) => (
          <li key={n.id} data-kind={n.kind}>
            <small>
              {kinds[n.kind]} · {new Date(n.at).toLocaleString("zh-TW", { hour12: false })}
            </small>
            {n.kind === "submission" ? (
              <dl>
                <dt>完成內容</dt>
                <dd>{n.body.summary}</dd>
                <dt>測試</dt>
                <dd>{n.body.tests}</dd>
                <dt>限制</dt>
                <dd>{n.body.risks}</dd>
              </dl>
            ) : (
              <p>{n.body.text}</p>
            )}
            {n.kind === "finding" &&
              (n.remembered ? (
                <small>已加入部門記憶</small>
              ) : (
                <button
                  disabled={busy || locked || !job.live}
                  onClick={() =>
                    void act("local.remember", { project_id: scope.project_id, note_id: n.id })
                  }
                >
                  加入部門記憶
                </button>
              ))}
          </li>
        ))}
      </ol>
      {!notes.length && <p>尚無紀錄。</p>}
      {submitted && spent ? (
        <p>退回次數已用完。需要繼續修改時，請建立新的工作區。</p>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            void act(submitted ? "local.return" : "local.tell", { ...scope, text })
          }}
        >
          <label>
            {submitted ? "退回理由" : "給員工的訊息"}
            <textarea rows={2} value={text} onChange={(e) => write(e.target.value)} />
          </label>
          <button disabled={busy || locked || !job.live || !fits(text)}>{submitted ? "退回修改" : "送出"}</button>
        </form>
      )}
    </div>
  )
}
