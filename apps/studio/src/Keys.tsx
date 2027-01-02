import { invoke } from "@tauri-apps/api/core"
import { useState } from "react"
import { KeyRound } from "lucide-react"
import { demo } from "./client"

const failures: Record<string, string> = {
  invalid_credential: "金鑰格式不符。請確認沒有空白或換行，長度為 8 到 1024 個字元。",
  credential_missing: "沒有已儲存的金鑰。",
  vault_unavailable: "無法使用系統憑證庫。請先解鎖後再試一次。",
  window_unavailable: "無法開啟輸入視窗。請確認桌面環境正常後再試一次。",
  missing_core: "安裝不完整。請重新安裝 Arch。",
  busy: "已有一個輸入視窗開啟，請先完成或取消。",
}

interface Props {
  kind: "model" | "cloud" | "release"
  /** What the key is for. A model profile, or project, environment, provider and destination. */
  target: string[]
  disabled?: boolean
  /** A disabled model can only lose its key. */
  removeOnly?: boolean
  saved?: () => void
}

/** The key is typed into a system window and never passes through this page. */
export function Keys({ kind, target, disabled, removeOnly, saved }: Props) {
  const [busy, wait] = useState(false)
  const [confirm, ask] = useState(false)
  const [status, report] = useState("")
  async function manage(action: "bind" | "forget") {
    wait(true)
    ask(false)
    report("")
    try {
      const done = await invoke<boolean>("manage_key", { action, kind, target })
      if (action === "forget") report("已移除這台電腦上的金鑰")
      else report(done ? "已儲存至系統憑證庫，第一次使用時才會向供應商驗證" : "已取消")
      if (done && action === "bind") saved?.()
    } catch (code) {
      report(failures[String(code)] ?? "無法完成，請確認 Core 已連線後再試一次。")
    } finally {
      wait(false)
    }
  }
  const off = disabled || busy || demo
  return (
    <>
      <div className="resourceLine">
        {!removeOnly && (
          <button
            className={kind === "model" ? "primary" : ""}
            disabled={off}
            onClick={() => void manage("bind")}
          >
            <KeyRound />
            {busy ? "等待系統視窗…" : "綁定或更新金鑰"}
          </button>
        )}
        {confirm ? (
          <button className="error" disabled={off} onClick={() => void manage("forget")}>
            確認移除金鑰
          </button>
        ) : (
          <button disabled={off} onClick={() => ask(true)}>
            移除金鑰
          </button>
        )}
      </div>
      <p role="status">{status}</p>
    </>
  )
}
