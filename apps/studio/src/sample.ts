// Volatile browser-only fixture. Never mix these identifiers with a native workspace.
import type { Project, Session, Run } from "./client"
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
const listeners = new Set<(e: RunEvent) => void>()
const size = (s: string) => new TextEncoder().encode(s).length
const receipts = new Map<string, unknown>()
let seq = 120
function append(run: RecordRun, event: string, at = new Date().toISOString(), data: RunEvent["data"] = {}) {
  run.last_seq = ++seq
  const frame = { v: 1, run_id: run.run_id, event: "run." + event, seq, at, data }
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
    usage: { input_tokens: null, output_tokens: null, status: "held", actual: null },
  }
  runs.unshift(run)
  append(run, "queued", created_at)
  return run
}
function begin(run: RecordRun, at?: string) {
  run.state = "running"
  const prior = runs
    .filter((r) => r.session_id === run.session_id && r.state === "completed")
    .slice(0, 16)
    .reverse()
  run.snapshot = JSON.stringify([
    { role: "system", content: "Arch GM (mock)" },
    ...prior.flatMap((r) => [
      { role: "user", content: r.prompt },
      { role: "assistant", content: r.output },
    ]),
    { role: "user", content: run.prompt },
  ])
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
  run.state = "completed"
  run.usage = {
    actual: 0,
    status: "settled",
    input_tokens: [...run.snapshot].length,
    output_tokens: [...run.output].length,
  }
  append(run, "completed", at)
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
  if (status.paused || !status.max_active || runs.some((r) => r.state === "running")) return
  const run = runs.filter((r) => r.state === "queued").at(-1)
  if (!run) return
  begin(run)
  const parts = [...("Mock · " + run.prompt)]
  const timer = setInterval(() => {
    if (run.state !== "running") {
      clearInterval(timer)
      return
    }
    if (parts.length && [...run.output].length < run.max_output_tokens) {
      delta(
        run,
        parts
          .splice(0, Math.min(Math.ceil(parts.length / 12), run.max_output_tokens - [...run.output].length))
          .join(""),
      )
    } else {
      clearInterval(timer)
      if (parts.length) {
        run.state = "failed"
        run.error_code = "output_limit"
        run.usage.status = "settled"
        run.usage.actual = 0
        append(run, "failed")
      } else finish(run)
      schedule()
    }
  }, 85)
}
type Params = {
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
  switch (method) {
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
    case "run.start": {
      if (!session || project?.archived) throw Error("not_found")
      if (status.paused) throw Error("paused")
      session.title ??= p.prompt!.slice(0, 40)
      const r = create(session, p.prompt!, p.max_output_tokens!, id)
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
    case "limits.set":
      status.max_active = p.max_active!
      schedule()
      return save({ ...status })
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
