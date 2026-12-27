import { useEffect, useState } from "react"
import {
  ArrowLeft,
  CheckCircle2,
  Cloud as CloudIcon,
  Download,
  GitBranch,
  ShieldCheck,
  Users,
} from "lucide-react"
import { call } from "./client"
import { dollars, type DeploymentState } from "./Deployment"
import { downloadPackage, type Manifest } from "./cloudPackage"
import Infra from "./Infra"
import { blankGoals, goalsReady, VersionGoals } from "./VersionGoals"
import "./cloud.css"

const services: Record<string, string> = {
  frontend: "前端",
  mobile: "行動端",
  backend: "後端",
  database: "資料庫",
  model: "模型",
}
const order = ["database", "model", "backend", "frontend", "mobile"]
const roles: Record<string, string> = { engineering: "工程", devops: "DevOps", finance: "財務" }
const labels: Record<string, string> = {
  site: "靜態網站",
  fullstack: "全端網站",
  ai: "全端網站 + AI",
  mobile: "全端網站 + App",
  mobile_ai: "全端網站 + App + AI",
}
type Quote = number[] | null
type Request = {
  project_id: string
  head: string
  previous: string
  environment: string
  workload: string
  limit: number
  quotes: Quote[]
}
type Meeting = { room_id: string; outcome: string | null; expired: boolean; staff_changed: boolean }
type Option = {
  name: string
  targets: Record<string, string>
  total: number | null
  allowed: boolean
  operations: string
  risks: string[]
  approval: string
  meeting?: Meeting
}
type Report = {
  options: Option[]
  team: { name: string; department: string }[]
  recommended: number | null
  engineering: string
}
type Step = {
  requires: string[]
  unblocked: boolean
  effective: boolean
  status: string
  spent?: number | null
  at?: string
}
type Deployment = NonNullable<DeploymentState["current"]> & {
  assessment?: { name: string; quotes: Quote[]; choice: number; meeting: Meeting | null }
}
type Status = {
  head: string
  deployment: Deployment | null
  open: Request | null
  openChoice?: number
  workload: string
  suggested: string
  revision: number
  period: string
  bills: { service: string; provider: string; spent: number }[]
  alert: string
  steps: Record<string, Step>
  spent: number
}
type Props = {
  project_id: string
  head: string
  previous: string
  busy: boolean
  work: (fn: () => Promise<void>) => Promise<void>
  back: () => void
  done: () => Promise<void>
}
function cents(s: string) {
  const n = Math.round(Number(s) * 100)
  return /^\d+(\.\d{1,2})?$/.test(s) && n <= 4294967295 ? n : NaN
}
const amount = (n: number) => String(n / 100)
const blank = () => Array.from({ length: 4 }, () => Array<string>(5).fill(""))
function Comparison({ state, work, busy, done, project_id, head, previous }: Props & { state: Status }) {
  const old = state.open
  const d = state.deployment
  const [goals, setGoals] = useState(d?.roadmap ?? blankGoals())
  const [workload, kind] = useState(old?.workload ?? state.workload)
  const [environment, env] = useState(old?.environment ?? d?.targets.environment ?? "staging")
  const [limit, cap] = useState(amount(old?.limit ?? d?.budget?.limit ?? 0))
  const [inputs, fill] = useState(
    () =>
      (old?.quotes ?? d?.assessment?.quotes)?.map((row) => row?.map(amount) ?? Array<string>(5).fill("")) ??
      blank(),
  )
  const [index, pick] = useState(old ? (state.openChoice ?? 0) : (d?.assessment?.choice ?? 0))
  const [report, set] = useState<Report>()
  const [epoch, refresh] = useState(0)
  const [problem, error] = useState("")
  const [accepted, accept] = useState(false)
  const keys = Object.keys(services)
  const enabled = (k: string) =>
    k === "frontend" ||
    (k === "mobile"
      ? workload.includes("mobile")
      : k === "model"
        ? workload.includes("ai")
        : workload !== "site")
  const quotes = inputs.map((row) => {
    const values = row.map((v, i) => (enabled(keys[i]) ? cents(v) : 0))
    return values.every(Number.isFinite) ? values : null
  })
  const request: Request = { project_id, head, previous, environment, workload, limit: cents(limit), quotes }
  const body = JSON.stringify(request)
  const [loaded, stamp] = useState("")
  useEffect(() => {
    let alive = true
    if (!Number.isFinite(request.limit)) return
    const timer = setTimeout(() => {
      call<Report>("cloud.compare", request)
        .then((r) => {
          if (alive) {
            set(r)
            stamp(body)
            error("")
          }
        })
        .catch(() => {
          if (alive) error("無法取得總經理評估，請確認派任、暫停狀態及目前版本。")
        })
    }, 120)
    return () => {
      alive = false
      clearTimeout(timer)
    }
  }, [body, epoch])
  const option = report?.options[index]
  const meeting = option?.meeting
  const valid = body === loaded && !problem && !!option?.allowed
  const canMeet =
    report?.team.length === 3 &&
    (!meeting ||
      meeting.staff_changed ||
      (meeting.outcome !== "adopt" && (meeting.expired || meeting.outcome)))
  const approved = !meeting || (meeting.outcome === "adopt" && !meeting.staff_changed)
  function decide(method: string) {
    void work(async () => {
      if (!valid || !option) return
      await call(method, { request, option: index, approval: option.approval, ...(method === "cloud.approve" && { roadmap: goals }) })
      if (method === "cloud.approve") {
        await done()
        return
      }
      stamp("")
      accept(false)
      refresh((n) => n + 1)
    })
  }
  return (
    <>
      <div className="cloudInputs">
        <label>
          產品需求
          <select
            aria-label="產品需求"
            value={workload}
            onChange={(e) => {
              kind(e.target.value)
              fill(blank())
              accept(false)
            }}
          >
            {Object.entries(labels).map(([k, v]) => (
              <option key={k} value={k}>
                {v}
              </option>
            ))}
          </select>
        </label>
        <label>
          目標環境
          <select
            aria-label="目標環境"
            value={environment}
            onChange={(e) => {
              env(e.target.value)
              fill(blank())
              accept(false)
            }}
          >
            <option value="development">開發</option>
            <option value="staging">預備上線</option>
            <option value="production">正式環境</option>
          </select>
        </label>
        <label>
          月費上限（USD）
          <input
            aria-label="月費上限（USD）"
            type="number"
            min="0"
            step="0.01"
            value={limit}
            onChange={(e) => {
              cap(e.target.value)
              accept(false)
            }}
          />
        </label>
      </div>
      {problem && <p role="alert">{problem}</p>}
      {!Number.isFinite(request.limit) && <p role="alert">請填寫有效上限，最多兩位小數。</p>}
      {state.suggested !== "site" && (
        <p>
          依最近的計畫目標與 Git 檔名，建議從「{labels[state.suggested]}」評估。
          {workload === "site" && "靜態網站只涵蓋前端。"}
        </p>
      )}
      {report && option && (
        <div className="cloudCols">
          <section>
            <small>01　/　PLATFORMS</small>
            <h3>雲端方案比較</h3>
            <p>使用你提供的月費報價，按符合預算的最低總額推薦。沒有連線查價。</p>
            {report.options.map((o, i) => (
              <button
                key={i}
                className="cloudOption"
                aria-pressed={i === index}
                onClick={() => {
                  pick(i)
                  accept(false)
                }}
              >
                <span>
                  <b>{o.name}</b> {report.recommended === i && <em>總經理推薦</em>}
                  <br />
                  {[o.targets.frontend, o.targets.backend, o.targets.database]
                    .filter((t) => t !== "none")
                    .join(" · ")}
                </span>
                <strong>
                  {o.total === null ? "待報價" : dollars(o.total)}
                  {o.total !== null && !o.allowed && <em>超支</em>}
                </strong>
              </button>
            ))}
            <h4>
              <Users />
              部門會審
            </h4>
            <p>
              {Object.entries(roles)
                .map(([k, v]) => v + " · " + (report.team.find((m) => m.department === k)?.name ?? "未派任"))
                .join("　")}
            </p>
            {meeting ? (
              <p>
                {meeting.staff_changed
                  ? "派任已變動，請重新召集。"
                  : meeting.outcome === "adopt"
                    ? "會審已採納。"
                    : meeting.outcome || meeting.expired
                      ? "未採納或會議已逾期。"
                      : "已建立會議，請至「協作與會議」收集意見並裁決。"}
                　{meeting.room_id.slice(0, 8)}
              </p>
            ) : (
              <p>目前為本機規則評估。可直接核准，或先召集本案三個部門。召集不會呼叫模型。</p>
            )}
            <div className="cloudActions">
              <button disabled={!valid || !canMeet || busy} onClick={() => decide("cloud.convene")}>
                召集部署會審
              </button>
              <button
                disabled={busy}
                onClick={() => {
                  accept(false)
                  stamp("")
                  refresh((v) => v + 1)
                }}
              >
                更新會審
              </button>
            </div>
          </section>
          <section>
            <small>02　/　OWNER REVIEW</small>
            <h3>{option.name} · 月費估算</h3>
            {keys.map(
              (k, i) =>
                enabled(k) && (
                  <label className="cloudLine" key={k}>
                    <span>{services[k]}</span>
                    <b>{option.targets[k]}</b>
                    <input
                      type="number"
                      min="0"
                      step="0.01"
                      placeholder="USD"
                      aria-label={services[k] + "報價"}
                      value={inputs[index][i]}
                      onChange={(e) => {
                        const value = e.target.value
                        fill(
                          inputs.map((row, j) =>
                            j !== index ? row : row.map((v, l) => (l === i ? value : v)),
                          ),
                        )
                        accept(false)
                      }}
                    />
                  </label>
                ),
            )}
            <p>每項皆須填寫，免費填 0。更換需求或環境會清除報價。</p>
            <h4>
              <ShieldCheck />
              相容性與獨立監察
            </h4>
            <p>
              {report.engineering}
              {option.operations}
            </p>
            <ul>
              {option.risks.map((s) => (
                <li key={s}>{s}</li>
              ))}
            </ul>
            <strong>
              {body !== loaded
                ? "等待重新評估"
                : option.total === null
                  ? "報價尚未完整"
                  : option.allowed
                    ? "每月可用餘額 " + dollars(request.limit - option.total)
                    : "超出預算 " + dollars(option.total - request.limit)}
            </strong>
            {accepted && <VersionGoals current={d?.roadmap} value={goals} change={setGoals} />}
            <div className="cloudActions">
              {accepted ? (
                <>
                  <button onClick={() => accept(false)}>取消</button>
                  <button
                    className="primary"
                    disabled={!valid || busy || !approved || !goalsReady(goals)}
                    onClick={() => decide("cloud.approve")}
                  >
                    <GitBranch />
                    確認方案並記錄至 Git
                  </button>
                </>
              ) : (
                <button
                  className="primary"
                  disabled={!valid || busy || !approved}
                  onClick={() => accept(true)}
                >
                  核對部署決策
                </button>
              )}
            </div>
            {accepted && (
              <p>
                {environment} · {option.name} · {option.total !== null && dollars(option.total)} / 月。
                {meeting ? "附會審結果。" : "未經員工會審。"}只存入
                Git，不建立資源。變更環境會停止原預覽及重設發布歷程。
              </p>
            )}
          </section>
        </div>
      )}
    </>
  )
}

