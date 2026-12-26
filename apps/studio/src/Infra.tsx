import { useState, useEffect } from "react"
import { Database, Server, Globe, RefreshCw, ShieldCheck, History } from "lucide-react"
import { call } from "./client"
import { dollars } from "./Deployment"
import "./infra.css"

type Mode = "simulate" | "live"
type Snapshot = {
  revision: number
  phase: string
  pending?: boolean
  id?: string
  account?: string
  previous?: string
  healthy?: string
  image?: string
  error?: string
  bill?: { spent: number; forecast: number; period: string; rows: number; through: number }
}
type Item = {
  service: string
  target: string
  provider: string
  resource: string
  live: Snapshot
  simulate: Snapshot
}
type Status = {
  head: string
  deployment: string
  environment: string
  items: Item[]
  devops?: { name: string }
  history: {
    revision: number
    target: string
    environment: string
    mode: Mode
    action: string
    phase: string
    at: string
    error?: string
  }[]
}
type Request = {
  project_id: string
  head: string
  deployment: string
  service: string
  revision: number
  mode: Mode
  account: string
  action: string
  image: string
}
type Plan = {
  request: { method: string; url: string; body: unknown }
  costs: { spent: number; budget?: { limit: number } }
  approval: string
  confirmation: string
}
type Props = {
  project_id: string
  head: string
  previous: string
  work: (fn: () => Promise<void>) => Promise<void>
}
const phases: Record<string, string> = {
  idle: "未建立",
  empty: "尚未發布",
  pending: "處理中",
  building: "建置中",
  ready: "可用",
  failed: "失敗",
  unknown: "待核對",
  interrupted: "已中斷",
  synced: "已讀帳單",
}
const actions: Record<string, string> = {
  create: "建立資源",
  check: "查詢狀態",
  deploy: "更新映像",
  rollback: "回復前一版",
  watch: "DevOps 追蹤建置",
  billing: "讀取本月費用",
}
const examples: Record<string, string> = {
  render: "tea-… 或 usr-…",
  cloudflare: "32 位十六進位帳戶 ID",
  vercel: "team_…",
}
const advice: Record<string, string> = {
  "Cloudflare Pages":
    "Direct Upload 建立後無法改為 Git 整合。首次上傳請至 Pages，回復限已記錄且仍保留的正式部署。",
  "Render Web Service":
    "使用同一個公開 Docker Hub 映像庫，須提供 /health。請先核對映像摘要與 Git 提交，建立時會部署並開放 HTTP 服務。",
  "Render Postgres": "Oregon · PostgreSQL 16 · 0.1c-256mb。停用外部 IP 存取，資料庫連線與遷移須另行設定。",
  Vercel: "建立專案後，請到發布中心使用專案 ID 送審與發布。費用只統計可歸屬本專案的明細。",
}
const guides: Record<string, Record<string, string>> = {
  "Render Web Service": {
    映像部署與回復: "https://render.com/docs/deploying-an-image",
    建立服務: "https://api-docs.render.com/reference/create-service",
  },
  "Render Postgres": {
    "建立 PostgreSQL": "https://api-docs.render.com/reference/create-postgres",
    私有網路: "https://render.com/docs/private-network",
  },
  "Cloudflare Pages": {
    "Direct Upload": "https://developers.cloudflare.com/pages/get-started/direct-upload/",
    回復正式部署: "https://developers.cloudflare.com/pages/configuration/rollbacks/",
  },
  Vercel: {
    建立專案: "https://vercel.com/docs/rest-api/projects/create-a-new-project",
    帳單明細與權限: "https://vercel.com/docs/rest-api/billing/list-focus-billing-charges",
    正式部署回復: "https://vercel.com/docs/deployments/rollback-production-deployment",
  },
}

function Guides({ target }: { target: string }) {
  const [copied, set] = useState("")
  return (
    <details className="infraGuides">
      <summary>官方使用說明</summary>
      {Object.entries(guides[target]).map(([title, url]) => (
        <div key={url}>
          <div className="infraRow">
            <b>{title}</b>
            <button
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(url)
                  set(url)
                } catch {
                  set("manual")
                }
              }}
            >
              {copied === url ? "已複製" : "複製網址"}
            </button>
          </div>
          <code>{url}</code>
        </div>
      ))}
      {copied === "manual" && <p>請選取上方網址手動複製。</p>}
    </details>
  )
}

