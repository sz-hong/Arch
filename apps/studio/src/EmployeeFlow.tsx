
import { useEffect, useRef, useState } from "react"
import { Check, Play, Pause, RefreshCw } from "lucide-react"
import { call, money, read, type Control, type Profile, type Project } from "./client"
import { useResume } from "./pages"
import "./employeeFlow.css"

type Task = {
  order: number
  goal: string
  session: string
  state: string
  template: string
  version: number
  stage: number
  progress: { run?: string; reason?: string; checkpoints: { run: string; stage: number }[]; attempts: number }
}
type Stage = { name: string; acceptance: string; steps: number; review: boolean }
type View = {
  board: {
    revision: number
    tasks: Record<string, Task>
    automatic: string[]
    spending: Record<string, {profile_id: string; limit_usd_micro: number}>
    templates: Record<string, { version: number; stages: Stage[] }[]>
  }
  eligible: string[]
  candidates: Record<string, string[]>
  next: string[]
}
type Org = {
  employees: { agent_id: string; name: string; title: string }[]
  assignments: { session_id: string; agent_id: string; profile_id: string }[]
}
type Preview = { preview: string; approval?: string; reserved_usd_micro: number; profile_id: string }
const states: Record<string, string> = {
  assigned: "待執行",
  running: "執行中",
  waiting: "等待回覆",
  blocked: "已阻塞",
  reviewing: "待審查",
  ready: "待結案",
  completed: "已完成",
  cancelled: "已取消",
}

const tooLong = (value: string) => new TextEncoder().encode(value.trim()).length > 96

function Output({ project, run }: { project: string; run: string }) {
  const [text, set] = useState<string>()
  const [failed, fail] = useState(false)

  return (
    <details
      onToggle={(e) => {
        if (e.currentTarget.open && text === undefined) {
          fail(false)
          read(project, run, "output").then(set).catch(() => fail(true))
        }
      }}
    >
      <summary>查看執行結果</summary>
        <pre>{failed ? "讀取失敗，請收合後重新展開" : text === undefined ? "讀取中…" : text || "尚無輸出"}</pre>
    </details>
  )
}

