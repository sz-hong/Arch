import { useEffect, useState } from "react"
import { ArrowRight, Check, RefreshCw } from "lucide-react"
import { call, money, type Control, type Profile, type Project } from "./client"
import { ModelForm, ModelKey, type ApplyModel } from "./Models"

const windows = navigator.platform.startsWith("Win")
const mac = navigator.platform.startsWith("Mac")

/** Explains a failed Core start in terms of what the Owner can do next. */
export function ConnectHelp({ code }: { code: string }) {
  if (code === "missing_postgres")
    return (
      <div className="setupHelp">
        <p>Arch 用 PostgreSQL 16 保存公司資料，用 Git 保存專案。</p>
        <p>這台電腦找不到 PostgreSQL 16。</p>
        {windows ? (
          <p>
            請從 postgresql.org 下載並安裝 PostgreSQL 16，從 git-scm.com 安裝 Git，兩者都使用預設位置。
          </p>
        ) : (
          <>
            <p>請在終端機執行：</p>
            <code>{mac ? "brew install git postgresql@16" : "sudo apt install git postgresql-16"}</code>
            {!mac && <p>其他發行版請安裝同名套件，版本須為 16。</p>}
          </>
        )}
        <p>安裝完成後按「重新連線」。不需要建立資料庫或提供密碼。</p>
      </div>
    )
  const help: Record<string, string> = {
    database_failed:
      "資料庫無法啟動。請確認磁碟空間足夠，並以一般使用者帳號開啟 Arch，不要使用系統管理員或 root。若曾還原或搬移資料，請先完成還原。請勿刪除公司資料。",
    missing_core: "安裝不完整。請重新解壓或安裝，並讓 Arch Studio 與 arch-core 留在同一個資料夾。",
    timeout: "Core 沒有在時間內回應。首次啟動需要建立資料庫，可能較久，請稍候再試一次。",
    unsupported_version: "背景執行的是其他版本的 Arch。請重新啟動電腦，再開啟 Arch Studio。",
    authentication_failed: "無法讀取本機連線憑證。請使用當初安裝 Arch 的帳號開啟，並確認家目錄可以寫入。",
  }
  return <p className="setupHelp">{help[code] ?? "請重新連線。若持續發生，請重新開啟 Arch Studio。"}</p>
}

interface Props {
  profiles: Profile[]
  projects: Project[]
  control: Control
  disabled: boolean
  apply: ApplyModel
  enable: (limit: number) => void
  finish: (name: string, profile: string) => void
  skip: () => void
}
const steps = ["設定模型與金鑰", "設定每月預算", "建立第一個專案"]

