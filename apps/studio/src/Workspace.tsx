import { MemoryCenter } from "./MemoryCenter"
import { ToolCenter } from "./ToolCenter"
import { useEffect, useRef, useState, type ReactNode } from "react"
import { createPortal } from "react-dom"
import { Visible } from "./pages"
import {
  Activity,
  ArrowUp,
  Box,
  Check,
  ChevronDown,
  CircleCheck,
  CircleDot,
  Clock3,
  Copy,
  Cpu,
  Folder,
  Gauge,
  LayoutGrid,
  ListChecks,
  Maximize2,
  MessageSquare,
  Network,
  PanelRightClose,
  Route,
  Play,
  Radio,
  Square,
  Users,
  X,
} from "lucide-react"
import { type RunEvent, type Scope, canSubmit } from "@arch/protocol"
import {
  active,
  bytes,
  call,
  demo,
  hydrate,
  money,
  reason,
  read,
  watch,
  type Control,
  type ContextPlan,
  runContext,
  type AgentPlan,
  type Page,
  type Profile,
  type Run,
  type Summary,
} from "./client"

export function Logo() {
  return (
    <svg viewBox="0 0 36 32" className="logo" aria-hidden="true">
      <path fill="currentColor" d="M1 29 13 4Q14 2 16 2h5L8 29zm11 0L23 6l12 23h-8l-4-8h-4l-4 8z" />
    </svg>
  )
}
export function Modal({ children, title, close }: { children: ReactNode; title: string; close: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  return (
    <dialog
      ref={dialog}
      onCancel={close}
      onClick={(e) => {
        if (e.target === dialog.current) close()
      }}
    >
      <div className="dialogBody">
        <header>
          <strong>{title}</strong>
          <button className="icon" aria-label="關閉" onClick={close}>
            <X />
          </button>
        </header>
        {children}
      </div>
    </dialog>
  )
}
const labels = {
  queued: "排隊中",
  running: "執行中",
  cancelling: "停止中",
  cancelled: "已取消",
  completed: "已完成",
  failed: "失敗",
  interrupted: "已中斷",
}
const errors: Record<string, string> = {
  memory_denied: "記憶已撤銷或被取代，請移除引用並重新選擇。",
  tool_denied: "工具未獲授權，或授權已失效。",
  invalid_tool_call: "模型的工具要求不符合契約，已停止執行。",
  loop_detected: "偵測到重複的工具要求，已停止執行。",
  token_limit: "已達用量限制，或剩餘 Token 不足以執行下一步。",
  step_limit: "已達模型呼叫次數上限。",
  deadline_exceeded: "任務已逾時，請檢查各步用量。",
  usage_unknown: "供應商未提供有效用量，請核對費用。",
  approval_required: "執行條件已變動，請重新確認。",
  budget_exceeded: "預算不足以繼續執行。",
  context_limit: "必要內容超出視窗，請縮短輸入或降低輸出上限。",
  context_denied: "上下文來源未獲授權。",
  sensitive_input: "可能含憑證，已停止外送。",
  skill_denied: "Skill 的授權已失效。",
  mcp_denied: "MCP 的授權已失效。",
  auth_failed: "供應商拒絕驗證，請檢查憑證與權限。",
  rate_limited: "已達供應商速率限制，請稍後再試。",
  credential_missing: "尚未綁定金鑰，請至模型設定查看指令。",
  vault_unavailable: "系統憑證庫無法使用，請確認已解鎖。",
  timeout: "端點回覆逾時，請核對費用。",
  invalid_stream: "串流不完整或格式不符，請核對費用。",
  output_limit: "已達輸出上限。",
  redirect_denied: "端點要求重新導向，已停止。",
  provider_rejected: "供應商拒絕請求，請檢查模型和端點設定。",
  provider_unavailable: "供應商暫時無法服務。",
  connection_failed: "無法建立安全連線，請檢查端點與憑證。",
}
const names: Record<string, string> = {
  "run.queued": "任務排隊",
  "run.model_requested": "登記模型請求",
  "run.model_observed": "收到模型回覆",
  "run.tool_completed": "費用試算完成",
  "run.tool_denied": "拒絕工具要求",
  "run.provider": "供應商回覆紀錄",
  "run.running": "開始執行",
  "run.delta": "串流輸出",
  "run.completed": "執行完成",
  "run.interrupted": "執行中斷",
  "usage.resolved": "已對帳",
  "run.cancelling": "停止中",
  "run.cancelled": "已取消",
  "run.failed": "執行失敗",
}
const time = (at: string, sec = false) =>
  new Date(at).toLocaleTimeString("en-GB", {
    hour: "2-digit",
    minute: "2-digit",
    second: sec ? "2-digit" : undefined,
  })
const number = (n: number | null) => (n == null ? "—" : n.toLocaleString("en-US"))

function MapDiagram() {
  const [large, setLarge] = useState(false)
  const diagram = (
    <div className="map">
      <div className="parent">
        <LayoutGrid />
        工作台首頁
      </div>
      <svg viewBox="0 0 600 50" preserveAspectRatio="none" className="lines" aria-hidden="true">
        <path d="M300 0V50 M100 50V34Q100 24 110 24H490Q500 24 500 34V50" />
      </svg>
      <div className="nodes">
        <div>
          <ListChecks />
          我的待辦<small>今日任務與優先順序</small>
        </div>
        <div>
          <Gauge />
          專案進度<small>里程碑與交付狀態</small>
        </div>
        <div>
          <Users />
          團隊動態<small>最新更新與協作</small>
        </div>
      </div>
    </div>
  )
  return (
    <>
      <div className="diagram">
        <header>
          <Network />
          首頁資訊架構
          <button className="icon" title="放大架構圖" onClick={() => setLarge(true)}>
            <Maximize2 />
          </button>
        </header>
        {diagram}
      </div>
      {large && (
        <Modal title="首頁資訊架構" close={() => setLarge(false)}>
          {diagram}
        </Modal>
      )}
    </>
  )
}

function Timeline({ events, full }: { events: RunEvent[]; full: boolean }) {
  const [limit, setLimit] = useState(20)
  const items = full
    ? events
    : events.filter((e, i) => e.event !== "run.delta" || events[i - 1]?.event !== "run.delta")
  return (
    <div className="timeline">
      {items.slice(0, limit).map((e) => (
        <div key={e.seq}>
          <i>
            {e.event === "run.completed" ? (
              <CircleCheck />
            ) : e.event === "run.delta" ? (
              <Radio />
            ) : e.event === "run.queued" ? (
              <Clock3 />
            ) : (
              <Play />
            )}
          </i>
          <span>
            {names[e.event] ?? e.event}
            {full && (
              <small>
                #{e.seq} · {e.event}
                {e.data.offset != null && (
                  <>
                    <br />
                    {e.data.offset} – {e.data.end_offset} B
                  </>
                )}
              </small>
            )}
          </span>
          <time>{time(e.at, true)}</time>
        </div>
      ))}
      {items.length > limit && (
        <button className="link" onClick={() => setLimit((n) => n + 20)}>
          顯示更多事件
        </button>
      )}
    </div>
  )
}
function WindowBudget({ plan }: { plan: ContextPlan }) {
  const reserve = plan.framing_tokens + plan.margin_tokens
  return (
    <div className="contextBudget">
      <strong>{plan.counter === "utf8_estimate" ? "視窗估算（依 UTF-8）" : "模擬視窗"}</strong>
      <span>
        尚餘 {number(plan.remaining_tokens)} / {number(plan.window_tokens)}
      </span>
      <div aria-hidden="true">
        {[plan.input_units, plan.output_tokens, reserve].map((n, i) => (
          <i key={i} style={{ width: (100 * n) / plan.window_tokens + "%" }} />
        ))}
      </div>
      <small>
        輸入 {number(plan.input_units)} · 輸出預留 {number(plan.output_tokens)}
        {reserve > 0 && " · 格式與餘量 " + number(reserve)}
      </small>
      <small>
        採用 {plan.kept} 輪（含折疊 {plan.folded}）· 略過 {plan.omitted} 輪
        {plan.more_history && " · 有更早紀錄"}
      </small>
      {plan.release_id && <small>已套用研發指引 #{plan.release_id}，本次僅引用同版本歷史。</small>}
      {plan.before_units > plan.input_units && (
        <small>
          可用候選與必要輸入 {number(plan.before_units)} → {number(plan.input_units)}{" "}
          {plan.counter === "utf8_estimate" ? "bytes" : "模擬 tokens"}
        </small>
      )}
      {plan.local_only && <small>此輪限本機，後續對話不會自動帶入。</small>}
    </div>
  )
}

const selectionReasons: Record<string, string> = {
  kept: "完整保留",
  folded: "折疊重複行",
  duplicate: "重複問答",
  capacity: "視窗不足",
  local_only: "僅限本機",
  sensitive: "可能含憑證",
  read_limit: "已達讀取上限",
}

function HistorySources({ project, run, speaker }: { project: string; run: Run; speaker: string }) {
  const [source, setSource] = useState<{ id: string; text: string }>()
  const history = run.context?.history
  if (!history?.length) return null
  async function open(id: string) {
    if (source?.id === id) {
      setSource(undefined)
      return
    }
    setSource({ id, text: "讀取中…" })
    async function load(field: "prompt" | "output") {
      let result = "",
        offset = 0
      while (true) {
        const part = await call<{ text: string; next_offset: number; eof: boolean }>("run.source", {
          project_id: project,
          run_id: run.run_id,
          source_run_id: id,
          field,
          offset,
        })
        if (
          part.next_offset !== offset + bytes(part.text) ||
          part.next_offset > 262144 ||
          (!part.eof && !part.text)
        )
          throw Error()
        result += part.text
        offset = part.next_offset
        if (part.eof) return result
      }
    }
    let text
    try {
      text = "Owner\n" + (await load("prompt")) + "\n\n" + speaker + "\n" + (await load("output"))
    } catch {
      text = "原文已變更或無法讀取。"
    }
    setSource((prev) => (prev?.id === id ? { id, text } : prev))
  }
  return (
    <details className="historySources">
      <summary>歷史取捨與原文 · {history.length} 輪</summary>
      {history.map(({ run_id: id, reason, sha256 }) => (
        <div key={id}>
          <div>
            <span>
              {selectionReasons[reason] ?? reason} · {id.slice(0, 8)}
            </span>
            {sha256 && (
              <button aria-expanded={source?.id === id} onClick={() => void open(id)}>
                {source?.id === id ? "收合" : "查原文"}
              </button>
            )}
          </div>
          {source?.id === id && <p>{source.text}</p>}
        </div>
      ))}
    </details>
  )
}

function Snapshot({ project, run, speaker }: { project: string; run: Run; speaker: string }) {
  const [data, setData] = useState<{ role: string; content: string }[]>()
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let alive = true
    if (run.input_bytes)
      void read(project, run.run_id, "input_snapshot")
        .then((text) => {
          const messages = JSON.parse(text)
          if (
            !Array.isArray(messages) ||
            messages.some((m) => typeof m?.content !== "string" || typeof m.role !== "string")
          )
            throw Error()
          if (alive) setData(messages)
        })
        .catch(() => {
          if (alive) setFailed(true)
        })
    return () => {
      alive = false
    }
  }, [project, run.run_id, run.input_bytes])
  return (
    <section className="snap">
      <h4>
        輸入快照 <small>{number(run.input_bytes)} B</small>
      </h4>
      {run.context && <WindowBudget plan={run.context} />}
      <HistorySources speaker={speaker} key={run.run_id} project={project} run={run} />
      {failed
        ? "快照無法讀取，請檢查來源授權。"
        : !run.input_bytes
          ? "尚無快照"
          : !data
            ? "讀取中…"
            : data.map((m, i) => (
                <article key={i}>
                  <strong>
                    {m.role === "system"
                      ? "系統指令"
                      : i <= (run.context?.attachments.length ?? 0)
                        ? run.context?.attachments[i - 1]?.kind === "memory"
                          ? "本機記憶"
                          : "本機能力說明"
                        : m.role === "user"
                          ? "Owner"
                          : speaker}
                  </strong>
                  <code>{m.role}</code>
                  <p>{m.content}</p>
                </article>
              ))}
    </section>
  )
}

