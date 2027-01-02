import { useEffect, useState, useRef } from "react"
import {
  Activity,
  AlertTriangle,
  ArrowDown,
  ChevronRight,
  ClipboardCheck,
  Coins,
  FileClock,
  Gavel,
  Inbox,
  Pause,
  Play,
  RefreshCw,
  ShieldCheck,
  ShieldAlert,
  UserRound,
} from "lucide-react"
import { call, bytes, money, type Project, type Profile, type Control } from "./client"
import { useResume } from "./pages"
import "./oversight.css"

const scopes = [
  ["all", "全部決策", FileClock],
  ["open", "待處理", Inbox],
  ["alerts", "風險告警", AlertTriangle],
  ["gm", "總經理", UserRound],
  ["active", "執行與排隊", Activity],
  ["cost", "經費與用量", Coins],
  ["build", "開發與驗收", ClipboardCheck],
  ["controls", "介入紀錄", Gavel],
] as const
const risks: Record<string, string> = {
  delivery: "交付待複核",
  delegation: "總經理自動改派待複查",
  research: "研發驗證失敗",
  training: "部門考核失敗",
  interference: "干預監察",
  authority: "模型越權",
  emergency: "自動凍結",
  cost: "預算風險",
  pending: "用量待確認",
  access: "存取遭拒",
  build: "未通過",
  anomaly: "執行異常",
  blocked: "計畫受阻",
  appeal: "申訴",
}
const names: Record<string, string> = {
  "autonomy.opened": "自主研發方案比較",
  "experiment.created": "研發建立配置分支",
  "experiment.queued": "實驗派送",
  "experiment.decided": "實驗審核與版本決策",
  "team.reviewed": "跨部門交付審查",
  "governance.changed": "Owner 更新部門額度與派送授權",
  "governance.checked": "監察核對自主派送",
  "governance.alert": "監察攔截後續自主派送",
  department_warning: "部門額度已使用八成",
  billing_review: "自主派送費用異常",
  model_changed: "供應商回報模型已改變",
  model_unknown: "未回報模型名稱",
  delegation_review: "授權失效或待監察複核",
  delegated: "依預授權派送",
  auto_limit: "超出單次上限",
  delegate: "授予本月自主派送",
  manual: "逐次核准",
  "routing.changed": "Owner 更新模型授權",
  "run.routed": "總經理選定模型",
  "management.goal": "公司目標改版",
  "management.strategy": "專案策略與授權",
  "management.requested": "要求總經理巡檢",
  "management.reported": "總經理營運報告",
  "management.moved": "總經理自動改派",
  "management.checked": "監察部門檢查調度",
  "management.decided": "Owner 裁決營運建議",
  observe: "持續追蹤",
  rebalance: "平衡工作量",
  suspend: "暫停計畫派送",
  cleared: "符合改派授權",
  oversight_hold: "監察攔截自動改派",
  owner_required: "交由 Owner 決定",
  decline: "不採用",
  declined: "沿用先前退回決定",
  inspection_failed: "巡檢失敗",
  gm: "總經理",
  "operations.changed": "專案排程調整",
  "operations.transferred": "同部門改派",
  "learning.decided": "再培訓與經驗傳承",
  "learning.assessed": "Skill 使用複核",
  "performance.reviewed": "工作成果複核",
  "performance.referred": "改善提案轉交研發",
  "training.changed": "部門培訓決策",
  "training.assessed": "成員重現考核",
  "training.used": "使用傳承能力",
  "training.revoked": "自動撤回培訓授權",
  "research.opened": "發現重複工作",
  "research.checked": "研發隔離驗證",
  "research.changed": "能力採用決策",
  "research.revoked": "監察撤銷能力",
  "research.used": "使用本機能力",
  "org.changed": "人員與派任",
  "session.created": "建立對話",
  "project.created": "建立專案",
  "project.archived": "封存專案",
  "plan.delegated": "總經理分工",
  "plan.created": "建立計畫",
  "plan.progress": "計畫進度",
  "run.accepted": "核准任務",
  "run.model_requested": "請求模型推理",
  "run.tool_completed": "模型工具完成",
  "run.queued": "任務排入佇列",
  "run.running": "開始執行",
  "run.provider": "模型呼叫",
  "run.failed": "任務失敗",
  "run.completed": "任務完成",
  "run.tool_denied": "模型工具遭拒",
  "run.cancelled": "任務已取消",
  "run.cancelling": "請求取消",
  "run.interrupted": "執行中斷",
  "usage.overrun": "實際用量超支",
  "usage.resolved": "用量對帳",
  "budget.rejected": "預算不足",
  "limits.changed": "調整資源限制",
  "tool.denied": "工具存取遭拒",
  "tool.granted": "核發工具授權",
  "tool.revoked": "撤銷工具授權",
  "skill.denied": "Skill 存取遭拒",
  "system.paused": "全公司暫停",
  "system.resumed": "全公司恢復",
  "oversight.protected": "攔截監察人事變動",
  "oversight.automatic": "監察部門自動凍結",
  "oversight.changed": "Owner 介入",
  "official.changed": "官方技術資料審查與派發",
  "official.synced": "官方來源版本檢查",
  "build.infra_requested": "Owner 核准雲端作業",
  "build.infra_finished": "雲端作業結果",
  "build.cloud_meeting":"總經理召集部署會審",
  "build.cloud_recorded":"服務驗收與雲端支出填報",
  "build.release_opened": "建立送審快照",
  "build.release_action": "Owner 發布決策",
  "build.release_finished": "遠端發布作業結果",
  "build.launched": "Owner 核准工程交付",
  "build.cancelled": "Owner 取消工程交付",
  "build.tested": "QA 檢查工程分支",
  "build.repair": "免費模擬修復",
  "build.failed": "工程交付受阻",
  "build.integrated": "工程交付已整合",
  "workspace.deployment_confirmed":"確認部署環境",
  "build.backend_started":"核准並啟動專案後端",
  "build.backend_token":"核發後端試用身分",
  "build.backend_stopped":"停止專案後端",
  "build.orders_started":"啟動訂單服務",
  "build.orders_stopped":"停止訂單服務",
  "build.orders_ticket":"核發訂單試用身分",
  "build.web_started": "啟動本機 Web 預覽",
  "build.web_stopped": "停止本機 Web 預覽",
  "build.checked": "建置驗證",
  "run.model_observed": "模型決策",
  "plan.decided": "計畫裁決",
  "plan.review": "計畫待驗收",
  "collab.opened": "開啟協作",
  "collab.sent": "派送協作",
  "collab.collected": "收集意見",
  "collab.decided": "協作決議",
  "collab.completed": "協作完成",
  "workspace.restored": "還原專案版本",
  "workspace.saved": "儲存程式版本",
  "workspace.started": "派送修改",
  "workspace.staged": "建立修改分支",
  "workspace.integrated": "整合修改",
  "workspace.rejected": "退回修改",
  "appeal.resolved": "申訴裁決",
  "appeal.filed": "提出申訴",
  queued: "排隊中",
  running: "執行中",
  cancelling: "取消中",
  completed: "已完成",
  failed: "失敗",
  cancelled: "已取消",
  interrupted: "已中斷",
  establish: "建立部門",
  hire: "聘任",
  assign: "派任",
  transfer: "調職",
  archive: "封存",
  owner: "Owner",
  oversight: "獨立監察",
  core: "Core",
}
const actions = {
  request: ["要求改善", "說明要改善的項目。此處僅登記追蹤，不會自動聯絡員工。"],
  respond: ["登錄回覆", "由 Owner 登錄改善成果及證據，供後續複查。"],
  close: ["結案", "保留告警與複查紀錄。若有凍結或待對帳款項，仍需另行處理。"],
  hold: ["暫停排程", "保留這筆排隊任務及預留額度，直到放行或取消。"],
  release: ["放行任務", "重新加入可派送佇列，仍受預算與資源限制。"],
  stop: ["取消任務", "取消後無法恢復。已送出的模型請求可能仍會計費。"],
  freeze: ["凍結身分", "跨專案取消任務並撤銷工具、Skill、MCP 與本機能力授權。凍結總經理也會停止新分工。"],
  restore: ["解除凍結", "確認工作已停止且用量已對帳。原有授權與已取消的任務不會恢復。"],
  enable: [
    "啟用自動凍結",
    "從現在起，若同一 Agent 在十分鐘內於兩個不同任務提出未授權工具，監察部門會跨專案凍結該身分，包含總經理。",
  ],
  disable: ["停用自動凍結", "繼續記錄風險。既有凍結需手動解除。"],
  pause: [
    "暫停全公司",
    "取消所有排隊任務，要求執行中的任務停止。已送出的請求可能仍會計費，恢復後不會自動重跑。",
  ],
  resume: ["恢復全公司", "允許重新派送。個別身分的凍結仍然有效。"],
}
type Kind = keyof typeof actions
type Target = { seq: number } | { agent_id: string } | { run_id: string }
type Pending = { kind: Kind; subject: string; target?: Target }
type Entry = {
  seq: number
  at: string
  kind: string
  actor: string
  risk: string | null
  review: "request" | "respond" | "close" | null
  project: string | null
  employee: string | null
  role: string | null
  agent_id: string | null
  department: string | null
  run_id: string | null
  state: string | null
  held: boolean
  decision: string | null
  reserved: number | null
  actual: number | null
  step_cost: string | null
  evidence: string | null
} & Partial<Record<keyof typeof fields, string | null>>
const fields = {
  project_id: "專案 ID",
  session_id: "對話",
  profile_id: "模型設定",
  model: "模型",
  model_source: "選用依據",
  usage: "用量狀態",
  step: "步驟",
  capability: "能力",
  grant_id: "授權",
  plan_id: "計畫",
  node: "節點",
  study_id: "改善任務",
  case_id: "申訴案",
  node_reason: "節點原因",
  digest: "成果摘要值",
  room_id: "會議",
  oid: "版本",
  report_id: "報告",
  passed: "通過",
  operation_id: "操作",
  sha256: "SHA-256",
  policy: "規則",
  revision: "版本號",
  error: "錯誤碼",
}
type Note = {
  revision: number
  actor: string
  kind: Kind
  reason: string
  created_at: string
  effects: {
    assets?: number
    grants?: number
    workers?: number
    skills?: number
    mcp?: number
    cancelled?: number
    stopping?: number
    first_seq?: number
  }
}
type Detail = {
  delivery?: {
    plan_id: string
    revision: number
    type: string
    head: string
    deployment: string
    approval: string
    environment: string
    artifact?: string
    reports: number
  } | null
  official?: {
    key: string
    action: string
    digest: string
    version: string
    deprecated: boolean
    compatible: boolean
    approval?: string
    author?: string
    qa?: string
  } | null
  infra?: {
    target: string
    mode: string
    environment: string
    resource: string
    phase: string
    head: string
    approval: string
  } | null
  cloud?: {service:string;status:string;spent:number;period:string;provider:string;environment:string;total:number;limit:number|null} | null
  item: Entry
  action: Note | null
  history: Note[]
  tests: { name: string; passed: boolean }[] | null
  related: Pick<Entry, "seq" | "kind">[]
}
type Feed = {
  gm: string
  office: string
  revision: number
  open: number
  enabled: boolean
  items: Entry[]
  before_seq: number | null
  frozen: { agent_id: string; name: string; pending: boolean }[]
}
type Team = { employees: { agent_id: string; name: string }[]; departments: { id: string; name: string }[] }
type Props = { projects: Project[]; profiles: Profile[]; control: Control; sync: () => Promise<void> }
type Filters = {
  scope: string
  project_id?: string
  agent_id?: string
  department_id?: string
  profile_id?: string
  before_seq?: number
}
const errors: Record<string, string> = {
  oversight_stale: "處置或任務狀態已變動，請重新整理後再確認。",
  oversight_denied: "無法處置這個對象。",
  sensitive_input: "請移除機密資訊。",
  reconciliation_required: "請等待工作停止，並至「經費與資源」完成對帳。",
}
function label(s: string) {
  return names[s] ?? s
}
function title(e: Entry) {
  return e.kind === "oversight.changed" && e.decision && Object.hasOwn(actions, e.decision)
    ? actions[e.decision as Kind][0]
    : label(e.kind)
}
function subject(e: Entry) {
  return e.employee ?? (e.role === "gm" ? "總經理" : e.role === "oversight" ? "獨立監察" : label(e.actor))
}
function status(e: Entry) {
  return e.review === "close"
    ? "已結案"
    : e.review === "request"
      ? "待改善"
      : e.review === "respond"
        ? "待複查"
        : e.risk
          ? risks[e.risk]
          : e.held
            ? "已暫停"
            : e.state
              ? label(e.state)
              : ""
}

