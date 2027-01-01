import { lazy, Suspense, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react"
import {
  ArrowRight,
  Check,
  Circle,
  CircleCheck,
  CirclePause,
  FileCheck2,
  GitBranch,
  Lightbulb,
  LoaderCircle,
  Plus,
  RefreshCw,
  ShieldCheck,
  Undo2,
  Users,
  Workflow,
} from "lucide-react"
import { bytes, call, money, type Profile, type Control, type Page, type Project } from "./client"
import { useResume } from "./pages"
import "./planning.css"
import type { Decision } from "./Routing"
import type { Briefing, Receipt } from "./Delivery"
const Delivery = lazy(() => import("./Delivery"))
const Report = lazy(() => import("./Delivery").then((m) => ({ default: m.Report })))
const Governance = lazy(() => import("./Governance"))
const Routing = lazy(() => import("./Routing"))
const Evidence = lazy(() => import("./Routing").then((m) => ({ default: m.Evidence })))

const templates: Record<string, string> = {
  "pricing.v1": "訂閱定價",
  "launch.v1": "行銷推廣",
  "research.v1": "研究驗證",
  "product.v1": "產品開發",
}
const states: Record<string, string> = {
  active: "進行中",
  review: "待驗收",
  accepted: "已驗收",
  cancelled: "已取消",
  waiting: "等待前置",
  approval: "待核准",
  submitted: "已提交",
  verified: "已核對",
  blocked: "需處理",
  queued: "排隊中",
  running: "執行中",
  completed: "已完成",
  failed: "失敗",
  interrupted: "已中斷",
  cancelling: "取消中",
}
const errors: Record<string, string> = {
  profile_required: "請先到「模型設定」新增可用的 API 模型。",
  invalid_catalog: "請先在開發工作區提交有效的 shop.json。",
  workspace_stale: "程式已更新，請重新載入計畫後再測試。",
  deployment_postgres: "請先確認 Pages、Render API 與 Render Postgres 的部署設定。",
  development_active: "請先在開發工作區完成或取消工程交付。",
  review_unavailable: "審查人員無法執行或有未結監察風險，請人工檢查。",
  restricted_scope: "可能含敏感內容，請先確認可分享範圍。",
  risk_review: "交付標示風險，請人工複核。",
  metric_conflict: "部門回報的同名指標數值不一致，請裁決或退回。",
  invalid_delivery: "交付格式有誤，請核對原文。",
  missing_evidence: "摘要、依據、限制或指標不完整。",
  qa_mismatch: "驗證步驟或上游版本不符。",
  source_integrity: "上游版本無法驗證。",
  department_budget: "超過部門上限，請檢查部門預算。",
  auto_limit: "超出自主派送單次上限，請逐次核准。",
  delegation_review: "授權失效或監察要求複核，請檢查監察紀錄。",
  route_unavailable: "沒有符合條件的模型，請重新檢查派送內容。",
  invalid_request: "請檢查目標或退回理由的長度。",
  sensitive_input: "請移除疑似機密或金鑰的文字。",
  build_required: "請到開發工作區重新連結計畫，並通過目前版本的測試。",
  delivery_stale: "驗收證據已變更，請核對最新版本後再確認。",
  plan_stale: "計畫或派任已變更，請重新預覽或檢查最新進度。",
  busy: "尚有工作執行中或待對帳，請稍後再試。",
  project_budget: "已達專案計畫費用上限，請在公司營運中心核對。",
  project_suspended: "此專案計畫已暫停，請在公司營運中心核對。",
  budget_exceeded: "公司可用預算不足。",
  rework_limit: "已達兩次返工上限。",
  integrity_error: "成果與原始紀錄不符，請先核查。",
  approval_required: "估價已變更，請重新核對。",
  paused: "目前暫停派送。",
  context_limit: "輸入超過模型視窗。",
  reconciliation_required: "請先核對模型帳目。",
  organization_conflict: "組織已達上限或名稱衝突。",
  organization_limit: "員工名額不足。",
  agent_suspended: "總經理已凍結，請至監察與決策查看。",
  organization_denied: "無法配置所需人員或模型。",
}
type Attempt = Receipt & {
  delegated?: boolean
  model?: string
  run_id: string
  name: string
  state: string
  output: string
  actual: number | null
  reserved: number
  usage: string
  error: string | null
  attempt: number
  truncated: boolean
}
type NodeData = {
  key: string
  title: string
  department: string
  brief: string
  name: string
  needs: string[]
  dispatch_hold?: "gm_suspended" | "lead_suspended" | null
  lead: string | null
  profile_id: string
  model?: string
  department_id: string | null
  session_id: string | null
  attempts?: Attempt[]
  state?: string
  digest?: string
  reason?: string
  feedback?: string
  cleared?: boolean
  delegation?: {
    revision: number
    limit: number
    period: string
    profiles: { profile_id: string; model: string; origin: string; kind: string }[]
  }
  routing?: string
  disabled?: boolean
  allocation?: { load: number; busy: boolean; decided: number; passed: number }
}
type Version = { head: string; deployment: string | null; environment: string | null }
type Delivery = Version & {
  required: string[]
  blocker?: string
  approval?: string
  site?: { files: string[]; hash?: string }
  accepted?: { at: string; approval: string; evidence: Version }
  same_version?: boolean
  release?: { phase: string; provider: string; revision: number }
}
const kinds: Record<string, string> = {
  orders: "訂單管理", report: "規劃與研究", software: "軟體", site: "靜態網站", legacy: "歷史計畫",
}
const obstacles: Record<string, string> = {
  order_targets: "請設定 Cloudflare Pages、Render Web Service 和 Render Postgres",
  planning: "等待節點核對完成",
  developing: "工程交付進行中",
  staff: "請確認工程與 QA 由不同的在職員工負責",
  deployment: "請先確認部署設定",
  roadmap: "請先在開發工作區確認版本目標",
  code: "請先在開發工作區提交程式碼",
  tests: "請重新連結計畫並通過測試",
  environment: "部署設定已更新，請重測",
  frontend: "請設定前端部署平台",
  site: "請檢查 public/ 的發布限制及 index.html 的標題與正文",
  missing: "請在開發工作區連結計畫並補齊必要測試",
}
function DeliveryBar({ graph, delivery }: { graph: Graph; delivery?: Delivery | null }) {
  const receipt = delivery?.accepted
  const version = receipt?.evidence ?? delivery
  const release = delivery?.release
  return (
    <div className="planDelivery">
      <strong>{kinds[graph.deliverable]}</strong>
      {graph.deliverable === "legacy" || graph.deliverable === "report" ? (
        <span>僅核對節點成果，無產品驗收憑證。</span>
      ) : graph.deliverable === "orders" ? (
        <span>使用 Git 中的 shop.json 和暫存資料表驗證下單、重送與權限隔離。結果僅涵蓋本機服務。</span>
      ) : graph.deliverable === "site" ? (
        <span>public/index.html 須含 &lt;title&gt;{graph.site_title}&lt;/title&gt; 與非空的 &lt;body&gt;。僅檢查靜態文字。</span>
      ) : (
        <span>須通過同版本、同部署設定的測試 {delivery?.required.join("、")}</span>
      )}
      {version?.head && <code title={version.head}>Git {version.head.slice(0, 8)}</code>}
      {version?.deployment && <code title={version.deployment}>{version.environment} · {version.deployment.slice(0, 8)}</code>}
      {receipt ? (
        <>
          <span title={receipt.approval}>已驗收 {receipt.approval.slice(0, 12)} · {new Date(receipt.at).toLocaleString()}</span>
          {!delivery?.same_version && <b>目前版本或測試狀態已變更</b>}
          {graph.deliverable === "site" && (release
            ? <span>最近關聯發布 #{release.revision} · {release.provider === "local" ? "本機模擬" : release.provider} · {release.phase}</span>
            : <span>尚未關聯發布</span>)}
        </>
      ) : delivery && (
        <>
          {delivery.site && <span title={delivery.site.files.join(", ")}>{delivery.site.files.length} 個檔案 · {delivery.site.hash?.slice(0, 12)}</span>}
          <b>{delivery.blocker ? obstacles[delivery.blocker] : "可供 Owner 驗收"}</b>
        </>
      )}
    </div>
  )
}
type Graph = { deliverable: string; site_title?: string; team_review?: boolean; goal: string; template: string; nodes: NodeData[] }
type Plan = Graph & {
  delivery?: Delivery | null
  developing?: boolean
  briefing?: Briefing
  checks?: { tests?: { name: string; passed: boolean }[]; recipe: string; oid: string; report_id: string; environment_current: boolean; current: boolean; passed: boolean }[]
  id: string
  revision: number
  state: string
  reworks: number
}
type Preview = Graph & { preview_hash: string; public_goal?: boolean }
type Summary = { plan_id: string; goal: string }
type Quote = {
  route?: Decision
  approval: string | null
  model: string
  origin: string | null
  reserved: number
  max_output_tokens: number
  messages: { role: string; content: string }[]
}
type Props = {
  profiles: Profile[]
  initial?: string
  project: Project
  control: Control
  sync: () => Promise<void>
}

function status(n: NodeData) {
  if (!n.state) return n.session_id ? "既有派任" : n.department_id ? "增聘員工" : "新設部門"
  return n.state === "submitted"
    ? states[n.attempts!.at(-1)!.state]
    : n.state === "review"
      ? "待複核"
      : states[n.state]
}
function model(n: NodeData) {
  return (n.model ?? "遠端模型")
}
function Diagram({
  graph,
  selected,
  select,
  locked,
}: {
  graph: Graph
  selected: string
  select: (key: string) => void
  locked: boolean
}) {
  const depth = new Map<string, number>()
  const layers: NodeData[][] = []
  for (const n of graph.nodes) {
    const level = Math.max(-1, ...n.needs.map((d) => depth.get(d)!)) + 1
    depth.set(n.key, level)
    ;(layers[level] ??= []).push(n)
  }
  const canvas = useRef<HTMLDivElement>(null)
  const [edges, draw] = useState<{ from: string; to: string; path: string }[]>([])
  useLayoutEffect(() => {
    const root = canvas.current!
    function connect() {
      const boxes = new Map(
        Array.from(root.querySelectorAll<HTMLElement>("[data-step]"), (el) => [el.dataset.step!, el]),
      )
      const links = graph.nodes.map((n) => ({ key: n.key, needs: n.needs.length ? n.needs : ["gm"] }))
      links.push({ key: "owner", needs: ["qa"] })
      draw(
        links.flatMap(({ key, needs }) =>
          needs.map((from, i) => {
            const start = boxes.get(from)!,
              end = boxes.get(key)!
            const x = start.offsetLeft + start.offsetWidth / 2
            const y = start.offsetTop + start.offsetHeight
            const u = end.offsetLeft + end.offsetWidth / 2 + (i - (needs.length - 1) / 2) * 32
            const v = end.offsetTop - 3
            const mid = (y + v) / 2
            // A direct link that skips a row travels along the outside of the cards.
            const line =
              v - y > 60
                ? `M${start.offsetLeft} ${y - 24} H-6 V${v - 18} H${u} V${v}`
                : `M${x} ${y} C${x} ${mid + 5} ${u} ${mid - 5} ${u} ${v}`
            return { from, to: key, path: line + ` m-3 -4 l3 4 3 -4` }
          }),
        ),
      )
    }
    connect()
    const observer = new ResizeObserver(connect)
    observer.observe(root)
    return () => observer.disconnect()
  }, [graph])
  return (
    <div className="planGraph">
      <div className="planCanvas" ref={canvas}>
        <svg aria-hidden="true" className="planEdges">
          {edges.map((e) => (
            <path
              key={e.from + e.to}
              d={e.path}
              stroke={selected === e.from || selected === e.to ? "var(--violet)" : "var(--muted)"}
            />
          ))}
        </svg>
        <div className="planRoot" data-step="gm">
          <Workflow />
          總經理 · {templates[graph.template]}
        </div>
        {layers.map((layer, i) => (
          <div key={i} className="planLayer">
            <div>
              {layer.map((n) => {
                const Icon =
                  n.state === "verified"
                    ? CircleCheck
                    : n.state === "submitted"
                      ? LoaderCircle
                      : n.state === "blocked" || n.state === "approval"
                        ? CirclePause
                        : Circle
                return (
                  <button
                    key={n.key}
                    data-step={n.key}
                    disabled={locked}
                    className={n.state ?? "draft"}
                    aria-pressed={selected === n.key}
                    onClick={() => select(n.key)}
                  >
                    <span>
                      <Icon />
                      {n.department}
                      <small>{status(n)}</small>
                    </span>
                    <strong>{n.title}</strong>
                    <span>
                      {n.name} · {n.routing && n.routing !== "fixed" ? "模型路由" : model(n)}
                    </span>
                  </button>
                )
              })}
            </div>
          </div>
        ))}
        <div className="planRoot" data-step="owner">
          <FileCheck2 />
          Owner 最終驗收
        </div>
      </div>
    </div>
  )
}

function Results({ node }: { node: NodeData }) {
  const entries = node.attempts ?? []
  return (
    <>
      {entries
        .slice()
        .reverse()
        .map((a, index) => (
          <details key={a.run_id} open={index === 0}>
            <summary>
              第 {a.attempt} 次 · {a.name} · {a.model} · {states[a.state]}
              {a.delegated && " · 自主派送"}
            </summary>
            <small>
              任務 {a.run_id.slice(0, 8)}
              {"　"}
              {a.usage === "pending"
                ? "待對帳"
                : a.actual == null
                  ? "預留 " + money(a.reserved)
                  : "已結算 " + money(a.actual)}
            </small>
            {(a.review || !!a.handoffs?.length) && (
              <Suspense fallback="讀取交接紀錄…">
                <Delivery
                  receipt={a}
                  released={index === 0 && node.state === "verified"}
                  qaNode={node.key === "qa"}
                />
              </Suspense>
            )}
            {a.error && <p role="alert">{a.error}</p>}
            {a.output && (
              <pre>
                {a.output}
                {a.truncated && "…（截斷）"}
              </pre>
            )}
            {index === 0 && node.digest && <code>SHA256　{node.digest}</code>}
          </details>
        ))}
    </>
  )
}

export function Planning({ profiles, project, control, sync, initial }: Props) {
  const project_id = project.project_id
  const [history, setHistory] = useState<Summary[]>([])
  const [current, setCurrent] = useState("")
  const [plan, update] = useState<Plan>()
  const [draft, preview] = useState<Preview>()
  const [teamReview, enableTeam] = useState(false)
  const [publicGoal, declarePublic] = useState(false)
  const [governing, govern] = useState(false)
  const [deliverable, setKind] = useState("")
  const [title, setTitle] = useState("")
  const [goal, write] = useState("")
  const [selected, pick] = useState("market")
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  const [reload, reloadNow] = useState(0)
  const [confirm, ask] = useState<"cancel" | "accept" | "rework" | "verify" | "authorize">()
  const [editing, edit] = useState(false)
  const [quote, setQuote] = useState<Quote>()
  const [reason, explain] = useState("")
  const [replace, swap] = useState(false)
  const ref = { project_id, plan_id: current }
  const graph = draft ?? plan
  const node = graph?.nodes.find((n) => n.key === selected)
  const blockedByBuild = !!plan?.delivery?.blocker || plan?.checks?.some((c) => !c.current || !c.passed || !c.environment_current)
  const terminal = plan?.state === "accepted" || plan?.state === "cancelled"
  const submitted = plan?.nodes.some((n) => n.state === "submitted")
  const paid = graph?.nodes.filter((n) => n.profile_id !== "mock").length ?? 0
  const delegated = graph?.nodes.filter((n) => n.delegation || n.cleared) ?? []
  const attempts = plan?.nodes.flatMap((n) => n.attempts ?? []) ?? []
  const sum = attempts.reduce((a, b) => a + (b.actual ?? 0), 0)
  const finished = plan?.nodes.filter((n) => n.state === "verified").length ?? 0
  const blocked = control.paused ? "公司暫停派送" : !control.max_active ? "公司執行名額為零" : ""
  function clear() {
    ask(undefined)
    edit(false)
    govern(false)
    setQuote(undefined)
    explain("")
    swap(false)
    report("")
  }
  function open(id: string) {
    clear()
    declarePublic(false)
    enableTeam(false)
    setCurrent(id)
    update(undefined)
    preview(undefined)
    pick("market")
  }
  async function work(fn: () => Promise<void>) {
    if (busy) return
    lock(true)
    report("")
    try {
      await fn()
    } catch (e) {
      const code = e instanceof Error ? e.message : String(e)
      if (code === "plan_stale" || code === "delivery_stale") {
        ask(undefined)
        preview(undefined)
        reloadNow((n) => n + 1)
      }
      report(errors[code] ?? "無法完成操作，請重新整理。")
    } finally {
      lock(false)
    }
  }
  async function list() {
    const entries: Summary[] = []
    let cursor: string | null = null
    do {
      const result: Page<Summary> = await call("plan.list", { project_id, ...(cursor ? { cursor } : {}) })
      entries.push(...result.items)
      cursor = result.next_cursor
    } while (cursor)
    return entries
  }
  useEffect(() => {
    let alive = true
    async function load() {
      const entries = await list()
      if (alive) {
        setHistory(entries)
        if (entries.length) open(entries.find((x) => x.plan_id === initial)?.plan_id ?? entries[0].plan_id)
      }
    }
    void work(load)
    return () => {
      alive = false
    }
  }, [project_id])
  const visible = useResume(() => {
    void work(async () => {
      const entries = await list()
      setHistory(entries)
      // Opened from the operations page, or the first plan appeared meanwhile.
      const wanted = initial ?? (current || draft || goal ? undefined : entries[0]?.plan_id)
      if (wanted && wanted !== current) open(wanted)
    })
  })
  useEffect(() => {
    if (!visible || !current || busy || confirm) return
    let alive = true
    let timer: number
    async function refresh() {
      try {
        const fresh = await call<Plan>("plan.get", ref)
        if (!alive) return
        update(fresh)
        if (fresh.state === "active" || fresh.developing) timer = window.setTimeout(refresh, 1100)
      } catch {
        if (alive) report("無法同步進度，請重新整理。")
      }
    }
    void refresh()
    return () => {
      alive = false
      clearTimeout(timer)
    }
  }, [current, reload, busy, confirm, visible])
  function create() {
    if (!draft) return
    void work(async () => {
      const result = await call<{ plan_id: string }>("plan.create", {
        request: {
          project_id,
          goal: draft.goal,
          deliverable: draft.deliverable,
          ...(draft.site_title && { site_title: draft.site_title }),
          public_goal: !!draft.public_goal,
          team_review: !!draft.team_review,
        },
        preview_hash: draft.preview_hash,
      })
      setHistory((old) => [{ plan_id: result.plan_id, goal: draft.goal }, ...old])
      open(result.plan_id)
      write("")
      setKind("")
      setTitle("")
      await sync()
    })
  }
  function decide() {
    if (!plan || !node || !confirm) return
    const action =
      confirm === "rework"
        ? { kind: confirm, node: node.key, reason: reason.trim(), replace }
        : confirm === "authorize"
          ? { kind: confirm, node: node.key, approval: quote?.approval }
          : confirm === "verify"
            ? { kind: confirm, node: node.key }
            : { kind: confirm, ...(confirm === "accept" && plan.delivery?.approval && { approval: plan.delivery.approval }) }
    void work(async () => {
      await call("plan.decide", { ...ref, revision: plan.revision, action })
      clear()
      update(undefined)
      if (replace) await sync()
    })
  }
  function confirmation(): ReactNode {
    if (!confirm) return null
    const labels = {
      rework: "確認退回",
      accept: "確認驗收",
      cancel: "確認取消計畫",
      verify: "確認交付",
      authorize: "核准並派送",
    }
    return (
      <div className="planConfirm">
        {confirm === "cancel" && (
          <p>停止後續工作並取消佇列。已送出的請求可能產生費用，已建立的員工會保留。</p>
        )}
        {confirm === "accept" && (
          <p>確認接受第 {plan?.revision} 版全部成果。模擬結果僅驗證流程，驗收後不會發布產品。{plan?.delivery?.approval && <code> 驗收摘要 {plan.delivery.approval.slice(0, 12)}</code>}</p>
        )}
        {confirm === "verify" && (
          <p>確認已核對此成果，允許同專案直接下游節點引用全文。遠端派送仍須另行核准。</p>
        )}
        {confirm === "rework" && (
          <>
            <label>
              退回理由
              <textarea rows={3} value={reason} onChange={(e) => explain(e.target.value)} />
            </label>
            <label className="planCheck">
              <input type="checkbox" checked={replace} onChange={(e) => swap(e.target.checked)} />
              改派同部門新員工，沿用原模型
            </label>
            <p>此節點與相依工作會重做，保留其他成果和歷次費用。</p>
          </>
        )}
        {confirm === "authorize" && quote?.route && (
          <Suspense fallback="讀取路由…">
            <Evidence route={quote.route} />
          </Suspense>
        )}
        {confirm === "authorize" && quote?.approval && (
          <>
            <b>
              {quote.origin ?? "本機計費模擬"} · {quote.model}
            </b>
            <p>
              輸出上限 {quote.max_output_tokens} tokens · 預留 {money(quote.reserved)}
            </p>
            {quote.messages.map((m, i) => (
              <pre key={i}>
                {m.role}
                {"\n"}
                {m.content}
              </pre>
            ))}
          </>
        )}
        <div className="planActions">
          <button disabled={busy} onClick={clear}>
            返回
          </button>
          <button
            className="primary"
            disabled={
              busy ||
              (confirm === "authorize" && !quote?.approval) ||
              (confirm === "rework" && (!reason.trim() || bytes(reason.trim()) > 512))
            }
            onClick={decide}
          >
            {labels[confirm]}
          </button>
        </div>
      </div>
    )
  }
  return (
    <div className="planning">
      <div className="planNav">
        <strong>{project.name}</strong>
        <select aria-label="切換計畫" disabled={busy} value={current} onChange={(e) => open(e.target.value)}>
          <option value="">新計畫</option>
          {history.map((p) => (
            <option key={p.plan_id} value={p.plan_id}>
              {p.goal}
            </option>
          ))}
        </select>
        <button
          disabled={busy || !!confirm}
          title="重新整理計畫"
          onClick={() => {
            report("")
            reloadNow((n) => n + 1)
          }}
        >
          <RefreshCw />
        </button>
        <button disabled={busy || project.archived} onClick={() => open("")}>
          <Plus />
          新增計畫
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
      {!graph ? (
        current ? (
          <p>讀取計畫中…</p>
        ) : (
          <form
            className="planNew"
            onSubmit={(e) => {
              e.preventDefault()
              void work(async () =>
                preview(
                  await call<Preview>("plan.preview", {
                    project_id,
                    goal: goal.trim(),
                    ...(deliverable && { deliverable }),
                    ...(deliverable === "site" && { site_title: title.trim() }),
                    public_goal: publicGoal,
                    team_review: teamReview,
                  }),
                ),
              )
            }}
          >
            <Lightbulb />
            <h2>這個專案要達成什麼目標？</h2>
            <p>總經理會依目標選擇模板、安排團隊與前置工作。預覽不建立人員，也不呼叫模型。</p>
            <textarea
              aria-label="專案目標"
              required
              placeholder="例如，為小型電商設計訂閱費用試算器，包含年繳方案。"
              rows={5}
              value={goal}
              onChange={(e) => {
                write(e.target.value)
                declarePublic(false)
                enableTeam(false)
              }}
            />
            <div className="deliveryFields">
              <select aria-label="交付類型" value={deliverable} disabled={busy} onChange={(e) => setKind(e.target.value)}>
                <option value="">由總經理依目標判定交付類型</option>
                <option value="report">規劃與研究</option>
                <option value="orders">訂單管理 · Pages / Render / PostgreSQL</option>
                <option value="software">軟體</option>
                <option value="site">靜態網站</option>
              </select>
              {deliverable === "site" && (
                <input required disabled={busy} aria-label="驗收網頁標題" placeholder="驗收網頁標題（限 120 bytes）"
                  maxLength={120} value={title} onChange={(e) => setTitle(e.target.value)} />
              )}
            </div>
            <label className="planCheck govPublic">
              <input
                type="checkbox"
                checked={publicGoal}
                disabled={busy || !goal.trim()}
                onChange={(e) => declarePublic(e.target.checked)}
              />
              目標可公開，允許已授權的市場與研發員工自動外送首輪工作
            </label>
            <label className="planCheck govPublic">
              <input
                type="checkbox"
                checked={teamReview}
                disabled={busy || !goal.trim()}
                onChange={(e) => enableTeam(e.target.checked)}
              />
              啟用跨部門交付審查，允許主管與 QA 依規則核對並分享摘要、限制和指標
            </label>
            <div className="planActions">
              <small>{bytes(goal)} / 1024 bytes</small>
              <button
                className="primary"
                disabled={project.archived || busy || !goal.trim() || bytes(goal) > 1024}
              >
                預覽分工
                <ArrowRight />
              </button>
            </div>
          </form>
        )
      ) : (
        <>
          <div className="planTitle">
            <h2>{graph.goal}</h2>
            <b>{plan ? states[plan.state] : "分工預覽"}</b>
          </div>
          <div className="planStats">
            {plan ? (
              <>
                <progress max={graph.nodes.length} value={finished} />
                <span>
                  {finished} / {graph.nodes.length} 已核對
                </span>
                <span>返工 {plan.reworks} / 2</span>
                <span>已結算 {money(sum)}</span>
                <span>v{plan.revision}</span>
              </>
            ) : (
              <>
                <Users />
                將建立 {graph.nodes.filter((n) => !n.department_id).length} 個部門、新增{" "}
                {graph.nodes.filter((n) => !n.department_id).length +
                  graph.nodes.filter((n) => !n.session_id).length}{" "}
                名員工
              </>
            )}
          </div>
          <DeliveryBar graph={graph} delivery={plan?.delivery} />
          {!draft && plan?.deliverable === "orders" && (
            <div className="planDelivery">
              {plan.state === "review" && (
                <button
                  type="button"
                  disabled={busy || !!blocked || !plan.delivery?.head || !!plan.delivery?.blocker &&
                    !["missing", "environment", "tests"].includes(plan.delivery.blocker)}
                  onClick={() => work(async () => {
                    await call("orders.check", { ...ref, head: plan.delivery?.head, revision: plan.revision })
                    ask(undefined)
                    reloadNow((n) => n + 1)
                  })}
                >執行訂單驗收測試</button>
              )}
              {plan.checks?.find((c) => c.recipe === "orders")?.tests?.map((t) => (
                <span key={t.name}>{t.passed ? "✓" : "未通過"} {t.name}</span>
              ))}
            </div>
          )}
          {draft?.public_goal && (
            <div className="govPreview">
              <strong>
                {delegated.length
                  ? "確認啟動後，以下工作可直接付費外送"
                  : "沒有符合預授權條件的工作，遠端派送仍須逐次核准"}
              </strong>
              {delegated.map((n) => (
                <div key={n.key}>
                  {n.department} · {n.name} · 單次上限 {money(n.delegation!.limit)} · {n.delegation!.period}{" "}
                  UTC
                  <small>
                    {n
                      .delegation!.profiles.map(
                        (p) =>
                          p.model +
                          " · " +
                          (p.kind === "responses" ? "Responses" : "Chat") +
                          " · " +
                          p.origin +
                          " · " +
                          p.profile_id.slice(0, 8),
                      )
                      .join(" ／ ")}
                  </small>
                </div>
              ))}
            </div>
          )}
          {draft?.team_review && (
            <div className="govPreview">
              <strong>跨部門交付審查 · arch.delivery.v1</strong>
              <div>
                僅直接下游可引用通過的摘要、限制和指標。規則檢查格式與版本，無法確認內容真偽。衝突與最終驗收交由
                Owner，付費補件須重新核准。
              </div>
            </div>
          )}
          {plan?.briefing && (
            <Suspense fallback="彙整中…">
              <Report
                data={plan.briefing}
                locked={busy || !!confirm}
                select={(key) => {
                  clear()
                  pick(key)
                }}
              />
            </Suspense>
          )}
          <div className="planMain">
            <Diagram
              graph={graph}
              selected={selected}
              locked={busy || !!confirm}
              select={(key) => {
                clear()
                pick(key)
              }}
            />
            {node && (
              <div className="planDetail" key={node.key}>
                <h3>
                  <GitBranch />
                  {node.title}
                </h3>
                <p>{node.brief}</p>
                <dl>
                  <dt>分派</dt>
                  <dd>
                    {node.lead ?? "總經理"} → {node.name}
                  </dd>
                  {node.allocation && (
                    <>
                      <dt>派工依據</dt>
                      <dd>
                        {node.allocation.busy ? "忙碌" : "可用"} · 在手 {node.allocation.load} 件 · 同類通過{" "}
                        {node.allocation.passed} / {node.allocation.decided}
                        {node.allocation.decided < 3 && "（樣本不足）"}
                      </dd>
                    </>
                  )}
                  <dt>預設模型</dt>
                  <dd>
                    {model(node)}
                    {node.disabled && " · 已停用"}
                    {node.routing && node.routing !== "fixed" && " · 計畫採路由"}
                  </dd>
                  <dt>前置工作</dt>
                  <dd>
                    {node.needs.length
                      ? node.needs.map((key) => (
                          <button disabled={busy || !!confirm} key={key} onClick={() => pick(key)}>
                            {graph.nodes.find((n) => n.key === key)?.title}
                          </button>
                        ))
                      : "可獨立啟動"}
                  </dd>
                </dl>
                {node.feedback && <p>退回理由　{node.feedback}</p>}
                {node.dispatch_hold && (
                  <p role="status">
                    {node.dispatch_hold === "gm_suspended" ? "總經理" : "上級主管"}已凍結，暫停派送。請至監察與決策查看。
                  </p>
                )}
                {node.reason && (
                  <p role="alert">
                    {node.state === "approval" ? "待核准" : node.state === "review" ? "待複核" : "工作受阻"}　
                    {errors[node.reason] ?? node.reason}
                  </p>
                )}
                {plan && node.session_id && !project.archived && !confirm && (
                  <>
                    <button
                      disabled={busy}
                      aria-expanded={governing}
                      onClick={() => {
                        edit(false)
                        govern(!governing)
                      }}
                    >
                      {governing ? "收合部門預算" : "部門預算與授權"}
                    </button>
                    {governing && (
                      <Suspense fallback="讀取部門預算…">
                        <Governance
                          key={node.session_id}
                          project_id={project_id}
                          session_id={node.session_id}
                        />
                      </Suspense>
                    )}
                  </>
                )}
                {plan && node.session_id && !node.profile_id.startsWith("mock") && !confirm && (
                  <>
                    <button
                      disabled={busy}
                      aria-expanded={editing}
                      onClick={() => {
                        govern(false)
                        edit(!editing)
                      }}
                    >
                      {editing ? "收合模型路由" : "模型路由"}
                    </button>
                    {editing && (
                      <Suspense fallback="讀取授權…">
                        <Routing
                          key={node.session_id}
                          project_id={project_id}
                          session_id={node.session_id}
                          profiles={profiles}
                          saved={() => {
                            edit(false)
                            reloadNow((n) => n + 1)
                          }}
                        />
                      </Suspense>
                    )}
                  </>
                )}
                {plan && !terminal && !confirm && (
                  <div className="planActions">
                    {node.state === "approval" && (
                      <button
                        className="primary"
                        disabled={busy || node.disabled || !!node.dispatch_hold}
                        onClick={() =>
                          void work(async () => {
                            setQuote(await call<Quote>("plan.quote", { ...ref, node: node.key }))
                            ask("authorize")
                          })
                        }
                      >
                        檢查派送內容
                      </button>
                    )}
                    {node.state === "review" && (
                      <button className="primary" disabled={busy} onClick={() => ask("verify")}>
                        核對成果
                      </button>
                    )}
                    {["blocked", "approval", "review", "verified"].includes(node.state ?? "") && (
                      <button
                        disabled={busy || submitted || plan.developing || plan.reworks >= 2}
                        onClick={() => ask("rework")}
                      >
                        <Undo2 />
                        退回重做
                      </button>
                    )}
                  </div>
                )}
                {confirm && confirmation()}
                {plan && <Results node={node} />}
                {draft && (
                  <p>
                    確認後會建立必要的部門和員工，並將目標交給本計畫的團隊。預設不帶入私人對話、記憶或工具。
                  </p>
                )}
              </div>
            )}
          </div>
          <div className="planFoot">
            <ShieldCheck />
            <small>
              {plan?.checks?.map((c) => (
                <span key={c.recipe} title={c.report_id}>
                  {c.recipe === "orders" ? "訂單測試" : c.recipe === "project" ? "專案建置" : c.recipe + ".py"} · {c.oid.slice(0, 8)} ·{" "}
                  {terminal ? "結案紀錄" : !c.current || !c.environment_current ? "須重測" : c.passed ? "通過" : "未通過"}　
                </span>
              ))}
              {plan?.developing
                ? "工程交付尚未完成，請到開發工作區查看。"
                : blockedByBuild && !terminal
                  ? (plan?.delivery?.blocker ? obstacles[plan.delivery.blocker] : "請至開發工作區連結此計畫並重測。")
                  : blocked && !terminal
                    ? blocked
                    : paid === 0
                      ? "請先配置可用的 API 模型。"
                      : delegated.length
                        ? "已標記 " + delegated.length + " 項首輪預授權工作。條件不符時改由 Owner 核准。"
                        : paid + " 項工作須逐次核准費用或外送。"}
            </small>
            {!confirm && (
              <div className="planActions">
                {draft ? (
                  <>
                    <button disabled={busy} onClick={() => preview(undefined)}>
                      修改目標
                    </button>
                    <button disabled={busy} className="primary" onClick={create}>
                      {delegated.length ? "確認分工並授權外送" : "確認分工並啟動"}
                    </button>
                  </>
                ) : (
                  !terminal && (
                    <>
                      <button disabled={busy || plan?.developing} onClick={() => ask("cancel")}>
                        取消計畫
                      </button>
                      {plan?.state === "review" && (
                        <button
                          disabled={busy || plan.developing || blockedByBuild}
                          className="primary"
                          onClick={() => ask("accept")}
                        >
                          <Check />
                          驗收計畫
                        </button>
                      )}
                    </>
                  )
                )}
              </div>
            )}
          </div>
        </>
      )}
    </div>
  )
}
