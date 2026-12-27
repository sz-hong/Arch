// Volatile browser-only fixture. Never mix these identifiers with a native workspace.
import type { Project, Session, Run, Caps, Control } from "./client"
import type { RunEvent } from "@arch/protocol"

const projects: Project[] = ["Orbit 工作台", "Pulse Analytics", "Atlas 品牌官網", "Arch Core"].map(
  (name, i) => ({ project_id: String(i), name, archived: false }),
)
const sessions: Session[] = [
  ["工作台首頁架構", "使用者訪談大綱", "設計系統規範", "第一版功能範圍"],
  ["儀表板指標", "資料匯入流程"],
  ["品牌定位"],
  ["權限設計"],
].flatMap((titles, i) =>
  titles.map((title, j) => ({ title, project_id: String(i), session_id: i + "-" + j })),
)
const status = { paused: false, max_active: 1, period: new Date().toISOString().slice(0, 7) }
type RecordRun = Run & { project_id: string; session_id: string; events: RunEvent[]; snapshot: string }
const runs: RecordRun[] = []
const limits: Caps = { cpu_percent: null, ram_mib: null, gpu_percent: null }
let cap = 1000000,
  overrun = false
const metrics = { cpu_percent: 27, ram_mib: 6100, total_mib: 16384, gpu_percent: null }
function gate() {
  if (status.paused) return "paused"
  if (!status.max_active) return "slots_disabled"
  if (limits.cpu_percent !== null && metrics.cpu_percent >= limits.cpu_percent) return "cpu_limit"
  if (limits.ram_mib !== null && metrics.ram_mib >= limits.ram_mib) return "ram_limit"
  if (limits.gpu_percent !== null) return "gpu_unavailable"
  return null
}
function control(): Control {
  const pending = runs.filter((r) => r.usage.status === "pending").reverse()
  const held = runs.reduce(
    (n, r) => n + (["held", "pending"].includes(r.usage.status) ? r.usage.reserved : 0),
    0,
  )
  const spent = runs.reduce((n, r) => n + (r.usage.actual ?? 0), 0)
  const active_count = runs.filter((r) => r.state === "running").length
  const queue_depth = runs.filter((r) => r.state === "queued").length
  return {
    ...status,
    limits: { ...limits },
    metrics: { ...metrics, sampled_at: new Date().toISOString() },
    active_count,
    queue_depth,
    queue_reason:
      gate() ??
      (queue_depth && active_count ? "busy" : overrun && queue_depth ? "reconciliation_required" : null),
    enforcement: { cpu_percent: "scheduler", ram_mib: "scheduler", gpu_percent: "unavailable" },
    budget: { limit_usd_micro: cap, held, spent, available: Math.max(0, cap - held - spent) },
    ledger_mismatch: false,
    overrun,
    pending_count: pending.length,
    pending: pending.slice(0, 20).map((r) => ({
      run_id: r.run_id,
      profile_id: r.profile_id,
      project: projects.find((p) => p.project_id === r.project_id)!.name,
      period: status.period,
      reserved: r.usage.reserved,
    })),
  }
}
const listeners = new Set<(e: RunEvent) => void>()
const size = (s: string) => new TextEncoder().encode(s).length
const receipts = new Map<string, unknown>()
let seq = 120
function append(run: RecordRun, event: string, at = new Date().toISOString(), data: RunEvent["data"] = {}) {
  run.last_seq = ++seq
  const frame = {
    v: 1,
    run_id: run.run_id,
    event: event === "usage.resolved" ? event : "run." + event,
    seq,
    at,
    data,
  }
  run.events.push(frame)
  listeners.forEach((listener) => listener(frame))
}
function create(session: Session, prompt: string, limit: number, id: string, stamp = new Date()) {
  const created_at = stamp.toISOString()
  const run: RecordRun = {
    ...session,
    created_at,
    prompt,
    output: "",
    profile_id: "mock",
    max_output_tokens: limit,
    error_code: null,
    state: "queued",
    run_id: id,
    last_seq: 0,
    events: [],
    snapshot: "",
    input_bytes: 0,
    output_bytes: 0,
    usage: { reserved: 0, input_tokens: null, output_tokens: null, status: "held", actual: null },
  }
  runs.unshift(run)
  append(run, "queued", created_at)
  return run
}
function snapshot(session: string, prompt: string, limit: number) {
  const messages = [
    { role: "system", content: "Arch GM (mock)" },
    { role: "user", content: prompt },
  ]
  let bytes = size(JSON.stringify(messages)) + 4 * limit
  if (bytes > 262144) throw Error("context_limit")
  for (const r of runs.filter((r) => r.session_id === session && r.state === "completed").slice(0, 16)) {
    const pair = [
      { role: "user", content: r.prompt },
      { role: "assistant", content: r.output },
    ]
    bytes += size(JSON.stringify(pair))
    if (bytes > 262144) break
    messages.splice(1, 0, ...pair)
  }
  return JSON.stringify(messages)
}
function begin(run: RecordRun, at?: string) {
  run.state = "running"
  run.snapshot ||= snapshot(run.session_id, run.prompt, run.max_output_tokens)
  run.input_bytes = size(run.snapshot)
  append(run, "running", at)
}
function delta(run: RecordRun, text: string, at?: string) {
  const offset = run.output_bytes
  run.output += text
  run.output_bytes += size(text)
  append(run, "delta", at, { offset, end_offset: run.output_bytes })
}
function finish(run: RecordRun, at?: string) {
  run.state = run.error_code ? "failed" : "completed"
  run.usage = {
    reserved: run.usage.reserved,
    actual: run.profile_id === "mock" ? 0 : Math.ceil([...run.snapshot].length / 4) + [...run.output].length,
    status: "settled",
    input_tokens: [...run.snapshot].length,
    output_tokens: [...run.output].length,
  }
  append(run, run.state, at)
}
function cancel(run: RecordRun) {
  if (!["running", "queued"].includes(run.state)) return
  run.usage.status = run.state === "queued" ? "released" : "pending"
  run.state = "cancelled"
  append(run, "cancelled")
}
const exampleTime = new Date(Date.now() - 120_000)
const seed = create(
  sessions[0],
  "幫我規劃 Orbit 的工作台首頁，讓團隊一打開就知道今天該做什麼。",
  2048,
  "a48f2e91-demo",
  exampleTime,
)
const at = (n: number) => new Date(+exampleTime + n).toISOString()
begin(seed, at(180))
delta(seed, "建議以「今天要做什麼」為主線，把首頁分成三個區塊。", at(850))
delta(seed, "\n待辦事項放在最前面，接著是專案進度和團隊動態。", at(1450))
delta(seed, "\n第一版可以先做「我的待辦」，串接指派與截止日期，再逐步加入其他區塊。", at(2730))
finish(seed, at(3260))

