import test from "node:test"
import assert from "node:assert/strict"
import { acceptEvent, scopeKey, canSubmit, resultOf } from "./index.ts"

test("draft keys require both identifiers and cannot collide on delimiters", () => {
  const key = scopeKey({ project_id: "a", session_id: "b:c" })
  assert.notEqual(key, scopeKey({ project_id: "a:b", session_id: "c" }))
  assert.notEqual(key, scopeKey({ project_id: "z", session_id: "b:c" }))
  assert.notEqual(key, scopeKey({ project_id: "a", session_id: "c" }))
})
test("global sequence gaps are allowed but stale and foreign frames are ignored", () => {
  const frame = { v: 1, run_id: "r", at: new Date().toISOString(), event: "run.delta", seq: 7, data: {} }
  assert.ok(acceptEvent("r", 2, frame))
  assert.ok(!acceptEvent("r", 7, frame) && !acceptEvent("r", 8, frame) && !acceptEvent("other", 0, frame))
  assert.throws(() => resultOf("a", { v: 1, id: "b", result: {} }))
  assert.throws(() => resultOf("a", { v: 1, id: "a", result: {}, error: {} }))
  assert.throws(() => resultOf("a", { v: 1, id: "a", error: { code: "paused" } }), /paused/)
})
test("never submit IME composition or unmodified enter", () => {
  const press = { key: "Enter", ctrlKey: true, metaKey: false, keyCode: 13, isComposing: false }
  assert.ok(canSubmit(press))
  assert.ok(!canSubmit({ ...press, isComposing: true }))
  assert.ok(!canSubmit({ ...press, keyCode: 229 }))
  assert.ok(!canSubmit({ ...press, ctrlKey: false }))
  assert.ok(canSubmit({ ...press, ctrlKey: false, metaKey: true }))
})
