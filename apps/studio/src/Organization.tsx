import { useEffect, useState, type FormEvent } from "react"
import {
  ArrowRightLeft,
  Building2,
  ChevronRight,
  CircleUserRound,
  MessageSquare,
  Network,
  Plus,
  RefreshCw,
  ShieldCheck,
  UserPlus,
  Users,
  Wrench,
} from "lucide-react"
import { call, type Profile, type Project } from "./client"
import { useResume } from "./pages"
import { Roles } from "./Roles"
import "./organization.css"

type Employee = { agent_id: string; name: string; title: string; department_id: string }
type Department = { id: string; template: string; name: string; parent_id: string | null; version: number }
type Assignment = { session_id: string; agent_id: string; project_id: string; profile_id: string }
type Snapshot = {
  revision: number
  gm: string
  oversight: string
  employees: Employee[]
  departments: Department[]
  templates: { id: string; department: string; specialist: string; focus: string }[]
  assignments: Assignment[]
}
const actions = {
  establish: "建立部門",
  hire: "新增員工",
  assign: "新增派任",
  transfer: "調職",
  release: "結束派任",
  archive: "封存員工",
}
type Action = keyof typeof actions
type Decision = Employee & {
  model_source?: "owner" | "project_lead" | "fallback"
  action: Action
  handover?: string
  profile_id?: string
  withdrawn?: number
}
type Entry = {
  report_id: string | null
  oid: string | null
  room_id: string | null
  outcome: string | null
  plan_id: string | null
  step: string | null
  decision_kind: string | null
  seq: number
  at: string
  kind: string
  actor: string
  agent_id: string | null
  decision: Decision | null
  project_id: string | null
  run_id: string | null
  session_id: string | null
}
type Props = {
  projects: Project[]
  current: string
  profiles: Profile[]
  sync: () => Promise<void>
  choose: (id: string, sid: string) => void
}

function Audit({ data }: { data: Snapshot }) {
  const [history, setHistory] = useState<Entry[]>([])
  const [before, next] = useState<number | null>()
  const [loading, setLoading] = useState(false)
  const [failed, fail] = useState(false)
  async function load(cursor?: number) {
    setLoading(true)
    fail(false)
    try {
      const page = await call<{ items: Entry[]; before_seq: number | null }>(
        "org.audit",
        cursor ? { before_seq: cursor } : {},
      )
      setHistory((prev) => (cursor ? [...prev, ...page.items] : page.items))
      next(page.before_seq)
    } catch {
      fail(true)
    } finally {
      setLoading(false)
    }
  }
  useEffect(() => {
    void load()
  }, [])
  useResume(() => void load())
  return (
    <>
      <div className="orgBar">
        <h2>
          <ShieldCheck />
          獨立監察
        </h2>
        <button disabled={loading} onClick={() => void load()}>
          <RefreshCw />
          更新
        </button>
      </div>
      <p>直屬 Owner，唯讀查閱全公司的事件。包含總經理與員工，隱藏對話原文。</p>
      {failed && <p role="alert">無法讀取紀錄，請重新整理。</p>}
      {history.map((e) => {
        const d = e.decision
        const actor =
          d?.name ??
          (e.agent_id === data.gm
            ? "總經理"
            : (data.employees.find((x) => x.agent_id === e.agent_id)?.name ??
              e.agent_id?.slice(0, 8) ??
              e.actor))
        return (
          <details key={e.seq}>
            <summary>
              <span>#{e.seq}</span>
              <b>{actor}</b>
              <span>{d ? actions[d.action] : e.kind}</span>
              <time>{new Date(e.at).toLocaleString("zh-TW", { hour12: false })}</time>
            </summary>
            <div>
              紀錄者　{e.actor}　·　{e.kind}
            </div>
            {d && (
              <div>
                總經理規則 v1　·　{d.title}　{d.handover}
                {d.withdrawn != null && "　已結束 " + d.withdrawn + " 項派任"}
              </div>
            )}
            {Object.entries({
              Agent: e.agent_id ?? d?.agent_id,
              專案: e.project_id,
              對話: e.session_id,
              任務: e.run_id,
              提交: e.oid,
              建置報告: e.report_id,
              協作: e.room_id,
              裁決: e.outcome,
              計畫: e.plan_id,
              節點: e.step,
              決策: e.decision_kind,
              模型: d?.profile_id,
              配置依據:
                d?.model_source &&
                { owner: "Owner 指定", project_lead: "同部門、同專案主管", fallback: "免費預設" }[
                  d.model_source
                ],
            }).map(
              ([k, v]) =>
                v && (
                  <div key={k}>
                    {k}　<code>{v}</code>
                  </div>
                ),
            )}
          </details>
        )
      })}
      {loading ? (
        "讀取中…"
      ) : before ? (
        <button onClick={() => void load(before)}>載入較早紀錄</button>
      ) : !history.length && !failed ? (
        "尚無事件"
      ) : null}
    </>
  )
}