/** Progress comes from Core, so closing Studio midway resumes at the right step. */
export function Setup({ profiles, projects, control, disabled, apply, enable, finish, skip }: Props) {
  const usable = profiles.filter((p) => !p.disabled)
  const ids = usable.map((p) => p.profile_id).join()
  const [picked, pick] = useState("")
  const [bound, setBound] = useState<string>()
  const [budget, setBudget] = useState("")
  const [name, setName] = useState("")
  const [failure, report] = useState("")
  const model = usable.find((p) => p.profile_id === (picked || bound)) ?? usable.at(-1)
  useEffect(() => {
    let live = true
    async function look() {
      for (const id of ids ? ids.split(",") : []) {
        const found = await call<{ available: boolean }>("profile.check", { profile_id: id })
          .then((r) => r.available)
          .catch(() => false)
        if (!live) return
        if (found) return setBound(id)
      }
      setBound("")
    }
    void look()
    return () => {
      live = false
    }
  }, [ids])
  if (ids && bound === undefined) return <p role="status">檢查設定中…</p>

  // The most expensive first message: a full context and the default output.
  const price = model && {
    input: model.limits.context_tokens * model.limits.input_micro_per_million,
    output: Math.min(2048, model.limits.max_output_tokens) * model.limits.output_micro_per_million,
  }
  const needed = price ? Math.ceil((price.input + price.output) / 1e6) : 0
  const funded = !control.paused && !!control.max_active && control.budget.available >= needed
  const ready = !!model && bound === model.profile_id
  const done = [ready, ready && funded, projects.some((p) => !p.archived)]
  const step = done.slice(0, 2).indexOf(false) === -1 ? 2 : done.indexOf(false)
  const limit = Math.round(Number(budget) * 1e6)
  const spent = control.budget.spent + control.budget.held

  return (
    <div className="setup">
      <header>
        <h2>首次設定</h2>
        <p>完成三個步驟後，就能把第一個任務交給總經理。進度會自動保存。</p>
      </header>
      <ol className="setupSteps">
        {steps.map((title, i) => (
          <li key={title} aria-current={i === step ? "step" : undefined} className={done[i] ? "done" : ""}>
            <i>{done[i] ? <Check /> : i + 1}</i>
            {title}
          </li>
        ))}
      </ol>
      <section aria-label={steps[step]}>
        {step === 0 && !model && (
          <div className="models">
            <p>
              Arch 不附模型，需要你自己的 API。請準備供應商的 HTTPS 端點、API 金鑰、模型名稱與單價，端點須相容 OpenAI 的
              Chat Completions 或 Responses。
            </p>
            <ModelForm
              disabled={disabled}
              apply={apply}
              done={(id, failure) => {
                pick(id)
                report(failure)
                if (!failure) setBound(id)
              }}
            />
          </div>
        )}
        {step === 0 && model && (
          <div className="models">
            <p>
              {model.model} · {model.origin}
            </p>
            {failure && (
              <p className="error" role="alert">
                模型已建立，但金鑰沒有儲存。{failure}
              </p>
            )}
            <ModelKey
              key={model.profile_id}
              id={model.profile_id}
              disabled={disabled}
              ready={() => setBound(model.profile_id)}
            />
          </div>
        )}
        {step === 1 && model && (
          <form
            onSubmit={(e) => {
              e.preventDefault()
              enable(limit)
            }}
          >
            <p>
              每月支出達到上限後，Arch 會停止呼叫模型。送出任務前，你仍會先看到預留金額並逐次核准。
            </p>
            <label>
              每月上限（美元）
              <input
                autoFocus
                type="number"
                required
                min={(needed + spent) / 1e6}
                max={1e9}
                step={0.000001}
                value={budget}
                placeholder="例如 20"
                onChange={(e) => setBudget(e.target.value)}
              />
            </label>
            <p>
              {model.model} 每次最多需要預留 {money(needed)}，按模型的完整上下文計算。完成後依實際用量結算，多的部分會退回。
              {spent > 0 && " 本月已使用與預留 " + money(spent) + "。"}
            </p>
            <button className="primary" disabled={disabled || !(limit >= needed + spent && limit > 0)}>
              儲存並啟用任務派送
            </button>
          </form>
        )}
        {step === 2 && model && (
          <form
            onSubmit={(e) => {
              e.preventDefault()
              finish(name.trim(), model.profile_id)
            }}
          >
            {done[2] ? (
              <p>設定已完成，可以開始交付任務。</p>
            ) : (
              <label>
                專案名稱
                <input
                  autoFocus
                  required
                  maxLength={80}
                  value={name}
                  placeholder="例如 Orbit 工作台"
                  onChange={(e) => setName(e.target.value)}
                />
              </label>
            )}
            <button className="primary" disabled={disabled || (!done[2] && !name.trim())}>
              {done[2] ? "開始第一個任務" : "建立專案並開始第一個任務"}
              <ArrowRight />
            </button>
          </form>
        )}
      </section>
      <button className="link" onClick={skip}>
        {step === 2 && done[2] ? "關閉" : "稍後再設定"}
      </button>
    </div>
  )
}

export function Connecting({ working, code, retry }: { working: boolean; code: string; retry: () => void }) {
  return (
    <>
      <h2>{working ? "正在啟動 Arch Core" : "無法連線至 Arch Core"}</h2>
      {working ? <p role="status">首次啟動會建立本機資料庫，請稍候。</p> : <ConnectHelp code={code} />}
      <button className={working ? "" : "primary"} disabled={working} onClick={retry}>
        <RefreshCw />
        {working ? "連線中…" : "重新連線"}
      </button>
    </>
  )
}
