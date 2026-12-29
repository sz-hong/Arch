import assert from "node:assert/strict"
import test from "node:test"
import { workflowSummary } from "../src/workflowOutput.ts"

const echo = (feedback: unknown, prior: unknown) =>
  "Mock · " + JSON.stringify({
    goal: "驗證訂單", stage: "交付", role: "研發工程師", objective: "提供步驟",
    acceptance: "可重現", task: "internal", project: "internal", department: "internal", feedback, prior,
  })

test("summarizes the workflow echo without internal identifiers", () => {
  const rows = workflowSummary(echo("correct: 補上步驟", [{ run: "internal" }]))
  assert.ok(rows)
  assert.equal(Object.fromEntries(rows)["回饋"], "修正要求：補上步驟")
  assert.equal(Object.fromEntries(rows)["先前成果"], "已引用 1 個階段檢查點")
  assert.doesNotMatch(JSON.stringify(rows), /internal/)
  assert.equal(workflowSummary(echo(null, []))?.length, 5)
})

test("keeps plain text, unrelated JSON and invalid echoes verbatim", () => {
  for (const text of ["文字", "{}", "Mock · {", "Mock · null", echo({}, []), echo(null, [null])])
    assert.equal(workflowSummary(text), null)
})