export function Organization({ projects, current, profiles, sync, choose }: Props) {
  const [data, setData] = useState<Snapshot>()
  const [selected, select] = useState("")
  const [view, setView] = useState<"tree" | "audit" | "roles">("tree")
  const [mode, setMode] = useState<Action>()
  const [member, pick] = useState<Employee>()
  const [session, target] = useState("")
  const [template, setTemplate] = useState("engineering")
  const [parent, nest] = useState("")
  const [destination, move] = useState("")
  const [project, setProject] = useState("")
  const [model, setModel] = useState("")
  const [error, report] = useState("")
  const [busy, lock] = useState(false)
  const [label, write] = useState("")
  async function refresh() {
    const value = await call<Snapshot>("org.snapshot")
    setData(value)
    return value
  }
  useEffect(() => {
    void refresh().catch(() => report("無法讀取組織，請重新連線。"))
  }, [])
  useResume(() => void refresh().catch(() => report("無法讀取組織，請重新連線。")))
  if (!data) return <p>{error || "讀取組織中…"}</p>
  const dept = data.departments.find((d) => d.id === selected)
  const people = data.employees.filter((x) => !dept || x.department_id === dept.id)
  const title = (id: string) => data.departments.find((d) => d.id === id)?.name
  const modelName = (id: string) =>
    (profiles.find((x) => x.profile_id === id)?.model ?? "模型已停用")
  const spec = data.templates.find((t) => t.id === (mode === "establish" ? template : dept?.template))
  function change(id: string) {
    select(id)
    setMode(undefined)
    setView("tree")
    report("")
  }
  function start(action: Action, person?: Employee, sid = "") {
    pick(person)
    target(sid)
    write("")
    report("")
    setMode(action)
    setModel("")
    nest(selected)
    move("")
    setProject(projects.find((x) => x.project_id === current)?.project_id ?? projects[0]?.project_id ?? "")
  }
  async function apply(event: FormEvent) {
    event.preventDefault()
    if (!data || busy || !mode) return
    const placement = { project_id: project, ...(model ? { profile_id: model } : {}) }
    const agent_id = member?.agent_id
    const name = label.trim()
    const plans = {
      establish: { template, name, placement, ...(parent ? { parent_id: parent } : {}) },
      hire: { name, placement, department_id: selected },
      assign: { agent_id, placement },
      transfer: { agent_id, placement, department_id: destination, confirm_revoke: true },
      release: { session_id: session },
      archive: { agent_id, handover: name, confirm_revoke: true },
    }
    lock(true)
    report("")
    let saved = false
    try {
      const result = await call<Decision>("org.change", {
        revision: data.revision,
        plan: { action: mode, ...plans[mode] },
      })
      saved = true
      change(result.department_id)
      await Promise.all([refresh(), sync()])
    } catch (e) {
      const code = e instanceof Error ? e.message : String(e)
      const messages: Record<string, string> = {
        busy: "尚有任務、工具或帳務未結，請先處理。",
        agent_suspended: "總經理已凍結，請至監察與決策查看。",
        profile_required: "請先到「模型設定」新增可用的 API 模型，再指定給員工。",
        organization_denied: "無法派任，請檢查重複專案、部門和模型狀態。",
        organization_limit: "已達員工人數上限。",
        organization_conflict: "部門或姓名重複，或組織已達上限。",
        organization_stale: "組織已更新。請關閉後重新開啟，再核對派任。",
        invalid_request: "請檢查姓名或交接說明，限 96 bytes，避免保留名稱或機密。",
      }
      report(
        saved ? "已儲存，請重新連線同步最新對話。" : (messages[code] ?? "請重新開啟組織，確認最新狀態。"),
      )
    } finally {
      lock(false)
    }
  }
  function branches(id: string | null): React.ReactNode {
    return data!.departments
      .filter((d) => d.parent_id === id)
      .map((d) => (
        <div className="orgBranch" key={d.id}>
          <button
            disabled={busy}
            aria-pressed={view === "tree" && d.id === selected}
            onClick={() => change(d.id)}
          >
            <Building2 />
            {d.name.split(" / ").at(-1)}
            <small>{data!.employees.filter((x) => x.department_id === d.id).length}</small>
          </button>
          {branches(d.id)}
        </div>
      ))
  }
  const placing = mode !== "archive" && mode !== "release"
  return (
    <div className="org">
      <div className="orgTree">
        <strong>
          <CircleUserRound />
          Owner
        </strong>
        <button
          disabled={busy}
          aria-pressed={view === "audit"}
          onClick={() => {
            setView("audit")
            report("")
            setMode(undefined)
          }}
        >
          <ShieldCheck />
          獨立監察<small>唯讀</small>
        </button>
        <button
          disabled={busy}
          aria-pressed={view === "roles"}
          onClick={() => {
            setView("roles")
            report("")
            setMode(undefined)
          }}
        >
          <Wrench />
          職位工具與 Skill
        </button>
        <button disabled={busy} aria-pressed={view === "tree" && !dept} onClick={() => change("")}>
          <Network />
          總經理<small>{data.employees.length}</small>
        </button>
        {branches(null)}
        <button
          className="orgAdd"
          disabled={busy}
          onClick={() => {
            setView("tree")
            start("establish")
          }}
        >
          <Plus />
          建立部門
        </button>
      </div>
      <div className="orgBody" key={selected + view + mode}>
        {error && <p role="alert">{error}</p>}
        {view === "audit" ? (
          <Audit data={data} />
        ) : view === "roles" ? (
          <Roles />
        ) : mode ? (
          <form onSubmit={apply}>
            <h2>
              {actions[mode]}
              {member && " · " + member.name}
            </h2>
            {mode === "establish" && (
              <>
                <label>
                  上級單位
                  <select value={parent} onChange={(e) => nest(e.target.value)}>
                    <option value="">總經理</option>
                    {data.departments.map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.name}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  部門模板
                  <select value={template} onChange={(e) => setTemplate(e.target.value)}>
                    {data.templates.map((t) => (
                      <option key={t.id} value={t.id}>
                        {t.department}
                      </option>
                    ))}
                  </select>
                </label>
                <p>{spec?.focus} 總經理會一併建立部門主管。</p>
              </>
            )}
            {mode === "hire" && (
              <p>
                {dept?.name}　/　{spec?.specialist}
              </p>
            )}
            {(mode === "establish" || mode === "hire" || mode === "archive") && (
              <label>
                {mode === "archive" ? "交接紀錄或無待辦說明" : mode === "hire" ? "員工姓名" : "主管姓名"}
                <input required maxLength={32} value={label} onChange={(e) => write(e.target.value)} />
              </label>
            )}
            {mode === "transfer" && (
              <label>
                調往部門
                <select required value={destination} onChange={(e) => move(e.target.value)}>
                  <option value="">請選擇</option>
                  {data.departments
                    .filter((d) => d.id !== member?.department_id)
                    .map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.name}
                      </option>
                    ))}
                </select>
              </label>
            )}
            {placing && (
              <>
                <label>
                  派任專案
                  <select required value={project} onChange={(e) => setProject(e.target.value)}>
                    {projects.map((p) => (
                      <option key={p.project_id} value={p.project_id}>
                        {p.name}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  模型配置
                  <select required value={model} onChange={(e) => setModel(e.target.value)}>
                    <option value="">請選擇已設定的模型</option>
                    {profiles.filter((p) => !p.disabled).map((p) => (
                      <option key={p.profile_id} value={p.profile_id}>
                        {p.model} · {p.origin} · {p.profile_id.slice(0, 6)}
                      </option>
                    ))}
                  </select>
                </label>
                <p>
                  {projects.length
                    ? "每項派任建立獨立對話。知識、Skill 與 MCP 依派任驗權。"
                    : "請先建立專案。"}
                </p>
              </>
            )}
            {(mode === "archive" || mode === "transfer" || mode === "release") && (
              <label className="orgConfirm">
                <input type="checkbox" required />
                確認結束{mode === "release" ? "這項" : "全部"}派任並撤銷舊授權。
                {mode === "transfer"
                  ? "新職務依目標部門的專員模板配置。"
                  : mode === "archive"
                    ? "封存後無法復職。"
                    : ""}
              </label>
            )}
            <div className="orgOps">
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  setMode(undefined)
                  report("")
                }}
              >
                取消
              </button>
              <button className="primary" disabled={busy || (placing && !project)}>
                確認{actions[mode]}
              </button>
            </div>
          </form>
        ) : (
          <>
            <div className="orgBar">
              <h2>
                <Users />
                {dept?.name ?? "營運團隊"}
              </h2>
              {dept && (
                <button className="primary" onClick={() => start("hire")} disabled={busy}>
                  <UserPlus />
                  新增員工
                </button>
              )}
            </div>
            <p>
              {dept
                ? spec?.focus + "　·　模板 v" + dept.version
                : data.departments.length +
                  " 個部門　·　" +
                  data.employees.length +
                  " 名員工　·　" +
                  data.assignments.length +
                  " 項專案派任"}
            </p>
            {!people.length && (
              <div className="orgEmpty">
                <Network />
                <h3>{dept ? "目前沒有在職員工" : "建立第一個營運團隊"}</h3>
                <p>選擇模板和專案，由總經理安排職務。</p>
                <button className="primary" onClick={() => start(dept ? "hire" : "establish")}>
                  {dept ? "新增第一位員工" : "選擇模板"}
                  <ChevronRight />
                </button>
              </div>
            )}
            {people.map((person) => {
              const jobs = data.assignments.filter((a) => a.agent_id === person.agent_id)
              return (
                <section key={person.agent_id}>
                  <div className="orgPerson">
                    <b>{Array.from(person.name)[0]}</b>
                    <div>
                      <strong>{person.name}</strong>
                      <small>
                        {person.title}
                        {!dept && "　·　" + title(person.department_id)}
                      </small>
                    </div>
                    <code title={person.agent_id}>{person.agent_id.slice(0, 8)}</code>
                  </div>
                  {jobs.map((a) => (
                    <div className="orgJob" key={a.session_id}>
                      <div>
                        {projects.find((p) => p.project_id === a.project_id)?.name ?? a.project_id}
                        <small>{modelName(a.profile_id)}</small>
                      </div>
                      <button disabled={busy} onClick={() => start("release", person, a.session_id)}>
                        結束派任
                      </button>
                      <button disabled={busy} onClick={() => choose(a.project_id, a.session_id)}>
                        <MessageSquare />
                        直接對話
                      </button>
                    </div>
                  ))}
                  <div className="orgOps">
                    <button disabled={busy} onClick={() => start("assign", person)}>
                      <Plus />
                      新增派任
                    </button>
                    <button
                      disabled={busy || data.departments.length < 2}
                      onClick={() => start("transfer", person)}
                    >
                      <ArrowRightLeft />
                      調職
                    </button>
                    <button disabled={busy} onClick={() => start("archive", person)}>
                      封存員工
                    </button>
                  </div>
                </section>
              )
            })}
          </>
        )}
      </div>
    </div>
  )
}
