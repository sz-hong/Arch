import { invoke } from "@tauri-apps/api/core"
import { useState } from "react"

export function Updates() {
  const [pending, setPending] = useState(false)
  const [message, setMessage] = useState("")
  const [url, setUrl] = useState("")
  async function check() {
    setPending(true)
    setUrl("")
    setMessage("")
    try {
      const { current, next } = await invoke<{ current: string; next: string | null }>("check_updates")
      setMessage(next ? `目前 v${current}，可更新至 v${next}。請先備份公司資料並下載同格式的安裝檔，再按下方的「結束 Arch」，然後開啟安裝檔。` : `目前 v${current}。未找到較新的相容安裝檔。`)
      if (next) setUrl("https://github.com/sz-hong/Arch/releases/tag/v" + next)
    } catch {
      setMessage("無法取得 GitHub 發行資訊，請稍後再試。")
    } finally {
      setPending(false)
    }
  }
  return (
    <section>
      <div className="setting">
        <strong>Arch Studio</strong>
        <button disabled={pending} onClick={() => void check()}>{pending ? "檢查中…" : "透過 GitHub 檢查更新"}</button>
      </div>
      {message && <p role="status">{message}</p>}
      {url && <input aria-label="發行頁網址" readOnly value={url} onFocus={(e) => e.target.select()} />}
    </section>
  )
}