function schedule() {
  if (gate() || runs.some((r) => r.state === "running")) return
  const run = runs.filter((r) => r.state === "queued" && (!overrun || r.profile_id === "mock")).at(-1)
  if (!run) return
  begin(run)
  const parts = [...("Mock · " + run.prompt)]
  const timer = setInterval(() => {
    if (run.state !== "running") {
      clearInterval(timer)
      return
    }
    if (gate()) return
    if (parts.length && [...run.output].length < run.max_output_tokens) {
      delta(
        run,
        parts
          .splice(0, Math.min(Math.ceil(parts.length / 12), run.max_output_tokens - [...run.output].length))
          .join(""),
      )
    } else {
      clearInterval(timer)
      if (parts.length) run.error_code = "output_limit"
      finish(run)
      schedule()
    }
  }, 85)
}
// The browser demo stores only synthetic grant metadata, never pasted text.
type DemoGrant = { grant_id: string; capability: string; expires_at: string; session_id: string }
const grants: DemoGrant[] = []
const audit: { session_id: string; event: string; at: string; seq: number; actor: string; data: object }[] =
  []
type Params = Partial<Caps> & {
  grant_id?: string
  capability?: string
  ttl_seconds?: number
  before_seq?: number
  profile_id?: string
  limit_usd_micro?: number
  actual_usd_micro?: number
  evidence_ref?: string
  project_id?: string
  session_id?: string
  run_id?: string
  name?: string
  prompt?: string
  max_active?: number
  max_output_tokens?: number
  cursor?: string
  limit?: number
}
export function call(method: string, p: Params, id: string): unknown {
  if (receipts.has(id)) return receipts.get(id)
  const project = projects.find((x) => x.project_id === p.project_id)
  const session = sessions.find((s) => s.project_id === p.project_id && s.session_id === p.session_id)
  const save = (v: unknown) => {
    receipts.set(id, v)
    return v
  }
  const log = (event: string, g: DemoGrant) =>
    audit.unshift({
      session_id: g.session_id,
      event,
      at: new Date().toISOString(),
      seq: audit.length + 1,
      actor: "owner",
      data: { grant_id: g.grant_id, capability: g.capability },
    })
  switch (method) {
    case "tool.list":
      return {
        items: grants.filter(
          (g) =>
            g.session_id === session?.session_id &&
            !project?.archived &&
            Date.parse(g.expires_at) > Date.now(),
        ),
        next_cursor: null,
      }
    case "tool.history": {
      const rows = audit.filter(
        (e) => e.session_id === session?.session_id && e.seq < (p.before_seq ?? Infinity),
      )
      return { items: rows.slice(0, 20), next_before_seq: rows.length > 20 ? rows[19].seq : null }
    }
    case "tool.grant": {
      if (!session || project?.archived) throw Error("not_found")
      const g = {
        grant_id: id,
        capability: p.capability!,
        expires_at: new Date(Date.now() + p.ttl_seconds! * 1000).toISOString(),
        session_id: session.session_id,
      }
      grants.push(g)
      log("tool.granted", g)
      return save(g)
    }
    case "tool.revoke":
    case "tool.invoke": {
      const g = grants.find((g) => g.grant_id === p.grant_id && g.session_id === session?.session_id)
      if (!g) throw Error("tool_denied")
      if (method === "tool.revoke") {
        grants.splice(grants.indexOf(g), 1)
        log("tool.revoked", g)
        return save(g)
      }
      if (status.paused || g.capability !== "cost.quote" || Date.parse(g.expires_at) <= Date.now())
        throw Error("tool_denied")
      log("tool.completed", g)
      return save({ quoted_usd_micro: 70 })
    }
    case "project.list":
      return { items: [...projects], next_cursor: null }
    case "project.create": {
      const item = { project_id: id, name: p.name!, archived: false }
      projects.push(item)
      return save(item)
    }
    case "project.archive":
      project!.archived = true
      return save({ ...project })
    case "session.list":
      return { items: sessions.filter((s) => s.project_id === p.project_id), next_cursor: null }
    case "session.create": {
      const item = { project_id: p.project_id!, session_id: id, title: null }
      sessions.unshift(item)
      return save(item)
    }
    case "run.list": {
      const list = runs.filter((r) => r.session_id === session?.session_id)
      const start = p.cursor ? list.findIndex((x) => x.run_id === p.cursor) + 1 : 0
      const items = list.slice(start, start + (p.limit ?? 20))
      return { items, next_cursor: start + items.length < list.length ? items.at(-1)?.run_id : null }
    }
    case "run.get":
      return { ...runs.find((r) => r.project_id === p.project_id && r.run_id === p.run_id) }
    case "run.estimate":
    case "run.start": {
      if (!session || project?.archived) throw Error("not_found")
      const input = snapshot(session.session_id, p.prompt!, p.max_output_tokens!)
      const reserved =
        p.profile_id === "mock-metered" ? Math.ceil([...input].length / 4) + p.max_output_tokens! : 0
      if (method === "run.estimate") return { reserved_usd_micro: reserved }
      if (status.paused) throw Error("paused")
      if (reserved && overrun) throw Error("reconciliation_required")
      if (reserved > control().budget.available) throw Error("budget_exceeded")
      session.title ??= p.prompt!.slice(0, 40)
      const r = create(session, p.prompt!, p.max_output_tokens!, id)
      if (reserved) {
        r.profile_id = "mock-metered"
        r.snapshot = input
        r.input_bytes = size(input)
        r.usage.reserved = reserved
      }
      schedule()
      return save({ run_id: r.run_id })
    }
    case "run.cancel":
      cancel(runs.find((r) => r.run_id === p.run_id && r.project_id === p.project_id)!)
      schedule()
      return save({})
    case "system.pause":
      status.paused = true
      runs.forEach(cancel)
      return save({ ...status })
    case "system.resume":
      status.paused = false
      schedule()
      return save({ ...status })
    case "system.status":
      return control()
    case "usage.resolve": {
      const r = runs.find((r) => r.run_id === p.run_id && r.usage.status === "pending")
      if (!r || !p.evidence_ref?.trim() || (r.profile_id === "mock" && p.actual_usd_micro !== 0))
        throw Error("invalid_request")
      r.usage.status = "settled"
      r.usage.actual = p.actual_usd_micro!
      overrun ||= r.usage.actual > r.usage.reserved
      append(r, "usage.resolved")
      return save({})
    }
    case "limits.set": {
      const { spent, held } = control().budget
      if (p.limit_usd_micro! < spent + held) throw Error("budget_exceeded")
      cap = p.limit_usd_micro!
      overrun = false
      for (const key of ["cpu_percent", "ram_mib", "gpu_percent"] as const)
        if (p[key] !== undefined) limits[key] = p[key]
      status.max_active = p.max_active!
      schedule()
      return save({ ...status })
    }
    case "mock.status":
      return { ...status }
    default:
      throw Error("invalid_request")
  }
}
export function watch(id: string, after: number, receive: (e: RunEvent) => void) {
  const handle = (e: RunEvent) => {
    if (e.run_id === id && e.seq > after) receive(e)
  }
  runs.find((r) => r.run_id === id)?.events.forEach(handle)
  listeners.add(handle)
  return () => {
    listeners.delete(handle)
  }
}
export function read(project: string, id: string, field: string) {
  const r = runs.find((x) => x.run_id === id && x.project_id === project)!
  return field === "output" ? r.output : r.snapshot
}
