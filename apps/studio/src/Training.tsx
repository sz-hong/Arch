import { useEffect, useState } from "react"
import { BookOpen, CheckCircle2, Play, RefreshCw, XCircle } from "lucide-react"
import { bytes, call, type Control } from "./client"
import type { Study } from "./Research"

const actions = {
  publish: [
    "發布至部門",
    "發布後，同案有效派任的合資格成員會自動排入考核，包含日後加入的新人。每人仍須個別授權。",
  ],
  withdraw: ["撤回課程", "立即撤銷這門課程的所有個人授權。再次發布時，所有成員都須重考。"],
  grant: ["核准使用", "只開放此成員在目前派任內手動執行這個版本。原有工具、模型與記憶權限保持不變。"],
  revoke: ["撤銷授權", "立即停止此成員使用這門課程的能力。要恢復使用，須重新考核與核准。"],
  retry: ["重新考核", "使用合成案例重新驗證，保留前次紀錄。"],
}
type Action = keyof typeof actions
const labels = {
  queued: "排隊中",
  retry: "待重考",
  passed: "待授權",
  failed: "未通過",
  grant: "已授權",
  revoke: "已撤銷",
  publish: "已發布",
  withdraw: "已撤回",
}
type Member = {
  session_id: string
  name: string
  title: string
  state: keyof typeof labels
  progress: number
  uses: number
  report: null | {
    practice: boolean
    tests: boolean[]
    score: number
    qa: string
    elapsed_ms: number
    suite: string
    error: string | null
  }
}
type Department = {
  department_id: string
  name: string
  course: number
  published: boolean
  members: Member[]
}
type RecordSet = {
  revision: number
  example_output?: string
  qa_available: boolean
  departments: Department[]
  history: {
    seq: number
    revision: number
    action: keyof typeof labels
    created_at: string
    department: string
    employee: string | null
    score: number | null
    qa: string | null
    suite: string | null
    error: string | null
    reason: string | null
  }[]
}

