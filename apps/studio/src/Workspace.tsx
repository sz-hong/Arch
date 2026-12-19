import { useEffect, useRef, useState, type ReactNode } from "react"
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
function Snapshot({ project, run }: { project: string; run: Run }) {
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
      {failed
        ? "讀取失敗"
        : !run.input_bytes
          ? "尚無快照"
          : !data
            ? "讀取中…"
            : data.map((m, i) => (
                <article key={i}>
                  <strong>{m.role === "system" ? "系統指令" : m.role === "user" ? "Owner" : "總經理"}</strong>
                  <code>{m.role}</code>
                  <p>{m.content}</p>
                </article>
              ))}
    </section>
  )
}

function Inspector({
  run,
  project,
  events,
  close,
}: {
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
          <Snapshot project={project} run={run} />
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
                <dd>總經理</dd>
                <dt>模型</dt>
                <dd>
                  <Cpu />
                  {external ? run.model : run.profile_id === "mock" ? "Mock" : "計費模擬"}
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
  scope: Scope
  project: string
  archived: boolean
  showInspector: boolean
  close: () => void
  open: () => void
  control: Control
  profiles: Profile[]
  settings: () => void
  draft: string
  setDraft: (s: string) => void
  submit: (prompt: string, limit: number, profile: string, approval?: string) => Promise<boolean>
  offline: boolean
  failure: (e: unknown) => void
  revision: number
}

export function Workspace(props: Props) {
  const { scope, project, draft, setDraft, control, offline, revision } = props
  const [runs, setRuns] = useState<Run[]>([])
  const [chosen, setChosen] = useState("")
  const [older, setOlder] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const [sending, setSending] = useState(false)
  const [limit, setLimit] = useState(2048)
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
  const [profile, setProfile] = useState("mock")
  const remote = props.profiles.find((p) => p.profile_id === profile && !p.disabled)
  const external = profile !== "mock" && profile !== "mock-metered"
  const [review, setReview] = useState("")
  type Quote = { reserved_usd_micro: number; approval?: string; messages?: number; input_bytes?: number }
  const [quote, setQuote] = useState<{ key: string; result?: Quote; error?: string }>()
  const max = remote?.limits.max_output_tokens ?? 8192
  const options = Array.from(new Set([...[512, 1024, 2048, 4096, 8192].filter((n) => n <= max), max]))
  useEffect(() => {
    if (external && !remote) {
      setProfile("mock")
      setLimit(2048)
    }
  }, [external, remote])

  const estimating =
    profile !== "mock" &&
    !busy &&
    !loading &&
    !offline &&
    !props.archived &&
    !!draft.trim() &&
    bytes(draft) <= 65536
  const quoteKey = estimating
    ? JSON.stringify({ ...scope, profile_id: profile, prompt: draft, max_output_tokens: limit })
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
    (external && (!remote || !estimate?.approval)) ||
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
      if (await props.submit(draft, limit, profile, estimate?.approval)) {
        stick.current = true
        setChosen("")
        setRestart((n) => n + 1)
        requestAnimationFrame(() => textarea.current?.focus())
      }
    } finally {
      setSending(false)
    }
  }
  return (
    <>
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
                ? "、此對話最近 " + (estimate.messages - 2) / 2 + " 輪完整問答"
                : ""}
              與本次草稿，共 {estimate.input_bytes} bytes。請先移除敏感資料。
            </p>
            <p>
              輸出上限 {limit} tokens · 費率 {remote.limits.price_version}
            </p>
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
                  {project} · 總經理 · {remote?.model ?? (profile === "mock" ? "Mock" : "計費模擬")}
                </p>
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
                      <strong>總經理</strong>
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
          {control.queue_reason &&
            (!busy || latest?.state === "queued" || control.queue_reason !== "busy") && (
              <div className="quote">
                {reason(control.queue_reason)} · 排隊 {control.queue_depth}
              </div>
            )}
          {estimating && (
            <div className="quote" role="status">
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
          <div className="composer">
            <textarea
              ref={textarea}
              value={draft}
              disabled={props.archived || sending}
              placeholder={props.archived ? "專案已封存" : "傳送訊息給總經理…"}
              aria-label="傳送訊息給總經理"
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
                  disabled={sending || busy}
                  onChange={(e) => {
                    const id = e.target.value
                    setProfile(id)
                    const max =
                      props.profiles.find((x) => x.profile_id === id)?.limits.max_output_tokens ?? 8192
                    if (limit > max || ![512, 1024, 2048, 4096, 8192].includes(limit))
                      setLimit(Math.min(2048, max))
                  }}
                >
                  <option value="mock">Mock</option>
                  <option value="mock-metered">計費模擬</option>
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
                <select aria-label="最大輸出 Token" value={limit} onChange={(e) => setLimit(+e.target.value)}>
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
                : "本機模擬，不會呼叫外部模型"}
          </div>
        </div>
      </main>
      {props.showInspector && (
        <Inspector
          run={selected}
          events={events[selected?.run_id ?? ""] ?? []}
          project={scope.project_id}
          close={props.close}
        />
      )}
    </>
  )
}
