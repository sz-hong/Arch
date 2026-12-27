// Run the exported Pages module against the real loopback Render-mode binary.
// Never contact an external service or forward the test credentials elsewhere.
import assert from "node:assert/strict"
import http from "node:http"
import { pathToFileURL } from "node:url"

const { onRequest } = await import(pathToFileURL("functions/api/[[path]].js"))
const host = "mori-test.onrender.com"
const site = "mori-test.pages.dev"
const origin = "https://" + site
const env = { SHOP_SITE_HOST: site, SHOP_API_HOST: host, SHOP_PROXY_KEY: process.env.SHOP_PROXY_KEY }
const port = Number(process.argv[2])
assert.ok(port > 0 && port <= 65535)

async function call(path, { data, token, status = 200, headers = {}, config = {} } = {}) {
  const request = new Request(origin + "/api/" + path, {
    method: data == null ? "GET" : "POST",
    headers: {
      Origin: origin, "Content-Type": "application/json",
      "X-Shop-Proxy": "client-spoof", Cookie: "ignore=me",
      ...(token && { Authorization: "Bearer " + token }), ...headers,
    },
    body: data == null ? undefined : JSON.stringify(data),
  })
  const reply = await onRequest({ request, env: { ...env, ...config } })
  assert.equal(reply.status, status, path)
  assert.equal(reply.headers.get("cache-control"), "no-store")
  for (const name of ["location", "x-shop-proxy", "set-cookie"]) assert.equal(reply.headers.has(name), false)
  return reply.json()
}

let calls = 0
globalThis.fetch = async () => {
  calls++
  return Response.redirect("https://invalid.example", 307)
}
const data = { code: "bad" }
await call("login", { data, status: 403, headers: { Origin: "https://other.example" } })
await call("login", { data, status: 415, headers: { "Content-Type": "text/plain" } })
await call("login", { data: { code: "訂".repeat(3000) }, status: 413 })
await call("login", { data, status: 403, config: { SHOP_SITE_HOST: "other.pages.dev" } })
await call("login", { data, status: 503, config: { SHOP_API_HOST: "evil.example/#.onrender.com" } })
await call("login", { data, status: 503, config: { SHOP_PROXY_KEY: "" } })
await call("healthz", { status: 404 })
await call("orders?buyer=guest", { status: 404 })
await call("status", { status: 404 })
assert.equal(calls, 0)
await call("login", { data, status: 502 })
assert.equal(calls, 1)

globalThis.fetch = async (url, { method, headers, body, redirect }) => {
  const target = new URL(url)
  assert.equal(target.origin, "https://" + host)
  assert.equal(redirect, "manual")
  assert.equal(headers.has("cookie"), false)
  assert.equal(headers.get("x-shop-proxy"), env.SHOP_PROXY_KEY)
  if (body) headers.set("Content-Length", String(body.length))
  headers.set("Host", host)
  return new Promise((resolve, reject) => {
    const req = http.request({
      hostname: "127.0.0.1", port, path: target.pathname, method, headers: Object.fromEntries(headers),
    }, (res) => {
      resolve(new Response(res, { status: res.statusCode, headers: res.headers }))
    })
    req.on("error", reject)
    req.end(body)
  })
}
const login = async (role) => (await call("login", { data: { code: process.env["SHOP_" + role + "_KEY"] } })).token
const a = await login("CUSTOMER")
const b = await login("GUEST")
const admin = await login("MANAGER")
await call("orders", { status: 401 })
await call("menu", { token: a })
const order = { token: a, data: { nonce: "pages-end-to-end", cart: { latte: 2 } } }
const first = await call("orders", order)
assert.ok(first.id)
assert.deepEqual(await call("orders", order), first)
assert.equal((await call("orders", { token: b })).orders.some(o => o.id === first.id), false)
const move = { id: first.id, revision: 1, state: "preparing" }
for (const token of [a, b]) await call("status", { data: move, token, status: 403 })
await call("status", { data: move, token: admin })
assert.equal((await call("orders", { token: a })).orders.find(o => o.id === first.id).state, "preparing")
await call("logout", { token: a, data: {} })
await call("orders", { token: a, status: 401 })
console.log("Exported Pages function -> local Render-mode HTTP -> PostgreSQL OK")