const failures: Record<string, string> = {
  infra_no_charges: "沒有可歸屬的費用",
  infra_access: "帳戶權限不足",
  infra_rate: "請求過於頻繁",
  credential_missing: "尚未綁定憑證",
  vault_unavailable: "無法讀取系統鑰匙圈",
  infra_network: "連線失敗",
  infra_interrupted: "作業中斷",
  infra_response: "無法確認平台回應",
  infra_remote: "平台拒絕請求",
  cloud_stale: "專案或預算已變更",
}

export default function Infra(props: Props) {
  const [data, set] = useState<Status>()
  const [mode, switchMode] = useState<Mode>("simulate")
  const [index, choose] = useState(0)
  const [error, warn] = useState(false)
  async function load() {
    const d = await call<Status>("infra.status", { project_id: props.project_id })
    if (d.head !== props.head || d.deployment !== props.previous) throw Error("cloud_stale")
    set(d)
  }
  useEffect(() => {
    void load().catch(() => warn(true))
  }, [])
  const item = data?.items[index]
  const pending = data?.items.some((i) => i.live.pending)
  useEffect(() => {
    if (pending && !error) {
      const timer = setTimeout(() => void load().catch(() => warn(true)), 2000)
      return () => clearTimeout(timer)
    }
  }, [data, error])
  if (error) return <p role="alert">無法讀取，請重新整理工作區。</p>
  if (!data) return <p>讀取資源中…</p>
  if (!item) return <p>此方案尚未提供自動化操作。請使用「服務與費用」下載部署設定包。</p>
  const live = mode === "live"
  return (
    <div className="cloudCols infra">
      <section>
        <small>01　/　INFRASTRUCTURE</small>
        <div className="infraRow">
          <h3>
            {data.environment} · Git {data.head.slice(0, 8) || "尚無提交"}
          </h3>
          <button title="更新雲端作業紀錄" onClick={() => props.work(load)}>
            <RefreshCw />
            重新整理
          </button>
        </div>
        <div className="infraModes">
          <button aria-pressed={!live} onClick={() => switchMode("simulate")}>
            本機演練
          </button>
          <button aria-pressed={live} onClick={() => switchMode("live")}>
            連線模式
          </button>
        </div>
        {live ? (
          <p role="alert">將使用真實帳戶。建立或更新資源可能產生費用。</p>
        ) : (
          <p>使用合成資料，不連線、不計費，也不會更新服務驗收。</p>
        )}
        {data.items.map((i, n) => {
          const Icon = i.service === "database" ? Database : i.service === "backend" ? Server : Globe
          return (
            <button
              className="cloudOption"
              key={i.service}
              aria-pressed={n === index}
              onClick={() => choose(n)}
            >
              <Icon />
              <span>
                <b>{i.target}</b>
                <br />
                {i.resource}
              </span>
              <strong>{phases[i[mode].phase]}</strong>
            </button>
          )
        })}
        <p>僅列出已支援的服務。平台狀態與 Owner 驗收分開記錄。</p>
        <h4>
          <History />
          最近作業
        </h4>
        {data.history.length === 0 && <p>完成第一筆演練後，可在這裡回查結果。</p>}
        {data.history.map((h) => (
          <div className="infraRecord" key={h.revision} title={new Date(h.at).toLocaleString()}>
            <span>
              {h.mode === "live" ? "連線" : "演練"} · {h.environment} · {h.target}
            </span>
            <span>
              {actions[h.action]} · {phases[h.phase]} {h.error && (failures[h.error] ?? h.error)}
            </span>
          </div>
        ))}
      </section>
      <Operation
        key={[item.resource, mode, item[mode].revision].join("-")}
        {...props}
        item={item}
        mode={mode}
        load={load}
        data={data}
      />
    </div>
  )
}

