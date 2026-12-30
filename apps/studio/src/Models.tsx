import { invoke } from "@tauri-apps/api/core"
import { useState } from "react"
import { Check, Copy, Cpu, KeyRound, Plus, ShieldCheck } from "lucide-react"
import { call, demo, type Profile } from "./client"

interface Props {
  profiles: Profile[]
  disabled: boolean
  apply: (method: string, params: object, done: (id: string) => void) => void
}
export function Models({ profiles, disabled, apply }: Props) {
  const nativeKey = !demo && navigator.platform.startsWith("Mac")
  const [binding, bind] = useState(false)
  const [adding, create] = useState(!profiles.length)
  const [selected, pick] = useState("")
  const [checked, setCheck] = useState<{ id: string; text: string }>()
  const [copied, copy] = useState(false)
  const [confirm, ask] = useState(false)
  const selectedProfile = profiles.find((x) => x.profile_id === selected) ?? profiles[0]
  const change = (id: string) => {
    pick(id)
    create(false)
    ask(false)
    setCheck(undefined)
    copy(false)
  }
  const p = selectedProfile
  const command = p ? "arch-core --bind-key " + p.profile_id : ""
  return (
    <div className="models">
      <div className="resourceLine">
        <strong>
          <Cpu /> 模型供應商
        </strong>
        <small>HTTPS · SSE · 文字串流</small>
      </div>
      {demo && <p>離線示範只預覽設定欄位。請在桌面版新增端點及綁定憑證。</p>}
      {profiles.length > 0 && (
        <div className="modelList">
          {profiles.map((x) => (
            <button key={x.profile_id} aria-pressed={!adding && x === p} onClick={() => change(x.profile_id)}>
              {x.model} · {x.kind === "responses" ? "Responses" : "Chat"} · {x.origin}{" "}
              {x.disabled ? "已停用" : ""}
            </button>
          ))}
          <button onClick={() => create(true)}>
            <Plus />
            新增端點
          </button>
        </div>
      )}
      {adding || !p ? (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            const data = new FormData(e.currentTarget)
            const number = (key: string) => Number(data.get(key))
            const text = (key: string) => String(data.get(key)).trim()
            apply(
              "profile.create",
              {
                kind: text("kind"),
                endpoint: text("endpoint"),
                model: text("model"),
                limits: {
                  context_tokens: number("context"),
                  max_output_tokens: number("max"),
                  input_micro_per_million: number("input"),
                  output_micro_per_million: number("output"),
                  price_version: text("version"),
                },
              },
              change,
            )
          }}
        >
          <label>
            API 協議
            <select name="kind">
              <option value="chat_completions">Chat Completions · /chat/completions</option>
              <option value="responses">Responses · /responses（單一文字訊息）</option>
            </select>
          </label>
          <label>
            完整 HTTPS 端點
            <input
              name="endpoint"
              type="url"
              required
              maxLength={1024}
              placeholder="https://provider.example/v1/chat/completions"
            />
          </label>
          <div className="modelGrid">
            <label>
              模型 ID
              <input name="model" required maxLength={160} placeholder="供應商模型名稱" />
            </label>
            <label>
              費率版本
              <input name="version" required maxLength={64} placeholder="例如 2026-12" />
            </label>
            <label>
              上下文容量 (tokens)
              <input name="context" type="number" required min={1} max={100000000} />
            </label>
            <label>
              輸出上限 (tokens)
              <input name="max" type="number" required min={1} max={65536} />
            </label>
            <label>
              輸入費率
              <input name="input" type="number" required min={1} max={Number.MAX_SAFE_INTEGER} />
            </label>
            <label>
              輸出費率
              <input name="output" type="number" required min={1} max={Number.MAX_SAFE_INTEGER} />
            </label>
          </div>
          <p>
            費率單位為每百萬 tokens 的微美元。若單價為 1 美元，請填 1000000。僅支援按輸入與輸出計價的模型。
          </p>
          <p className="vaultHint">
            <ShieldCheck />
            建立後再透過{nativeKey ? "系統安全視窗" : "原生終端機"}綁定 API Key。
          </p>
          <button disabled={disabled || demo} className="primary">
            <Plus />
            建立模型設定
          </button>
        </form>
      ) : (
        <section key={p.profile_id}>
          <h3>{p.model}</h3>
          <p>
            {p.origin} · {p.limits.price_version}
          </p>
          <p>
            上下文 {p.limits.context_tokens} · 最大輸出 {p.limits.max_output_tokens} tokens
          </p>
          <p>
            每百萬 tokens 費率　輸入 {p.limits.input_micro_per_million} · 輸出{" "}
            {p.limits.output_micro_per_million} 微美元
          </p>
          {p.disabled ? (
            <p>此設定已停用。可在終端機刪除憑證。</p>
          ) : (
            <>
              <strong>
                <KeyRound />
                系統憑證庫
              </strong>
              {nativeKey && (
                <button
                  className="primary"
                  disabled={disabled || binding}
                  onClick={async () => {
                    bind(true)
                    setCheck(undefined)
                    try {
                      const saved = await invoke<boolean>("bind_model_key", { profileId: p.profile_id })
                      setCheck({ id: p.profile_id, text: saved ? "已儲存至鑰匙圈，尚未驗證供應商" : "已取消" })
                    } catch {
                      setCheck({ id: p.profile_id, text: "無法儲存，請檢查金鑰格式、Core 版本及鑰匙圈權限" })
                    } finally {
                      bind(false)
                    }
                  }}
                >
                  {binding ? "等待系統視窗…" : "綁定或更新 API Key"}
                </button>
              )}
              <p>請核對完整網址後再輸入金鑰。金鑰不會回傳給 Studio。</p>
              <details open={!nativeKey}>
              <summary>使用終端機綁定</summary>
              <button
                className="vaultHint"
                title="複製綁定指令"
                onClick={async () => {
                  await navigator.clipboard.writeText("./" + command)
                  copy(true)
                }}
              >
                <code>./{command}</code>
                {copied ? <Check /> : <Copy />}
              </button>
              </details>
              <div className="resourceLine">
                <button
                  className="primary"
                  disabled={disabled}
                  onClick={async () => {
                    setCheck({ id: p.profile_id, text: "檢查中…" })
                    try {
                      const result = await call<{ available: boolean }>("profile.check", {
                        profile_id: p.profile_id,
                      })
                      setCheck({
                        id: p.profile_id,
                        text: result.available ? "已綁定 · 未連線至供應商" : "找不到憑證或憑證庫不可用",
                      })
                    } catch {
                      setCheck({ id: p.profile_id, text: "檢查失敗，請確認 Core 連線" })
                    }
                  }}
                >
                  檢查本機憑證
                </button>
                <span role="status">{checked?.id === p.profile_id ? checked.text : ""}</span>
              </div>
            </>
          )}
          <details>
            <summary>移除憑證</summary>
            <code>./arch-core --forget-key {p.profile_id}</code>
          </details>
          {!p.disabled &&
            (confirm ? (
              <>
                <p className="error">停用會取消所有專案使用此設定的任務。已送出的請求仍可能計費。</p>
                <button
                  className="error"
                  disabled={disabled}
                  onClick={() =>
                    apply("profile.disable", { profile_id: p.profile_id }, () => change(p.profile_id))
                  }
                >
                  確認停用
                </button>
              </>
            ) : (
              <button className="error" onClick={() => ask(true)}>
                停用設定
              </button>
            ))}
        </section>
      )}
    </div>
  )
}