export function EmployeeFlow({ project, control, profiles }: { project: Project; control: Control; profiles: Profile[] }) {
  const project_id = project.project_id
  const [data, set] = useState<{ view: View; org: Org }>()
  const [goal, edit] = useState(""),
    [session, select] = useState(""),
    [template, choose] = useState("")
  const [error, report] = useState(""),
    [busy, lock] = useState(false)
  const [cap, setCap] = useState("")
  const [preview, show] = useState<{ task: string; revision: number; quote: Preview }>()
  const sequence = useRef(0)
  async function refresh() {
    const seq = ++sequence.current
    try {
      const [view, org] = await Promise.all([
        call<View>("workflow.get", { project_id }),
        call<Org>("org.snapshot"),
      ])
      if (seq === sequence.current) set({ view, org })
    } catch (e) {
      if (seq === sequence.current) report(String(e))
    }
  }
  const visible = useResume(() => {})
  useEffect(() => {
    if (!visible) return
    void refresh()
    const timer = setInterval(refresh, 2500)
    return () => {
      clearInterval(timer)
      sequence.current++
    }
  }, [project_id, visible])
  if (!data) return <p>{error || "正在載入員工工作流程…"}</p>
  const { view, org } = data,
    { board } = view
  const scope = { project_id, revision: board.revision }
  const people = org.assignments
    .filter((a) => view.eligible.includes(a.session_id))
    .map((a) => {
      const employee = org.employees.find((e) => e.agent_id === a.agent_id)
      return { ...a, label: employee ? employee.name + " · " + employee.title : a.session_id }
    })
  async function act(work: () => Promise<unknown>) {
    if (busy) return
    lock(true)
    report("")
    try {
      await work()
    } catch (e) {
      report(String(e))
    } finally {
      await refresh()
      lock(false)
    }
  }
  function change(kind: string, id: string, fields: object = {}) {
    return act(() => call("workflow.change", { ...scope, command: { kind, id, ...fields } }))
  }
  return (
    <section className="employeeFlow">
      <div className="flowBar">
        <strong>{project.name}</strong>
        <span>
          {control.paused ? "公司已暫停" : control.max_active === 0 ? "請先開啟執行名額" : "Core 已連線"} ·
          版本 {board.revision}
        </span>
        <button aria-label="重新整理" onClick={() => void refresh()}>
          <RefreshCw size={15} />
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
      {!people.length ? (
        <p>請先到「組織與員工」建立部門，並將主管與員工派任到這個專案。</p>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            void act(async () => {
              await call("workflow.change", {
                ...scope,
                command: {
                  kind: "launch",
                  id: crypto.randomUUID(),
                  session,
                  goal: goal.trim(),
                  template: template || null,
                },
              })
              edit("")
            })
          }}
        >
          <label>
            負責員工
            <select
              value={session}
              required
              onChange={(e) => {
                select(e.target.value)
                choose("")
              }}
            >
              <option value="">選擇員工</option>
              {people.map((a) => (
                <option key={a.session_id} value={a.session_id}>
                  {a.label} · {profiles.find(p=>p.profile_id===a.profile_id)?.model ?? a.profile_id}
                </option>
              ))}
            </select>
          </label>
          <label>
            工作流程
            <select value={template} onChange={(e) => choose(e.target.value)}>
              <option value="">分析 → 交付審查</option>
              {Object.entries(view.candidates)
                .filter(([, ids]) => ids.includes(session))
                .map(([name]) => (
                  <option key={name}>{name}</option>
                ))}
            </select>
          </label>
          <input
            aria-label="任務目標"
            required
            placeholder="輸入任務目標"
            value={goal}
            onChange={(e) => edit(e.target.value)}
          />
          <button className="launch" disabled={busy || !session || !goal.trim() || tooLong(goal)}>
            建立並啟用
          </button>
          {tooLong(goal) && <span role="alert">任務目標上限為 96 位元組，約 32 個中文字。</span>}
        </form>
      )}
      <p>
        可逐次確認，或授權指定模型自動執行至任務累計上限。包含先前支出及退回重跑，每次最多輸出 1,024 tokens。停用會撤銷授權，已送出請求仍可能計費。
      </p>
      <p>
        每次執行都會附上已通過的前階段成果、相依任務的成果，以及被退回的上一版，一併送往該員工的模型供應商。
      </p>
      {Object.entries(board.tasks)
        .sort(([, a], [, b]) => b.order - a.order)
        .map(([id, t]) => {
          const stages = board.templates[t.template].find((v) => v.version === t.version)!.stages
          const stage = stages[t.stage],
            auto = board.automatic.includes(id),
            done = ["completed", "cancelled"].includes(t.state)
          const person = people.find((p) => p.session_id === t.session)
          const args = { ...scope, task: id, max_output_tokens: 1024 }
          const quote =
            preview?.task === id && preview.revision === scope.revision ? preview.quote : undefined
          const provider = profiles.find(p=>p.profile_id===person?.profile_id)
          const grant = board.spending[id]
          const micro = /^\d+(\.\d{1,6})?$/.test(cap) ? Math.round(Number(cap)*1e6) : 0
          return (
            <article key={id}>
              <div className="flowBar">
                <strong>{t.goal}</strong>
                <span>
                  {states[t.state] || t.state}
                  {!done && (grant ? " · 授權上限 " + money(grant.limit_usd_micro) : auto ? " · 逐次確認" : " · 手動")}
                </span>
              </div>
              <p>
                {person?.label || "派任已失效或凍結"} · 第 {t.stage + 1} / {stages.length} 階段 · {stage.name}
                {!done && t.state !== "ready" && ` · 已用 ${t.progress.attempts}/${stage.steps} 步`}
              </p>
              <div>{stage.acceptance}</div>
              {t.progress.reason && <p>{t.progress.reason}</p>}
              {t.progress.checkpoints.map((cp) => (
                <div key={cp.run}>
                  <Check size={14} /> {stages[cp.stage].name}
                  <Output project={project_id} run={cp.run} />
                </div>
              ))}
              {t.progress.run && t.state !== "running" && (
                <Output key={t.progress.run} project={project_id} run={t.progress.run} />
              )}
              {quote && (
                <pre>
                  {provider?.model} · {provider?.origin} · 預留 {money(quote.reserved_usd_micro)}
                  {"\n"}
                  {quote.preview}
                </pre>
              )}
              {!done && (
                <fieldset disabled={busy}>
                  {(grant || ["assigned", "running"].includes(t.state)) && (
                    <button onClick={() => change("automate", id, { enabled: !auto })}>
                      {auto ? <Pause size={14} /> : <Play size={14} />}
                      {grant ? "撤銷預算授權" : auto ? "停用自動收取" : "啟用自動收取"}
                    </button>
                  )}
                  {t.state === "assigned" &&
                    !grant && view.next.includes(id) &&

                    (quote ? (
                      <>
                      <label>任務累計上限（美元）
                        <input inputMode="decimal" value={cap} placeholder="例如 0.05" onChange={e=>setCap(e.target.value)} />
                      </label>
                      <button disabled={!Number.isSafeInteger(micro) || micro < quote.reserved_usd_micro || micro > control.budget.available || !provider || provider.profile_id !== quote.profile_id}
                        onClick={() => change("authorize",id,{profile_id:quote.profile_id,limit_usd_micro:micro})}>
                        授權自主執行 {micro > 0 && Number.isSafeInteger(micro) && money(micro)}
                      </button>
                      <button
                        onClick={() =>
                          act(() =>
                            call("workflow.start", { ...args, approval: quote.approval ?? undefined }),
                          )
                        }
                      >
                        確認執行本階段
                      </button>
                      </>
                    ) : (
                      <button
                        onClick={() =>
                          act(async () => {
                            setCap("")
                            show({
                              task: id,
                              revision: scope.revision,
                              quote: await call<Preview>("workflow.preview", args),
                            })
                          })
                        }
                      >
                        預覽執行
                      </button>
                    ))}
                  {t.state === "running" && !auto && (
                    <button
                      onClick={() =>
                        act(() => call("workflow.submit", { ...scope, task: id, run_id: t.progress.run }))
                      }
                    >
                      收取結果
                    </button>
                  )}
                  {t.state === "ready" && (
                    <button onClick={() => change("complete_task", id)}>確認結案</button>
                  )}
                  {(t.state === "reviewing" || t.state === "blocked") && (
                    <Decision
                      key={JSON.stringify([t.state, t.stage, t.progress.run, t.progress.attempts])}
                      state={t.state}
                      submit={(kind, fields) => change(kind, id, fields)}
                    />
                  )}
                  <button onClick={() => change("cancel", id)}>取消任務</button>
                </fieldset>
              )}
            </article>
          )
        })}
    </section>
  )
}

// Each task owns one draft per decision. Polling the same run preserves edits.
function Decision({
  state,
  submit,
}: {
  state: "reviewing" | "blocked"
  submit: (kind: "review" | "resume" | "extend", fields?: object) => void
}) {
  const [draft, setDraft] = useState("")
  const reason = draft.trim()
  const invalid = !reason || tooLong(reason)
  return (
    <>
      <input
        placeholder={state === "reviewing" ? "填寫本輪審查意見" : "填寫延長原因"}
        aria-label="處理原因"
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
      />
      {tooLong(reason) && <span role="alert">原因上限為 96 位元組。</span>}
      {state === "reviewing" ? (
        [true, false].map((accept) => (
          <button key={String(accept)} disabled={invalid} onClick={() => submit("review", { accept, reason })}>
            {accept ? "通過" : "退回"}
          </button>
        ))
      ) : (
        <>
          <button onClick={() => submit("resume")}>恢復</button>
          <button disabled={invalid} onClick={() => submit("extend", { reason })}>
            延長步數
          </button>
        </>
      )}
    </>
  )
}
