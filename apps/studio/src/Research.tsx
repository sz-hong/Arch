import { lazy, Suspense, useEffect, useState } from "react"
import {
  ArrowRight,
  CheckCircle2,
  CircleDashed,
  FlaskConical,
  Layers,
  Play,
  RefreshCw,
  ShieldCheck,
  XCircle,
} from "lucide-react"
import { call, bytes, money, type Control, type Project } from "./client"
import { useResume } from "./pages"
import { Training } from "./Training"
import "./research.css"

const Official = lazy(() => import("./Official"))

type Stats = {
  samples: number
  attempts: number
  completed: number
  correct: number
  evaluated: number
  cost: number
  inputs: number
  outputs: number
  avg_ms: number
}
type Report = {
  version: string
  sha256: string
  suite: string
  author: string
  qa: string
  elapsed_ms: number
  passed: boolean
  tests: { name: string; passed: boolean }[]
  error: string | null
  baseline: Stats
}
const labels = {
  queued: "等待驗證",
  manual: "需人工評估",
  verified: "待核准",
  failed: "驗證失敗",
  adopt: "已採用",
  dismiss: "已擱置",
  retry: "等待重測",
  retire: "已停用",
}
type State = keyof typeof labels
const decisions = {
  adopt: ["採用此版本", "限本專案的原始對話使用，只能手動執行。原本的模型派送設定保持不變。"],
  dismiss: ["擱置研究", "保留歷史指標與證據，後續同類輸入不會重開研究。"],
  retire: ["停用能力", "立即撤回來源及部門成員的使用權。要再次採用，必須重新驗證並核准。"],
  retry: ["重新驗證", "交由同案研發及 QA 再次執行隔離測試。完成後須另行核准。"],
}
type Action = keyof typeof decisions
export type Study = {
  id: string
  session_id: string
  project_id: string
  profile_id: string
  employee: string
  department: string | null
  model: string
  state: State
  revision: number
  available: boolean
  current: boolean
  seq: number
  created_at: string
  uses: number
  last_ms: number | null
  contract: { kind: string; name: string; example: string }
  report: Report | null
  metrics: Stats
  history: { action: State; revision: number; created_at: string; reason: string | null }[]
  sources: string[]
}
type Feed = {
  items: Study[]
  before: number | null
  team: { archived: boolean; research: number; qa: number }
}
const errors: Record<string, string> = {
  training_denied: "目前派任、課程或考核不符合授權條件，請重新整理。",
  training_stale: "課程、成績或來源版本已更新，請重新整理研究。",
  research_denied: "權限或派任已變更，請核對來源對話及研發與 QA 的有效身分。",
  research_stale: "此版本已變動，請重新整理再確認。",
  paused: "公司已暫停派送。",
  busy: "目前沒有可用名額，請核對工作佇列及資源限制。",
  outside_contract: "格式或範圍不符，請核對範例。沒有呼叫模型。",
  sensitive_input: "請移除敏感內容。",
  sandbox_unavailable: "本機隔離環境無法使用。",
  worker_interrupted: "隔離工作已中斷。",
  invalid_result: "結果未通過核對，請停用此版本並複查。",
}
const formats: Record<string, string> = {
  Rule: "依序填入現有量和最低庫存。低於門檻才補貨。",
  Algorithm: "輸入 2 至 20 筆非負整數，以空格分隔。",
  Script: "依序填入 TWD 或 USD、整數報價和年繳或月繳。保留原付款週期。",
  Workflow: "依序填入 TWD 或 USD、全年總價和月付金額。比較同一年期的費用。",
  Skill: "只有文字格式重複，缺少可獨立驗證的答案。請人工評估是否適合撰寫 Skill。",
}
function rate(n: number, d: number) {
  return d ? Math.round((n / d) * 100) + "%" : "未評量"
}
function Comparison({ study }: { study: Study }) {
  const { metrics: m, report: r } = study
  const count = r?.tests.filter((t) => t.passed).length ?? 0
  const [volume, units] = useState("100")
  const [overhead, charge] = useState("0")
  const [coverage, cover] = useState("100")
  const valid =
    [volume, coverage].every((x) => /^\d{1,6}$/.test(x)) &&
    Number(coverage) <= 100 &&
    Number(volume) > 0 &&
    /^\d{1,6}(\.\d{1,6})?$/.test(overhead)
  const net = Math.round(
    ((m.cost / m.attempts) * Number(volume) * Number(coverage)) / 100 - Number(overhead) * 1000000,
  )
  return (
    <>
      <div className="rdStats">
        {[
          ["不同輸入", String(m.samples), m.attempts + " 次模型任務"],
          [
            "Token 用量",
            (m.inputs + m.outputs).toLocaleString(),
            m.inputs + " 輸入 · " + m.outputs + " 輸出",
          ],
          ["模型費用", money(m.cost), "已結算 · 含重試"],
          ["平均耗時", m.avg_ms + " ms", "派送至結束"],
        ].map(([label, v, desc]) => (
          <div key={label}>
            <small>{label}</small>
            <b>{v}</b>
            <small>{desc}</small>
          </div>
        ))}
      </div>
      <div className="rdCompare">
        <section>
          <b>歷史模型完成率</b>
          <strong>{rate(m.completed, m.attempts)}</strong>
          <p>
            完成 {m.completed} / {m.attempts} 次
          </p>
          <progress max={m.attempts} value={m.completed} />
          <small>
            {study.profile_id.startsWith("mock")
              ? "歷史模擬紀錄"
              : m.evaluated
                ? "答案精確符合 " + m.correct + " / " + m.evaluated + " 次"
                : "缺少答案驗收標準"}
          </small>
        </section>
        <section>
          <b>隔離驗證</b>
          <strong>{r ? rate(count, r.tests.length) : "—"}</strong>
          <p>{r ? "通過 " + count + " / " + r.tests.length + " 項合成測試" : "尚未取得測試結果"}</p>
          <progress max={r?.tests.length || 1} value={count} />
          <small>{r ? "整批 " + r.elapsed_ms + " ms · 0 Token · 無模型費用" : "不會傳送原始對話"}</small>
        </section>
      </div>
      {r?.passed && (
        <details className="rdForecast">
          <summary>估算可節省的 API 費用</summary>
          <div className="rdLine">
            <label>
              預期任務數
              <input inputMode="numeric" value={volume} onChange={(e) => units(e.target.value)} />
            </label>
            <label>
              可替代比例 %
              <input inputMode="numeric" value={coverage} onChange={(e) => cover(e.target.value)} />
            </label>
            <label>
              額外總成本 USD
              <input inputMode="decimal" value={overhead} onChange={(e) => charge(e.target.value)} />
            </label>
          </div>
          <b>
            {valid ? (net < 0 ? "預估增加 " : "預估節省 ") + money(Math.abs(net)) : "請檢查數量、比例及成本"}
          </b>
          <p>
            歷史每次平均模型費用 × 預期任務數 ×
            可替代比例，扣除額外成本。請計入研發、驗證、維護和本機運算費用。這是情境估算，尚未入帳。
          </p>
        </details>
      )}
    </>
  )
}

