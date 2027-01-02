import { useState } from "react"
import { Cpu, Plus, ShieldCheck } from "lucide-react"
import { call, demo, money, type Profile } from "./client"
import { Keys } from "./Keys"

interface Props {
  profiles: Profile[]
  disabled: boolean
  apply: (method: string, params: object, done: (id: string) => void) => void
}
export function Models({ profiles, disabled, apply }: Props) {
  const [adding, create] = useState(!profiles.length)
  const [selected, pick] = useState("")
  const [confirm, ask] = useState(false)
  const selectedProfile = profiles.find((x) => x.profile_id === selected) ?? profiles[0]
  const change = (id: string) => {
    pick(id)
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
}: Pick<Props, "disabled" | "apply"> & { done: (id: string) => void }) {
  const [kind, choose] = useState("chat_completions")
  const [endpoint, locate] = useState("")
  const fix = (next = kind) => locate((value) => complete(value, next === "responses"))
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        const data = new FormData(e.currentTarget)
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
          done,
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
        API 金鑰在下一步綁定，請勿填在這裡。
      </p>
      <button disabled={disabled || demo} className="primary">
        <Plus />
        建立模型設定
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
  const [status, report] = useState("")
  return (
    <>
      <strong>
        <ShieldCheck />
        系統憑證庫
      </strong>
      <p>
        {removeOnly
          ? "此設定已停用。不再使用時，可以移除這台電腦上的金鑰。"
          : "按下按鈕會開啟系統視窗。請核對模型與完整網址後輸入金鑰。金鑰只存放在這台電腦的系統憑證庫，不會傳給這個畫面。"}
      </p>
      <Keys kind="model" target={[id]} disabled={disabled} removeOnly={removeOnly} saved={ready} />
      {!removeOnly && (
        <div className="resourceLine">
          <button
            disabled={disabled}
            onClick={async () => {
              report("檢查中…")
              try {
                const { available } = await call<{ available: boolean }>("profile.check", { profile_id: id })
                report(available ? "已綁定 · 未連線至供應商" : "找不到憑證或憑證庫不可用")
                if (available) ready?.()
              } catch {
                report("檢查失敗，請確認 Core 連線")
              }
            }}
          >
            檢查本機憑證
          </button>
          <span role="status">{status}</span>
        </div>
      )}
    </>
  )
}
