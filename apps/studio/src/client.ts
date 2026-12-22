import { Channel, invoke, isTauri } from "@tauri-apps/api/core"
import { acceptEvent, parseHello, resultOf, type State, type RunEvent, type Scope } from "@arch/protocol"
import * as sample from "./sample"

export interface Project {
  project_id: string
  name: string
  archived: boolean
}
export interface Session extends Scope {
  employee?: { name: string; title: string; profile_id: string; ended: boolean }
  title: string | null
}
export type Resource = "cpu_percent" | "ram_mib" | "gpu_percent"
export type Caps = Record<Resource, number | null>
export interface Control {
  oversight_open?: number
  paused: boolean
  max_active: number
  period: string
  active_count: number
  queue_depth: number
  queue_reason: string | null
  ledger_mismatch: boolean
  overrun: boolean
  pending_count: number
  pending: { run_id: string; project: string; period: string; profile_id: string; reserved: number }[]
  budget: { limit_usd_micro: number; spent: number; held: number; available: number }
  limits: Caps
  enforcement: Record<Resource, "scheduler" | "unavailable">
  metrics: Caps & { total_mib: number | null; sampled_at: string | null }
}
export function money(micro: number) {
  return (
    "$" + Math.floor(micro / 1000000).toLocaleString("en-US") + "." + String(micro % 1000000).padStart(6, "0")
  )
}
const reasons: Record<string, string> = {
  paused: "公司已暫停",
  slots_disabled: "執行名額為零",
  busy: "等待執行名額",
  cpu_pressure: "CPU 負載過高",
  memory_pressure: "記憶體不足",
  gpu_pressure: "GPU 負載過高",
  cpu_limit: "達 CPU 上限",
  ram_limit: "達記憶體上限",
  gpu_limit: "達 GPU 上限",
  cpu_unavailable: "無法量測 CPU",
  ram_unavailable: "無法量測記憶體",
  gpu_unavailable: "無法量測 GPU",
  reconciliation_required: "計費任務需先對帳",
}
export function reason(code: string) {
  return reasons[code] ?? code
}
export interface Page<T> {
  items: T[]
  next_cursor: string | null
}
export interface Summary {
  run_id: string
  state: State
  created_at: string
}
export interface Profile {
  profile_id: string
  model: string
  origin: string
  disabled: boolean
  kind: string
  limits: {
    context_tokens: number
    max_output_tokens: number
    input_micro_per_million: number
    output_micro_per_million: number
    price_version: string
  }
}
export interface AgentPlan {
  grant_id: string
  allow_quote_result: true
  max_steps: number
  max_total_tokens: number
  max_cost_usd_micro: number
  timeout_seconds: number
}
export function runContext(omitHistory: boolean, agent?: AgentPlan, memory?: string[]) {
  if (memory?.length) return { context: { memory_ids: memory } }
  if (!omitHistory && !agent) return {}
  return { context: { ...(omitHistory ? { history_turns: 0 } : {}), ...(agent ? { agent } : {}) } }
}
export interface ContextPlan {
  release_id?: number
  counter: "utf8_estimate" | "mock_scalar"
  window_tokens: number
  input_units: number
  before_units: number
  output_tokens: number
  framing_tokens: number
  margin_tokens: number
  remaining_tokens: number
  kept: number
  folded: number
  omitted: number
  more_history: boolean
  local_only: boolean
  history: { run_id: string; reason: string; sha256?: string }[]
  attachments: { kind: string }[]
}
interface AgentStep {
  step: number
  operation_id: string
  input_tokens: number | null
  output_tokens: number | null
  cost_usd_micro: number | null
  decision: {
    kind: "tool" | "answer" | "stopped"
    reported_model: string | null
    error?: string
    quoted_usd_micro?: number
    args?: {
      input_tokens: number
      output_tokens: number
      input_micro_per_million: number
      output_micro_per_million: number
    }
  } | null
}
export interface Run extends Summary {
  agent_steps?: AgentStep[]
  context?: ContextPlan | null
  model?: string
  provider?: { reported_model: string | null; price_version: string; received_done: boolean }
  prompt: string
  output: string
  profile_id: string
  max_output_tokens: number
  error_code: string | null
  usage: {
    reserved: number
    input_tokens: number | null
    output_tokens: number | null
    status: string
    actual: number | null
  }
  input_bytes: number
  output_bytes: number
  last_seq: number
}
export const demo = !isTauri()
export const active = (r?: Summary) => !!r && ["queued", "running", "cancelling"].includes(r.state)
export const bytes = (s: string) => new TextEncoder().encode(s).length
export const uid = () =>
  crypto.randomUUID?.() ??
  Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("")
export async function call<T>(method: string, params: object = {}, id: string = uid()): Promise<T> {
  if (demo) return sample.call(method, params, id) as T
  return resultOf<T>(id, await invoke("studio_call", { method, params, id }))
}
export async function hello() {
  return demo ? "0.1.0" : parseHello(await invoke("core_hello")).core_version
}

export async function read(
  project_id: string,
  run_id: string,
  field: "input_snapshot" | "output",
  previous = "",
  until = Infinity,
) {
  if (demo) return sample.read(project_id, run_id, field)
  let offset = bytes(previous)
  while (offset < until) {
    const chunk = await call<{ text: string; next_offset: number; eof: boolean }>("run.read", {
      project_id,
      run_id,
      field,
      offset,
    })
    if (
      chunk.next_offset !== offset + bytes(chunk.text) ||
      (!chunk.text && !chunk.eof) ||
      chunk.next_offset > 262144
    )
      throw Error("invalid_response")
    previous += chunk.text
    offset = chunk.next_offset
    if (chunk.eof) break
  }
  return previous
}
export async function hydrate(project_id: string, summary: Summary, previous = ""): Promise<Run> {
  const info = await call<Run>("run.get", { project_id, run_id: summary.run_id })
  if (info.run_id !== summary.run_id) throw Error("invalid_response")
  const output = await read(project_id, info.run_id, "output", previous, info.output_bytes)
  return { ...summary, ...info, output }
}
export function watch(
  project_id: string,
  run_id: string,
  after_seq: number,
  receive: (e: RunEvent) => void,
  fail: (e: unknown) => void,
) {
  if (demo) return sample.watch(run_id, after_seq, receive)
  const id = uid()
  let stopped = false,
    last = after_seq
  const events = new Channel<RunEvent & { id?: string }>()
  events.onmessage = (frame) => {
    if (stopped) return
    if (frame.id) {
      try {
        resultOf(id, frame)
      } catch (e) {
        fail(e)
      }
    } else if (acceptEvent(run_id, last, frame)) {
      last = frame.seq
      receive(frame)
    }
  }
  void invoke("studio_watch", { params: { project_id, run_id, after_seq }, id, events }).catch((e) => {
    if (!stopped) fail(e)
  })
  return () => {
    stopped = true
    void invoke("studio_detach", { id }).catch(() => {})
  }
}
