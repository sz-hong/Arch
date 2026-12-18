import test from "node:test"
import assert from "node:assert/strict"
import { parseHello, parseProbe, sample } from "./index.ts"

test("the shared reply matches the Studio decoder", () => {
  assert.deepEqual(parseProbe(JSON.stringify(sample)), sample.result)
})

test("reject mismatched or ambiguous replies", () => {
  for (const patch of [{ id: "other" }, { v: 2 }, { error: {} }, { result: {} }, { result: {...sample.result, paused: 1} }]) {
    assert.throws(() => parseProbe(JSON.stringify({ ...sample, ...patch })))
  }
})

test("native bridge checks negotiated version and capabilities", () => {
  assert.deepEqual(parseHello(sample.result), sample.result)
  assert.throws(() => parseHello({ ...sample.result, version: 2 }))
  assert.throws(() => parseHello({ ...sample.result, capabilities: [42] }))
})
