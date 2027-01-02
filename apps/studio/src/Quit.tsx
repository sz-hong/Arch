import { invoke } from "@tauri-apps/api/core"
import { useState } from "react"
import { Power } from "lucide-react"
import type { Control } from "./client"

/** Closing the window leaves Core running. This stops Core and its database as well. */
export function Quit({ control }: { control?: Control }) {
  const [step, go] = useState<"idle" | "confirm" | "stopping">("idle")
  const [error, report] = useState("")
  const work = (control?.active_count ?? 0) + (control?.queue_depth ?? 0)
  async function stop() {
    go("stopping")
    report("")
    try {
      await invoke("quit")
    } catch (code) {
      go("idle")
      report(
        code === "unsupported_version"
          ? "背景執行的是其他版本的 Arch，請重新啟動電腦。"
          : "Arch 沒有在時間內停止，請稍候再試一次。在它停止前請勿更新或關機。",
      )
    }
  }
  return (
    <section>
      <div className="setting">
        <strong>結束 Arch</strong>
        {step === "idle" && (
          <button onClick={() => go("confirm")}>
            <Power />
            結束 Arch
          </button>
        )}
      </div>
      <p>關閉視窗後，任務會在背景繼續執行。更新、移除或備份前，請在這裡結束 Arch。</p>
      {step === "confirm" && (
        <>
          <p role="alert">
            {work > 0
              ? `有 ${work} 個任務正在執行或排隊，結束後會中斷並需要重新核准。已送出的請求仍可能計費。`
              : "目前沒有進行中的任務。資料會保留，下次開啟時自動啟動。"}
          </p>
          <div className="quitActions">
            <button className={work ? "error" : "primary"} onClick={() => void stop()}>
              {work ? "中斷任務並結束" : "確認結束"}
            </button>
            <button onClick={() => go("idle")}>取消</button>
          </div>
        </>
      )}
      {step === "stopping" && <p role="status">正在停止並關閉資料庫，完成後視窗會自動關閉…</p>}
      {error && <p role="alert">{error}</p>}
    </section>
  )
}
