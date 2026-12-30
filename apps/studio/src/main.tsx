import { Updates } from "./Updates"
import { lazy, Suspense, useEffect, useRef, useState } from "react"
import { createRoot } from "react-dom/client"
import {
  Archive,
  PanelsTopLeft,
  ChartNoAxesCombined,
  Box,
  Check,
  ChevronDown,
  ChevronRight,
  Command,
  Code2,
  Cpu,
  FlaskConical,
  Microscope,
  FolderPlus,
  Workflow,
  Gauge,
  Network,
  Layers,
  Library,
  MessageSquare,
  MessagesSquare,
  Moon,
  PanelLeft,
  PanelRight,
  Pause,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  ShieldCheck,
  SquarePen,
  Sun,
  Terminal,
  Wrench,
  X,
} from "lucide-react"
import { scopeKey, parseProbe, sample } from "@arch/protocol"
import {
  call,
  demo,
  hello,
  uid,
  type Profile,
  runContext,
  type AgentPlan,
  type Project,
  type Session,
  type Control,
  type Page,
} from "./client"
import { Logo, Modal, Workspace } from "./Workspace"
import { CodeWorkspace, type Draft } from "./CodeWorkspace"
import { Collaboration } from "./Collaboration"
import { EmployeeFlow } from "./EmployeeFlow"
import { Planning } from "./Planning"
import { Performance } from "./Performance"
import { Autonomy } from "./Autonomy"
import { Research } from "./Research"
import { Oversight } from "./Oversight"
import { Organization } from "./Organization"
import { Resources } from "./Resources"
import { Models } from "./Models"
import "./style.css"

const Operations = lazy(() => import("./Operations").then(({ Operations }) => ({ default: Operations })))

