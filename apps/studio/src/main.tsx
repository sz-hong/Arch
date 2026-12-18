import { useEffect, useState } from "react"
import { createRoot } from "react-dom/client"
import { invoke, isTauri } from "@tauri-apps/api/core"
import { parseProbe, request, sample, parseHello, type Hello } from "@arch/protocol"
import "./style.css"

const example = JSON.stringify(sample, null, 2)

const errors: Record<string, string> = {
  unsupported_version: "協議版本不相容。請使用相容版本的 Core 和 Studio。",
  authentication_failed: "身分驗證失敗。請檢查目前帳號與本機目錄權限。",
  timeout: "等待 Core 逾時，請確認背景服務狀態後重試。",
  missing_core: "找不到 Core 執行檔。請確認桌面程式與 Core 位於相同目錄。",
}

function Desktop() {
  const [state, setState] = useState<"busy" | { message: string } | { hello: Hello; time: string }>("busy")
  async function connect() {
    setState("busy")
    try {
      const hello = parseHello(await invoke("core_hello"))
      setState({ hello, time: new Date().toLocaleTimeString() })
    } catch (error) {
      setState({ message: errors[String(error)] ?? "無法連線到 Core，請重新連線。" })
    }
  }
  useEffect(() => { void connect() }, [])
  return <main>
    <header><strong>Arch Studio</strong><span>本機服務</span></header>
    <section><h1>Core 連線</h1>
      <button disabled={state === "busy"} onClick={connect}>重新連線</button>
    </section>
    <div aria-live="polite">
      {state === "busy" ? <p>正在驗證本機服務…</p> :
        "message" in state ? <p role="alert">{state.message}</p> :
        <>
          <output>握手成功 · 最後檢查 {state.time}</output>
          <dl>
            <dt>Core 版本</dt><dd>{state.hello.core_version}</dd>
            <dt>協議版本</dt><dd>v{state.hello.version}</dd>
            <dt>任務派送</dt><dd>{state.hello.paused ? "已暫停" : "已啟用"}</dd>
          </dl>
          <p>目前僅提供連線檢查。關閉視窗後，Core 會繼續在背景執行。</p>
        </>}
    </div>
  </main>
}

function Offline() {
  const [text, setText] = useState(example)
  const version = request.v
  let status: string
  try {
    const result = parseProbe(text, version)
    status = `格式相符 · Core ${result.core_version} · Protocol v${version}`
  } catch {
    status = "無法驗證，請檢查 JSON、請求 ID 與協議版本。"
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

createRoot(document.getElementById("root")!).render(isTauri() ? <Desktop /> : <Offline />)
