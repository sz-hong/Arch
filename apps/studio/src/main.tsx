import { useEffect, useState } from "react"
import { createRoot } from "react-dom/client"
import { invoke, isTauri } from "@tauri-apps/api/core"
import { parseProbe, request, sample } from "@arch/protocol"
import "./style.css"

const example = JSON.stringify(sample, null, 2)

function Studio() {
  const [text, setText] = useState(example)
  const [version, setVersion] = useState<number | null>(isTauri() ? null : request.v)
  useEffect(() => {
    if (isTauri()) invoke<number>("protocol_version").then(setVersion).catch(() => setVersion(-1))
  }, [])
  let status = "正在讀取桌面協議版本…"
  if (version !== null) {
    if (version !== request.v) status = "桌面協議版本不相容或無法讀取"
    else {
      try {
        const result = parseProbe(text, version)
        status = `格式相符 · Core ${result.core_version} · Protocol v${version}`
      } catch {
        status = "無法驗證，請檢查 JSON、請求 ID 與協議版本。"
      }
    }
  }
  return <main>
    <header><strong>Arch Studio</strong><span>離線開發模式</span></header>
    <h1>協議檢查</h1>
    <p>這個畫面只比對本機資料，尚未連線到背景服務。可貼上以下指令的輸出，檢查握手回應。</p>
    <pre>cargo run --locked -q -p arch-core -- --probe</pre>
    <section><label htmlFor="reply">system.hello 回應</label>
      <button onClick={() => setText(example)}>還原範例</button></section>
    <textarea id="reply" value={text} spellCheck={false} onChange={event => setText(event.target.value)} />
    <output>{status}</output>
  </main>
}

createRoot(document.getElementById("root")!).render(<Studio />)
