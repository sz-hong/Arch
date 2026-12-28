// Cloudflare Pages Function. Only the server knows the Render credential.
const routes = new Set([
  "POST /api/login", "POST /api/logout", "GET /api/menu",
  "GET /api/orders", "POST /api/orders", "POST /api/status",
])
const responseHeaders = {
  "Content-Type": "application/json; charset=utf-8",
  "Cache-Control": "no-store",
  "X-Content-Type-Options": "nosniff",
  "Content-Security-Policy": "default-src 'none'; frame-ancestors 'none'",
}
function error(status) {
  return new Response('{"error":"unavailable"}', { status, headers: responseHeaders })
}

async function boundedBody(stream) {
  if (!stream) return null
  const reader = stream.getReader()
  const bytes = new Uint8Array(8192)
  let used = 0
  for (;;) {
    const { done, value } = await reader.read()
    if (done) return used ? bytes.slice(0, used) : null
    if (used + value.length > bytes.length) {
      await reader.cancel()
      return null
    }
    bytes.set(value, used)
    used += value.length
  }
}

export async function onRequest({ request, env }) {
  const url = new URL(request.url)
  const { SHOP_SITE_HOST: site, SHOP_API_HOST: host, SHOP_PROXY_KEY: key } = env
  if (url.protocol !== "https:" || url.host !== site) return error(403)
  if (url.search || !routes.has(request.method + " " + url.pathname)) return error(404)
  if (typeof host !== "string" || !/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.onrender\.com$/.test(host)
      || typeof key !== "string" || !/^[a-fA-F0-9]{32,128}$/.test(key)) return error(503)
  const origin = "https://" + host
  const headers = new Headers({ "X-Shop-Proxy": key })
  const auth = request.headers.get("authorization")
  if (auth) {
    if (!/^Bearer [0-9a-f]{48}$/.test(auth)) return error(401)
    headers.set("Authorization", auth)
  }
  try {
    let body
    if (request.method === "POST") {
      if (request.headers.get("origin") !== url.origin) return error(403)
      if (request.headers.get("content-type") !== "application/json") return error(415)
      body = await boundedBody(request.body)
      if (!body) return error(413)
      headers.set("Origin", origin)
      headers.set("Content-Type", "application/json")
    }
    const reply = await fetch(origin + url.pathname, {
      method: request.method, headers, body, redirect: "manual", cache: "no-store",
      signal: AbortSignal.timeout(15000),
    })
    if (reply.status >= 300 && reply.status < 400 ||
        reply.headers.get("content-type")?.split(";")[0] !== "application/json") return error(502)
    return new Response(reply.body, { status: reply.status, headers: responseHeaders })
  } catch {
    return error(502)
  }
}