export function Oversight({ projects, profiles, control, sync }: Props) {
  const [filters, filter] = useState<Filters>({ scope: "all" })
  const [feed, setFeed] = useState<Feed>()
  const [team, setTeam] = useState<Team>()
  const [detail, show] = useState<Detail>()
  const [pending, confirm] = useState<Pending>()
  const [reason, write] = useState("")
  const [error, report] = useState("")
  const [busy, lock] = useState(false)
  const pane = useRef<HTMLDivElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const item = detail?.item
  async function perform(fn: () => Promise<void>) {
    lock(true)
    report("")
    try {
      await fn()
    } catch (err) {
      report(
        errors[err instanceof Error ? err.message : String(err)] ?? "操作未能確認，請重新整理以核對紀錄。",
      )
    } finally {
      lock(false)
    }
  }
  async function inspect(seq?: number) {
    show(seq ? await call<Detail>("oversight.get", { seq }) : undefined)
    pane.current?.scrollTo(0, 0)
  }
  async function load(query: Filters, select?: number) {
    const data = await call<Feed>("oversight.list", query)
    const org = await call<Team>("org.snapshot")
    filter(query)
    setTeam(org)
    setFeed(data)
    show(undefined)
    list.current?.scrollTo(0, 0)
    await inspect(select ?? data.items[0]?.seq)
  }
  function reload(query: Filters) {
    confirm(undefined)
    void perform(() => load(query))
  }
  useEffect(() => {
    reload({ scope: "all" })
  }, [])
  useResume(() => {
    if (!pending) void perform(() => load(filters, item?.seq))
  })
  function ask(kind: Kind, subject: string, target?: Target) {
    report("")
    write("")
    confirm({ kind, subject, target })
  }
  function submit() {
    if (!feed || !pending || busy) return
    const { kind, target } = pending
    void perform(async () => {
      if (kind === "pause" || kind === "resume") await call("system." + kind, { reason: reason.trim() })
      else
        await call("oversight.change", {
          revision: feed.revision,
          reason: reason.trim(),
          action: { kind, ...target },
        })
      confirm(undefined)
      await sync()
      await load(filters, target && "seq" in target ? target.seq : undefined)
    })
  }
  const latest = { ...filters, before_seq: undefined }
  const gmFrozen = feed?.frozen.some((f) => f.agent_id === feed.gm)
  const stopped = feed?.frozen.find((f) => f.agent_id === item?.agent_id)
  function select(key: keyof Omit<Filters, "scope" | "before_seq">, name: string, options: string[][]) {
    return (
      <select
        aria-label={name}
        value={filters[key] ?? ""}
        onChange={(e) => reload({ ...latest, [key]: e.target.value || undefined })}
      >
        <option value="">{name}</option>
        {options.map(([id, text]) => (
          <option key={id} value={id}>
            {text}
          </option>
        ))}
      </select>
    )
  }
  function link(seq: number, text: string) {
    return (
      <button key={seq} onClick={() => void perform(() => inspect(seq))}>
        #{seq} · {text}
        <ChevronRight />
      </button>
    )
  }
  function note(n: Note) {
    const fx = n.effects
    return (
      <div className="ovNote" key={n.revision}>
        <b>
          {actions[n.kind][0]} · {label(n.actor)}
        </b>
        <time>{new Date(n.created_at).toLocaleString()}</time>
        <div>{n.reason}</div>
        {fx.grants != null && (
          <small>
            撤銷工具 {fx.grants} · Skill {fx.skills} · MCP {fx.mcp} · 本機能力 {fx.assets ?? 0}
            <br />
            取消排隊 {fx.cancelled} · 請求停止 {fx.stopping} · 工具工作 {fx.workers}
          </small>
        )}
        {fx.first_seq && link(fx.first_seq, "首次越權")}
      </div>
    )
  }
  return (
    <div className="ov">
      <fieldset disabled={busy || !!pending}>
        <div className="ovTop">
          <ShieldCheck />
          <b>獨立監察部</b>
          <span>直屬 Owner</span>
          <small>
            {control.active_count} 執行中 · {control.queue_depth} 排隊 · 本期支出{" "}
            {money(control.budget.spent)}
          </small>
          <button title="重新整理" onClick={() => reload(latest)}>
            <RefreshCw />
          </button>
          <button
            className={control.paused ? "ovGood" : "ovDanger"}
            onClick={() => ask(control.paused ? "resume" : "pause", "全公司")}
          >
            {control.paused ? <Play /> : <Pause />}
            {control.paused ? "恢復全公司" : "暫停全公司"}
          </button>
        </div>
        <div className="ovFilters">
          {select(
            "project_id",
            "全部專案",
            projects.map((p) => [p.project_id, p.name]),
          )}
          {select("department_id", "全部部門", team?.departments.map((d) => [d.id, d.name]) ?? [])}
          {select(
            "agent_id",
            "全部人員",
            team && feed ? [[feed.gm, "總經理"], ...team.employees.map((a) => [a.agent_id, a.name])] : [],
          )}
          {select(
            "profile_id",
            "全部模型",
            profiles.map((m) => [m.profile_id, m.model + " · " + m.profile_id.slice(0, 8)]),
          )}
          <button onClick={() => reload({ scope: filters.scope })}>重設篩選</button>
        </div>
      </fieldset>
      {error && (
        <div className="ovError" role="alert">
          {error}
        </div>
      )}
      <div className="ovGrid">
        <fieldset className="ovRail" disabled={busy || !!pending}>
          {scopes.map(([key, text, Icon]) => (
            <button
              key={key}
              aria-pressed={filters.scope === key}
              onClick={() => reload({ ...latest, scope: key })}
            >
              <Icon />
              {text}
              {key === "open" && <b>{feed?.open ?? 0}</b>}
            </button>
          ))}
          {feed && (
            <>
              <h4>公司介入</h4>
              {!gmFrozen && (
                <button onClick={() => ask("freeze", "總經理", { agent_id: feed.gm })}>
                  <ShieldAlert />
                  凍結總經理
                </button>
              )}
              {feed.frozen.map((f) => (
                <div key={f.agent_id} className="ovFrozen">
                  <b>{f.name} · 已凍結</b>
                  {f.pending && <small>等待停止或對帳</small>}
                  <button onClick={() => ask("restore", f.name, { agent_id: f.agent_id })}>解除凍結</button>
                </div>
              ))}
              <div className="ovPolicy">
                <b>自動凍結</b>
                <span className={feed.enabled ? "ovGood" : ""}>{feed.enabled ? "已啟用" : "關閉"}</span>
                <p>同一人於 10 分鐘內，在兩個不同任務由模型提出未授權工具。</p>
                <button onClick={() => ask(feed.enabled ? "disable" : "enable", "全公司 · denied.v1")}>
                  {feed.enabled ? "停用自動凍結" : "啟用自動凍結"}
                </button>
              </div>
            </>
          )}
        </fieldset>
        <fieldset className="ovList" disabled={busy || !!pending}>
          <div className="ovHeading">
            <b>{scopes.find((s) => s[0] === filters.scope)?.[1]}</b>
            <small>最新在前 · 全公司待處理 {feed?.open ?? 0}</small>
          </div>
          <div ref={list} className="ovRows">
            {feed?.items.map((e) => (
              <button
                className="ovRow"
                key={e.seq}
                aria-pressed={e.seq === item?.seq}
                onClick={() => void perform(() => inspect(e.seq))}
              >
                <span className={e.risk && e.review !== "close" ? "ovFlag" : "ovMark"}>
                  {e.risk && e.review !== "close" ? <AlertTriangle /> : <FileClock />}
                </span>
                <span>
                  <b>{title(e)}</b>
                  <small>
                    {subject(e)} · {e.project ?? "公司"}
                  </small>
                </span>
                <span>
                  <em className={e.review === "close" ? "ovGood" : e.risk ? "ovRisk" : ""}>{status(e)}</em>
                  <time>
                    #{e.seq} ·{" "}
                    {new Date(e.at).toLocaleTimeString("zh-TW", {
                      hour12: false,
                      hour: "2-digit",
                      minute: "2-digit",
                    })}
                  </time>
                </span>
              </button>
            ))}
            {feed && !feed.items.length && <p>目前沒有符合條件的紀錄。</p>}
          </div>
          <div className="ovPages">
            <button disabled={!filters.before_seq} onClick={() => reload(latest)}>
              回到最新
            </button>
            <button
              disabled={!feed?.before_seq}
              onClick={() => reload({ ...filters, before_seq: feed!.before_seq! })}
            >
              較早紀錄
              <ArrowDown />
            </button>
          </div>
        </fieldset>
        <div className="ovPane" ref={pane}>
          {pending ? (
            <form
              onSubmit={(e) => {
                e.preventDefault()
                submit()
              }}
            >
              <small>Owner 裁決 · {pending.subject}</small>
              <h3>{actions[pending.kind][0]}</h3>
              <p>{actions[pending.kind][1]}</p>
              <label>
                理由或證據 · 請勿輸入機密
                <textarea
                  required
                  rows={5}
                  autoFocus
                  value={reason}
                  onChange={(e) => write(e.target.value)}
                />
              </label>
              <small>{bytes(reason)} / 512 bytes</small>
              <div className="ovButtons">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    confirm(undefined)
                    report("")
                  }}
                >
                  返回
                </button>
                <button className="primary" disabled={busy || !reason.trim() || bytes(reason) > 512}>
                  確認{actions[pending.kind][0]}
                </button>
              </div>
            </form>
          ) : item && detail ? (
            <fieldset key={item.seq} disabled={busy}>
              <small>
                事件 #{item.seq} · {new Date(item.at).toLocaleString()}
              </small>
              <h3>{title(item)}</h3>
              <div className="ovBy">
                {subject(item)} · {item.project ?? "公司"}{" "}
                {item.risk && <b className="ovRisk">{risks[item.risk]}</b>}
              </div>
              <div className="ovButtons">
                {item.review !== "close" && (
                  <>
                    {item.review === "request" ? (
                      <button
                        className="primary"
                        onClick={() => ask("respond", "#" + item.seq, { seq: item.seq })}
                      >
                        登錄回覆
                      </button>
                    ) : (
                      <>
                        <button
                          className="primary"
                          onClick={() => ask("request", "#" + item.seq, { seq: item.seq })}
                        >
                          要求改善
                        </button>
                        {(item.review || item.risk) && (
                          <button onClick={() => ask("close", "#" + item.seq, { seq: item.seq })}>
                            結案
                          </button>
                        )}
                      </>
                    )}
                  </>
                )}
                {item.agent_id && item.role === "employee" && !stopped && (
                  <button onClick={() => ask("freeze", subject(item), { agent_id: item.agent_id! })}>
                    凍結員工
                  </button>
                )}
                {item.run_id && item.state === "queued" && (
                  <button
                    onClick={() =>
                      ask(item.held ? "release" : "hold", item.run_id!, { run_id: item.run_id! })
                    }
                  >
                    {item.held ? "放行任務" : "暫停排程"}
                  </button>
                )}
                {item.run_id && ["queued", "running"].includes(item.state ?? "") && (
                  <button
                    className="ovDanger"
                    onClick={() => ask("stop", item.run_id!, { run_id: item.run_id! })}
                  >
                    取消任務
                  </button>
                )}
              </div>
              {item.case_id && <p>請至此專案的「協作與會議」查看監察申訴。此處結案只會關閉告警。</p>}
              {detail.action && note(detail.action)}
              {item.evidence && link(Number(item.evidence), "原始事件")}
              {!!detail.history.length && (
                <>
                  <h4>改善與複查</h4>
                  {detail.history.map(note)}
                </>
              )}
              {detail.delivery && (
                <p>
                  產品驗收 · {detail.delivery.plan_id.slice(0, 8)} v{detail.delivery.revision}
                  <br />
                  Git {detail.delivery.head.slice(0, 10)} · {detail.delivery.environment} · 部署 {detail.delivery.deployment.slice(0, 10)}
                  <br />
                  {detail.delivery.artifact ? "網站摘要 " + detail.delivery.artifact.slice(0, 12) : detail.delivery.reports + " 份測試報告"}
                  {" · 核准摘要 " + detail.delivery.approval.slice(0, 12)}
                </p>
              )}
              {detail.official && (
                <p>
                  {detail.official.key} · {detail.official.action} · {detail.official.version || "文件版本"}
                  <br />
                  SHA-256 {detail.official.digest.slice(0, 16)}
                  {detail.official.deprecated && " · 棄用訊號"}
                  {!detail.official.compatible && " · 格式不相容"}
                  {detail.official.approval && " · 核准摘要 " + detail.official.approval.slice(0, 12)}
                  {detail.official.author && " · 研發 " + detail.official.author + " · QA " + detail.official.qa}
                </p>
              )}
              {detail.infra && (
                <p>
                  {detail.infra.mode === "live" ? "連線" : "演練"} · {detail.infra.environment} · {detail.infra.target}
                  <br />
                  {detail.infra.resource} · {detail.infra.phase}
                  <br />
                  Git {detail.infra.head.slice(0, 8)} · 核准摘要 {detail.infra.approval.slice(0, 12)}
                </p>
              )}
              {detail.cloud && <p>
                {detail.cloud.period} · {detail.cloud.environment} · {detail.cloud.provider} · {detail.cloud.status}<br/>
                本月服務支出 ${(detail.cloud.spent/100).toFixed(2)}，環境合計 ${(detail.cloud.total/100).toFixed(2)}
                {detail.cloud.limit!==null&&" ／ 上限 $"+(detail.cloud.limit/100).toFixed(2)}
              </p>}
              <h4>決策證據</h4>
              <dl>
                {Object.entries({
                  事件: item.kind,
                  記錄者: label(item.actor),
                  部門: item.department,
                  身分: item.agent_id,
                  決策: item.decision && label(item.decision),
                  任務: item.run_id,
                  目前狀態: item.held ? "已暫停" : item.state && label(item.state),
                  預留: item.reserved != null ? money(item.reserved) : null,
                  實際: item.actual != null ? money(item.actual) : null,
                  步驟費用: item.step_cost && money(Number(item.step_cost)),
                  ...Object.fromEntries(
                    Object.entries(fields).map(([key, name]) => [name, item[key as keyof typeof fields]]),
                  ),
                }).map(
                  ([name, value]) =>
                    value != null && (
                      <div key={name}>
                        <dt>{name}</dt>
                        <dd>{value}</dd>
                      </div>
                    ),
                )}
              </dl>
              {detail.tests?.map((t) => (
                <div key={t.name} className={t.passed ? "ovGood" : "ovDanger"}>
                  {t.passed ? "通過" : "失敗"} · {t.name}
                </div>
              ))}
              {!!detail.related.length && (
                <>
                  <h4>相關事件</h4>
                  {detail.related.map((r) => link(r.seq, label(r.kind)))}
                </>
              )}
            </fieldset>
          ) : (
            <p>{busy ? "正在讀取紀錄…" : "選擇事件以查看決策證據。"}</p>
          )}
        </div>
      </div>
    </div>
  )
}