function AgentSteps({ run }: { run: Run }) {
  if (!run.agent_steps?.length) return null
  const labels = { tool: "費用試算", answer: "最終回覆", stopped: "停止執行" }
  return (
    <section className="agentSteps">
      <h4>
        模型呼叫 <small>{run.agent_steps.length} 步</small>
      </h4>
      {run.agent_steps.map(
        ({ step, operation_id, decision, input_tokens, output_tokens, cost_usd_micro }) => {
          const args = decision?.args
          return (
            <details key={operation_id}>
              <summary>
                第 {step} 步 · {decision ? labels[decision.kind] : active(run) ? "等待回覆" : "缺少用量回報"}
              </summary>
              <dl>
                <dt>回報模型</dt>
                <dd>{decision?.reported_model ?? "—"}</dd>
                <dt>輸入 / 輸出 Token</dt>
                <dd>
                  {number(input_tokens)} / {number(output_tokens)}
                </dd>
                <dt>本步模型費用</dt>
                <dd>{cost_usd_micro === null ? "未知" : money(cost_usd_micro)}</dd>
              </dl>
              {args && decision.quoted_usd_micro != null && (
                <div className="quoteResult">
                  <strong>試算結果 {money(decision.quoted_usd_micro)}</strong>
                  <div>
                    輸入 {number(args.input_tokens)} · 輸出 {number(args.output_tokens)} Token
                  </div>
                  <div>每百萬 Token 單價</div>
                  <div>
                    輸入 {money(args.input_micro_per_million)} · 輸出 {money(args.output_micro_per_million)}
                  </div>
                </div>
              )}
              {decision?.error && <p className="error">{errors[decision.error] ?? decision.error}</p>}
              <small>
                操作 ID <code>{operation_id}</code>
              </small>
            </details>
          )
        },
      )}
    </section>
  )
}

