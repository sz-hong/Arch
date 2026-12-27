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
import { blankGoals, goalsReady, VersionGoals, type Roadmap } from "./VersionGoals"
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
export type Budget = { costs: number[]; limit: number }
export const blankBudget = () => ({ costs: [0, 0, 0, 0, 0], limit: 0 })
export const dollars = (c: number) => "$" + (c / 100).toFixed(2)
export function Monthly({
  targets,
  value,
  change,
  locked = false,
}: {
  targets: Record<string, string>
  value: Budget
  change: (b: Budget) => void
  locked?: boolean
}) {
  const sum = value.costs.reduce((a, b) => a + b, 0)
  function field(label: string, cents: number, set: (n: number) => void, disabled = false) {
    return (
      <label key={label}>
        <span>{label}</span>
        <input
          aria-label={label + "月費美元"}
          type="number"
          min="0"
          step="0.01"
          max="42949672.95"
          disabled={disabled}
          defaultValue={cents / 100}
          onChange={(e) => set(Math.round(e.currentTarget.valueAsNumber * 100))}
        />
      </label>
    )
  }
  return (
    <div className="monthly">
      {fields
        .slice(1)
        .map(
          ([k, t], i) =>
            targets[k] &&
            targets[k] !== "none" &&
            field(t, value.costs[i], (n) =>
              change({ ...value, costs: value.costs.map((v, j) => (j === i ? n : v)) }),
            ),
        )}
      {field("上限", value.limit, (n) => change({ ...value, limit: n }), locked)}
      <strong>
        每月預估 {dollars(sum)} ／ {dollars(value.limit)}
      </strong>
      {sum > value.limit && <span role="alert">超過預算</span>}
    </div>
  )
}
export function within(b: Budget) {
  return (
    [...b.costs, b.limit].every((n) => Number.isSafeInteger(n) && n >= 0 && n <= 4294967295) &&
    b.costs.reduce((a, c) => a + c, 0) <= b.limit
  )
}
export type DeploymentState = {
  options: Record<string, string[]>
  current: null | {
    roadmap?: Roadmap | null
    budget?: Budget | null
    oid: string
    branch: string
    revision: number
    targets: Record<string, string>
  }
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
  confirm: (targets: Record<string, string>, roadmap: Roadmap, budget?: Budget) => void
}) {
  const { options, current } = state
  const [goals, setGoals] = useState(current?.roadmap ?? blankGoals())
  const [targets, set] = useState<Record<string, string>>(current?.targets ?? {})
  const [budget, estimate] = useState<Budget | undefined>(current?.budget ?? undefined)
  const complete = fields.every(([key]) => options[key].includes(targets[key]))
  const used = fields.slice(1).filter(([key]) => targets[key] && targets[key] !== "none")
  const changed =
    !current?.roadmap || (Object.keys(goals) as (keyof Roadmap)[]).some((k) => goals[k] !== current.roadmap?.[k]) ||
    JSON.stringify(budget) !== JSON.stringify(current?.budget ?? undefined) ||
    fields.some(([key]) => current?.targets[key] !== targets[key])
  return (
    <div className="deploy">
      <section>
        <small>PROJECT　/　DEPLOYMENT</small>
        <h2>確認部署環境</h2>
        <p>可從上方「雲端規劃」比較方案及召集會審，或在此自行指定目標。不需要的項目請選「不使用」。</p>
        {fields.map(([key, title, Icon]) => (
          <label key={key}>
            <Icon />
            <span>{title}</span>
            <select
              aria-label={title}
              disabled={busy}
              value={targets[key] ?? ""}
              onChange={(e) => {
                set({ ...targets, [key]: e.target.value })
                if (budget && e.target.value === "none")
                  estimate({
                    ...budget,
                    costs: budget.costs.map((v, i) => (fields[i + 1][0] === key ? 0 : v)),
                  })
              }}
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
        <VersionGoals current={current?.roadmap} value={goals} change={setGoals} />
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
        {complete && (
          <>
            <p>
              {targets.frontend === "Vercel"
                ? "可發布 public/ 靜態網站。其餘服務需另外部署。"
                : "此組合支援遠端送審，雲端部署需另行處理。"}
              {targets.environment === "production" && " 正式發布及回滾均需 Owner 再次確認。"}
            </p>
            <label>
              <input
                type="checkbox"
                checked={!!budget}
                onChange={(e) => estimate(e.target.checked ? blankBudget() : undefined)}
              />
              設定每月部署預算（USD，手動估算）
            </label>
            {budget && <Monthly value={budget} targets={targets} change={estimate} />}
          </>
        )}
        <p>
          確認後才可開發。此處只記錄部署規劃，不會連線、建立雲端資源或產生費用。更換環境將停止此專案的預覽。
        </p>
        <div className="depActions">
          {current?.roadmap && (
            <button disabled={busy} onClick={cancel}>
              返回工作區
            </button>
          )}
          <button
            disabled={busy || !goalsReady(goals) || !complete || !changed || !used.length || (!!budget && !within(budget))}
            className="primary"
            onClick={() => confirm(targets, goals, budget)}
          >
            <Check />
            確認並記錄至 Git
          </button>
        </div>
      </section>
    </div>
  )
}
