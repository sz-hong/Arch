import { ShieldCheck } from "lucide-react"
import { money } from "./client"

type Conflict = { node: string; metric: string; previous: number; current: number }
export type Briefing = {
  released: number
  passed: number
  simulated: number
  held: number
  owner: number
  handoffs: number
  issues: { key: string; title: string; state: string; reason: string | null; conflict: Conflict | null }[]
}
export type Receipt = {
  review?: {
    outcome: string
    reason: string
    digest: string
    lead: string | null
    qa: string | null
    detail: { lead: string; qa: string; conflict?: Conflict }
  } | null
  handoffs?: { source_run: string; key: string; attempt: number; mode: string }[]
}

const departments: Record<string, string> = {
  market: "市場研究",
  research: "研發",
  product: "產品",
  engineering: "工程",
  marketing: "行銷",
  qa: "品質保證",
}
const modes: Record<string, string> = {
  summary: "限摘要、限制與指標",
  owner: "Owner 核准全文",
  digest: "僅版本雜湊",
}
const outcomes: Record<string, string> = {
  pass: "規則通過",
  simulation: "模擬核對",
  owner: "提請 Owner 複核",
  blocked: "交付受阻",
  return: "退回補件",
}
const checks: Record<string, string> = {
  pass: "通過",
  skipped: "未執行",
  echo: "模擬回顯",
  digest: "版本核對",
  return: "退回",
  conflict: "指標衝突",
}

function difference(c: Conflict) {
  return c.metric + "　" + departments[c.node] + " " + c.previous + " ／ 本次 " + c.current
}
function issueLabel(i: Briefing["issues"][number]) {
  if (i.conflict) return difference(i.conflict)
  if (i.state === "review") return "待複核"
  if (i.state !== "approval") return "工作受阻"
  return ["qa_mismatch", "missing_evidence", "invalid_delivery"].includes(i.reason ?? "")
    ? "補件待核准"
    : "待核准派送"
}
export function Report({
  data,
  locked,
  select,
}: {
  data: Briefing
  locked: boolean
  select: (key: string) => void
}) {
  return (
    <div className="teamReport">
      <strong>
        <ShieldCheck size={16} />
        總經理彙整
      </strong>
      <span>規則通過 {data.passed}</span>
      {data.released > 0 && <span>Owner 放行 {data.released}</span>}
      {data.simulated > 0 && <span>模擬 {data.simulated}</span>}
      <span>交接 {data.handoffs}</span>
      <span>預留 {money(data.held)}</span>
      <b>待處理節點 {data.owner}</b>
      {data.issues.map((i) => (
        <button key={i.key} disabled={locked} onClick={() => select(i.key)}>
          {i.title} · {issueLabel(i)}
        </button>
      ))}
    </div>
  )
}

export default function Delivery({
  receipt: { review: v, handoffs },
  released,
  qaNode,
}: {
  receipt: Receipt
  released: boolean
  qaNode: boolean
}) {
  return (
    <div className="teamReceipt">
      {v && (
        <>
          <strong>
            {outcomes[v.outcome]}
            {released && v.outcome === "owner" && " · 已由 Owner 放行"}
          </strong>
          <div>
            主管 {v.lead ?? "未指派"} · {checks[v.detail.lead]}
          </div>
          <div>
            QA {v.qa ?? (qaNode && v.lead ? "主管覆核" : "未指派")} · {checks[v.detail.qa]}
          </div>
          {v.detail.conflict && <b>{difference(v.detail.conflict)}</b>}
          <small title={v.digest}>
            審查代碼　{v.reason} · {v.digest.slice(0, 8)}
          </small>
        </>
      )}
      {handoffs?.map((h) => (
        <div key={h.source_run} title={h.source_run}>
          ← {departments[h.key]} v{h.attempt} · {modes[h.mode]}
        </div>
      ))}
    </div>
  )
}
