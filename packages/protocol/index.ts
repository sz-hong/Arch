import request from "./hello.json" with { type: "json" }
import sample from "./reply.json" with { type: "json" }

export { request, sample }

export function parseProbe(input: string, version = request.v) {
  const reply = JSON.parse(input)
  const result = reply?.result
  if (reply?.id !== request.id || reply.v !== version || "error" in reply ||
      result?.version !== version || typeof result.core_version !== "string" ||
      typeof result.paused !== "boolean" || !Array.isArray(result.capabilities) ||
      !result.capabilities.every((entry: unknown) => typeof entry === "string")) {
    throw new Error("Invalid system.hello response")
  }
  return result as { version: number; core_version: string; paused: boolean; capabilities: string[] }
}