const errors: Record<string, string> = {
  plan_active: "專案仍有進行中的計畫，請先完成驗收或取消。",
  memory_denied: "記憶已撤銷或被取代，請移除引用並重新選擇。",
  tool_denied: "授權已失效，請回到工具管理中心重新設定。",
  token_limit: "總 Token 上限不足，請重新設定。",
  sensitive_input: "輸入可能包含憑證，請移除後再試。",
  context_denied: "此內容僅供本機使用。",
  approval_required: "外送內容或估價已變動，請重新確認。",
  invalid_endpoint: "請使用完整 HTTPS 端點，結尾為 /chat/completions，不可包含帳密、查詢或片段。",
  authentication_failed: "身分驗證失敗，請檢查帳號與目錄權限。",
  unsupported_version: "Core 與 Studio 協議不相容。",
  missing_core: "找不到 Core 執行檔。",
  timeout: "連線逾時，請檢查 PostgreSQL 與 Core。",
  connection_failed: "與 Core 的連線中斷，草稿已保留。",
  invalid_request: "無法執行，請檢查輸入內容。",
  agent_suspended: "此 Agent 已凍結，請至監察與決策查看。",
  busy: "目前有任務執行中，請稍後再試。",
  paused: "公司已暫停派送。",
  reconciliation_required: "請先到「經費與資源」核對帳目。",
  context_limit: "對話過長，請降低輸出上限。",
  price_unknown: "無法取得費率。",
  not_found: "找不到項目，請重新整理。",
  budget_exceeded: "預算不足。上限須涵蓋已用與預留金額。",
}
function defaultSession(sessions: Session[] = []) {
  return (
    (sessions.find((s) => !s.employee) ?? sessions.find((s) => !s.employee?.ended) ?? sessions[0])
      ?.session_id ?? ""
  )
}
function sessionLabel(s: Pick<Session, "title" | "employee">) {
  return s.employee
    ? (s.employee.ended ? "已結束 · " : "") + s.employee.name + " · " + s.employee.title
    : s.title || "新對話"
}
const titles = {
  code: "開發工作區",
  collab: "協作與會議",
  planning: "任務規劃",
  employeeFlow: "員工工作流程",
  operations: "公司營運中心",
  organization: "組織與員工",
  memory: "知識與記憶",
  tools: "工具管理中心",
  agent: "多步執行",
  models: "模型設定",
  research: "研發與能力資產",
  autonomy: "自主研發",
  performance: "員工能力與履歷",
  oversight: "監察與決策",
  resources: "經費與資源",
  new: "新增專案",
  search: "快速切換",
  settings: "工作區設定",
  archive: "封存專案",
  probe: "協議檢查",
}
type Dialog = keyof typeof titles
async function pages<T>(method: string, params: object = {}) {
  let cursor: string | null = null
  const items: T[] = []
  do {
    const page: Page<T> = await call(method, { ...params, cursor, limit: 100 })
    items.push(...page.items)
    cursor = page.next_cursor
  } while (cursor)
  return items
}
function Probe() {
  const [text, update] = useState(JSON.stringify(sample, null, 2))
  let status = "格式不符"
  try {
    status = "Core " + parseProbe(text).core_version + " · 格式相符"
  } catch {}
  return (
    <>
      <textarea rows={10} value={text} onChange={(e) => update(e.target.value)} />
      <p>{status}</p>
      <button onClick={() => update(JSON.stringify(sample, null, 2))}>還原範例</button>
    </>
  )
}
function App() {
  const codeDrafts = useRef(new Map<string, Draft>())
  const [light, theme] = useState(localStorage.getItem("arch-theme") === "light")
  const [side, toggleSide] = useState(innerWidth > 800)
  const [inspect, toggleInspect] = useState(innerWidth > 1100)
  const [profiles, setProfiles] = useState<Profile[]>([])
  const loadProfiles = async () => {
    if (!demo)
      setProfiles(
        (await pages<Profile>("profile.list")).filter(
          (x) => x.kind === "chat_completions" || x.kind === "responses",
        ),
      )
  }
  const [projects, setProjects] = useState<Project[]>([])
  const [sessions, setSessions] = useState<Record<string, Session[]>>({})
  const [collapsed, collapse] = useState(false)
  const [pid, selectProject] = useState("")
  const [sid, selectSession] = useState("")
  const [control, setControl] = useState<Control>()
  const [targetPlan, setTargetPlan] = useState<string>()
  const [modal, show] = useState<Dialog>()
  const [query, input] = useState("")
  const [archive, showArchive] = useState(false)
  const [version, connected] = useState("")
  const [sync, lastSync] = useState("")
  const [error, report] = useState("")
  const [offline, disconnect] = useState(true)
  const [working, lock] = useState(false)
  const [revision, refresh] = useState(0)
  const [drafts, save] = useState<Record<string, string>>({})
  const pending = useRef(
    new Map<
      string,
      {
        id: string
        prompt: string
        limit: number
        profile: string
        approval?: string
        omitHistory: boolean
        memory?: string[]
        agent?: AgentPlan
      }
    >(),
  )
  const project = projects.find((p) => p.project_id === pid)
  const session = sessions[pid]?.find((s) => s.session_id === sid)
  const key = scopeKey({ project_id: pid, session_id: sid })
  const failure = (e: unknown) => {
    const code = e instanceof Error ? e.message : String(e)
    report(errors[code] ?? "操作失敗，請重新連線。")
    if (
      ![
        "agent_suspended",
        "busy",
        "plan_active",
        "memory_denied",
        "tool_denied",
        "token_limit",
        "invalid_endpoint",
        "sensitive_input",
        "context_denied",
        "approval_required",
        "invalid_request",
        "paused",
        "budget_exceeded",
        "reconciliation_required",
        "context_limit",
        "price_unknown",
        "not_found",
      ].includes(code)
    )
      disconnect(true)
  }
  async function perform(fn: () => Promise<void>) {
    if (working) return
    lock(true)
    report("")
    try {
      await fn()
    } catch (e) {
      failure(e)
    } finally {
      lock(false)
    }
  }
  function choose(id: string, sessionId?: string) {
    collapse(false)
    selectProject(id)
    selectSession(sessionId ?? defaultSession(sessions[id]))
    if (innerWidth <= 800) toggleSide(false)
    if (innerWidth <= 1100) toggleInspect(false)
    show(undefined)
    report("")
  }
  const connect = () =>
    perform(async () => {
      const v = await hello()
      const state = await call<Control>("system.status")
      await loadProfiles()
      const list = await pages<Project>("project.list")
      const map: Record<string, Session[]> = {}
      for (const p of list)
        map[p.project_id] = await pages<Session>("session.list", { project_id: p.project_id })
      const id =
        list.find((p) => p.project_id === pid)?.project_id ??
        list.find((p) => !p.archived)?.project_id ??
        list[0]?.project_id ??
        ""
      setProjects(list)
      setSessions(map)
      selectProject(id)
      selectSession(map[id]?.find((s) => s.session_id === sid)?.session_id ?? defaultSession(map[id]))
      setControl(state)
      connected(v)
      disconnect(false)
      lastSync(new Date().toLocaleTimeString())
      refresh((n) => n + 1)
    })
  useEffect(() => {
    void connect()
    const resize = () => {
      toggleSide(innerWidth > 800)
      toggleInspect(innerWidth > 1100)
    }
    const shortcuts = (e: KeyboardEvent) => {
      if (e.isComposing || e.keyCode === 229) return
      if (document.querySelector("dialog")) return
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault()
        input("")
        show("search")
      }
      if (e.key === "Escape") {
        if (innerWidth <= 1100) toggleInspect(false)
        if (innerWidth <= 800) toggleSide(false)
      }
    }
    window.addEventListener("keydown", shortcuts)
    window.addEventListener("resize", resize)
    return () => {
      window.removeEventListener("keydown", shortcuts)
      window.removeEventListener("resize", resize)
    }
  }, [])
  useEffect(() => {
    if (offline || working) return
    let live = true
    let timer: number
    async function poll() {
      try {
        const data = await call<Control>("system.status")
        if (live) setControl(data)
      } catch (e) {
        if (live) failure(e)
      }
      if (live) timer = window.setTimeout(poll, 2000)
    }
    timer = window.setTimeout(poll, 2000)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [offline, working])
  function open(m: Dialog) {
    setTargetPlan(undefined)
    input("")
    show(m)
  }
  async function createSession(project_id: string) {
    const s = await call<Session>("session.create", { project_id })
    setSessions((old) => ({ ...old, [project_id]: [s, ...(old[project_id] ?? [])] }))
    choose(project_id, s.session_id)
  }
  const newSession = () =>
    !project || project.archived ? open("new") : void perform(() => createSession(pid))
  const create = () =>
    perform(async () => {
      const next = await call<Project>("project.create", { name: query.trim() })
      setProjects((old) => [...old, { ...next, archived: false }])
      choose(next.project_id)
      await createSession(next.project_id)
    })
  async function submit(
    prompt: string,
    limit: number,
    profile: string,
    approval?: string,
    omitHistory = false,
    agent?: AgentPlan,
    memory?: string[],
  ) {
    const old = pending.current.get(key)
    const req =
      old &&
      old.prompt === prompt &&
      old.limit === limit &&
      old.profile === profile &&
      old.omitHistory === omitHistory &&
      JSON.stringify(old.memory) === JSON.stringify(memory) &&
      JSON.stringify(old.agent) === JSON.stringify(agent)
        ? old
        : { id: uid(), prompt, limit, profile, approval, omitHistory, agent, memory }
    pending.current.set(key, req)
    try {
      await call(
        "run.start",
        {
          project_id: pid,
          session_id: sid,
          profile_id: profile,
          prompt,
          max_output_tokens: limit,
          approval: req.approval,
          ...runContext(req.omitHistory, req.agent, req.memory),
        },
        req.id,
      )
      pending.current.delete(key)
      save((prev) => (prev[key] === prompt ? { ...prev, [key]: "" } : prev))
      setSessions((prev) => ({
        ...prev,
        [pid]: prev[pid].map((s) =>
          s.session_id === sid && !s.title ? { ...s, title: prompt.slice(0, 40) } : s,
        ),
      }))
      report("")
      return true
    } catch (e) {
      // If the acknowledgement was lost, replay the original id and quote together.
      const code = e instanceof Error ? e.message : String(e)
      if (
        [
          "memory_denied",
          "tool_denied",
          "token_limit",
          "sensitive_input",
          "context_denied",
          "approval_required",
          "budget_exceeded",
          "paused",
          "invalid_request",
          "agent_suspended",
          "busy",
          "not_found",
          "context_limit",
          "reconciliation_required",
        ].includes(code)
      ) {
        pending.current.delete(key)
        if (code === "approval_required") refresh((n) => n + 1)
      }
      failure(e)
      return false
    }
  }
  const enabled = !!control && !control.paused
  const settings = () => open("settings")
  const projectName = project?.name ?? "專案"
  const openInspector = () => {
    toggleInspect(true)
    if (innerWidth <= 800) toggleSide(false)
  }
  return (
    <div
      className={
        "app" +
        (light ? " light" : "") +
        (side ? " withSide" : "") +
        (inspect && session ? " withInspect" : "")
      }
    >
      {side && (
        <aside className="sidebar">
          <header className="brand">
            <Logo />
            Arch <span>Studio</span>
            <button className="icon" title="收合側欄" onClick={() => toggleSide(false)}>
              <PanelLeft />
            </button>
          </header>
          <div className="quick">
            <button className="newChat" disabled={offline || working} onClick={newSession}>
              <SquarePen />
              新對話
              <Plus />
            </button>
            <button onClick={() => open("search")}>
              <Search />
              搜尋<kbd>{navigator.platform.includes("Mac") ? <Command /> : "Ctrl"} K</kbd>
            </button>
          </div>
          <div className="group">
            專案
            <button
              className="icon"
              title="新增專案"
              disabled={offline || working}
              onClick={() => open("new")}
            >
              <Plus />
            </button>
          </div>
          <nav>
            {projects.map((p, i) => {
              const id = p.project_id,
                active = id === pid
              if (p.archived && !archive && !active) return null
              return (
                <div className="tree" key={id}>
                  <button
                    className="folder"
                    aria-expanded={active && !collapsed}
                    onClick={() => (active ? collapse(!collapsed) : choose(id))}
                  >
                    {active && !collapsed ? <ChevronDown /> : <ChevronRight />}
                    <span className={"tile t" + (i % 4)}>
                      {p.archived ? <Archive /> : i % 2 ? <Layers /> : <Box />}
                    </span>
                    <span>{p.name}</span>
                  </button>
                  {active && !collapsed && (
                    <div className="children">
                      {sessions[id]?.map((s) => (
                        <button
                          key={s.session_id}
                          className={s.session_id === sid ? "chosen" : ""}
                          onClick={() => choose(id, s.session_id)}
                        >
                          <MessageSquare />
                          <span>{sessionLabel(s)}</span>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              )
            })}
          </nav>
          <div className="bottom">
            <button disabled={offline || demo} onClick={() => open("operations")}>
              <PanelsTopLeft />
              公司營運中心
            </button>
            <button disabled={offline} onClick={() => open("resources")}>
              <Gauge />
              經費與資源{control?.pending_count ? <small>{control.pending_count} 待對帳</small> : null}
            </button>
            <button disabled={offline || demo} onClick={() => open("oversight")}>
              <ShieldCheck />
              <span>監察與決策</span>
              {control?.oversight_open ? <small>{control.oversight_open} 待處理</small> : null}
            </button>
            <button disabled={offline || demo || !project} onClick={() => open("performance")}>
              <ChartNoAxesCombined />
              員工能力與履歷
            </button>
            <button disabled={offline || demo || !project} onClick={() => open("autonomy")}>
              <Microscope />
              自主研發
            </button>
            <button disabled={offline || demo || !project} onClick={() => open("research")}>
              <FlaskConical />
              研發與能力資產
            </button>
            <button disabled={offline || demo || !project} onClick={() => open("code")}>
              <Code2 />
              開發工作區
            </button>
            <button disabled={offline || demo || !project} onClick={() => open("collab")}>
              <MessagesSquare />
              協作與會議
            </button>
            <button disabled={offline || demo || !project} onClick={() => open("employeeFlow")}>
              <Layers />員工工作流程
            </button>
            <button disabled={offline || demo || !project} onClick={() => open("planning")}>
              <Workflow />
              任務規劃
            </button>
            <button disabled={offline || demo} onClick={() => open("organization")}>
              <Network />
              組織與員工
            </button>
            <button onClick={() => open("models")} disabled={offline}>
              <Cpu />
              模型設定
            </button>
            <button
              disabled={offline || !session || session.employee?.ended || !!project?.archived || demo}
              title={demo ? "請連接桌面版 Core 管理記憶" : "知識與記憶"}
              onClick={() => open("memory")}
            >
              <Library />
              知識與記憶
            </button>
            <button disabled={offline || !session || session.employee?.ended} onClick={() => open("tools")}>
              <Wrench />
              工具管理中心
            </button>
            <button aria-pressed={archive} onClick={() => showArchive(!archive)}>
              <Archive />
              {archive ? "隱藏封存" : "顯示封存"}
              <small>{projects.filter((p) => p.archived).length}</small>
            </button>
            <button onClick={settings}>
              <Settings2 />
              工作區設定
            </button>
          </div>
          <button className="account" onClick={settings}>
            <div className="avatar">我</div>
            <div>
              <strong>Owner</strong>
              <small>個人工作區</small>
            </div>
            <ChevronDown />
          </button>
        </aside>
      )}
      <header className="top bar">
        {!side && (
          <button className="icon" title="顯示側欄" onClick={() => toggleSide(true)}>
            <PanelLeft />
          </button>
        )}
        <button className="crumb" onClick={() => open("search")}>
          <Box />
          <span>{projectName}</span>
        </button>
        <ChevronRight />
        <strong>{session ? sessionLabel(session) : "新對話"}</strong>
        <button className="mode" onClick={settings}>
          {demo ? <FlaskConical /> : <Terminal />}
          {demo ? "離線示範" : enabled ? "派送啟用" : "派送暫停"}
        </button>
        <button
          className="icon"
          title={light ? "深色主題" : "淺色主題"}
          onClick={() => {
            theme(!light)
            localStorage.setItem("arch-theme", light ? "dark" : "light")
          }}
        >
          {light ? <Moon /> : <Sun />}
        </button>
        {(!inspect || !session) && (
          <button className="icon" title="顯示執行檢視" onClick={openInspector} disabled={!session}>
            <PanelRight />
          </button>
        )}
      </header>
      {session && control ? (
        <Workspace
          key={key}
          scope={{ project_id: pid, session_id: sid }}
          project={projectName}
          employee={session.employee}
          sessionTitle={session.employee ? sessionLabel(session) : (session.title ?? "")}
          center={modal === "memory" || modal === "tools" || modal === "agent" ? modal : undefined}
          openCenter={() => open("agent")}
          closeCenter={() => {
            show(undefined)
            refresh((n) => n + 1)
          }}
          archived={!!project?.archived || !!session.employee?.ended}
          showInspector={inspect}
          close={() => toggleInspect(false)}
          open={openInspector}
          profiles={profiles}
          settings={settings}
          control={control}
          offline={offline}
          revision={revision}
          failure={failure}
          draft={drafts[key] ?? ""}
          setDraft={(s) => save((d) => ({ ...d, [key]: s }))}
          submit={submit}
        />
      ) : (
        <main className="empty">
          <Logo />
          <h2>{offline ? "連線至 Arch Core" : !project ? "建立第一個專案" : project.name}</h2>
          {offline ? (
            <button disabled={working} onClick={connect}>
              {working ? "連線中…" : "重新連線"}
            </button>
          ) : (
            <button className="primary" onClick={newSession}>
              <Plus />
              {!project || project.archived ? "新增專案" : "新對話"}
            </button>
          )}
        </main>
      )}
      <footer>
        <button title="重新連線" disabled={working} onClick={connect}>
          <i className={offline ? "bad" : ""} />
          {offline ? "離線" : demo ? "示範模式" : "Core 已連線"}
          <RefreshCw />
        </button>
        <span>{offline && sync ? "最後同步 " + sync : "Arch Studio v" + (version || "0.1.0")}</span>
        <button onClick={settings}>
          <Terminal />
          {"本機 Core"}
        </button>
      </footer>
      {error && !modal && (
        <div className="toast" role="alert">
          {error}
          <button onClick={connect}>重新連線</button>
          <button className="icon" aria-label="關閉" onClick={() => report("")}>
            <X />
          </button>
        </div>
      )}
      {modal && modal !== "memory" && modal !== "tools" && modal !== "agent" && (
        <Modal key={modal} title={titles[modal]} close={() => show(undefined)}>
          {error && <p className="error">{error}</p>}
          {modal === "performance" && project && <Performance project={project} projects={projects} />}
          {modal === "autonomy" && project && <Autonomy project={project} projects={projects} />}
          {modal === "research" && project && control && (
            <Research project={project} projects={projects} control={control} />
          )}
          {modal === "oversight" && control && (
            <Oversight
              projects={projects}
              profiles={profiles}
              control={control}
              sync={async () => {
                setControl(await call("system.status"))
                refresh((n) => n + 1)
              }}
            />
          )}
          {modal === "code" && project && control && (
            <CodeWorkspace
              key={pid}
              project={project}
              sessions={sessions[pid] ?? []}
              control={control}
              drafts={codeDrafts.current}
            />
          )}
          {modal === "collab" && project && control && (
            <Collaboration key={pid} project={project} projects={projects} control={control} />
          )}
          {modal === "operations" && control && (
            <Suspense fallback={<p role="status">正在載入公司營運中心…</p>}>
              <Operations
                current={pid}
                control={control}
                inspect={(projectId, planId) => {
                  choose(projectId)
                  setTargetPlan(planId)
                  show("planning")
                }}
              />
            </Suspense>
          )}
          {modal === "employeeFlow" && project && control && <EmployeeFlow profiles={profiles} key={pid} project={project} control={control}/>}
          {modal === "planning" && project && control && (
            <Planning
              profiles={profiles}
              initial={targetPlan}
              key={pid}
              project={project}
              control={control}
              sync={async () => {
                const items = await pages<Session>("session.list", { project_id: pid })
                setSessions((old) => ({ ...old, [pid]: items }))
                refresh((n) => n + 1)
              }}
            />
          )}
          {modal === "organization" && (
            <Organization
              projects={projects.filter((p) => !p.archived)}
              current={pid}
              profiles={profiles.filter((p) => !p.disabled)}
              sync={async () => {
                const next: Record<string, Session[]> = {}
                for (const p of projects)
                  next[p.project_id] = await pages<Session>("session.list", { project_id: p.project_id })
                setSessions(next)
                refresh((n) => n + 1)
              }}
              choose={choose}
            />
          )}
          {modal === "models" && (
            <Models
              profiles={profiles}
              disabled={working || offline}
              apply={(method, params, done) =>
                void perform(async () => {
                  const result = await call<{ profile_id: string }>(method, params)
                  await loadProfiles()
                  refresh((n) => n + 1)
                  done(result.profile_id)
                })
              }
            />
          )}
          {modal === "resources" && control && (
            <Resources
              key={control.period}
              state={control}
              disabled={working || offline}
              apply={(method, params, done) =>
                void perform(async () => {
                  await call(method, params)
                  setControl(await call("system.status"))
                  refresh((n) => n + 1)
                  done()
                })
              }
            />
          )}
          {modal === "new" && (
            <form
              onSubmit={(e) => {
                e.preventDefault()
                void create()
              }}
            >
              <label>
                專案名稱
                <input
                  autoFocus
                  required
                  placeholder="例如 Orbit 工作台"
                  value={query}
                  maxLength={80}
                  onChange={(e) => input(e.target.value)}
                />
              </label>
              <button className="primary" disabled={working || !query.trim()}>
                建立專案
              </button>
            </form>
          )}
          {modal === "search" && (
            <>
              <input
                autoFocus
                placeholder="搜尋專案或對話…"
                value={query}
                onChange={(e) => input(e.target.value)}
              />
              <div className="results">
                {projects.flatMap((p) =>
                  [{ session_id: "", title: p.name }, ...(sessions[p.project_id] ?? [])]
                    .filter((s) =>
                      (p.name + sessionLabel(s) + (s.title ?? ""))
                        .toLowerCase()
                        .includes(query.toLowerCase()),
                    )
                    .map((s) => (
                      <button
                        key={p.project_id + s.session_id}
                        onClick={() => choose(p.project_id, s.session_id || undefined)}
                      >
                        {s.session_id ? <MessageSquare /> : <Box />}
                        <span>{sessionLabel(s)}</span>
                        {s.session_id && <small>{p.name}</small>}
                      </button>
                    )),
                )}
                <button onClick={() => open("new")} disabled={offline}>
                  <FolderPlus />
                  新增專案
                </button>
              </div>
            </>
          )}
          {modal === "settings" && (
            <>
              <p>{demo ? "示範資料僅保留在目前分頁。" : "本機 Core " + version + " · 最後同步 " + sync}</p>
              {!demo && <Updates />}
              <div className="setting">
                <strong>公司任務派送</strong>
                <span>{enabled ? (control?.max_active ? "已啟用" : "僅排隊") : "已暫停"}</span>
              </div>
              <p>
                {enabled
                  ? "暫停會取消所有專案排隊中及執行中的任務，已送出的請求仍可能計費。"
                  : "啟用後將以單一名額處理所有專案排隊中的任務。外部模型可能產生費用。"}
              </p>
              <button
                className="primary"
                disabled={working || offline || !control}
                onClick={() =>
                  void perform(async () => {
                    if (!control) return
                    if (!enabled && !control.max_active)
                      await call("limits.set", {
                        period: control.period,
                        max_active: 1,
                        limit_usd_micro: control.budget.limit_usd_micro,
                      })
                    await call(enabled ? "system.pause" : "system.resume", { reason: "Owner · Studio" })
                    setControl(await call("system.status"))
                    refresh((n) => n + 1)
                    show(undefined)
                  })
                }
              >
                {enabled ? <Pause /> : <Check />}
                {enabled ? "暫停並取消公司任務" : "啟用任務派送"}
              </button>
              <div className="results">
                <button
                  onClick={() => {
                    show(undefined)
                    void connect()
                  }}
                >
                  <RefreshCw />
                  重新連線
                </button>
                {demo && (
                  <button onClick={() => open("probe")}>
                    <Terminal />
                    協議檢查
                  </button>
                )}
                {project && !project.archived && (
                  <button disabled={offline} onClick={() => open("archive")}>
                    <Archive />
                    封存目前專案
                  </button>
                )}
              </div>
            </>
          )}
          {modal === "archive" && (
            <>
              <p>封存「{projectName}」後仍可閱讀歷史，但不能新增對話或任務。</p>
              <button
                className="primary"
                disabled={working}
                onClick={() =>
                  void perform(async () => {
                    await call("project.archive", { project_id: pid })
                    setProjects((old) =>
                      old.map((p) => (p.project_id === pid ? { ...p, archived: true } : p)),
                    )
                    showArchive(true)
                    show(undefined)
                  })
                }
              >
                確認封存
              </button>
            </>
          )}
          {modal === "probe" && <Probe />}
        </Modal>
      )}
    </div>
  )
}
createRoot(document.getElementById("root")!).render(demo ? <main>請使用 Arch 桌面版連接本機 Core。</main> : <App />)
