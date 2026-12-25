import { useState } from "react"
import {
  Cloud,
  GitBranch,
  Database,
  Globe,
  Server,
  Smartphone,
  BrainCircuit,
  Check,
  Layers,
} from "lucide-react"
import "./deployment.css"

const fields = [
  ["environment", "部署階段", Layers],
  ["frontend", "前端", Globe],
  ["mobile", "行動端", Smartphone],
  ["backend", "後端", Server],
  ["database", "資料庫", Database],
  ["model", "模型服務", BrainCircuit],
] as const
const names: Record<string, string> = {
  development: "開發",
  staging: "預備上線",
  production: "正式環境",
  none: "不使用",
}
export type DeploymentState = {
  options: Record<string, string[]>
  current: null | { oid: string; branch: string; revision: number; targets: Record<string, string> }
}
export default function Deployment({
  state,
  busy,
  cancel,
  confirm,
}: {
  state: DeploymentState
  busy: boolean
  cancel: () => void
  confirm: (targets: Record<string, string>) => void
}) {
  const { options, current } = state
  const [targets, set] = useState<Record<string, string>>(current?.targets ?? {})
  const complete = fields.every(([key]) => options[key].includes(targets[key]))
  const used = fields.slice(1).filter(([key]) => targets[key] && targets[key] !== "none")
  const changed = fields.some(([key]) => current?.targets[key] !== targets[key])
  return (
    <div className="deploy">
      <section>
        <small>PROJECT　/　DEPLOYMENT</small>
        <h2>確認部署環境</h2>
        <p>先為每項服務指定目標。可以跨平台組合，不需要的項目請選「不使用」。</p>
        {fields.map(([key, title, Icon]) => (
          <label key={key}>
            <Icon />
            <span>{title}</span>
            <select
              aria-label={title}
              disabled={busy}
              value={targets[key] ?? ""}
              onChange={(e) => set({ ...targets, [key]: e.target.value })}
            >
              <option value="">請選擇</option>
              {options[key].map((v) => (
                <option value={v} key={v}>
                  {names[v] ?? v}
                </option>
              ))}
            </select>
          </label>
        ))}
      </section>
      <section>
        <h3>
          <GitBranch />
          專案 Git 已建立
        </h3>
        <p>
          {current ? "目前環境 v" + current.revision + " · " + current.oid.slice(0, 8) : "首次設定"}
          　·　部署決策將以獨立 Git 分支保存。
        </p>
        <article>
          <h3>
            <Cloud /> {names[targets.environment] ?? "待指定階段"}　·　{used.length} 項服務
          </h3>
          {used.map(([key, title, Icon]) => (
            <div key={key}>
              <Icon />
              {title}
              <b>{targets[key]}</b>
            </div>
          ))}
          {!used.length && <p>請至少指定一項雲端服務。</p>}
        </article>
        {complete && (!targets.database.includes("Postgre") || targets.backend === "none") && (
          <p>本機「全端訂單」與「通用後端」需要後端及 PostgreSQL 目標。其他開發功能仍可使用。</p>
        )}
        <p>
          確認後才可開發。此處只記錄部署規劃，不會連線、建立雲端資源或產生費用。更換環境將停止此專案的預覽。
        </p>
        <div className="depActions">
          {current && (
            <button disabled={busy} onClick={cancel}>
              返回工作區
            </button>
          )}
          <button
            disabled={busy || !complete || !changed || !used.length}
            className="primary"
            onClick={() => confirm(targets)}
          >
            <Check />
            確認並記錄至 Git
          </button>
        </div>
      </section>
    </div>
  )
}