function Inspector({
  speaker,
  snapshotRevision,
  run,
  project,
  events,
  close,
}: {
  speaker: string
  snapshotRevision: number
  run?: Run
  project: string
  events: RunEvent[]
  close: () => void
}) {
  const [tab, setTab] = useState(0)
  const [copied, copy] = useState(false)
  const external = run && !["mock", "mock-metered"].includes(run.profile_id)
  const input = run?.usage.input_tokens ?? 0,
    output = run?.usage.output_tokens ?? 0
  const total = input + output
  const lastRunEvent = events.at(events.at(-1)?.event === "usage.resolved" ? -2 : -1)
  const duration =
    lastRunEvent && events.length > 1 ? (Date.parse(lastRunEvent.at) - Date.parse(events[0].at)) / 1000 : null
  return (
    <aside className="inspector">
      <header className="bar">
        <Activity />
        <strong>執行檢視</strong>
        <button title="收合執行檢視" className="icon" onClick={close}>
          <PanelRightClose />
        </button>
      </header>
      <div className="tabs">
        {["概覽", "輸入快照", "事件"].map((t, i) => (
          <button key={t} aria-pressed={tab === i} onClick={() => setTab(i)}>
            {t}
          </button>
        ))}
      </div>
      <div className="inspectScroll" key={run?.run_id + ":" + tab}>
        {!run ? (
          <p>送出訊息後可在這裡查看執行紀錄。</p>
        ) : tab === 1 ? (
          <Snapshot speaker={speaker} key={run.run_id + ":" + snapshotRevision} project={project} run={run} />
        ) : tab === 2 ? (
          <section>
            <h4>
              全部事件 <small>{events.length}</small>
            </h4>
            <Timeline events={events} full />
          </section>
        ) : (
          <>
            <section>
              <h4>
                任務狀態{" "}
                <span className={"status " + run.state}>
                  <CircleDot />
                  {labels[run.state]}
                </span>
              </h4>
              <dl>
                <dt>執行 ID</dt>
                <dd>
                  <button
                    className="copy"
                    title="複製執行 ID"
                    onClick={async () => {
                      await navigator.clipboard.writeText(run.run_id)
                      copy(true)
                      setTimeout(() => copy(false), 1500)
                    }}
                  >
                    {run.run_id.slice(0, 8)}
                    {copied ? <Check /> : <Copy />}
                  </button>
                </dd>
                <dt>負責人</dt>
                <dd>{speaker}</dd>
                <dt>模型</dt>
                <dd>
                  <Cpu />
                  {external ? run.model : "歷史模擬紀錄"}
                </dd>
                {external && (
                  <>
                    <dt>回報模型</dt>
                    <dd>{run.provider?.reported_model ?? "未提供"}</dd>
                    <dt>費率版本</dt>
                    <dd>{run.provider?.price_version ?? "—"}</dd>
                  </>
                )}
                <dt>執行時間</dt>
                <dd>{duration === null ? "—" : duration.toFixed(2) + " s"}</dd>
              </dl>
            </section>
            <AgentSteps run={run} />
            <section>
              <h4>
                Token 用量 <small>{external ? "供應商" : "模擬"}</small>
              </h4>
              <div className="usage">
                <div
                  className={total ? "ring" : "ring unused"}
                  style={{ "--percent": (total ? (100 * input) / total : 0) + "%" } as React.CSSProperties}
                >
                  <div>
                    <b>{total ? number(total) : "—"}</b>
                    <small>總計</small>
                  </div>
                </div>
                <div className="legend">
                  <div>
                    <i />
                    輸入<b>{number(run.usage.input_tokens)}</b>
                  </div>
                  <div>
                    <i />
                    輸出<b>{number(run.usage.output_tokens)}</b>
                  </div>
                </div>
              </div>
              <div className="cost">
                {
                  (
                    { settled: "已結算", pending: "待對帳", held: "已預留", released: "已釋放" } as Record<
                      string,
                      string
                    >
                  )[run.usage.status]
                }
                <b>{money(run.usage.actual ?? run.usage.reserved)}</b>
              </div>
            </section>
            <section>
              <h4>
                執行歷程
                <button className="link" onClick={() => setTab(2)}>
                  全部事件 →
                </button>
              </h4>
              <Timeline events={events} full={false} />
            </section>
          </>
        )}
      </div>
    </aside>
  )
}