function Resources({
  state,
  d,
  work,
  project_id,
  head,
  busy,
  load,
}: Props & { state: Status; d: Deployment; load: () => Promise<void> }) {
  const [active, pick] = useState(order.find((k) => state.steps[k])!)
  const v = state.steps[active]
  const [amountText, change] = useState("")
  const [status, mark] = useState("pending")
  const [editing, edit] = useState(false)
  const params = { project_id, deployment: d.oid, head }
  function select(k: string) {
    const step = state.steps[k]
    pick(k)
    mark(step.effective ? "ready" : step.status === "failed" ? "failed" : "pending")
    change(step.spent == null ? "" : amount(step.spent))
    edit(true)
  }
  return (
    <div className="cloudCols">
      <section>
        <small>01　/　DEPENDENCIES</small>
        <h3>服務驗收順序</h3>
        <p>
          {d.targets.environment} · {d.assessment?.name ?? "自訂組合"} · Git {head.slice(0, 8) || "尚無提交"}
        </p>
        {order.map((k) => {
          const step = state.steps[k]
          if (!step) return null
          return (
            <button
              className="cloudOption"
              key={k}
              aria-pressed={active === k && editing}
              onClick={() => select(k)}
            >
              <span>
                <b>
                  {services[k]}　{d.targets[k]}
                </b>
                <br />
                {step.requires.length
                  ? "前置服務 · " + step.requires.map((dep) => services[dep]).join("、")
                  : "可獨立驗收"}
              </span>
              <strong>
                {step.effective
                  ? "已驗收"
                  : step.status === "failed"
                    ? "異常"
                    : !step.unblocked
                      ? "等待上游"
                      : step.status === "ready"
                        ? "需複驗"
                        : "待驗收"}
                <br />
                {step.spent == null ? "未填報" : dollars(step.spent)}
              </strong>
            </button>
          )
        })}
        <p>由 Owner 逐層回填。上游異常或 Git 版本改變後需重新驗收。請先在供應商端完成實際部署與檢查。</p>
        <button
          disabled={busy}
          onClick={() => void work(async () => downloadPackage(await call<Manifest>("cloud.export", params)))}
        >
          <Download />
          下載部署設定包
        </button>
        <p>包含服務清單、相依順序及支援平台的設定草稿。無原始碼、憑證或實際部署。</p>
      </section>
      <section>
        <small>02　/　MONTHLY COST</small>
        <h3>當月已填報支出 · {state.period}</h3>
        <strong>
          {dollars(state.spent)} ／ {d.budget ? dollars(d.budget.limit) : "未設上限"}
        </strong>
        {d.budget && <progress value={state.spent} max={Math.max(1, d.budget.limit)} />}
        <p>依 UTC 月份合計本案同環境費用，包含換方案前的支出。未填報項目未納入。</p>
        {state.bills.length > 0 && !editing && (
          <>
            <h4>本月支出與估算</h4>
            {state.bills.map((b) => {
              const current = d.targets[b.service] === b.provider
              const estimate = current ? d.budget?.costs[Object.keys(services).indexOf(b.service)] : undefined
              return (
                <div className="cloudBill" key={b.service + b.provider}>
                  <span>
                    {b.provider} {!current && "（先前方案）"}
                  </span>
                  <b>
                    {dollars(b.spent)} ／ {estimate != null ? dollars(estimate) : "—"}
                  </b>
                </div>
              )
            })}
          </>
        )}
        {state.alert !== "normal" && (
          <p role="alert">{state.alert === "over" ? "超出上限，暫停新發布。" : "已使用至少 80% 預算。"}</p>
        )}
        {editing ? (
          <>
            <h4>
              {services[active]} · {d.targets[active]}
            </h4>
            <label>
              驗收狀態
              <select aria-label="驗收狀態" value={status} onChange={(e) => mark(e.target.value)}>
                <option value="pending">待驗收</option>
                <option value="ready" disabled={!v.unblocked || !head}>
                  已驗收
                </option>
                <option value="failed">異常</option>
              </select>
            </label>
            <label>
              本月累計（USD）
              <input
                aria-label="本月累計（USD）"
                type="number"
                min="0"
                step="0.01"
                value={amountText}
                onChange={(e) => change(e.target.value)}
              />
            </label>
            <p>請輸入本月累計金額，這次填報會取代原金額，保留舊紀錄。驗收不會觸發遠端操作。</p>
            <button
              className="primary"
              disabled={busy || !Number.isFinite(cents(amountText))}
              onClick={() =>
                void work(async () => {
                  await call("cloud.record", {
                    ...params,
                    revision: state.revision,
                    period: state.period,
                    service: active,
                    status,
                    spent: cents(amountText),
                  })
                  await load()
                  edit(false)
                })
              }
            >
              <CheckCircle2 />
              儲存填報
            </button>
          </>
        ) : (
          <p>選擇服務可更新費用與驗收狀態。</p>
        )}
      </section>
    </div>
  )
}
export default function Cloud(props: Props) {
  const [state, set] = useState<Status>()
  const [infra, manage] = useState(false)
  const [planning, plan] = useState(!props.previous)
  const [error, warn] = useState(false)
  async function load() {
    const r = await call<Status>("cloud.status", { project_id: props.project_id })
    if (r.head !== props.head || (r.deployment?.oid ?? "") !== props.previous) throw Error("cloud_stale")
    set(r)
  }
  useEffect(() => {
    void load().catch(() => warn(true))
  }, [])
  return (
    <div className="cloudPanel">
      <header>
        <button disabled={props.busy} onClick={props.back}>
          <ArrowLeft />
          返回
        </button>
        <b>
          <CloudIcon />
          雲端規劃
        </b>
        {state?.deployment && (
          <button
            disabled={props.busy}
            onClick={() => {
              plan(false)
              manage(!infra)
            }}
          >
            {infra ? "服務與費用" : "基礎設施"}
          </button>
        )}
        {state?.deployment && !infra && (
          <button disabled={props.busy} onClick={() => plan(!planning)}>
            {planning ? "服務與費用" : "比較新方案"}
          </button>
        )}
      </header>
      {error ? (
        <p>讀取失敗，請重新整理工作區。</p>
      ) : state ? (
        <fieldset disabled={props.busy}>
          {infra ? (
            <Infra {...props} />
          ) : planning || !state.deployment ? (
            <Comparison {...props} state={state} />
          ) : (
            <Resources {...props} state={state} d={state.deployment} load={load} />
          )}
        </fieldset>
      ) : (
        <p>讀取部署狀態…</p>
      )}
    </div>
  )
}
