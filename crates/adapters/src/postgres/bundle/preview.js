// Only this trusted renderer runs in the browser. Manifest text and responses
// are never interpreted as markup, URLs, event handlers or script.
const form = document.querySelector("form")
const result = document.querySelector("output")
function element(tag, value) {
  const el = document.createElement(tag)
  el.textContent = value
  return el
}
async function start() {
  const { web, runtime } = await (await fetch("./config")).json()
  document.querySelector("#runtime").textContent = "本機預覽 · " + runtime
  document.querySelector("h1").textContent = web?.title ?? "JSON 試用"
  document.querySelector("p").textContent = web?.description ?? "請輸入 JSON 物件，勿填入敏感資料。"
  const fields = (web?.fields ?? [{ label: "JSON", value: "{}" }]).map((field) => {
    const label = element("label", field.label)
    const input = document.createElement(web ? "input" : "textarea")
    if (typeof field.value === "number") {
      input.type = "number"
      input.step = "any"
    }
    input.required = true
    input.value = field.value
    label.append(input)
    form.append(label)
    return { key: field.key, input }
  })
  const submit = element("button", web?.submit ?? "執行")
  form.append(submit)
  form.addEventListener("input", () => result.replaceChildren())
  form.onsubmit = async (event) => {
    event.preventDefault()
    if (submit.disabled) return
    submit.disabled = true
    for (const { input } of fields) input.readOnly = true
    result.textContent = "計算中…"
    try {
      const body = web
        ? JSON.stringify(
            Object.fromEntries(
              fields.map(({ key, input }) => [
                key,
                input.type === "number" ? input.valueAsNumber : input.value,
              ]),
            ),
          )
        : fields[0].input.value
      const response = await fetch("./run", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body,
      })
      if (response.status === 429) {
        result.textContent = "執行名額使用中，請稍後再試。"
        return
      }
      if (!response.ok) {
        result.textContent = "無法執行，請檢查輸入與版本。"
        return
      }
      const { value } = await response.json()
      result.replaceChildren()
      if (
        value &&
        typeof value === "object" &&
        !Array.isArray(value) &&
        Object.keys(value).length &&
        Object.values(value).every((v) => typeof v === "string" || typeof v === "number")
      ) {
        const rows = Object.entries(value)
        rows.sort(([a], [b]) => Number(a === web?.highlight) - Number(b === web?.highlight))
        for (const [key, v] of rows) {
          const row = element("div", key)
          if (key === web?.highlight) row.className = "highlight"
          row.append(element("strong", v))
          result.append(row)
        }
      } else result.append(element("pre", JSON.stringify(value, null, 2)))
    } catch {
      result.textContent = "連線已中斷，請回 Studio 重新啟動。"
    } finally {
      for (const { input } of fields) input.readOnly = false
      submit.disabled = false
    }
  }
}
start().catch(() => {
  document.querySelector("h1").textContent = "預覽已停止"
})