function Operation({
  project_id,
  head,
  previous,
  work,
  item,
  mode,
  load,
  data,
}: Props & { item: Item; mode: Mode; load: () => Promise<void>; data: Status }) {
  const state = item[mode]
  const live = mode === "live"
  const [account, bind] = useState(state.account ?? "")
  const [image, change] = useState("")
  const [action, select] = useState(state.id ? "check" : "create")
  const [confirmation, type] = useState("")
  const [plan, show] = useState<Plan>()
  const web = item.service === "backend"
  const needsImage = web && (action === "create" || action === "deploy")
  const ops = state.id
    ? [
        "check",
        ...(data.devops ? ["watch"] : []),
        ...(web ? ["deploy"] : []),
        ...(state.previous || (web && state.healthy && state.healthy !== state.image) ? ["rollback"] : []),
        ...(item.provider === "vercel" ? ["billing"] : []),
      ]
    : ["create"]
  const req: Request = {
    project_id,
    head,
    deployment: previous,
    service: item.service,
    mode,
    action,
    revision: state.revision,
    account: live ? account : "",
    image: needsImage ? image : "",
  }
  const bill = state.bill
  const cmd =
    "arch-core --bind-cloud-key " +
    project_id +
    " " +
    data.environment +
    " " +
    item.provider +
    " " +
    (/^[a-zA-Z0-9_-]+$/.test(account) ? account : "ACCOUNT_ID")
  function reset() {
    show(undefined)
    type("")
  }
  return (
    <section>
      <small>02　/　{live ? "LIVE" : "SIMULATION"}</small>
      <h3>{item.target}</h3>
      <p>{advice[item.target]}</p>
      <Guides target={item.target} />
      {state.id && (
        <p>
          資源 ID　<code>{state.id}</code>
        </p>
      )}
      {state.error && (
        <p role="alert">{failures[state.error] ?? state.error}。請先到平台核對結果，再決定是否重試。</p>
      )}
      {live && (
        <>
          <label>
            帳戶 ID
            <input
              disabled={!!state.id}
              value={account}
              placeholder={examples[item.provider]}
              onChange={(e) => {
                bind(e.target.value)
                reset()
              }}
            />
          </label>
          <details>
            <summary>在本機鑰匙圈管理憑證</summary>
            <p>在終端機執行，依提示輸入 Token。僅限本專案、環境、平台與帳戶。</p>
            <code>{cmd}</code>
            <p>移除本機憑證</p>
            <code>{cmd.replace("--bind-", "--forget-")}</code>
          </details>
        </>
      )}
      {bill && (
        <div className="infraBill">
          <small>
            {bill.period} · USD · {live ? "最近同步" : "合成明細"}
          </small>
          <div className="infraRow">
            <span>累計費用</span>
            <strong>{dollars(bill.spent)}</strong>
          </div>
          <div className="infraRow">
            <span>月底推估</span>
            <strong>{dollars(bill.forecast)}</strong>
          </div>
          <p>
            截至 {bill.through} 日，共 {bill.rows} 筆。依日均推估，未含團隊共用支出。未覆寫手動填報。
          </p>
        </div>
      )}
      <label>
        維運操作
        <select
          value={action}
          onChange={(e) => {
            select(e.target.value)
            reset()
          }}
        >
          {ops.map((a) => (
            <option value={a} key={a}>
              {actions[a]}
            </option>
          ))}
        </select>
      </label>
      {needsImage && (
        <label>
          映像摘要
          <input
            placeholder="docker.io/org/api@sha256:…"
            value={image}
            onChange={(e) => {
              change(e.target.value)
              reset()
            }}
          />
        </label>
      )}
      {action === "watch" && <p>{data.devops?.name} · 建置中每 5 秒查詢，最多 3 次。</p>}
      {action === "billing" && <p>平台回傳整個團隊的月明細，Core 在本機篩選專案，只保存合計與推估。</p>}
      {!plan ? (
        <div className="cloudActions">
          <button
            className="primary"
            disabled={state.pending || (live && !account) || (needsImage && !image)}
            onClick={() => work(async () => show(await call<Plan>("infra.preview", req)))}
          >
            <ShieldCheck />
            預覽請求
          </button>
        </div>
      ) : (
        <div className="infraPlan">
          <h4>核對外送內容</h4>
          <p>
            環境已填報 {dollars(plan.costs.spent)} ·{" "}
            {plan.costs.budget ? "上限 " + dollars(plan.costs.budget.limit) : "未設定上限"}
          </p>
          <code>
            {plan.request.method} {plan.request.url}
          </code>
          {!!plan.request.body && <pre>{JSON.stringify(plan.request.body, null, 2)}</pre>}
          {plan.confirmation && (
            <>
              <p role="alert">真實寫入可能收費。請輸入下列文字確認。</p>
              <code>{plan.confirmation}</code>
              <input aria-label="操作確認" value={confirmation} onChange={(e) => type(e.target.value)} />
            </>
          )}
          <div className="cloudActions">
            <button
              className="primary"
              disabled={confirmation !== plan.confirmation}
              onClick={() =>
                work(async () => {
                  await call("infra.apply", { request: req, confirmation, approval: plan.approval })
                  reset()
                  await load()
                })
              }
            >
              {live ? "送出至雲端" : "執行演練"}
            </button>
            <button onClick={reset}>取消</button>
          </div>
        </div>
      )}
    </section>
  )
}
