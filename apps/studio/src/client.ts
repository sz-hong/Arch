import { Channel, invoke, isTauri } from "@tauri-apps/api/core"
import { acceptEvent, parseHello, resultOf, type State, type RunEvent, type Scope } from "@arch/protocol"
import * as sample from "./sample"

export interface Project {
  project_id: string
  name: string
  archived: boolean
}
export interface Session extends Scope {
  title: string | null
}
export interface Control {
  paused: boolean
  max_active: number
  period: string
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
export interface Run extends Summary {
  prompt: string
  output: string
  profile_id: string
  max_output_tokens: number
  error_code: string | null
  usage: { input_tokens: number | null; output_tokens: number | null; status: string; actual: number | null }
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
