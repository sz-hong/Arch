import { invoke } from "@tauri-apps/api/core"
import { useState } from "react"
import { KeyRound } from "lucide-react"
import { demo } from "./client"

const failures: Record<string, string> = {
  invalid_credential: "金鑰格式不符。長度須為 8 到 1024 個字元，中間不能有空白。",
  credential_missing: "這台電腦上沒有已儲存的金鑰。",
  vault_unavailable: "無法使用系統憑證庫。請先解鎖後再試一次。",
  missing_core: "安裝不完整。請重新安裝 Arch。",
  busy: "正在處理另一個金鑰，請稍候再試一次。",
}
type Kind = "model" | "cloud" | "release"

/** Write-only. Returns an explanation on failure. The saved key can never be read back. */
export async function saveKey(kind: Kind, target: string[], key: string | null) {
  try {
    await invoke("manage_key", { kind, target, key })
    return ""
  } catch (code) {
    return failures[String(code)] ?? "無法完成，請確認 Core 已連線後再試一次。"
  }
}

export function KeyInput({ label }: { label: string }) {
  return (
    <label>
      {label}
      <input
        name="key"
        type="password"
        required
        maxLength={1100}
        autoComplete="off"
        spellCheck={false}
        placeholder="貼上金鑰"
      />
    </label>
  )
}

interface Props {
  kind: Kind
  /** What the key is for. A model profile, or project, environment, provider and destination. */
  target: string[]
  label: string
  disabled?: boolean
  /** A disabled model can only lose its key. */
  removeOnly?: boolean
  changed?: (saved: boolean) => void
}

export function Keys({ kind, target, label, disabled, removeOnly, changed }: Props) {
  const [busy, wait] = useState(false)
  const [confirm, ask] = useState(false)
  const [status, report] = useState("")
  async function manage(key: string | null) {
    wait(true)
    ask(false)
    report("")
    const failure = await saveKey(kind, target, key)
    wait(false)
    report(failure || (key === null ? "已移除這台電腦上的金鑰。" : "已儲存。第一次使用時才會向供應商驗證。"))
    if (!failure) changed?.(key !== null)
  }
  const off = disabled || busy || demo
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        const key = String(new FormData(e.currentTarget).get("key"))
        e.currentTarget.reset() // The page does not keep the key.
        void manage(key)
      }}
    >
      {!removeOnly && <KeyInput label={label} />}
      <div className="keyActions">
        {!removeOnly && (
          <button className={kind === "model" ? "primary" : ""} disabled={off}>
            <KeyRound />
            儲存金鑰
          </button>
        )}
        {confirm ? (
          <button type="button" className="error" disabled={off} onClick={() => void manage(null)}>
            確認移除金鑰
          </button>
        ) : (
          <button type="button" disabled={off} onClick={() => ask(true)}>
            移除金鑰
          </button>
        )}
      </div>
      <p role="status">{status}</p>
    </form>
  )
}
