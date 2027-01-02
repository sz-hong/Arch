import { Updates } from "./Updates"
import { Quit } from "./Quit"
import { lazy, Suspense, useEffect, useRef, useState } from "react"
import { createRoot } from "react-dom/client"
import {
  Archive,
  ArrowLeft,
  Building2,
  Box,
  Check,
  ChevronDown,
  ChevronRight,
  Command,
  FlaskConical,
  FolderPlus,
  Layers,
  Library,
  MessageSquare,
  Moon,
  PanelLeft,
  PanelRight,
  Pause,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  SquarePen,
  Sun,
  Terminal,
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
import { LocalProject } from "./LocalProject"
import { Planning } from "./Planning"
import { Performance } from "./Performance"
import { Autonomy } from "./Autonomy"
import { Research } from "./Research"
import { Oversight } from "./Oversight"
import { Organization } from "./Organization"
import { Resources } from "./Resources"
import { saveKey } from "./Keys"
import { Models, type ApplyModel } from "./Models"
import { Connecting, Setup } from "./Setup"
import { pages as catalog, sectionOf, sections, Visible, type PageName, type SectionTitle } from "./pages"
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
  missing_postgres: "找不到 PostgreSQL 16。",
  database_failed: "本機資料庫無法啟動。",
  timeout: "連線逾時，請重新連線。",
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
const firstTask = "請簡短說明你能怎麼協助這個專案，並列出開始前需要我回答的三個問題。"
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
  agent: "多步執行",
  new: "新增專案",
  search: "快速切換",
  archive: "封存專案",
  probe: "協議檢查",
}
const sectionIcons = {
  專案工作: Layers,
  公司管理: Building2,
  研發: FlaskConical,
  知識與工具: Library,
  設定: Settings2,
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
  const [page, turn] = useState<PageName>()
  const [visited, visit] = useState<{ name: PageName; pid: string }[]>([])
  const [latest, remember] = useState<Partial<Record<SectionTitle, PageName>>>({})
  const [host, setHost] = useState<HTMLElement | null>(null)
  const [query, input] = useState("")
  const [archive, showArchive] = useState(false)
  const [version, connected] = useState("")
  const [sync, lastSync] = useState("")
  const [error, report] = useState("")
  const [fault, blame] = useState("")
  // Undefined follows the company state: a company without projects starts here.
  const [guide, showGuide] = useState<boolean>()
  const [preferred, prefer] = useState("")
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
    ) {
      blame(code)
      disconnect(true)
    }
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
    showGuide(false)
    leave()
    report("")
  }
  // Attachments and quotes may have changed on the page being left.
  function leave() {
    turn(undefined)
    if (page) refresh((n) => n + 1)
  }
  function available(name: PageName) {
    if (name === "settings") return true
    if (offline) return false
    const scope = catalog[name].scope
    if (scope === "company") return true
    if (scope === "project") return !!project
    return !!session && !session.employee?.ended && (name === "tools" || !project?.archived)
  }
  function go(name: PageName, project_id = pid, plan?: string) {
    const entry = { name, pid: catalog[name].scope === "project" ? project_id : "" }
    setTargetPlan(plan)
    show(undefined)
    report("")
    turn(name)
    remember((old) => ({ ...old, [sectionOf(name).title]: name }))
    if (catalog[name].scope !== "session")
      visit((old) => (old.some((v) => v.name === name && v.pid === entry.pid) ? old : [...old, entry]))
    if (innerWidth <= 800) toggleSide(false)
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
  const settings = () => go("settings")
  const guiding = !offline && !!control && !page && (guide ?? !projects.length)
  const saveModel: ApplyModel = (method, params, done, key) =>
    void perform(async () => {
      const result = await call<{ profile_id: string }>(method, params)
      const failure = key === undefined ? "" : await saveKey("model", [result.profile_id], key)
      await loadProfiles()
      refresh((n) => n + 1)
      done(result.profile_id, failure)
    })
  const finishSetup = (name: string, profile: string) =>
    void perform(async () => {
      const kept = project && !project.archived ? project : projects.find((p) => !p.archived)
      let id = kept?.project_id
      if (!id) {
        const next = await call<Project>("project.create", { name })
        setProjects((old) => [...old, { ...next, archived: false }])
        id = next.project_id
      }
      const session = await call<Session>("session.create", { project_id: id })
      setSessions((old) => ({ ...old, [id]: [session, ...(old[id] ?? [])] }))
      prefer(profile)
      save((old) => ({ ...old, [scopeKey({ project_id: id, session_id: session.session_id })]: firstTask }))
      showGuide(false)
      choose(id, session.session_id)
    })
  const section = page && sectionOf(page)
  const alerts: Partial<Record<PageName, string>> = {
    ...(control?.oversight_open ? { oversight: control.oversight_open + " 待處理" } : {}),
    ...(control?.pending_count ? { resources: control.pending_count + " 待對帳" } : {}),
  }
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
        (inspect && session ? " withInspect" : "") +
        (page || guiding ? " paged" : "")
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
            <span>專案</span>
            {projects.some((p) => p.archived) && (
              <button
                className="icon"
                title={archive ? "隱藏封存" : "顯示封存"}
                aria-pressed={archive}
                onClick={() => showArchive(!archive)}
              >
                <Archive />
              </button>
            )}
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
                          aria-current={s.session_id === sid && !page ? "page" : undefined}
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
            {sections.map(({ title, pages }) => {
              const Icon = sectionIcons[title]
              const last = latest[title]
              const target = last && available(last) ? last : pages.find(available)
              const alert = pages.flatMap((name) => alerts[name] ?? []).join(" · ")
              return (
                <button
                  key={title}
                  aria-current={section?.title === title ? "page" : undefined}
                  disabled={!target}
                  onClick={() => target && go(target)}
                >
                  <Icon />
                  <span>{title}</span>
                  {alert && <small>{alert}</small>}
                </button>
              )
            })}
          </div>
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
          <span>{page && catalog[page].scope === "company" ? "公司" : projectName}</span>
        </button>
        <ChevronRight />
        <strong>{page ? catalog[page].title : guiding ? "首次設定" : session ? sessionLabel(session) : "新對話"}</strong>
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
        {!page && !guiding && (!inspect || !session) && (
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
          page={page === "memory" || page === "tools" ? page : undefined}
          host={host}
          agentOpen={modal === "agent"}
          openAgent={() => open("agent")}
          closeCenter={() => {
            show(undefined)
            turn(undefined)
            refresh((n) => n + 1)
          }}
          archived={!!project?.archived || !!session.employee?.ended}
          showInspector={inspect}
          close={() => toggleInspect(false)}
          open={openInspector}
          profiles={profiles}
          preferred={preferred}
          setup={() => showGuide(true)}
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
          {offline ? (
            <Connecting working={working} code={fault} retry={connect} />
          ) : (
            <h2>{!project ? "建立第一個專案" : project.name}</h2>
          )}
          {!offline && (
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
      {error && !modal && !(offline && !session) && (
        <div className="toast" role="alert">
          {error}
          <button onClick={connect}>重新連線</button>
          <button className="icon" aria-label="關閉" onClick={() => report("")}>
            <X />
          </button>
        </div>
      )}
      {guiding && (
        <section className="page guide" aria-label="首次設定">
          <Setup
            profiles={profiles}
            projects={projects}
            control={control}
            disabled={working}
            apply={saveModel}
            enable={(limit_usd_micro) =>
              void perform(async () => {
                await call("limits.set", {
                  ...control.limits,
                  period: control.period,
                  max_active: control.max_active || 1,
                  limit_usd_micro,
                })
                if (control.paused) await call("system.resume", { reason: "Owner · Studio" })
                setControl(await call("system.status"))
                refresh((n) => n + 1)
              })
            }
            finish={finishSetup}
            skip={() => showGuide(false)}
          />
        </section>
      )}
      {/* Always mounted: hidden pages keep their drafts and selections. */}
      <section className="page" aria-label={section?.title} hidden={!page}>
        {section && (
          <header>
            <button className="icon" title="返回對話" onClick={leave}>
              <ArrowLeft />
            </button>
            <nav aria-label={section.title}>
              {section.pages.map((name) => (
                <button
                  key={name}
                  aria-current={page === name ? "page" : undefined}
                  disabled={page !== name && !available(name)}
                  onClick={() => go(name)}
                >
                  <span>{catalog[name].title}</span>
                  {alerts[name] && <small>{alerts[name]}</small>}
                </button>
              ))}
            </nav>
          </header>
        )}
        <div className="pageHost" ref={setHost} hidden={!page || catalog[page].scope !== "session"} />
        {visited.map(({ name, pid: target }) => {
          const owner = projects.find((p) => p.project_id === target)
          const shown = name === page && (!target || target === pid)
          return (
            <div className={"panel panel-" + name} key={name + target} hidden={!shown}>
              <Visible value={shown}>
                {name === "performance" && owner && <Performance project={owner} projects={projects} />}
                {name === "autonomy" && owner && <Autonomy project={owner} projects={projects} />}
                {name === "research" && owner && control && (
                  <Research project={owner} projects={projects} control={control} />
                )}
                {name === "oversight" && control && (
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
                {name === "code" && owner && control && (
                  <CodeWorkspace
                    project={owner}
                    sessions={sessions[target] ?? []}
                    control={control}
                    drafts={codeDrafts.current}
                  />
                )}
                {name === "collab" && owner && control && (
                  <Collaboration project={owner} projects={projects} control={control} />
                )}
                {name === "operations" && control && (
                  <Suspense fallback={<p role="status">正在載入公司營運中心…</p>}>
                    <Operations
                      current={pid}
                      control={control}
                      inspect={(projectId, planId) => {
                        choose(projectId)
                        go("planning", projectId, planId)
                      }}
                    />
                  </Suspense>
                )}
                {name === "employeeFlow" && owner && control && <EmployeeFlow profiles={profiles} project={owner} control={control} />}
                {name === "folder" && owner && <LocalProject project={owner} />}
                {name === "planning" && owner && control && (
                  <Planning
                    profiles={profiles}
                    initial={target === pid ? targetPlan : undefined}
                    project={owner}
                    control={control}
                    sync={async () => {
                      const items = await pages<Session>("session.list", { project_id: target })
                      setSessions((old) => ({ ...old, [target]: items }))
                      refresh((n) => n + 1)
                    }}
                  />
                )}
                {name === "organization" && (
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
                {name === "models" && (
                  <Models
                    profiles={profiles}
                    disabled={working || offline}
                    apply={saveModel}
                  />
                )}
                {name === "resources" && control && (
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
                {name === "settings" && (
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
                        })
                      }
                    >
                      {enabled ? <Pause /> : <Check />}
                      {enabled ? "暫停並取消公司任務" : "啟用任務派送"}
                    </button>
                    <div className="results">
                      <button
                        disabled={offline}
                        onClick={() => {
                          leave()
                          showGuide(true)
                        }}
                      >
                        <Check />
                        開啟首次設定
                      </button>
                      <button
                        onClick={() => void connect()}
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
                    {!demo && <Quit control={control} />}
                  </>
                )}
              </Visible>
            </div>
          )
        })}
      </section>
      {modal && modal !== "agent" && (
        <Modal key={modal} title={titles[modal]} close={() => show(undefined)}>
          {error && <p className="error">{error}</p>}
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
                placeholder="搜尋專案、對話或功能…"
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
                {sections.flatMap((section) =>
                  section.pages
                    .filter((name) => query.trim() && catalog[name].title.toLowerCase().includes(query.trim().toLowerCase()))
                    .map((name) => {
                      const Icon = sectionIcons[section.title]
                      return (
                        <button key={name} disabled={!available(name)} onClick={() => go(name)}>
                          <Icon />
                          <span>{catalog[name].title}</span>
                          <small>{section.title}</small>
                        </button>
                      )
                    }),
                )}
                <button onClick={() => open("new")} disabled={offline}>
                  <FolderPlus />
                  新增專案
                </button>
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
