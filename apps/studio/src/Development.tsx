import { useState } from "react"
import { ArrowLeft, ArrowRight, CheckCircle2, GitBranch, GitMerge, ShieldCheck, Workflow } from "lucide-react"
import { call, money } from "./client"
import type { Products, Recipe } from "./BuildPanel"
import "./development.css"

type Assignment = {
  recipe: Recipe
  name: string
  model: string
  profile_id: string
  attempt: number
  reserved: number
}
type Job = Assignment & {
  run_id: string
  proposal: string | null
  state: string
  actual: number | null
  reason: string | null
  report: null | {
    passed: boolean
    error?: string
    line?: number
    tests: { name: string; passed: boolean }[]
  }
}
export type Batch = {
  id: string
  plan_id: string
  goal: string
  head: string
  final_oid: string | null
  qa: string
  state: "running" | "failed" | "integrated" | "cancelled"
  reason: string | null
  jobs: Job[]
}
type Quote = {
  request: { project_id: string; plan_id: string; head: string; revision: number }
  approval: string
  qa: string
  retry: string | null
  jobs: (Assignment & { origin: string | null; messages: { role: string; content: string }[] })[]
}
type Props = {
  project_id: string
  head: string
  products: Products
  selected: string
  busy: boolean
  paused: boolean
  dirty: (p: string) => boolean
  work: (f: () => Promise<void>) => Promise<void>
  refresh: () => Promise<void>
  back: (r?: Recipe) => void
}
const states: Record<string, string> = {
  running: "執行中",
  failed: "待處理",
  integrated: "已整合",
  cancelled: "已取消",
  queued: "排隊中",
  completed: "等待 QA",
  interrupted: "已中斷",
  cancelling: "取消中",
}
const reasons: Record<string, string> = {
  qa_failed: "測試未通過。已通過的分支會保留，僅需修復失敗的項目。",
  workspace_stale: "版本或派任已變更。請取消本批，重新檢查分工。",
  sandbox_unavailable: "無法啟動隔離測試。請檢查本機環境。",
}
const display = (s: string | null) => (s ? s.slice(0, 8) : "初始版本")
function Task({ job: j }: { job: Job }) {
  const r = j.report
  return (
    <article className="devTask">
      <div>
        <GitBranch size={15} />
        <strong>{j.recipe}.py</strong>
        <small>第 {j.attempt} 次</small>
        <b data-ok={r?.passed}>{r ? (r.passed ? "通過" : "未通過") : (states[j.state] ?? j.state)}</b>
      </div>
      <p>
        {j.name} · {j.model}
      </p>
      <small title={j.run_id}>
        任務 {display(j.run_id)}　{j.proposal && "分支 " + display(j.proposal) + "　"}
        {j.actual === null ? "預留 " + money(j.reserved) : "結算 " + money(j.actual)}
      </small>
      {r?.tests.length ? (
        <details>
          <summary>
            測試 {r.tests.filter((t) => t.passed).length} / {r.tests.length}
          </summary>
          {r.tests.map((t) => (
            <div key={t.name} data-ok={t.passed}>
              {t.passed ? "✓" : "×"} {t.name}
            </div>
          ))}
        </details>
      ) : null}
      {(j.reason || r?.error) && (
        <small>
          {j.reason ?? r?.error}
          {r?.line ? " · 第 " + r.line + " 行" : ""}
        </small>
      )}
    </article>
  )
}
export default function Development({
  project_id,
  head,
  products,
  selected,
  busy,
  paused,
  dirty,
  work,
  refresh,
  back,
}: Props) {
  const active = products.batches.find((b) => b.state === "running" || b.state === "failed")
  const [planId, choose] = useState(active?.plan_id || selected || products.plans[0]?.plan_id || "")
  const [quote, show] = useState<Quote>()
  const [stopping, confirmStop] = useState(false)
  const plan = products.plans.find((p) => p.plan_id === planId)
  const batch = active ?? products.batches.find((b) => b.plan_id === planId)
  const canRetry =
    batch?.state === "failed" &&
    batch.head === head &&
    !batch.jobs.some((j) => j.attempt === 2 && !j.report?.passed)
  const prepare = () =>
    plan &&
    void work(async () =>
      show(
        await call<Quote>("build.propose", {
          project_id,
          head,
          plan_id: plan.plan_id,
          revision: plan.revision,
        }),
      ),
    )
  const approve = () =>
    quote &&
    void work(async () => {
      await call("build.launch", { request: quote.request, approval: quote.approval })
      show(undefined)
      await refresh()
    })
  const stop = () =>
    active &&
    void work(async () => {
      await call("build.cancel", { project_id, batch_id: active.id })
      confirmStop(false)
      await refresh()
    })
  const draft =
    quote?.jobs.some((j) => dirty(j.recipe + ".py")) ||
    (!!quote?.retry && batch?.jobs.some((j) => dirty(j.recipe + ".py")))
  const outdated = quote && (quote.request.head !== head || quote.request.revision !== plan?.revision)
  const targets = [...new Set(batch?.jobs.map((j) => j.recipe))]
  return (
    <div className="bp dev">
      <aside>
        <button className="bpBack" disabled={busy} onClick={() => back()}>
          <ArrowLeft />
          返回建置
        </button>
        <h3>
          <Workflow />
          工程交付
        </h3>
        <label>
          產品計畫
          <select
            value={planId}
            disabled={busy || !!active || !!quote}
            onChange={(e) => choose(e.target.value)}
          >
            {!products.plans.length && <option value="">尚無待驗收計畫</option>}
            {products.plans.map((p) => (
              <option key={p.plan_id} value={p.plan_id}>
                {p.goal}
              </option>
            ))}
          </select>
        </label>
        <small>
          {plan
            ? "計畫 v" + plan.revision + " · 基準 " + display(head)
            : "請在任務規劃建立含「登入」或「Todo」的產品計畫，等候五個部門完成工作。"}
        </small>
        {!quote && (!active || canRetry) && (
          <button className="primary" disabled={busy || !plan || paused} onClick={prepare}>
            {canRetry ? "預覽修復分工" : "預覽工程分工"}
            <ArrowRight />
          </button>
        )}
        {!quote &&
          active &&
          (stopping ? (
            <>
              <small>停止未完成的任務並解除計畫鎖定。已外送的請求可能收費，已建立的分支會保留。</small>
              <button onClick={stop} disabled={busy}>
                確認取消交付
              </button>
              <button disabled={busy} onClick={() => confirmStop(false)}>
                返回
              </button>
            </>
          ) : (
            <button disabled={busy} onClick={() => confirmStop(true)}>
              取消本批交付
            </button>
          ))}
        {paused && <small>公司已暫停派送。</small>}
        <div className="bpNote">
          <b>
            <ShieldCheck />
            交付範圍
          </b>
          <small>
            限登入與 Todo 兩個 Python 原型。每個工程人員只取得自己的目標檔，QA 在本機執行隔離測試。
          </small>
        </div>
      </aside>
      <section>
        <h3>
          <GitBranch />
          總經理分工
        </h3>
        <h2>{(active?.goal ?? plan?.goal) || "從產品目標開始"}</h2>
        {quote ? (
          quote.jobs.map((j) => (
            <article className="devTask" key={j.recipe}>
              <div>
                <strong>{j.recipe}.py</strong>
                <b>{money(j.reserved)}</b>
              </div>
              <p>
                {j.name} · {j.model}
              </p>
              <small>
                {j.origin ?? "本機模擬"} · 第 {j.attempt} 次
              </small>
              <details>
                <summary>核對完整輸入</summary>
                {j.messages.map((m, i) => (
                  <pre key={i}>
                    {m.role}
                    {"\n"}
                    {m.content}
                  </pre>
                ))}
              </details>
            </article>
          ))
        ) : batch ? (
          batch.jobs.map((j) => <Task job={j} key={j.run_id} />)
        ) : (
          <div className="bpEmpty">
            <Workflow />
            <b>等待預覽分工</b>
            <small>預覽會列出檔案、指派人員、模型及預留費用，不會送出工作。</small>
          </div>
        )}
      </section>
      <section>
        <h3>
          <GitMerge />
          {quote ? "核准範圍" : "QA 與版本整合"}
        </h3>
        {quote ? (
          <div className="devDecision">
            <small>本次預留 · {quote.jobs.length} 項工作</small>
            <h2>{money(quote.jobs.reduce((n, j) => n + j.reserved, 0))}</h2>
            <p>QA　{quote.qa}</p>
            <p>
              核准後會派送上列輸入。遠端模型會收到整份目標檔案。所有項目通過測試後，自動整合到本機 Owner
              版本，取代同名檔案。
            </p>
            {quote.retry && (
              <p>整合範圍包含前次已通過的檔案。整批目標為 {targets.map((t) => t + ".py").join("、")}。</p>
            )}
            {quote.jobs.some((j) => j.profile_id === "mock") && (
              <p>
                免費 Mock 使用內建範例，既有非空白檔案限 4 KiB，會先測試原文，失敗時可自動以範例修復一次。
              </p>
            )}
            <small>付費修復須重新核准。整合後仍由 Owner 驗收。</small>
            {(draft || outdated) && (
              <p role="alert">
                {draft ? "目標檔有未儲存的草稿，請先回工作區處理。" : "版本已變更，請重新預覽。"}
              </p>
            )}
            <button className="primary" disabled={busy || paused || draft || outdated} onClick={approve}>
              核准派送與自動整合
            </button>
            <button disabled={busy} onClick={() => show(undefined)}>
              返回分工
            </button>
          </div>
        ) : batch ? (
          <div className="devDecision">
            <h2 data-ok={batch.state === "integrated" ? true : batch.state === "failed" ? false : undefined}>
              {states[batch.state]}
            </h2>
            <p>QA　{batch.qa}</p>
            <small>
              交付 {display(batch.id)} · 基準 {display(batch.head)}
            </small>
            {batch.reason && <p>{reasons[batch.reason] ?? batch.reason}</p>}
            {batch.state === "running" && <p>背景處理中。可關閉視窗，稍後回來查閱。</p>}
            {batch.state === "integrated" && (
              <>
                <strong>
                  <CheckCircle2 size={16} /> Owner 版本 {display(batch.final_oid)}
                </strong>
                {batch.final_oid === head ? (
                  <>
                    <p>請先在本機試用成果，再到「任務規劃」驗收。</p>
                    {targets.map((t) => (
                      <button
                        key={t}
                        className="primary"
                        disabled={busy || dirty(t + ".py")}
                        onClick={() => back(t)}
                      >
                        預覽 {t}.py
                        <ArrowRight />
                      </button>
                    ))}
                  </>
                ) : (
                  <p>目前版本已變更，請重新測試。</p>
                )}
              </>
            )}
          </div>
        ) : (
          <div className="bpNote">
            <b>
              <ShieldCheck />由 Owner 最終驗收
            </b>
            <p>各檔案在獨立 Git 分支上開發。任何一項測試失敗，原本的 Owner 版本都會保留。</p>
          </div>
        )}
      </section>
    </div>
  )
}
