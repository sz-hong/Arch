import { useState } from "react"
import { Cpu, MemoryStick, CircuitBoard, Wallet, Activity } from "lucide-react"
import { demo, money, reason, type Control, type Resource } from "./client"

const fields = [
  { key: "cpu_percent", name: "CPU", unit: "%", icon: Cpu },
  { key: "ram_mib", name: "RAM", unit: "MiB", icon: MemoryStick },
  { key: "gpu_percent", name: "GPU", unit: "%", icon: CircuitBoard },
] as const
function width(n: number, total: number) {
  return (total ? Math.min(100, (100 * n) / total) : 0) + "%"
}
function optional(data: FormData, key: Resource) {
  return data.get(key) === "" ? null : Number(data.get(key))
}
type Props = {
  state: Control
  disabled: boolean
  apply: (method: string, params: object, done: () => void) => void
}
export function Resources({ state: s, disabled, apply }: Props) {
  const [saved, notify] = useState("")
  const { spent, held, available, limit_usd_micro: cap } = s.budget
  const m = s.metrics
  return (
    <div className="resources">
      <div className="resourceTitle">
        <Wallet />
        公司月預算{" "}
        <small>
          {s.period} UTC · {demo ? "示範資料" : "公司總額"}
        </small>
      </div>
      <div className="balances">
        <div>
          <span>可用餘額</span>
          <b>{money(available)}</b>
        </div>
        <div>
          <span>已結算</span>
          <b>{money(spent)}</b>
        </div>
        <div>
          <span>預留中</span>
          <b>{money(held)}</b>
        </div>
      </div>
      <div className="meter">
        <span style={{ width: width(spent, cap) }} />
        <span style={{ width: width(held, cap) }} />
      </div>
      <div className="resourceLine">
        <span>月上限 {money(cap)}</span>
        <span>1 美元 = 1,000,000 微美元</span>
      </div>
      {s.ledger_mismatch && (
        <p className="error">帳本與用量不符，計費任務已停用。請查核資料庫並重新啟動 Core。</p>
      )}
      {s.overrun && <p className="error">實際金額超出預留。請核對帳目後重新儲存上限，恢復計費任務。</p>}
      <div className="resourceTitle">
        <Activity />
        主機負載{" "}
        <small>{m.sampled_at ? new Date(m.sampled_at).toLocaleTimeString() + " 取樣" : "等待取樣"}</small>
      </div>
      <form
        onChange={() => notify("")}
        onSubmit={(e) => {
          e.preventDefault()
          const data = new FormData(e.currentTarget)
          notify("")
          apply(
            "limits.set",
            {
              period: s.period,
              max_active: Number(data.get("max_active")),
              limit_usd_micro: Number(data.get("budget")),
              cpu_percent: optional(data, "cpu_percent"),
              ram_mib: optional(data, "ram_mib"),
              gpu_percent: optional(data, "gpu_percent"),
            },
            () => notify("已儲存上限"),
          )
        }}
      >
        <div className="hardware">
          {fields.map(({ key, name, unit, icon: Icon }) => {
            const value = m[key],
              total = key === "ram_mib" ? m.total_mib : 100
            return (
              <div key={key}>
                <div className="resourceLine">
                  <Icon />
                  {name}
                  <small>{s.enforcement[key] === "scheduler" ? "排程控制" : "無法量測"}</small>
                </div>
                <strong>
                  {value === null
                    ? "—"
                    : value.toLocaleString("en-US") +
                      (key === "ram_mib" && total ? " / " + total.toLocaleString("en-US") : "") +
                      " " +
                      unit}
                </strong>
                <div className="meter">
                  <span style={{ width: width(value ?? 0, total ?? 0) }} />
                </div>
                <label>
                  {name} 上限 ({unit})
                  <input
                    name={key}
                    type="number"
                    min={key === "ram_mib" ? 1 : 0}
                    max={key === "ram_mib" ? 2147483647 : 100}
                    defaultValue={s.limits[key] ?? ""}
                    placeholder="自動"
                  />
                </label>
              </div>
            )
          })}
        </div>
        <p>第 2 個名額限不同員工的跨專案計畫。資源上限留白採自動調度。指定上限後，達上限或無法量測時會等待。</p>
        <div className="resourceLine limits">
          <label>
            月上限 (微美元)
            <input
              type="number"
              name="budget"
              required
              min={0}
              max={Number.MAX_SAFE_INTEGER}
              defaultValue={cap}
            />
          </label>
          <label>
            執行名額 (0–2)
            <input name="max_active" required type="number" min={0} max={2} defaultValue={s.max_active} />
          </label>
          <button className="primary" disabled={disabled}>
            儲存上限
          </button>
        </div>
      </form>
      <div className="resourceLine dispatch">
        <strong>{s.queue_reason ? reason(s.queue_reason) : "可派送"}</strong>
        <span>
          執行 {s.active_count} / {s.max_active}　排隊 {s.queue_depth}　待對帳 {s.pending_count}
        </span>
      </div>
      {saved && <p role="status">{saved}</p>}
      {s.pending.length > 0 && <h4>待對帳 · 最早 {s.pending.length} 筆</h4>}
      {s.pending.map((item) => (
        <form
          className="reconcile"
          key={item.run_id}
          onSubmit={(e) => {
            e.preventDefault()
            const data = new FormData(e.currentTarget)
            notify("")
            apply(
              "usage.resolve",
              {
                run_id: item.run_id,
                actual_usd_micro: Number(data.get("actual")),
                evidence_ref: String(data.get("ref")).trim(),
              },
              () => notify("已完成對帳"),
            )
          }}
        >
          <strong>
            {item.project} · {item.period} · 預留 {money(item.reserved)}
          </strong>
          <p>{item.run_id}</p>
          <div className="resourceLine limits">
            <label>
              實際金額 (微美元)
              <input
                type="number"
                name="actual"
                required
                min={0}
                max={item.profile_id === "mock" ? 0 : Number.MAX_SAFE_INTEGER}
                defaultValue={item.profile_id === "mock" ? 0 : ""}
              />
            </label>
            <label>
              憑證編號
              <input name="ref" maxLength={64} required pattern=".*\S.*" placeholder="請勿填入密鑰" />
            </label>
            <button disabled={disabled} className="primary">
              確認入帳
            </button>
          </div>
        </form>
      ))}
    </div>
  )
}
