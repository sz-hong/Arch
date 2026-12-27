// The OS filter, not vm, is the security boundary. The script never evaluates
// project code in the trusted bootstrap. Only JSON text crosses the vm boundary.
const fs = require("node:fs")
const vm = require("node:vm")
const { stripTypeScriptTypes } = require("node:module")
if (process.getuid() === 0 || process.versions.node.split(".")[0] !== "24") process.exit(70)
const ts = process.argv[2] === "ts"
const react = process.argv[2] === "react"
const renderer = react ? fs.readFileSync(process.argv[3], "utf8") : ""
if (ts) stripTypeScriptTypes("let x: number = 1")
const guard = { exports: {} }
process.dlopen(guard, process.argv[1])
const finish = (data) => {
  const result = Buffer.from(JSON.stringify(data))
  for (let at = 0; at < result.length; ) at += fs.writeSync(1, result, at)
  guard.exports()
}
const payload = JSON.parse(fs.readFileSync(0, "utf8"))
const context = vm.createContext(Object.create(null), { codeGeneration: { strings: false, wasm: false } })
let stage = "compile",
  current
try {
  if (react) {
    vm.runInContext("globalThis.setTimeout=()=>0;globalThis.clearTimeout=()=>{};" + renderer, context)
    context.withClasses = payload.classes
  }
  vm.runInContext(
    `
    const factories = new Map(), loaded = new Map()
    function require(name) {
      if (typeof ArchRenderer !== "undefined") {
        if (!name.startsWith("./")) return ArchRenderer.dependency(name,withClasses)
        name = name.slice(2)
      }
      if (!factories.has(name)) throw new Error("undeclared module")
      if (!loaded.has(name)) {
        const module = {exports:{}}
        loaded.set(name,module)
        factories.get(name)(module,module.exports,require)
      }
      return loaded.get(name).exports
    }
  `,
    context,
  )
  for (const mod of payload.modules) {
    current = mod.name
    const source = react
      ? context.ArchRenderer.compile(mod.source)
      : ts
        ? stripTypeScriptTypes(mod.source)
        : mod.source
    const fn = vm.compileFunction('"use strict";\n' + source, ["module", "exports", "require"], {
      parsingContext: context,
      filename: "arch/" + mod.name,
      lineOffset: -1,
    })
    context.factory = fn
    vm.runInContext(
      "factories.set(" + JSON.stringify(mod.name) + ",factory);delete globalThis.factory",
      context,
    )
  }
  stage = "runtime"
  current = payload.entry
  context.raw = JSON.stringify(payload.inputs)
  context.entry = payload.entry
  const value = vm.runInContext(
    `
    const run = typeof ArchRenderer === "undefined" ? require(entry).run :
      (actions) => ArchRenderer.render(require("./"+entry).default,actions)
    const values = JSON.parse(raw).map(args=>run(...args))
    JSON.stringify(values,(_,v)=>{
      if (v === undefined || typeof v === 'function' || typeof v === 'symbol' ||
          (typeof v === 'number' && !Number.isFinite(v)) || v instanceof Promise) throw new Error()
      return v
    })`,
    context,
  )
  finish({ values: JSON.parse(value) })
} catch (error) {
  const stack = String(error?.stack ?? "").slice(0, 4096)
  const match = /arch\/([A-Za-z0-9_]+):(\d+)/.exec(stack)
  finish({
    error: stage,
    module: match?.[1] ?? current,
    line: Number(match?.[2] ?? error?.loc?.start?.line ?? error?.loc?.line ?? 0),
  })
}