type Props = {
  employee?: import("./client").Session["employee"]
  scope: Scope
  project: string
  sessionTitle: string
  preferred: string
  setup: () => void
  page?: "tools" | "memory"
  host: HTMLElement | null
  agentOpen: boolean
  openAgent: () => void
  closeCenter: () => void
  archived: boolean
  showInspector: boolean
  close: () => void
  open: () => void
  control: Control
  profiles: Profile[]
  settings: () => void
  draft: string
  setDraft: (s: string) => void
  submit: (
    prompt: string,
    limit: number,
    profile: string,
    approval?: string,
    omitHistory?: boolean,
    agent?: AgentPlan,
    memory?: string[],
  ) => Promise<boolean>
  offline: boolean
  failure: (e: unknown) => void
  revision: number
}

export function Workspace(props: Props) {
  const speaker = props.employee?.name ?? "總經理"
  const { scope, project, draft, setDraft, control, offline, revision } = props
  const [runs, setRuns] = useState<Run[]>([])
  const [chosen, setChosen] = useState("")
  const [older, setOlder] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const [sending, setSending] = useState(false)
  const [limit, setLimit] = useState(
    Math.min(
      2048,
      props.profiles.find((p) => p.profile_id === props.employee?.profile_id)?.limits.max_output_tokens ??
        2048,
    ),
  )
  const [events, setEvents] = useState<Record<string, RunEvent[]>>({})
  const [copied, copy] = useState("")
  const [restart, setRestart] = useState(0)
  const refresh = revision + ":" + restart
  const latest = runs.at(-1)
  const busy = active(latest)
  const selected = runs.find((x) => x.run_id === chosen) ?? latest
  const pane = useRef<HTMLDivElement>(null)
  const stick = useRef(true)
  const previousHeight = useRef(0)
  // Pages opened from this session stay mounted until the session changes.
  const seen = useRef(new Set<string>())
  if (props.page) seen.current.add(props.page)
  const textarea = useRef<HTMLTextAreaElement>(null)
  const [composing, compose] = useState(false)
  const current = useRef(0)
  async function load(cursor?: string) {
    const key = ++current.current
    setLoading(true)
    try {
      const result = await call<Page<Summary>>("run.list", { ...scope, cursor, limit: 6 })
      const page: Run[] = []
      for (const row of result.items) {
        if (current.current !== key) return
        page.unshift(await hydrate(scope.project_id, row))
      }
      if (current.current !== key) return
      if (cursor) previousHeight.current = pane.current?.scrollHeight ?? 0
      setRuns((prev) => (cursor ? [...page, ...prev] : page))
      setOlder(result.next_cursor)
    } catch (e) {
      if (current.current === key) props.failure(e)
    } finally {
      if (current.current === key) setLoading(false)
    }
  }
  useEffect(() => {
    if (!offline) void load()
    return () => {
      current.current++
    }
  }, [refresh, offline])
  useEffect(() => {
    const el = pane.current
    if (!el) return
    if (previousHeight.current) {
      el.scrollTop += el.scrollHeight - previousHeight.current
      previousHeight.current = 0
    } else if (stick.current) el.scrollTop = el.scrollHeight
  }, [runs])
  useEffect(() => {
    if (offline || !selected) return
    const targets = latest && busy && latest !== selected ? [selected, latest] : [selected]
    const cleanups = targets.map((run) => {
      let live = true,
        dirty = false,
        reading = false,
        prior = run.output
      const id = run.run_id
      const update = async () => {
        if (reading) return
        reading = true
        try {
          while (live && dirty) {
            dirty = false
            const next = await hydrate(scope.project_id, run, prior)
            if (!live) return
            prior = next.output
            setRuns((old) => old.map((r) => (r.run_id === id ? next : r)))
          }
        } catch (e) {
          if (live) props.failure(e)
        } finally {
          reading = false
        }
      }
      const cursor = events[id]?.at(-1)?.seq ?? 0
      if (cursor > run.last_seq) {
        dirty = true
        void update()
      }
      const stop = watch(
        scope.project_id,
        id,
        cursor,
        (e) => {
          if (!live) return
          setEvents((prev) => {
            const list = prev[id] ?? []
            return (list.at(-1)?.seq ?? 0) >= e.seq ? prev : { ...prev, [id]: [...list, e] }
          })
          if (e.seq > run.last_seq) {
            dirty = true
            void update()
          }
        },
        (e) => {
          if (live) {
            if (e instanceof Error && e.message === "cursor_expired" && cursor) {
              setEvents((prev) => ({ ...prev, [id]: [] }))
              setRestart((n) => n + 1)
            } else props.failure(e)
          }
        },
      )
      return () => {
        live = false
        stop()
      }
    })
    return () => cleanups.forEach((fn) => fn())
  }, [selected?.run_id, latest?.run_id, refresh, offline])
  const [memory, setMemory] = useState<string[]>([])
  const [profile, setProfile] = useState(props.employee?.profile_id ?? props.preferred)
  const remote = props.profiles.find((p) => p.profile_id === profile && !p.disabled)
  const usable = props.profiles.filter((p) => !p.disabled)
  const only = usable.length === 1 ? usable[0].profile_id : ""
  useEffect(() => {
    // With one model there is nothing to choose. Every send still asks for consent.
    if (!profile && only) setProfile(only)
  }, [profile, only])
  const ceiling = remote?.limits.max_output_tokens
  useEffect(() => {
    // A model can also be chosen without the menu, so keep the output limit within its range.
    if (ceiling) setLimit((n) => Math.min(n, ceiling))
  }, [ceiling])
  const external = true
  const [review, setReview] = useState("")
  const [agent, setAgent] = useState<AgentPlan>()
  const [omitHistory, setOmitHistory] = useState(false)
  type Quote = {
    preview?: { role: string; content: string }[]
    context?: ContextPlan
    reserved_usd_micro: number
    approval?: string
    messages?: number
    input_bytes?: number
  }
  const [quote, setQuote] = useState<{ key: string; result?: Quote; error?: string }>()
  const max = remote?.limits.max_output_tokens ?? 8192
  const options = Array.from(new Set([...[512, 1024, 2048, 4096, 8192].filter((n) => n <= max), max]))
  useEffect(() => {
    if (profile && !remote && !props.employee) {
      setAgent(undefined)
      setProfile("")
      setLimit(2048)
    }
  }, [external, remote])

  const estimating =
    !!remote &&
    !busy &&
    !loading &&
    !offline &&
    !props.archived &&
    !!draft.trim() &&
    bytes(draft) <= 65536
  const quoteKey = estimating
    ? JSON.stringify({
        ...scope,
        profile_id: profile,
        prompt: draft,
        max_output_tokens: limit,
        ...runContext(external && omitHistory, external ? agent : undefined, external ? undefined : memory),
      })
    : ""
  useEffect(() => {
    setReview("")
    setQuote(undefined)
    if (!quoteKey) return
    let live = true
    const timer = setTimeout(() => {
      call<Quote>("run.estimate", JSON.parse(quoteKey))
        .then((q) => {
          if (live) setQuote({ key: quoteKey, result: q })
        })
        .catch((e) => {
          if (live)
            setQuote({
              key: quoteKey,
              error:
                e instanceof Error && e.message === "context_limit"
                  ? "超出上下文限制"
                  : e instanceof Error && e.message === "sensitive_input"
                    ? "可能含憑證，請移除後再試"
                    : e instanceof Error && errors[e.message]
                      ? errors[e.message]
                      : "估價失敗，請重新連線",
            })
        })
    }, 300)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [quoteKey, revision, control.period])
  const estimate = quote?.key === quoteKey ? quote.result : undefined
  const amount = estimate?.reserved_usd_micro
  const blocked = control.overrun || control.ledger_mismatch
  const disabled =
    offline ||
    sending ||
    props.archived ||
    (!remote || !estimate?.approval) ||
    (estimating && (amount === undefined || amount > control.budget.available || blocked))
  const send = async (confirmed = false) => {
    if (disabled || busy || loading || composing || !draft.trim() || bytes(draft) > 65536) return
    if (control.paused) {
      props.settings()
      return
    }
    if (remote && (!confirmed || review !== estimate?.approval)) {
      setReview(estimate?.approval ?? "")
      return
    }
    setReview("")
    setSending(true)
    try {
      if (
        await props.submit(
          draft,
          limit,
          profile,
          estimate?.approval,
          external && omitHistory,
          external ? agent : undefined,
          !external && memory.length ? memory : undefined,
        )
      ) {
        setAgent(undefined)
        setMemory([])
        stick.current = true
        setChosen("")
        setRestart((n) => n + 1)
        requestAnimationFrame(() => textarea.current?.focus())
      }
    } finally {
      setSending(false)
    }
  }
  const toolCenter = (startAgent: boolean) => (
    <ToolCenter
      speaker={speaker}
      scope={scope}
      project={project}
      session={props.sessionTitle}
      archived={props.archived}
      paused={control.paused}
      profile={remote}
      limit={limit}
      startAgent={startAgent}
      agent={agent}
      apply={(plan) => {
        setAgent(plan)
        props.closeCenter()
      }}
    />
  )
  return (
    <>
      {props.host &&
        createPortal(
          <>
            {seen.current.has("memory") && (
              <div className="panel panel-memory" hidden={props.page !== "memory"}>
                <Visible value={props.page === "memory"}>
                  {offline || props.archived ? (
                    <p>目前無法讀取記憶，請確認連線與專案狀態。</p>
                  ) : (
                    <MemoryCenter
                      employee={!!props.employee}
                      scope={scope}
                      project={project}
                      session={props.sessionTitle}
                      attached={memory}
                      change={setMemory}
                      local={false}
                    />
                  )}
                </Visible>
              </div>
            )}
            {seen.current.has("tools") && (
              <div className="panel panel-tools" hidden={props.page !== "tools"}>
                <Visible value={props.page === "tools"}>{toolCenter(false)}</Visible>
              </div>
            )}
          </>,
          props.host,
        )}
      {props.agentOpen && (
        <Modal title="多步執行" close={props.closeCenter}>
          {toolCenter(true)}
        </Modal>
      )}
      {remote && review && review === estimate?.approval && amount !== undefined && (
        <Modal title="確認外送與預留費用" close={() => setReview("")}>
          <div className="models">
            <strong>
              <Cpu />
              {remote.model}
            </strong>
            <p>{remote.origin}</p>
            <p>
              將送出系統訊息
              {estimate.messages && estimate.messages > 2
                ? "、此對話選取的 " + (estimate.messages - 2) / 2 + " 輪問答"
                : ""}
              與本次草稿{estimate.context?.release_id ? "（含已核定的工作指引）" : ""}，共 {estimate.input_bytes} bytes。請先移除敏感資料。
            </p>
            {estimate.context && <WindowBudget plan={estimate.context} />}
            {estimate.preview && (
              <details className="sendPreview">
                <summary>核對將送出的 {estimate.preview.length} 則訊息</summary>
                <div>
                  {estimate.preview.map((message, index) => (
                    <div key={index}>
                      <b>
                        {message.role === "system" ? "系統指令" : message.role === "user" ? "Owner" : speaker}
                      </b>
                      <p>{message.content}</p>
                    </div>
                  ))}
                </div>
              </details>
            )}
            <p>
              輸出上限 {limit} tokens · 費率 {remote.limits.price_version}
            </p>
            {agent && (
              <div className="tcReview">
                <b>多步執行 · 最多 {agent.max_steps} 次模型呼叫</b>
                <p>
                  核准 cost.quote（{agent.grant_id.slice(0, 8)}
                  ）。每一步會將先前訊息、試算要求及數字結果送回此端點。
                </p>
                總上限 {number(agent.max_total_tokens)} tokens · {money(agent.max_cost_usd_micro)} ·{" "}
                {agent.timeout_seconds} 秒
              </div>
            )}
            <p className="vaultHint">
              預留 {money(amount)}，輸入按完整上下文容量估算。供應商可能收費，取消後仍可能需要對帳。
            </p>
            <button
              className="primary"
              disabled={disabled || busy || loading || control.paused}
              onClick={() => void send(true)}
            >
              確認外送
            </button>
            <button onClick={() => setReview("")}>返回編輯</button>
          </div>
        </Modal>
      )}
      <main>
        <div
          className="flow"
          ref={pane}
          onScroll={(e) => {
            const el = e.currentTarget
            stick.current = el.scrollHeight - el.clientHeight - el.scrollTop < 64
          }}
        >
          <div className="conversation">
            {older && (
              <button className="more" disabled={loading} onClick={() => void load(older)}>
                載入較早對話
              </button>
            )}
            {!runs.length ? (
              <div className="empty">
                <Logo />
                <h2>{loading ? "讀取中…" : "想先討論什麼？"}</h2>
                <p>
                  {project} · {speaker} ·{" "}
                  {remote?.model ?? (usable.length ? "請選擇模型" : "尚未設定模型")}
                </p>
                {!offline && !props.archived && !usable.length && (
                  <button className="primary" onClick={props.setup}>
                    完成首次設定
                  </button>
                )}
              </div>
            ) : (
              runs.map((r, i) => {
                const stamp = new Date(r.created_at)
                const seed = demo && r.run_id === "a48f2e91-demo"
                const date =
                  stamp.toDateString() === new Date().toDateString()
                    ? "今天"
                    : stamp.toLocaleDateString("zh-TW")
                return (
                  <article key={r.run_id}>
                    {(!i || new Date(runs[i - 1].created_at).toDateString() !== stamp.toDateString()) && (
                      <div className="date">{date}</div>
                    )}
                    <div className="owner">
                      <div className="bubble">{r.prompt}</div>
                      <div className="avatar">我</div>
                    </div>
                    <div className="sender" aria-live="polite">
                      <div className="gm">
                        <Logo />
                      </div>
                      <strong>{speaker}</strong>
                      <time>{time(r.created_at)}</time>
                      {r.state !== "completed" && (
                        <span className={"status " + r.state}>{labels[r.state]}</span>
                      )}
                    </div>
                    <div className="response">
                      {seed ? (
                        <>
                          <p>{r.output.split("\n").slice(0, 2).join("\n")}</p>
                          <MapDiagram />
                          <p>{r.output.split("\n")[2]}</p>
                        </>
                      ) : (
                        <p>
                          {r.output || (!active(r) ? "未產生輸出" : "")}
                          {active(r) && <span className="cursor" />}
                        </p>
                      )}
                      {r.error_code && <p className="error">{errors[r.error_code] ?? r.error_code}</p>}
                      <div className="actions">
                        <button
                          className="icon"
                          disabled={!r.output}
                          title="複製回應"
                          onClick={async () => {
                            await navigator.clipboard.writeText(r.output)
                            copy(r.run_id)
                            setTimeout(() => copy(""), 1500)
                          }}
                        >
                          {copied === r.run_id ? <Check /> : <Copy />}
                        </button>
                        <button
                          className={selected === r && props.showInspector ? "picked" : ""}
                          onClick={() => {
                            setChosen(r.run_id)
                            props.open()
                          }}
                        >
                          <Activity />
                          執行詳情
                        </button>
                      </div>
                    </div>
                  </article>
                )
              })
            )}
          </div>
        </div>
        <div className="dock">
          {remote && (
            <div className="tcMode">
              <button
                disabled={offline || busy || sending || props.archived}
                aria-pressed={!!agent}
                onClick={props.openAgent}
              >
                <Route />
                {agent ? `多步執行 · 最多 ${agent.max_steps} 步` : "設定多步執行"}
              </button>
              {agent && (
                <button disabled={sending} onClick={() => setAgent(undefined)}>
                  恢復單輪
                </button>
              )}
            </div>
          )}
          {control.queue_reason &&
            (!busy || latest?.state === "queued" || control.queue_reason !== "busy") && (
              <div className="quote">
                {reason(control.queue_reason)} · 排隊 {control.queue_depth}
              </div>
            )}
          {estimating && (
            <div className="quote" role="status">
              {external && (
                <label className="historySwitch">
                  <input
                    type="checkbox"
                    checked={omitHistory}
                    onChange={(e) => setOmitHistory(e.target.checked)}
                  />
                  不帶入歷史
                </label>
              )}
              {blocked ? (
                "請先核對帳目"
              ) : amount === undefined ? (
                (quote?.error ?? "估價中…")
              ) : (
                <>
                  預留 {money(amount)} · 可用 {money(control.budget.available)}{" "}
                  {amount > control.budget.available && <span className="error">預算不足</span>}
                </>
              )}
            </div>
          )}
          {!!memory.length && !external && (
            <div className="memoryChips">
              僅供本機使用
              {memory.map((id) => (
                <button
                  disabled={sending}
                  key={id}
                  title={"移除引用 " + id}
                  onClick={() => setMemory(memory.filter((v) => v !== id))}
                >
                  {id.slice(0, 8)}
                  <X />
                </button>
              ))}
            </div>
          )}
          <div className="composer">
            <textarea
              ref={textarea}
              value={draft}
              disabled={props.archived || sending}
              placeholder={
                props.employee?.ended
                  ? "派任已結束，僅供查閱"
                  : props.archived
                    ? "專案已封存"
                    : "傳送訊息給" + speaker + "…"
              }
              aria-label={"傳送訊息給" + speaker}
              onChange={(e) => setDraft(e.target.value)}
              onCompositionStart={() => compose(true)}
              onCompositionEnd={() => compose(false)}
              onKeyDown={(e) => {
                if (canSubmit(e.nativeEvent)) {
                  e.preventDefault()
                  void send()
                }
              }}
            />
            <div className="tools">
              <label className="model">
                <Box />
                <select
                  aria-label={demo ? "模擬模式" : "模型設定"}
                  value={profile}
                  disabled={!!props.employee || sending || busy}
                  onChange={(e) => {
                    const id = e.target.value
                    setAgent(undefined)
                    setMemory([])
                    setProfile(id)
                    const max =
                      props.profiles.find((x) => x.profile_id === id)?.limits.max_output_tokens ?? 8192
                    if (limit > max || ![512, 1024, 2048, 4096, 8192].includes(limit))
                      setLimit(Math.min(2048, max))
                  }}
                >
                  {!remote && <option value={profile}>請選擇 API 模型</option>}
                  {props.profiles
                    .filter((x) => !x.disabled)
                    .map((x) => (
                      <option key={x.profile_id} value={x.profile_id}>
                        {x.model} · {x.origin} · {x.limits.price_version} · {x.profile_id.slice(0, 6)}
                      </option>
                    ))}
                </select>
                <ChevronDown />
              </label>
              <span className="divider" />
              <label title="最大輸出 Token">
                <Gauge />
                <select
                  aria-label="最大輸出 Token"
                  value={limit}
                  disabled={sending || busy}
                  onChange={(e) => {
                    setAgent(undefined)
                    setLimit(+e.target.value)
                  }}
                >
                  {options.map((n) => (
                    <option key={n} value={n}>
                      {number(n)} tokens
                    </option>
                  ))}
                </select>
                <ChevronDown />
              </label>
              {bytes(draft) > 65536 ? (
                <small className="error">超過 64 KiB</small>
              ) : (
                <small>
                  {busy
                    ? labels[latest!.state]
                    : (navigator.platform.includes("Mac") ? "⌘" : "Ctrl") + " Enter"}
                </small>
              )}
              {busy ? (
                <button
                  className="send stop"
                  title="停止任務"
                  disabled={offline || latest!.state === "cancelling"}
                  onClick={() =>
                    void call("run.cancel", { project_id: scope.project_id, run_id: latest!.run_id }).catch(
                      props.failure,
                    )
                  }
                >
                  <Square />
                </button>
              ) : (
                <button
                  className="send"
                  title="送出訊息"
                  disabled={disabled || !draft.trim() || loading || bytes(draft) > 65536}
                  onClick={() => void send()}
                >
                  <ArrowUp />
                </button>
              )}
            </div>
          </div>
          <div className="hint">
            <Folder />
            {project}
            <span>·</span>
            {demo
              ? "離線示範，重新整理後重設"
              : remote
                ? "外送至 " + remote.origin + " · 可能收費"
                : "請先設定並選擇 API 模型"}
          </div>
        </div>
      </main>
      {props.showInspector && (
        <Inspector
          speaker={speaker}
          snapshotRevision={props.revision}
          run={selected}
          events={events[selected?.run_id ?? ""] ?? []}
          project={scope.project_id}
          close={props.close}
        />
      )}
    </>
  )
}
