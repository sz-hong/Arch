import request from "./hello.json" with { type: "json" }
import sample from "./reply.json" with { type: "json" }

export { request, sample }

export function parseProbe(input: string, version = request.v) {
  const reply = JSON.parse(input)
  const result = reply?.result
  if (reply?.id !== request.id || reply.v !== version || "error" in reply) {
    throw new Error("Invalid system.hello envelope")
  }
  return parseHello(result, version)
}

export type Hello = { version: number; core_version: string; paused: boolean; capabilities: string[] }

export function parseHello(input: unknown, version = request.v): Hello {
  const result = input as Partial<Hello> | null
  if (
    result?.version !== version ||
    typeof result.core_version !== "string" ||
    typeof result.paused !== "boolean" ||
    !Array.isArray(result.capabilities) ||
    !result.capabilities.every((entry: unknown) => typeof entry === "string")
  ) {
    throw new Error("Invalid system.hello response")
  }
  return result as Hello
}

export type State = "queued" | "running" | "cancelling" | "cancelled" | "failed" | "interrupted" | "completed"
export interface RunEvent {
  v: number
  run_id: string
  seq: number
  event: string
  at: string
  data: { offset?: number; end_offset?: number }
}
export type Scope = { project_id: string; session_id: string }

export function scopeKey(scope: Scope) {
  return JSON.stringify([scope.project_id, scope.session_id])
}

export function acceptEvent(runId: string, after: number, frame: RunEvent) {
  return (
    frame.v === 1 &&
    frame.run_id === runId &&
    Number.isSafeInteger(frame.seq) &&
    frame.seq > after &&
    typeof frame.event === "string" &&
    (frame.event.startsWith("run.") || frame.event === "usage.resolved") &&
    Number.isFinite(Date.parse(frame.at))
  )
}

export function canSubmit(event: {
  key: string
  ctrlKey: boolean
  metaKey: boolean
  isComposing: boolean
  keyCode: number
}) {
  return (
    event.key === "Enter" && (event.ctrlKey || event.metaKey) && !event.isComposing && event.keyCode !== 229
  )
}

export function resultOf<T>(id: string, frame: unknown): T {
  const reply = frame as { v: number; id: string; result?: T; error?: { code: string } }
  if (!reply || reply.v !== 1 || reply.id !== id || "result" in reply === "error" in reply)
    throw Error("invalid_response")
  if (reply.error) throw Error(reply.error.code)
  return reply.result as T
}
