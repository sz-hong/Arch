"use strict"
const form = document.querySelector("form")
const screenArea = document.querySelector("section")
const brand = document.querySelector("#brand")
const nav = document.querySelector("nav")
const alertBox = document.querySelector('[role="alert"]')
let token = "",
  account = "",
  catalog,
  basket = new Map(),
  nonce = "",
  busy = false
const labels = { customer: "顧客 A", guest: "顧客 B", manager: "門市管理員" }
const states = {
  pending: "待接單",
  preparing: "製作中",
  ready: "待取餐",
  completed: "已完成",
  cancelled: "已取消",
}
const next = {
  pending: ["開始製作", "preparing"],
  preparing: ["標記待取餐", "ready"],
  ready: ["完成訂單", "completed"],
}
const money = (n) => "NT$ " + n.toLocaleString("en-US")
function el(tag, text, cls) {
  const element = document.createElement(tag)
  if (text != null) element.textContent = text
  if (cls) element.className = cls
  return element
}
function row(...nodes) {
  const box = el("div", null, "line")
  box.append(...nodes)
  return box
}
function button(text, action, cls, label) {
  const b = el("button", text, cls)
  b.type = "button"
  if (label) b.setAttribute("aria-label", label)
  b.onclick = () => run(action)
  return b
}
async function run(action) {
  if (busy) return
  busy = true
  alertBox.textContent = ""
  try {
    await action()
  } catch (e) {
    const feedback = {
      401: "登入碼無效或身分已過期，請重新登入。",
      403: "此身分無權操作。",
      409: "訂單已更新，請重新整理。",
      422: "請核對品項和數量。",
      429: "請稍後重試。",
    }
    alertBox.textContent = feedback[e.status] ?? "連線失敗，請檢查服務狀態後重試。"
  } finally {
    busy = false
  }
}
async function api(path, data) {
  const response = await fetch("./api/" + path, {
    method: data ? "POST" : "GET",
    cache: "no-store",
    credentials: "omit",
    headers: { "Content-Type": "application/json", ...(token ? { Authorization: "Bearer " + token } : {}) },
    body: data ? JSON.stringify(data) : undefined,
  })
  if (!response.ok) {
    if (response.status === 401) reset()
    throw { status: response.status }
  }
  return response.json()
}
function reset() {
  token = ""
  account = ""
  catalog = null
  basket.clear()
  nonce = ""
  nav.replaceChildren()
  screenArea.replaceChildren()
  screenArea.hidden = true
  form.hidden = false
  form.reset()
}
async function logout() {
  try {
    if (token) await api("logout", {})
  } finally {
    reset()
  }
}
async function login(code) {
  if (token) await logout()
  const session = await api("login", { code })
  token = session.token
  account = session.account
  catalog = await api("menu")
  brand.textContent = catalog.name
  form.hidden = true
  form.reset()
  screenArea.hidden = false
  nav.replaceChildren(el("span", labels[account], "muted"))
  if (account !== "manager") nav.append(button("菜單", shop), button("我的訂單", orders))
  nav.append(button("登出", logout))
  if (account === "manager") await orders()
  else shop()
}
form.onsubmit = (e) => {
  e.preventDefault()
  const code = form.querySelector("input").value
  form.reset()
  run(() => login(code))
}
window.addEventListener("message", (event) => {
  if (
    parent !== window &&
    event.source === parent &&
    event.data?.type === "orders.ticket" &&
    typeof event.data.code === "string" &&
    event.data.code.length === 48
  )
    run(() => login(event.data.code))
})
function quantity(item, delta) {
  const count = (basket.get(item.id) || 0) + delta
  if (count > 20) return
  if (count > 0) basket.set(item.id, count)
  else basket.delete(item.id)
  nonce = crypto.randomUUID()
  shop()
}
function shop() {
  const layout = el("div", null, "layout"),
    main = el("div"),
    grid = el("div", null, "grid"),
    cart = el("aside")
  screenArea.replaceChildren(el("small", "ORDER ONLINE　/　TAKEAWAY"), el("h1", "今日特選"), layout)
  layout.append(main, cart)
  main.append(grid)
  cart.append(el("h2", "購物袋"), el("p", catalog.pickup, "muted"))
  let total = 0
  for (const item of catalog.menu) {
    const card = el("article"),
      photo = el("div", null, "photo " + item.color),
      cup = el("div", null, "cup"),
      detail = el("div", null, "detail")
    cup.append(el("i", catalog.name.slice(0, 1) + "."))
    photo.append(cup)
    const qty = basket.get(item.id) || 0
    const add = button("＋", () => quantity(item, 1), "", "加入" + item.name)
    add.disabled = qty >= 20
    detail.append(el("small", item.label), el("h3", item.name), row(el("b", money(item.price)), add))
    card.append(photo, detail)
    grid.append(card)
    if (!qty) continue
    const line = el("div", null, "item")
    const step = row(
      button("−", () => quantity(item, -1), "", "減少" + item.name),
      el("b", qty),
      button("＋", () => quantity(item, 1), "", "增加" + item.name),
    )
    line.append(el("b", item.name), row(step, el("span", money(item.price * qty))))
    cart.append(line)
    total += item.price * qty
  }
  if (!total) cart.append(el("p", "選擇飲品加入購物袋。", "item muted"))
  const footer = el("footer", null, "line")
  footer.append(el("span", "合計"), el("strong", money(total)))
  const submit = button(
    "送出訂單",
    async () => {
      await api("orders", { nonce, cart: Object.fromEntries(basket) })
      basket.clear()
      nonce = ""
      shop()
      await orders()
    },
    "solid",
  )
  submit.disabled = !total
  cart.append(footer, submit)
}
async function orders() {
  const { orders: list } = await api("orders")
  const manager = account === "manager"
  screenArea.replaceChildren(
    el("small", manager ? "MANAGEMENT　/　最近 50 筆" : "MY ORDERS　/　最近 50 筆"),
    row(el("h1", manager ? "門市訂單" : "我的訂單"), button("重新整理", orders)),
  )
  if (manager) {
    const board = el("div", null, "board")
    for (const state of ["pending", "preparing", "ready"]) {
      const box = el("div", states[state])
      box.append(el("strong", list.filter((o) => o.state === state).length))
      board.append(box)
    }
    screenArea.append(board)
  }
  if (!list.length) screenArea.append(el("p", "還沒有訂單。"))
  for (const o of list) {
    const card = el("div", null, "order")
    card.append(
      row(
        el("h3", "#" + String(o.id).padStart(4, "0") + "　" + labels[o.buyer]),
        el("span", states[o.state], "status " + o.state),
      ),
      el("p", o.items.map((item) => item.name + " × " + item.quantity).join("　/　")),
    )
    const footer = el("footer", null, "line")
    footer.append(el("b", money(o.total)), el("span", new Date(o.created_at).toLocaleString("zh-TW")))
    const move = async (state) => {
      await api("status", { id: o.id, revision: o.revision, state })
      await orders()
    }
    if (manager && o.state === "pending") {
      const cancel = button("取消訂單", () => {
        cancel.replaceWith(button("確認取消", () => move("cancelled")), button("保留", orders))
      })
      footer.append(cancel)
    }
    if (manager && next[o.state])
      footer.append(button(next[o.state][0], () => move(next[o.state][1]), "solid"))
    card.append(footer)
    screenArea.append(card)
  }
}