export function Research({
  project,
  projects,
  control,
}: {
  project: Project
  projects: Project[]
  control: Control
}) {
  const [pid, choose] = useState(project.project_id)
  const [feed, setFeed] = useState<Feed>()
  const [selected, select] = useState("")
  const [page, setPage] = useState<number>()
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  const [decision, ask] = useState<Action>()
  const [reason, write] = useState("")
  const [official, browse] = useState(false)
  const [training, teach] = useState(false)
  const [input, type] = useState("")
  const [output, show] = useState("")
  const study = feed?.items.find((r) => r.id === selected)
  const proof = study?.report
  async function perform(fn: () => Promise<unknown>) {
    lock(true)
    report("")
    try {
      await fn()
    } catch (e) {
      report(errors[e instanceof Error ? e.message : String(e)] ?? "無法確認結果，請重新整理並檢查紀錄。")
    } finally {
      lock(false)
    }
  }
  function focus(item?: Study) {
    teach(false)
    select(item?.id ?? "")
    ask(undefined)
    write("")
    type(item?.contract.example ?? "")
    show("")
    report("")
  }
  async function load(project_id: string, before?: number, id?: string) {
    const data = await call<Feed>("research.list", { project_id, before })
    choose(project_id)
    setPage(before)
    setFeed(data)
    focus(data.items.find((r) => r.id === id) ?? data.items[0])
  }
  useEffect(() => {
    void perform(() => load(pid))
  }, [])
  useResume(() => {
    void perform(async () => {
      if (!study) return load(pid, page)
      setFeed(await call<Feed>("research.list", { project_id: pid, before: page }))
    })
  })
  const team = feed?.team
  function apply() {
    if (!decision || !study) return
    void perform(async () => {
      await call("research.change", {
        project_id: pid,
        study_id: study.id,
        revision: study.revision,
        reason: reason.trim(),
        action: decision,
      })
      ask(undefined)
      await load(pid, page, study.id)
    })
  }
  function invoke() {
    if (!study) return
    show("")
    void perform(async () => {
      const result = await call<{ output: string; elapsed_ms: number }>("research.use", {
        project_id: pid,
        study_id: study.id,
        session_id: study.session_id,
        revision: study.revision,
        input,
      })
      await load(pid, page, study.id)
      type(input)
      show(result.output)
    })
  }
  function action(kind: Action, primary = false) {
    return (
      <button
        className={primary ? "primary" : ""}
        onClick={() => {
          ask(kind)
          write("")
          report("")
        }}
      >
        {decisions[kind][0]}
      </button>
    )
  }
  const pending = study?.state === "queued" || study?.state === "retry"
  return (
    <div className="rd">
      <fieldset disabled={busy || !!decision} className="rdTop rdLine">
        <select aria-label="研究專案" value={pid} onChange={(e) => void perform(() => load(e.target.value))}>
          {projects.map((p) => (
            <option key={p.project_id} value={p.project_id}>
              {p.name}
              {p.archived ? " · 封存" : ""}
            </option>
          ))}
        </select>
        <span>
          <FlaskConical />
          研發 {team?.research ?? 0} 人
        </span>
        <span>
          <ShieldCheck />
          QA {team?.qa ?? 0} 人
        </span>
        <small>
          {control.paused ? "公司已暫停" : control.max_active ? "空閒時自動驗證" : "執行名額為零"}
        </small>
        <button aria-pressed={official} onClick={() => browse(!official)}>
          {official ? "改善任務" : "官方技術庫"}
        </button>
        <button title="重新整理研究" onClick={() => void perform(() => load(pid, page, selected))}>
          <RefreshCw />
        </button>
      </fieldset>
      {error && (
        <div role="alert" className="rdError">
          {error}
        </div>
      )}
      {official && (
        <Suspense fallback={<p>讀取官方技術庫…</p>}>
          <Official key={pid} pid={pid} paused={control.paused} />
        </Suspense>
      )}
      {!official && <div className="rdGrid">
        <fieldset disabled={busy || !!decision} className="rdRail">
          <div className="rdCaption">
            改善任務 <small>同案 · 最新在前</small>
          </div>
          <div className="rdRows">
            {feed?.items.map((s) => (
              <button key={s.id} aria-pressed={selected === s.id} onClick={() => focus(s)}>
                <span>
                  <small>
                    {s.contract.kind} · #{s.seq}
                  </small>
                  <em className={"rd-" + s.state}>{labels[s.state]}</em>
                </span>
                <b>{s.contract.name}</b>
                <small>
                  {s.employee} · {s.metrics.samples} 筆不同輸入
                </small>
              </button>
            ))}
            {!feed?.items.length && <p>{busy ? "讀取中…" : "尚未發現候選"}</p>}
          </div>
          <div className="rdLine">
            <button disabled={!page} onClick={() => void perform(() => load(pid))}>
              最新
            </button>
            <button disabled={!feed?.before} onClick={() => void perform(() => load(pid, feed!.before!))}>
              較早紀錄 <ArrowRight />
            </button>
          </div>
        </fieldset>
        <div className="rdBody" key={selected}>
          {!study ? (
            <div className="rdEmpty">
              <Layers />
              <h3>讓重複工作成為可重用的能力</h3>
              <p>
                同一對話和模型累積三筆不同輸入後，Core 會自動建立改善任務。可
                在同一對話分別送出以下範例。
              </p>
              <pre>
                報價月均 TWD 1200 年繳{"\n"}報價月均 TWD 2400 年繳{"\n"}報價月均 TWD 150 月繳
              </pre>
              <p>
                在「組織與員工」派任技術研發部和品質保證部人員，開放執行名額後重新整理。驗證不會新增專案或呼叫模型。
              </p>
            </div>
          ) : (
            <fieldset disabled={busy}>
              <div className="rdLine rdTitle">
                <span>{study.contract.kind}</span>
                <small>改善任務 #{study.seq}</small>
                <em className={"rd-" + study.state}>{labels[study.state]}</em>
              </div>
              <h2>{study.contract.name}</h2>
              <p>
                {study.department ?? "總經理"} · {study.employee} · {study.model} · 對話{" "}
                {study.session_id.slice(0, 8)}
              </p>
              {proof && !decision && (
                <div className="rdLine rdTabs">
                  <button
                    aria-pressed={!training}
                    onClick={() => {
                      teach(false)
                      report("")
                    }}
                  >
                    研發與驗證
                  </button>
                  <button
                    aria-pressed={training}
                    onClick={() => {
                      teach(true)
                      report("")
                    }}
                  >
                    部門培訓
                  </button>
                </div>
              )}
              {training ? (
                <Training study={study} control={control} perform={perform} />
              ) : decision ? (
                <form
                  className="rdCard"
                  onSubmit={(e) => {
                    e.preventDefault()
                    apply()
                  }}
                >
                  <h3>{decisions[decision][0]}</h3>
                  <p>{decisions[decision][1]}</p>
                  <label>
                    決策理由 · 請勿填入機密
                    <textarea
                      rows={4}
                      required
                      autoFocus
                      value={reason}
                      onChange={(e) => write(e.target.value)}
                    />
                  </label>
                  <div className="rdLine">
                    <small>{bytes(reason)} / 512 bytes</small>
                    <button
                      type="button"
                      onClick={() => {
                        ask(undefined)
                        report("")
                      }}
                    >
                      返回
                    </button>
                    <button className="primary" disabled={!reason.trim() || bytes(reason) > 512}>
                      確認{decisions[decision][0]}
                    </button>
                  </div>
                </form>
              ) : (
                <>
                  {!study.available && <p className="rdError">來源已凍結、撤任或封存，無法使用。</p>}
                  {study.state === "adopt" && study.current && study.available && (
                    <form
                      className="rdCard rdUse"
                      onSubmit={(e) => {
                        e.preventDefault()
                        invoke()
                      }}
                    >
                      <b>本機執行 · v{proof?.version}</b>
                      <p>{formats[study.contract.kind]} 不符合條件時停止，不會改呼叫模型。</p>
                      <div className="rdLine">
                        <input
                          aria-label="能力輸入"
                          value={input}
                          onChange={(e) => {
                            type(e.target.value)
                            show("")
                          }}
                        />
                        <button
                          className="primary"
                          disabled={control.paused || !input.trim() || bytes(input) > 256}
                        >
                          <Play />
                          執行能力
                        </button>
                      </div>
                      {output && <output>{output}</output>}
                      <small>
                        已執行 {study.uses} 次{" "}
                        {study.last_ms != null ? " · 最近 " + study.last_ms + " ms" : ""} · 0 Token
                      </small>
                    </form>
                  )}
                  <Comparison study={study} />
                  {pending && (
                    <div className="rdCard">
                      <CircleDashed /> 等待同案研發與獨立 QA。QA
                      須與來源員工不同。請確認人員派任、執行名額及公司狀態，再重新整理。
                    </div>
                  )}
                  {proof && !pending && (
                    <section className="rdCard">
                      <div className="rdLine">
                        <b>驗證證據 · v{proof.version}</b>
                        <small>
                          研發 {proof.author} · QA {proof.qa}
                        </small>
                      </div>
                      <div className="rdTests">
                        {proof.tests.map((t) => (
                          <span key={t.name}>
                            {t.passed ? <CheckCircle2 /> : <XCircle />}
                            {t.name}
                          </span>
                        ))}
                      </div>
                      {proof.error && <p className="rdError">{proof.error}</p>}
                      {!study.current && <p className="rdError">實作已變更，請重新驗證。</p>}
                      <small>
                        {proof.suite} · SHA-256 {proof.sha256.slice(0, 16)}…
                      </small>
                    </section>
                  )}
                  {study.state !== "adopt" && (
                    <p>
                      {formats[study.contract.kind]} <code>{study.contract.example}</code>
                    </p>
                  )}
                  <div className="rdLine rdActions">
                    {study.state === "verified" && study.available && study.current && action("adopt", true)}
                    {study.state === "adopt"
                      ? action("retire")
                      : study.state !== "dismiss" && study.state !== "retire" && action("dismiss")}
                    {study.available &&
                      !pending &&
                      study.state !== "adopt" &&
                      study.contract.kind !== "Skill" &&
                      action("retry")}
                  </div>
                  <details>
                    <summary>版本、裁決歷程與來源</summary>
                    <p>研究 ID · {study.id}</p>
                    {proof && (
                      <>
                        <p>SHA-256 · {proof.sha256}</p>
                        <p>
                          驗證時基線 · {proof.baseline.attempts} 次 ·{" "}
                          {proof.baseline.inputs + proof.baseline.outputs} Token ·{" "}
                          {money(proof.baseline.cost)}
                        </p>
                      </>
                    )}
                    {study.history.map((h) => (
                      <p key={h.revision}>
                        {new Date(h.created_at).toLocaleString()} · {labels[h.action]} {h.reason}
                      </p>
                    ))}
                    <b>最近五筆來源任務</b>
                    {study.sources.map((id) => (
                      <p key={id}>{id}</p>
                    ))}
                  </details>
                </>
              )}
            </fieldset>
          )}
        </div>
      </div>}
    </div>
  )
}