export function Training({
  study,
  control,
  perform,
}: {
  study: Study
  control: Control
  perform: (work: () => Promise<unknown>) => Promise<void>
}) {
  const [data, setData] = useState<RecordSet>()
  const [department, choose] = useState("")
  const [member, pick] = useState("")
  const [action, ask] = useState<Action>()
  const [reason, write] = useState("")
  const [input, edit] = useState(study.contract.example)
  const [answer, show] = useState("")
  const q = { project_id: study.project_id, study_id: study.id }
  const dept = data?.departments.find((d) => d.department_id === department)
  const people = dept?.members ?? []
  const target = people.find((m) => m.session_id === member) ?? people[0]
  const proof = target?.report
  const current = study.state === "adopt" && study.available && study.current
  const allowed = current && data?.qa_available
  const pending = people.filter((m) => m.state === "queued" || m.state === "retry").length
  function focus(id: string) {
    pick(id)
    show("")
    edit(study.contract.example)
  }
  async function load() {
    show("")
    const result = await call<RecordSet>("training.list", q)
    if (result.revision !== study.revision) {
      setData(undefined)
      throw new Error("training_stale")
    }
    setData(result)
    const next = result.departments.find((d) => d.department_id === department) ?? result.departments[0]
    choose(next?.department_id ?? "")
    const same = next?.members.find((m) => m.session_id === target?.session_id)
    if (!same) focus(next?.members[0]?.session_id ?? "")
    else pick(same.session_id)
    return same
  }
  useEffect(() => {
    void perform(load)
  }, [])
  function decide() {
    if (!action || !dept) return
    const personal = action !== "publish" && action !== "withdraw"
    void perform(async () => {
      await call("training.change", {
        ...q,
        action,
        reason: reason.trim(),
        revision: study.revision,
        department_id: dept.department_id,
        course: dept.course,
        ...(personal ? { session_id: target.session_id, progress: target.progress } : {}),
      })
      ask(undefined)
      await load()
    })
  }
  function use() {
    show("")
    void perform(async () => {
      const result = await call<{ output: string }>("training.use", {
        task: { ...q, revision: study.revision, session_id: target.session_id, input },
        grant: target.progress,
      })
      const same = await load()
      if (same?.progress === target.progress && same?.state === "grant") show(result.output)
    })
  }
  function button(kind: Action, enabled = true) {
    return (
      <button
        disabled={!enabled}
        className={kind === "publish" || kind === "grant" ? "primary" : ""}
        onClick={() => {
          ask(kind)
          write("")
          show("")
        }}
      >
        {actions[kind][0]}
      </button>
    )
  }
  if (!data) return <p>請稍候，若資料已變更請重新整理研究。</p>
  if (action)
    return (
      <form
        className="rdCard"
        onSubmit={(e) => {
          e.preventDefault()
          decide()
        }}
      >
        <h3>
          {actions[action][0]} · {dept?.name} {action !== "publish" && action !== "withdraw" && target.name}
        </h3>
        <p>{actions[action][1]}</p>
        <label>
          決策理由 · 請勿填入機密
          <textarea required autoFocus rows={3} value={reason} onChange={(e) => write(e.target.value)} />
        </label>
        <div className="rdLine">
          <small>{bytes(reason)} / 512 bytes</small>
          <button type="button" onClick={() => ask(undefined)}>
            返回
          </button>
          <button className="primary" disabled={!reason.trim() || bytes(reason) > 512}>
            確認{actions[action][0]}
          </button>
        </div>
      </form>
    )
  return (
    <section className="rdTraining">
      <div className="rdLine rdActions">
        <select
          aria-label="培訓部門"
          value={department}
          onChange={(e) => {
            choose(e.target.value)
            focus("")
          }}
        >
          {data.departments.map((d) => (
            <option key={d.department_id} value={d.department_id}>
              {d.name} · {d.published ? "已發布" : "未發布"}
            </option>
          ))}
        </select>
        <button title="重新整理培訓" onClick={() => void perform(load)}>
          <RefreshCw />
        </button>
        {dept && (dept.published ? button("withdraw") : button("publish", !!allowed))}
      </div>
      {!current ? (
        <p>請先採用有效版本。舊課程和授權無法沿用。</p>
      ) : !data.qa_available ? (
        <p>原 QA 派任無效，暫停發布、考核和新增授權。</p>
      ) : null}
      <div className="rdCard rdLesson">
        <div className="rdLine">
          <BookOpen />
          <b>部門教材 · v{study.report?.version}</b>
          <small>
            來源 {study.employee} · QA {study.report?.qa}
          </small>
        </div>
        <p>
          示範{" "}
          <code>
            {study.contract.example} → {data.example_output}
          </code>
          <br />
          每人以獨立環境重現，另測 3 題。只評量本機能力，不傳送私人對話。
        </p>
      </div>
      {!dept?.published ? (
        <p>發布後，部門現有及新派任成員將自動排入考核。每人通過後仍須核准才能使用。</p>
      ) : !people.length ? (
        <p>等待合資格的同案成員。來源、研發作者及原 QA 不參加自己的考核。</p>
      ) : (
        <>
          <div className="rdLine rdRosterTitle">
            <b>
              課程 #{dept.course} · {people.length} 人
            </b>
            <small>
              {pending} 待考核 · {people.filter((m) => m.state === "passed").length} 待授權 ·{" "}
              {people.filter((m) => m.state === "grant").length} 已授權
            </small>
          </div>
          <div className="rdRoster">
            {people.map((m) => (
              <button key={m.session_id} aria-pressed={m === target} onClick={() => focus(m.session_id)}>
                <b>{m.name}</b>
                <em
                  className={
                    m.state === "grant" ? "rd-adopt" : m.state === "failed" ? "rd-failed" : "rd-verified"
                  }
                >
                  {labels[m.state]}
                </em>
              </button>
            ))}
          </div>
          <div className="rdCard">
            <div className="rdLine">
              <b>
                {target.name} · {target.title}
              </b>
              <small>派任 {target.session_id.slice(0, 8)}</small>
            </div>
            {target.state === "queued" || target.state === "retry" ? (
              <p>請確認公司已恢復派送，等待空閒名額後重新整理培訓。</p>
            ) : (
              proof && (
                <>
                  <div className="rdTests">
                    {[proof.practice, ...proof.tests].map((ok, i) => (
                      <span key={i}>
                        {ok ? <CheckCircle2 /> : <XCircle />}
                        {i ? "獨立案例 " + i : "重現示範"}
                      </span>
                    ))}
                  </div>
                  <small>
                    獨立案例 {proof.score} / 3 · {proof.elapsed_ms} ms · 0 Token · {proof.suite}
                  </small>
                  {proof.error && <p className="rdError">{proof.error}</p>}
                </>
              )
            )}
            {target.state === "grant" && current && (
              <form
                className="rdUse rdPractice"
                onSubmit={(e) => {
                  e.preventDefault()
                  use()
                }}
              >
                <div className="rdLine">
                  <input
                    aria-label="成員能力輸入"
                    value={input}
                    onChange={(e) => {
                      edit(e.target.value)
                      show("")
                    }}
                  />
                  <button
                    className="primary"
                    disabled={control.paused || !input.trim() || bytes(input) > 256}
                  >
                    <Play />
                    以此派任執行
                  </button>
                </div>
                {answer && <output>{answer}</output>}
                <small>本次授權已執行 {target.uses} 次 · 不呼叫模型</small>
              </form>
            )}
            <div className="rdLine rdActions">
              {target.state === "passed" && button("grant", !!allowed)}
              {target.state === "grant" && button("revoke")}
              {(target.state === "failed" || target.state === "revoke") && button("retry", current)}
            </div>
          </div>
        </>
      )}
      <details>
        <summary>培訓與撤權歷程 · 最近 20 筆</summary>
        {!data.history.length && <p>尚無紀錄</p>}
        {data.history.map((h) => (
          <p key={h.seq}>
            #{h.seq} · {new Date(h.created_at).toLocaleString()} · 採用版 #{h.revision} · {h.department}{" "}
            {h.employee} · {labels[h.action]} {h.reason}
            {h.score != null && (
              <small>
                {" "}
                · {h.score} / 3 · QA {h.qa} · {h.suite} {h.error}
              </small>
            )}
          </p>
        ))}
      </details>
    </section>
  )
}
