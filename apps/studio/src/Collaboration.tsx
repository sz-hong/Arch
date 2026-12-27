import { useEffect, useState } from "react"
import {
  ArrowRight,
  Check,
  CheckCircle2,
  Clock3,
  FileCheck2,
  Inbox,
  LockKeyhole,
  MessageSquare,
  Plus,
  RefreshCw,
  Send,
  ShieldCheck,
  Users,
} from "lucide-react"
import { bytes, call, money, type Control, type Page, type Project } from "./client"
import "./collaboration.css"

const kinds = { meeting: "召集會議", direct: "直接通訊", request: "跨部門請求" }
type Kind = keyof typeof kinds
const icons = { meeting: Users, direct: MessageSquare, request: FileCheck2 }
const results = { adopt: "採納", revise: "要求修正", defer: "暫結待補", cancel: "取消" }
const views: Record<string, string> = {
  mock: "模擬提交",
  support: "支持",
  object: "反對",
  failed: "未通過",
  unknown: "待補",
  proposal: "提案",
  unclassified: "待判讀",
  missing: "缺少有效意見",
  incomplete: "意見未齊",
  disputed: "有異議",
  rework: "需修正",
  review: "待 Owner 核對",
  queued: "排隊中",
  running: "執行中",
  cancelled: "已取消",
  cancelling: "取消中",
  interrupted: "已中斷",
}
const errors: Record<string, string> = {
  invalid_request: "請檢查名單、期限與文字長度。",
  collab_denied: "請檢查專案派任、分享範圍與部門。",
  collab_stale: "此項目已變更或逾時，請重新整理。",
  approval_required: "派送內容已變更，請重新核對。",
  sensitive_input: "請移除可能包含憑證的文字。",
  busy: "成員仍有任務執行中，請稍後再試。",
  evidence_required: "缺少必要意見或檢查未通過，請先補件。",
  paused: "公司已暫停派送。",
  budget_exceeded: "可用預算不足。",
  context_limit: "內容超過模型視窗。",
  reconciliation_required: "請先至經費與資源完成對帳。",
}
type Org = {
  employees: { agent_id: string; name: string; department_id: string }[]
  departments: { id: string; name: string }[]
  assignments: { session_id: string; agent_id: string; project_id: string; profile_id: string }[]
}
type Entry = { id: string; kind: Kind; title: string; outcome: keyof typeof results | null; pending: boolean }
type Member = {
  session_id: string
  name: string
  department: string
  guest: boolean
  model: string
  profile_id: string
  live: boolean
  disabled: boolean
  state: string | null
  view: string
  output?: string
  digest?: string
  usage: string | null
  actual: number | null
  reserved: number | null
  error: string | null
  late: boolean
}
type Room = {
  id: string
  agenda: string
  guest_brief: string | null
  kind: Kind
  expired: boolean
  deadline: string
  members: Member[]
  snapshot: string
  archived: boolean
  evidence: { assessment: string }
  decision: null | {
    outcome: keyof typeof results
    reason: string
    assignee: string | null
    task: string | null
  }
  completion: null | { result: string }
}
type Case = { id: string; author: string | null; report: string; ruling: string | null; created_at: string }
type Quote = {
  messages: { role: string; content: string }[]
  origin: string | null
  reserved: number
  model: string
  max_output_tokens: number
  approval: string
  session_id: string
}
const valid = (s: string) => s.trim().length > 0 && bytes(s.trim()) <= 2048
const date = (s: string) =>
  new Date(s).toLocaleString("zh-TW", {
    month: "numeric",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  })
