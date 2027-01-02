import { useEffect, useState } from "react"
import { Cpu, Plus, ShieldCheck } from "lucide-react"
import { call, demo, money, type Profile } from "./client"
import { KeyInput, Keys } from "./Keys"

interface Props {
  profiles: Profile[]
  disabled: boolean
  apply: ApplyModel
}
/** `key` is stored right after the model is created. `failure` explains why it was not. */
export type ApplyModel = (
  method: string,
  params: object,
  done: (id: string, failure: string) => void,
  key?: string,
) => void
export function Models({ profiles, disabled, apply }: Props) {
  const [adding, create] = useState(!profiles.length)
  const [selected, pick] = useState("")
  const [confirm, ask] = useState(false)
  const [failure, report] = useState("")
  const selectedProfile = profiles.find((x) => x.profile_id === selected) ?? profiles[0]
  const change = (id: string, failure = "") => {
    pick(id)
    report(failure)
    create(false)
    ask(false)
  }
  const p = selectedProfile
  return (
    <div className="models">
      <div className="resourceLine">
        <strong>
          <Cpu /> 模型供應商
        </strong>
        <small>HTTPS · SSE · 文字串流</small>
      </div>
      {demo && <p>離線示範只預覽設定欄位。請在桌面版新增端點及輸入金鑰。</p>}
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
        <ModelForm disabled={disabled} apply={apply} done={change} />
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
            每百萬 tokens 單價　輸入 {money(p.limits.input_micro_per_million)} · 輸出{" "}
            {money(p.limits.output_micro_per_million)}
          </p>
          {failure && (
            <p className="error" role="alert">
              模型已建立，但金鑰沒有儲存。{failure}
            </p>
          )}
          <ModelKey id={p.profile_id} disabled={disabled} removeOnly={p.disabled} />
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

const month = () => new Date().toLocaleDateString("sv").slice(0, 7)
/** Providers usually document the base address, so complete it to the endpoint Core calls. */
function complete(value: string, responses: boolean) {
  const base = value.trim().replace(/\/(chat\/completions|responses)?\/*$/, "")
  return /^https:\/\/.+\/v\d+$/.test(base)
    ? base + (responses ? "/responses" : "/chat/completions")
    : value.trim()
}

export function ModelForm({
  disabled,
  apply,
  done,
}: Pick<Props, "disabled" | "apply"> & { done: (id: string, failure: string) => void }) {
  const [kind, choose] = useState("chat_completions")
  const [endpoint, locate] = useState("")
  const fix = (next = kind) => locate((value) => complete(value, next === "responses"))
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        const form = e.currentTarget
        const data = new FormData(form)
        const number = (key: string) => Number(data.get(key))
        const text = (key: string) => String(data.get(key)).trim()
        apply(
          "profile.create",
          {
            kind,
            endpoint: complete(endpoint, kind === "responses"),
            model: text("model"),
            limits: {
              context_tokens: number("context"),
              max_output_tokens: number("max"),
              input_micro_per_million: Math.round(number("input") * 1e6),
              output_micro_per_million: Math.round(number("output") * 1e6),
              price_version: text("version"),
            },
          },
          (id, failure) => {
            form.reset() // The page does not keep the key.
            done(id, failure)
          },
          String(data.get("key")),
        )
      }}
    >
      <label>
        API 協議
        <select
          name="kind"
          value={kind}
          onChange={(e) => {
            choose(e.target.value)
            fix(e.target.value)
          }}
        >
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
          value={endpoint}
          onChange={(e) => locate(e.target.value)}
          onBlur={() => fix()}
        />
      </label>
      <KeyInput label="API 金鑰" />
      <div className="modelGrid">
        <label>
          模型 ID
          <input name="model" required maxLength={160} placeholder="供應商模型名稱" />
        </label>
        <label>
          單價版本（查詢月份）
          <input name="version" required maxLength={64} defaultValue={month()} />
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
          輸入單價（美元／百萬 tokens）
          <input name="input" type="number" required min={0.000001} max={10000} step={0.000001} />
        </label>
        <label>
          輸出單價（美元／百萬 tokens）
          <input name="output" type="number" required min={0.000001} max={10000} step={0.000001} />
        </label>
      </div>
      <p>
        請依供應商的模型與價格頁填寫。Arch 用這些數字計算每次預留的費用，僅支援按輸入與輸出計價的模型。輸出上限最多可填
        65536。
      </p>
      <p className="vaultHint">
        <ShieldCheck />
        API 金鑰只存放在這台電腦的系統憑證庫，只會送到上方的端點。
      </p>
      <button disabled={disabled || demo} className="primary">
        <Plus />
        儲存模型與金鑰
      </button>
    </form>
  )
}

export function ModelKey({
  id,
  disabled,
  removeOnly,
  ready,
}: {
  id: string
  disabled: boolean
  removeOnly?: boolean
  ready?: () => void
}) {
  const [saved, show] = useState<boolean>()
  useEffect(() => {
    let live = true
    call<{ available: boolean }>("profile.check", { profile_id: id })
      .then((r) => live && show(r.available))
      .catch(() => {})
    return () => {
      live = false
    }
  }, [id])
  return (
    <>
      <strong>
        <ShieldCheck />
        API 金鑰{saved !== undefined && (saved ? "：已設定" : "：尚未設定")}
      </strong>
      <p>
        {removeOnly
          ? "此設定已停用。不再使用時，可以移除這台電腦上的金鑰。"
          : "金鑰只存放在這台電腦的系統憑證庫，儲存後無法從 Arch 讀回。要更換時直接輸入新的金鑰。"}
      </p>
      <Keys
        kind="model"
        label="API 金鑰"
        target={[id]}
        disabled={disabled}
        removeOnly={removeOnly}
        changed={(saved) => {
          show(saved)
          if (saved) ready?.()
        }}
      />
    </>
  )
}