const active = (m: Member) => ["queued", "running", "cancelling"].includes(m.state ?? "")
function Avatar({ name }: { name: string }) {
  return <span className="coAvatar">{Array.from(name)[0]}</span>
}
export function Collaboration({
  project,
  projects,
  control,
}: {
  project: Project
  projects: Project[]
  control: Control
}) {
  const project_id = project.project_id
  const [org, setOrg] = useState<Org>()
  const [cases, showCases] = useState(false)
  const [entries, setEntries] = useState<Entry[]>([])
  const [reports, setReports] = useState<Case[]>([])
  const [cursor, next] = useState<string | null>(null)
  const [id, select] = useState("")
  const [room, update] = useState<Room>()
  const [kind, choose] = useState<Kind>("meeting")
  const [agenda, write] = useState("")
  const [brief, share] = useState("")
  const [members, invite] = useState<string[]>([])
  const [minutes, duration] = useState(60)
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  const [quote, preview] = useState<Quote>()
  const [decision, deciding] = useState(false)
  const [reason, explain] = useState("")
  const [outcome, decide] = useState("defer")
  const [assignee, assign] = useState("")
  const [task, describe] = useState("")
  const [complaint, file] = useState("")
  const [notice, notify] = useState("")
  const ref = { project_id, room_id: id }
  const people = (org?.assignments ?? [])
    .map((a) => {
      const person = org?.employees.find((e) => e.agent_id === a.agent_id)
      return {
        ...a,
        name: person?.name ?? "員工",
        department: org?.departments.find((d) => d.id === person?.department_id)?.name,
        guest: a.project_id !== project_id,
        project: projects.find((p) => p.project_id === a.project_id)?.name,
      }
    })
    .filter((a) => kind === "meeting" || !a.guest)
    .sort((a, b) => Number(a.guest) - Number(b.guest) || a.name.localeCompare(b.name))
  const selected = people.filter((a) => members.includes(a.session_id))
  const guests = selected.some((a) => a.guest)
  const eligible =
    members.length >= 2 &&
    members.length === selected.length &&
    selected.some((a) => !a.guest) &&
    (!guests || valid(brief)) &&
    (kind !== "request" || selected[0]?.department !== selected[1]?.department)
  const current = reports.find((r) => r.id === id)
  const submitted = room?.members.filter((m) => m.view !== "missing").length ?? 0
  const inFlight = room?.members.some(active)
  const finished = room?.decision
  const canSend = room && !finished && !room.expired && !room.archived && room.members.every((m) => m.live)
  const batch =
    canSend &&
    room.members.some((m, i) => !m.state && m.profile_id === "mock" && (room.kind === "meeting" || !i))
  const blocked = room?.archived || ["incomplete", "rework"].includes(room?.evidence.assessment ?? "")
  function clear() {
    preview(undefined)
    deciding(false)
    explain("")
    assign("")
    describe("")
    report("")
    notify("")
  }
  async function work(fn: () => Promise<void>) {
    if (busy) return
    lock(true)
    report("")
    notify("")
    try {
      await fn()
    } catch (e) {
      report(errors[e instanceof Error ? e.message : String(e)] ?? "無法完成操作，請重新整理。")
    } finally {
      lock(false)
    }
  }
  async function load(privateList: boolean, tail?: string) {
    const params = { project_id, ...(tail ? { cursor: tail } : {}) }
    if (privateList) {
      const page = await call<Page<Case>>("appeal.list", params)
      setReports((old) => (tail ? [...old, ...page.items] : page.items))
      next(page.next_cursor)
    } else {
      const page = await call<Page<Entry>>("collab.list", params)
      setEntries((old) => (tail ? [...old, ...page.items] : page.items))
      next(page.next_cursor)
    }
  }
  async function open(value: string, privateList = cases) {
    clear()
    select(value)
    update(undefined)
    if (value && !privateList) update(await call<Room>("collab.get", { project_id, room_id: value }))
  }
  function switchTab(to: boolean) {
    void work(async () => {
      showCases(to)
      next(null)
      setReports([])
      await open("", to)
      await load(to)
    })
  }
  useEffect(() => {
    void work(async () => {
      setOrg(await call<Org>("org.snapshot"))
      await load(false)
    })
  }, [])
  useEffect(() => {
    if (!room || busy || quote || decision || finished || (!inFlight && room.expired)) return
    let alive = true
    const t = setTimeout(
      async () => {
        try {
          const data = await call<Room>("collab.get", ref)
          if (alive) update(data)
        } catch {
          if (alive) report("進度同步失敗，請重新整理。")
        }
      },
      inFlight ? 900 : Math.max(1000, Math.min(30000, Date.parse(room.deadline) - Date.now() + 500)),
    )
    return () => {
      alive = false
      clearTimeout(t)
    }
  }, [room, busy, quote, decision])
  function create() {
    void work(async () => {
      const result = await call<{ room_id: string; existing: boolean }>("collab.open", {
        project_id,
        kind,
        agenda: agenda.trim(),
        members,
        minutes,
        ...(guests ? { guest_brief: brief.trim() } : {}),
      })
      write("")
      share("")
      invite([])
      await open(result.room_id)
      await load(false)
      if (result.existing) notify("這份議程已有相同名單，已開啟原紀錄。")
    })
  }
  function action(method: string, params: object) {
    void work(async () => {
      await call(method, params)
      await open(id)
      await load(false)
    })
  }
  function agendaForm() {
    return (
      <>
        <h2>新增協作</h2>
        <div className="coModes">
          {(Object.keys(kinds) as Kind[]).map((k) => {
            const Icon = icons[k]
            return (
              <button
                key={k}
                aria-pressed={kind === k}
                onClick={() => {
                  choose(k)
                  invite([])
                  share("")
                }}
              >
                <Icon />
                {kinds[k]}
              </button>
            )
          })}
        </div>
        <label>
          {kind === "meeting" ? "會議議程" : "協作主題"}
          <textarea
            placeholder="說明待決問題、已知證據與預期產出"
            value={agenda}
            onChange={(e) => write(e.target.value)}
          />
        </label>
        <div className="coLine">
          <b>{kind === "meeting" ? "指定與會者" : "依序選擇發起人與回覆人"}</b>
          <small>
            {members.length} / {kind === "meeting" ? 8 : 2}
          </small>
        </div>
        <div className="coPeople">
          {people.map((a) => {
            const sid = a.session_id
            const picked = members.includes(sid)
            return (
              <button
                key={sid}
                aria-pressed={picked}
                disabled={
                  !picked &&
                  (members.length >= (kind === "meeting" ? 8 : 2) ||
                    selected.some((x) => x.agent_id === a.agent_id))
                }
                onClick={() => invite(picked ? members.filter((s) => s !== sid) : [...members, sid])}
              >
                <Avatar name={a.name} />
                <span>
                  <b>{a.name}</b>
                  <small>
                    {a.department} · {a.profile_id === "mock" ? "Mock" : "逐次核准"}
                  </small>
                  {a.guest && <small className="coWarn">外案 · {a.project}</small>}
                </span>
                {picked && <i>{kind === "meeting" ? <Check /> : members.indexOf(sid) + 1}</i>}
              </button>
            )
          })}
        </div>
        {people.length < 2 && <p>請先從「組織與員工」建立至少兩項有效派任。</p>}
        {kind === "request" && <p>正式請求須指定同專案的兩個不同部門。</p>}
        {guests && (
          <label>
            外案分享摘要
            <textarea
              value={brief}
              onChange={(e) => share(e.target.value)}
              placeholder="只填可分享的事實，外案成員不會收到原議程"
            />
          </label>
        )}
        <div className="coLine">
          <label>
            收件期限
            <select value={minutes} onChange={(e) => duration(Number(e.target.value))}>
              {[15, 60, 240, 1440].map((n) => (
                <option key={n} value={n}>
                  {n < 60 ? n + " 分鐘" : n / 60 + " 小時"}
                </option>
              ))}
            </select>
          </label>
          <small>{bytes(agenda.trim())} / 2048 bytes</small>
        </div>
        <div className="coHint">
          <ShieldCheck />
          {kind === "meeting"
            ? "各自提交一份意見。外案僅收分享摘要，缺席不視為同意。"
            : "發起人先提交訊息，核對轉交內容後再請第二位回覆。"}
          建立紀錄不會呼叫模型。
        </div>
        <div className="coActions">
          <button
            className="primary"
            disabled={busy || project.archived || !valid(agenda) || !eligible}
            onClick={create}
          >
            {kind === "meeting" ? "建立會議" : "建立協作"}
            <ArrowRight />
          </button>
        </div>
      </>
    )
  }
  function detail(r: Room) {
    const decisionData = r.decision
    return (
      <>
        <div className="coLine">
          <span className="coTag">{kinds[r.kind]}</span>
          <small>
            <Clock3 />
            {finished ? "已結束收件" : r.expired ? "已截止" : date(r.deadline) + " 截止"}
          </small>
        </div>
        <h2>{r.agenda}</h2>
        {r.guest_brief && (
          <div className="coHint">
            <LockKeyhole />
            <span>外案僅收到　{r.guest_brief}</span>
          </div>
        )}
        <div className="coMetrics">
          <span>
            <b>
              {submitted} / {r.members.length}
            </b>
            有效提交
          </span>
          <span>
            <b>{finished ? results[finished.outcome] : views[r.evidence.assessment]}</b>
            {finished ? "Owner 決議" : "彙整結果"}
          </span>
          <span>
            <b>{money(r.members.reduce((s, m) => s + (m.actual ?? 0), 0))}</b>已結算
          </span>
        </div>
        {r.members.map((m, i) => (
          <div className="coTurn" key={m.session_id}>
            <div className="coPerson">
              <Avatar name={m.name} />
              <span>
                <b>{m.name}</b> {m.guest && <small className="coWarn">外案</small>}
                <small>
                  {m.department} · {m.profile_id === "mock" ? "Mock" : m.model}
                </small>
              </span>
              <span
                className={["missing", "failed", "object", "unknown"].includes(m.view) ? "coWarn" : "coGood"}
              >
                {!m.live && !finished
                  ? "已撤派"
                  : m.disabled && !m.state
                    ? "模型停用"
                    : m.late
                      ? "逾時"
                      : m.state
                        ? m.state === "completed"
                          ? views[m.view]
                          : (views[m.state] ?? m.state)
                        : r.expired || finished
                          ? "缺席"
                          : "待派送"}
              </span>
              {canSend &&
                !decision &&
                !quote &&
                !m.state &&
                (r.kind === "meeting" || !i || r.members[0].view !== "missing") && (
                  <button
                    disabled={busy || m.disabled}
                    onClick={() =>
                      void work(async () =>
                        preview({
                          ...(await call<Quote>("collab.quote", { ...ref, session_id: m.session_id })),
                          session_id: m.session_id,
                        }),
                      )
                    }
                  >
                    {i && r.kind !== "meeting" ? "核對轉交" : "預覽派送"}
                  </button>
                )}
            </div>
            {m.output && (
              <details>
                <summary>查看提交內容{m.actual !== null ? " · " + money(m.actual) : ""}</summary>
                <pre>{m.output}</pre>
                <small>SHA-256　{m.digest}</small>
                {m.view === "proposal" && (
                  <button
                    disabled={busy}
                    onClick={() =>
                      void work(async () => {
                        await open("")
                        choose("meeting")
                        invite([m.session_id])
                        write(m.output ?? "")
                        share("")
                      })
                    }
                  >
                    另擬會議議程
                  </button>
                )}
              </details>
            )}
            {m.error && <small>{m.error}</small>}
            {m.usage === "pending" && <small>待對帳</small>}
            {quote?.session_id === m.session_id && (
              <div className="coCheck">
                <b>
                  {quote.origin ?? "本機"} · {quote.model}
                </b>
                <p>
                  預留 {money(quote.reserved)} · 輸出上限 {quote.max_output_tokens} tokens
                </p>
                {quote.messages.map((msg, j) => (
                  <pre key={j}>
                    {msg.role}
                    {"\n"}
                    {msg.content}
                  </pre>
                ))}
                <div className="coActions">
                  <button disabled={busy} onClick={clear}>
                    返回
                  </button>
                  <button
                    disabled={busy}
                    className="primary"
                    onClick={() =>
                      action("collab.send", {
                        request: { ...ref, session_id: m.session_id },
                        approval: quote.approval,
                      })
                    }
                  >
                    核准並派送
                  </button>
                </div>
              </div>
            )}
          </div>
        ))}
        {!decisionData && !decision && !quote && (
          <>
            <div className="coHint">
              <ShieldCheck />
              <span>
                {control.paused ? "公司暫停派送。" : !control.max_active ? "執行名額為零。" : ""}Mock
                只驗證流程。遠端與計費模擬逐人核准。不帶入私人歷史、記憶或工具。
              </span>
            </div>
            <div className="coActions">
              <button
                disabled={busy}
                onClick={() => {
                  deciding(true)
                  decide(inFlight ? "cancel" : blocked ? "defer" : "adopt")
                }}
              >
                記錄決議
              </button>
              {batch && (
                <button
                  disabled={busy || control.paused}
                  className="primary"
                  onClick={() => action("collab.collect", ref)}
                >
                  <Send />
                  派送免費模擬
                </button>
              )}
            </div>
          </>
        )}
        {decision && (
          <div className="coCheck">
            <h3>Owner 決議</h3>
            {blocked && <p className="coWarn">有意見缺漏、必要檢查未通過或專案已封存，無法直接採納。</p>}
            <label>
              處理方式
              <select value={outcome} onChange={(e) => decide(e.target.value)}>
                {Object.entries(results).map(([v, t]) => (
                  <option
                    key={v}
                    value={v}
                    disabled={(v === "adopt" && (blocked || r.archived)) || (inFlight && v !== "cancel")}
                  >
                    {t}
                  </option>
                ))}
              </select>
            </label>
            <label>
              決議依據
              <textarea
                value={reason}
                onChange={(e) => explain(e.target.value)}
                placeholder="記錄依據、異議及仍缺少的證據"
              />
            </label>
            {outcome !== "cancel" && (
              <>
                <label>
                  追蹤負責人
                  <select value={assignee} onChange={(e) => assign(e.target.value)}>
                    <option value="">不新增待辦</option>
                    {r.members
                      .filter((m) => m.live && !m.guest)
                      .map((m) => (
                        <option key={m.session_id} value={m.session_id}>
                          {m.name}
                        </option>
                      ))}
                  </select>
                </label>
                {assignee && (
                  <label>
                    追蹤事項
                    <textarea value={task} onChange={(e) => describe(e.target.value)} />
                  </label>
                )}
              </>
            )}
            <p>
              {outcome === "cancel"
                ? "會取消未完成的工作。已送出的用量仍可能計費。"
                : "決議送出後結束收件。追蹤事項只做紀錄，需另行派工。"}
            </p>
            <div className="coActions">
              <button disabled={busy} onClick={clear}>
                返回
              </button>
              <button
                className="primary"
                disabled={busy || !valid(reason) || !!(outcome !== "cancel" && assignee && !valid(task))}
                onClick={() =>
                  action("collab.decide", {
                    ...ref,
                    snapshot: r.snapshot,
                    outcome,
                    reason: reason.trim(),
                    ...(assignee && outcome !== "cancel"
                      ? { follow_up: { session_id: assignee, task: task.trim() } }
                      : {}),
                  })
                }
              >
                確認決議
              </button>
            </div>
          </div>
        )}
        {decisionData && (
          <div className="coCheck">
            <h3>
              <CheckCircle2 /> Owner 決議 · {results[decisionData.outcome]}
            </h3>
            <p>{decisionData.reason}</p>
            {decisionData.task && (
              <>
                <b>追蹤事項 · {r.members.find((m) => m.session_id === decisionData.assignee)?.name}</b>
                <p>{decisionData.task}</p>
                {r.completion ? (
                  <p className="coGood">已完成　{r.completion.result}</p>
                ) : (
                  <>
                    <label>
                      完成紀錄
                      <textarea value={reason} onChange={(e) => explain(e.target.value)} />
                    </label>
                    <button
                      className="primary"
                      disabled={busy || !valid(reason)}
                      onClick={() => action("collab.complete", { ...ref, result: reason.trim() })}
                    >
                      完成追蹤
                    </button>
                  </>
                )}
              </>
            )}
          </div>
        )}
      </>
    )
  }
  function appeals() {
    return (
      <>
        <div className="coLine">
          <h2>獨立監察</h2>
          <span className="coTag">
            <LockKeyhole />
            機密
          </span>
        </div>
        <div className="coHint">
          <ShieldCheck />
          直達監察與 Owner。案件不轉交總經理，不外送至模型。協作員工以 [申訴] 開頭的回覆會自動立案。
        </div>
        {current ? (
          <>
            <h3>
              {current.author ?? "Owner"} · {date(current.created_at)}
            </h3>
            <pre>{current.report}</pre>
            {current.ruling ? (
              <div className="coCheck">
                <h3>Owner 裁決</h3>
                <p>{current.ruling}</p>
              </div>
            ) : (
              <>
                <label>
                  裁決理由
                  <textarea value={reason} onChange={(e) => explain(e.target.value)} />
                </label>
                <button
                  className="primary"
                  disabled={busy || !valid(reason)}
                  onClick={() =>
                    void work(async () => {
                      await call("appeal.resolve", { project_id, case_id: id, reason: reason.trim() })
                      clear()
                      await load(true)
                      select("")
                      notify("已保存裁決並結案。")
                    })
                  }
                >
                  確認結案
                </button>
              </>
            )}
          </>
        ) : (
          <>
            <label>
              申訴內容
              <textarea
                value={complaint}
                onChange={(e) => file(e.target.value)}
                placeholder="說明疑慮、相關事件及希望查核的事項"
              />
            </label>
            <div className="coActions">
              <button
                className="primary"
                disabled={busy || !valid(complaint)}
                onClick={() =>
                  void work(async () => {
                    const r = await call<{ case_id: string }>("appeal.file", {
                      project_id,
                      report: complaint.trim(),
                    })
                    file("")
                    await load(true)
                    await open(r.case_id, true)
                  })
                }
              >
                提交監察
              </button>
            </div>
          </>
        )}
      </>
    )
  }
  return (
    <div className="collab">
      <div className="coTop">
        <strong>{project.name}</strong>
        <button disabled={busy} aria-pressed={!cases} onClick={() => switchTab(false)}>
          <Inbox />
          協作紀錄
        </button>
        <button disabled={busy} aria-pressed={cases} onClick={() => switchTab(true)}>
          <ShieldCheck />
          監察申訴
        </button>
        <button
          disabled={busy}
          title="重新整理協作"
          onClick={() =>
            void work(async () => {
              setOrg(await call<Org>("org.snapshot"))
              await load(cases)
              await open(cases ? "" : id)
            })
          }
        >
          <RefreshCw />
        </button>
      </div>
      <div className="coGrid">
        <div className="coRail">
          <button
            disabled={busy || (!cases && project.archived)}
            className="coNew"
            onClick={() => void work(() => open(""))}
          >
            <Plus />
            {cases ? "新增申訴" : "新增協作"}
          </button>
          {cases
            ? reports.map((r) => (
                <button
                  disabled={busy}
                  key={r.id}
                  aria-pressed={id === r.id}
                  onClick={() => void work(() => open(r.id))}
                >
                  <LockKeyhole />
                  <span>
                    {r.author ?? "Owner"} · {date(r.created_at)}
                    <small>
                      {r.ruling ? "已結案" : "待裁決"} · {r.id.slice(0, 8)}
                    </small>
                  </span>
                </button>
              ))
            : entries.map((e) => {
                const Icon = icons[e.kind]
                return (
                  <button
                    disabled={busy}
                    key={e.id}
                    aria-pressed={id === e.id}
                    onClick={() => void work(() => open(e.id))}
                  >
                    <Icon />
                    <span>
                      {e.title}
                      <small>
                        {kinds[e.kind]} · {e.pending ? "待追蹤" : e.outcome ? results[e.outcome] : "待決議"}
                      </small>
                    </span>
                  </button>
                )
              })}
          {cursor && (
            <button disabled={busy} onClick={() => void work(() => load(cases, cursor))}>
              載入更多
            </button>
          )}
          {!(cases ? reports : entries).length && <small>尚無紀錄</small>}
        </div>
        <div className="coBody" key={String(cases) + id}>
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}
          {notice && <p className="coGood">{notice}</p>}
          {cases ? appeals() : room ? detail(room) : !id ? agendaForm() : null}
        </div>
      </div>
    </div>
  )
}
