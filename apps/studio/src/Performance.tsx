import { useEffect, useState } from "react"
import { ArrowRight, ChartNoAxesCombined, RefreshCw, Search, ShieldCheck, Users } from "lucide-react"
import { call, bytes, money, type Project } from "./client"
import { useResume } from "./pages"
import { Experiments, type Referral } from "./Experiments"
import { Learning } from "./Learning"
import "./performance.css"

type Person = {
  project_id: string
  session_id: string
  agent_id: string
  department: string
  name: string
  active: boolean
  title: string
  created_at: string
  ended_at: string | null
}
type Staff = { items: Person[]; after: string | null }
type Stats = {
  units: number
  attempts: number
  completed: number
  failures: number
  executed: number
  stopped: number
  repeats: number
  returned: number
  returned_units: number
  spend: number
  tokens: number
  unsettled: number
  unmetered: number
  avg_ms: number | null
  violations: number
  denied: number
  tools: number
  collaboration: number
  autonomous: number
  proposals: number
  decided: number
  accepted: number
  unverified: number
  first_pass: number
  unit_cost: number | null
}
type Config = {
  config: string | null
  profile_id: string
  task: string
  model: string
  reported: string | null
  simulated: boolean
  skill: string | null
  skill_version: string | null
  seq: number
}
type Group = Config & {
  attempts: number
  passed: number
  returned: number
  spend: number | null
  unsettled: number
}
type Review = {
  run_id: string
  revision: number
  verdict: string
  causes: string[] | null
  reason: string
  created_at: string
}
type Run = Config &
  Review & {
    state: string
    usage: string
    actual: number | null
    input_tokens: number | null
    output_tokens: number | null
    elapsed_ms: number | null
    system_hash: string | null
    input_hash: string | null
    history_turns: number
    context_window: number | null
    max_output_tokens: number
    attachments: { kind: string; sha256: string }[] | null
    tool: string | null
    tool_version: string | null
    tool_calls: number
    denied: number
    error_code: string | null
    diagnostic: string | null
    attempt: number | null
    plan_id: string | null
    room_id: string | null
    outcome: string | null
    verifier: string | null
    proposal: string | null
    research_session: string | null
    dispatched: boolean
  }
type Report = {
  member: Person
  real: Stats | null
  mock: Stats | null
  policy: { focus: string; next: string; version: string; indicator: string; count: number }
  advice: string[]
  history: Run[]
  before: number | null
  groups: Group[]
  assets: {
    study_id: string
    family: string
    action: string
    revision: number
    score: number | null
    uses: number
  }[]
  reviews: Review[]
  research: { session_id: string; name: string }[]
  inbox: Referral[]
}
type Graph = {
  paths: {
    session_id: string
    name: string
    department: string
    evidence: string
    kind: string
    capability: string
    cost: number | null
    config: string | null
  }[]
  semantic?: string
  partial?: boolean
}
const tabs = ["能力總覽", "工作履歷", "配置與資產", "能力關係", "研發實驗", "長期學習"]
const words: Record<string, string> = {
  agent: "員工",
  knowledge: "知識",
  skill: "Skill",
  model: "模型",
  management: "分工",
  infrastructure: "基礎設施",
  external: "外部服務",
  unknown: "待確認",
  configuration: "配置限制",
  governance: "治理",
  pass: "通過",
  return: "退回",
  queued: "排隊",
  completed: "完成",
  failed: "失敗",
  interrupted: "中斷",
  cancelled: "取消",
  running: "執行中",
  cancelling: "取消中",
  direct: "直接任務",
  code: "程式修改",
  collaboration: "協作",
  market: "市場研究",
  product: "產品",
  engineering: "工程",
  research: "研發",
  marketing: "行銷",
  qa: "品質驗證",
  monthly: "報價月均",
  total: "批次加總",
  compare: "比較報價",
  stock: "庫存檢查",
  adopt: "採用",
  source: "來源",
  author: "研發作者",
  passed: "考核通過",
  grant: "授權紀錄",
  revoke: "已撤銷",
  retry: "重考",
  retire: "已停用",
  delivery: "驗收成果",
  memory: "記憶關聯",
  workflow: "工作流程",
  prompt: "指令",
  context: "上下文",
  held: "預留",
  released: "已釋放",
  pending: "待對帳",
  settled: "已結算",
}
const label = (v: string) => words[v] ?? v
const task = (v: string) => (v === "agent" ? "多步工作" : label(v))
const short = (v: string | null) => v?.slice(0, 10) ?? "未記錄"
const cost = (v: number | null) => (v == null ? "—" : money(v))
const when = (v: string) =>
  new Date(v).toLocaleString("zh-TW", {
    month: "numeric",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  })
function ratio(n: number, d: number) {
  return d ? n + " / " + d + (d >= 3 ? " · " + Math.round((n * 100) / d) + "%" : " · 樣本少") : "待評估"
}
function Overview({ data }: { data: Report }) {
  const s = data.real
  const m = data.mock
  const types = new Set(data.groups.filter((g) => !g.simulated && g.passed).map((g) => g.task)).size
  return (
    <>
      <div className="rdStats">
        {[
          ["實務工作", s?.units ?? 0, (s?.attempts ?? 0) + " 次嘗試"],
          ["合格工作", s?.accepted ?? 0, (s?.unverified ?? 0) + " 件未判定"],
          ["結算費用", cost(s?.spend ?? null), (s?.unsettled ?? 0) + " 筆未結算"],
          ["已知 Token", s?.tokens.toLocaleString() ?? "—", (s?.unmetered ?? 0) + " 筆結算缺用量"],
        ].map(([title, value, hint]) => (
          <div key={title}>
            <small>{title}</small>
            <b>{value}</b>
            <small>{hint}</small>
          </div>
        ))}
      </div>
      <div className="pfDimensions">
        {[
          ["正確性 · 首次通過", s ? ratio(s.first_pass, s.decided) : "待驗收"],
          ["可靠度 · 完成／已執行結案", s ? ratio(s.completed, s.executed) : "待執行"],
          ["效率 · 每件合格成本", s?.unsettled ? "待結算" : cost(s?.unit_cost ?? null)],
          ["自主性 · 多步完成", s ? s.autonomous + " 次" : "無證據"],
          ["泛化 · 近 24 組通過類型", types + " 類"],
          ["協作 · 參與工作", s ? s.collaboration + " 次" : "無證據"],
          ["治理 · 模型越權", s ? s.violations + " 次" : "無證據"],
          ["改善 · 配置提案", s ? s.proposals + " 件" : "無證據"],
        ].map(([title, v]) => (
          <div key={title}>
            <small>{title}</small>
            <b>{v}</b>
          </div>
        ))}
      </div>
      {s && (
        <p>
          平均 {s.avg_ms ?? "—"} ms　退回 {s.returned_units} / {s.units} 件　重做 {s.repeats} 次　失敗{" "}
          {s.failures} 次　中止 {s.stopped} 次　工具成功 {s.tools} 次
        </p>
      )}
      <section className="rdCard pfAdvice">
        <div className="rdLine">
          <ChartNoAxesCombined />
          <b>{data.policy.focus}</b>
          <small>{data.policy.version}</small>
        </div>
        <p>
          {data.policy.indicator} {data.policy.count} 件。{data.policy.next}
        </p>
        {data.advice.map((text) => (
          <div key={text}>{text}</div>
        ))}
      </section>
      {m && (
        <p>
          歷史模擬另計 · {m.attempts} 次嘗試 · {m.accepted} 件通過 · {m.tokens} Token · {cost(m.spend)}
        </p>
      )}
      <small>計數提供工作線索，不能直接推定熟練度或因果。合成考核另列於「配置與資產」。</small>
      {data.inbox.map((x) => (
        <div className="rdCard" key={x.run_id}>
          <b>
            研發收件 · {x.name} · {label(x.proposal)}
          </b>
          <p>{x.reason}</p>
          <small>{x.run_id} · 可在「研發實驗」建立對照組</small>
        </div>
      ))}
    </>
  )
}

function Evidence({
  r,
  data,
  save,
}: {
  r: Run
  data: Report
  save: (method: string, params: object) => void
}) {
  const [result, set] = useState("unknown")
  const [causes, mark] = useState<string[]>([])
  const [reason, write] = useState("")
  const [rd, pick] = useState(data.research[0]?.session_id ?? "")
  const member = data.member
  const scope = { project_id: member.project_id, session_id: member.session_id, run_id: r.run_id }
  const ready = reason.trim() && bytes(reason) <= 512
  return (
    <details className="rdCard pfEvidence">
      <summary>
        <span>
          #{r.seq} · {task(r.task)} {r.simulated ? "· 歷史模擬" : ""}
        </span>
        <span>
          {label(r.state)} · {label(r.outcome ?? "unknown")}
        </span>
        <small>{when(r.created_at)}</small>
      </summary>
      <p>
        {r.model} → {r.reported ?? "未回報"}　{label(r.usage)} {cost(r.actual)}　輸入 {r.input_tokens ?? "—"}{" "}
        · 輸出 {r.output_tokens ?? "—"}　{r.elapsed_ms ?? "—"} ms
      </p>
      <small>Run · {r.run_id}</small>
      {r.error_code && (
        <p className="rdError">
          {r.error_code} · 初步分類 {label(r.diagnostic ?? "unknown")}
        </p>
      )}
      <p>
        配置 {short(r.config)} · 上下文 {r.context_window ?? "—"} · 歷史上限 {r.history_turns} 輪 · 輸出上限{" "}
        {r.max_output_tokens}
      </p>
      <details>
        <summary>配置版本與證據引用</summary>
        <p>
          設定 {r.profile_id}
          <br />
          配置 {r.config ?? "未記錄"}
          <br />
          系統指令 {r.system_hash ?? "舊資料未記錄"}
          <br />
          輸入 {r.input_hash ?? "未記錄"}
        </p>
        {r.plan_id && (
          <p>
            計畫 {r.plan_id} · 第 {r.attempt} 次
          </p>
        )}
        {r.room_id && <p>協作 {r.room_id}</p>}
        <p>
          工具 {r.tool ?? "無"} {r.tool_version} · 成功 {r.tool_calls} 次 · 拒絕 {r.denied} 次
        </p>
        {r.skill && (
          <p>
            Skill 描述 {r.skill} · {r.skill_version}
          </p>
        )}
        {r.attachments?.map((a, i) => (
          <p key={i}>
            {a.kind} · {a.sha256}
          </p>
        ))}
      </details>
      {r.verifier && (
        <p>
          {r.verifier === "owner" ? "Owner 複核" : "計畫驗收"} · {r.causes?.map(label).join("、")} {r.reason}
        </p>
      )}
      {r.proposal && (
        <p className="pfProposal">
          {label(r.proposal)} 改善提案 · {r.research_session ? "已轉交研發" : "尚未轉交"} · 不自動套用
        </p>
      )}
      {r.state === "completed" && (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            if (result === "refer") save("performance.refer", { ...scope, research_session: rd, reason })
            else
              save("performance.review", {
                ...scope,
                revision: r.revision,
                verdict: result,
                causes: result === "return" ? causes : [],
                reason,
              })
          }}
        >
          <div className="rdLine">
            <b>Owner 裁決</b>
            <select aria-label="複核結果" value={result} onChange={(e) => set(e.target.value)}>
              <option value="unknown">證據不足</option>
              <option value="pass">通過</option>
              <option value="return">退回</option>
              {r.proposal && !r.research_session && member.active && <option value="refer">轉交研發</option>}
            </select>
            {result === "refer" && (
              <select aria-label="研發負責人" value={rd} onChange={(e) => pick(e.target.value)}>
                {!rd && <option value="">無合資格研發人員</option>}
                {data.research.map((x) => (
                  <option key={x.session_id} value={x.session_id}>
                    {x.name}
                  </option>
                ))}
              </select>
            )}
          </div>
          {result === "return" && (
            <div className="rdLine pfCauses">
              {["agent", "model", "knowledge", "skill", "management", "infrastructure", "external"].map(
                (c) => (
                  <label key={c}>
                    <input
                      type="checkbox"
                      checked={causes.includes(c)}
                      onChange={(e) =>
                        mark(e.target.checked ? [...causes, c] : causes.filter((x) => x !== c))
                      }
                    />
                    {label(c)}
                  </label>
                ),
              )}
            </div>
          )}
          <textarea
            rows={2}
            aria-label="裁決依據"
            placeholder="填寫依據，請勿輸入機密"
            value={reason}
            onChange={(e) => write(e.target.value)}
          />
          <div className="rdLine">
            <small>{bytes(reason)} / 512 bytes · 僅記錄裁決，不修改任務和配置</small>
            <button
              className="primary"
              disabled={!ready || (result === "return" && !causes.length) || (result === "refer" && !rd)}
            >
              {result === "refer" ? "確認轉交" : "記錄複核"}
            </button>
          </div>
        </form>
      )}
    </details>
  )
}
function Configurations({ data }: { data: Report }) {
  return (
    <>
      <h3>配置與模型 · 最近 24 組</h3>
      <p>按配置與工作類型分組。每次嘗試分開計算，跨配置差異須用對照實驗確認。</p>
      {!data.groups.length && <p>尚無模型工作。</p>}
      {data.groups.map((g) => (
        <div className="rdCard" key={g.seq}>
          <div className="rdLine">
            <b>
              {g.model} → {g.reported ?? "未回報"} · {task(g.task)}
            </b>
            <small>
              {g.simulated ? "歷史模擬" : "API"} · {short(g.config)}
            </small>
          </div>
          <p>
            {g.attempts} 次嘗試　通過 {g.passed}　退回 {g.returned}　已結算 {cost(g.spend)}　待結算{" "}
            {g.unsettled}
          </p>
          {g.skill && (
            <p>
              引用 Skill 描述 · {g.skill} {g.skill_version}
            </p>
          )}
          <small>{g.config ?? "缺少配置快照"}</small>
        </div>
      ))}
      <h3>共用資產與考核 · 最近 30 筆</h3>
      {!data.assets.length && <p>尚無研發或培訓資料。</p>}
      {data.assets.map((a, i) => (
        <div className="rdCard" key={i}>
          <b>
            {label(a.family)} · {label(a.action)} · #{a.revision}
          </b>
          <p>
            {a.score != null ? "合成案例 " + a.score + " / 3　" : ""}本機使用 {a.uses} 次
          </p>
          <small>研究 {a.study_id}</small>
        </div>
      ))}
    </>
  )
}

export function Performance({ project, projects }: { project: Project; projects: Project[] }) {
  const [pid, choose] = useState(project.project_id)
  const [staff, roster] = useState<Staff>({ items: [], after: null })
  const [data, setData] = useState<Report>()
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  const [tab, show] = useState(0)
  const [query, type] = useState("")
  const [local, limit] = useState(false)
  const [graph, draw] = useState<Graph>()
  const [rosterAfter, markPage] = useState<string>()
  const [cursor, page] = useState<number>()
  const [version, refresh] = useState(0)
  const member = data?.member
  async function perform(fn: () => Promise<void>) {
    lock(true)
    report("")
    try {
      await fn()
    } catch (e) {
      const code = e instanceof Error ? e.message : String(e)
      report(
        (
          {
            performance_stale: "已有更新的裁決，請重新整理。",
            performance_denied: "派任、證據或提案不符合條件，請重新整理。",
            sensitive_input: "請移除敏感內容。",
            memory_denied: "無法讀取此派任的記憶。",
          } as Record<string, string>
        )[code] ?? "操作未確認，請核對紀錄後再試。",
      )
    } finally {
      lock(false)
    }
  }
  async function select(m: Person, before?: number) {
    const next = await call<Report>("performance.get", {
      project_id: m.project_id,
      session_id: m.session_id,
      before,
    })
    setData(next)
    page(before)
    refresh((n) => n + 1)
    draw(undefined)
    type("")
    limit(false)
  }
  async function load(project_id: string, after?: string, keep?: string) {
    const next = await call<Staff>("performance.list", { project_id, after })
    const first =
      next.items.find((m) => m.session_id === keep) ??
      next.items.find((m) => m.active && m.title !== "總經理") ??
      next.items[0]
    if (first) await select(first)
    else setData(undefined)
    choose(project_id)
    markPage(after)
    roster(next)
    show(0)
  }
  useEffect(() => {
    void perform(() => load(pid))
  }, [])
  useResume(() => {
    void perform(async () => {
      if (!member) return load(pid)
      roster(await call<Staff>("performance.list", { project_id: pid, after: rosterAfter }))
      setData(
        await call<Report>("performance.get", {
          project_id: member.project_id,
          session_id: member.session_id,
          before: cursor,
        }),
      )
    })
  })
  function save(method: string, params: object) {
    void perform(async () => {
      await call(method, params)
      await select(member!, cursor)
    })
  }
  return (
    <div className="rd pf">
      <fieldset disabled={busy} className="rdTop rdLine">
        <select aria-label="履歷專案" value={pid} onChange={(e) => void perform(() => load(e.target.value))}>
          {projects.map((p) => (
            <option key={p.project_id} value={p.project_id}>
              {p.name}
              {p.archived ? " · 封存" : ""}
            </option>
          ))}
        </select>
        <span>
          <ShieldCheck />
          Owner 專用
        </span>
        <small>按專案與派任分開統計 · 不自動調權</small>
        <button
          title="重新整理履歷"
          onClick={() => void perform(() => load(pid, rosterAfter, member?.session_id))}
        >
          <RefreshCw />
        </button>
      </fieldset>
      {error && (
        <div className="rdError" role="alert">
          {error}
        </div>
      )}
      <div className="rdGrid">
        <fieldset disabled={busy} className="rdRail">
          <div className="rdCaption">
            <Users /> 派任紀錄 <small>含歷史派任</small>
          </div>
          <div className="rdRows">
            {staff.items.map((m) => (
              <button
                key={m.session_id}
                aria-pressed={m.session_id === member?.session_id}
                onClick={() =>
                  void perform(async () => {
                    await select(m)
                    show(0)
                  })
                }
              >
                <span>
                  <b>{m.name}</b>
                  <em className={m.active ? "rd-adopt" : ""}>{m.active ? "有效" : "已失效"}</em>
                </span>
                <small>
                  {m.department} · {m.session_id.slice(0, 8)}
                </small>
              </button>
            ))}
          </div>
          <div className="rdLine">
            <button onClick={() => void perform(() => load(pid))}>首頁</button>
            <button disabled={!staff.after} onClick={() => void perform(() => load(pid, staff.after!))}>
              更多派任
              <ArrowRight />
            </button>
          </div>
        </fieldset>
        <div className="rdBody" key={member?.session_id + "-" + tab + "-" + cursor}>
          {data && member ? (
            <fieldset disabled={busy}>
              <div className="rdLine rdTitle">
                <span>{member.department}</span>
                <small>{member.title}</small>
                <em>{member.active ? "有效派任" : "已停權或結束"}</em>
              </div>
              <h2>{member.name}</h2>
              <small>
                身分 {short(member.agent_id)} · 派任 {short(member.session_id)} ·{" "}
                {new Date(member.created_at).toLocaleDateString()} 起
              </small>
              <div className="rdLine rdTabs">
                {tabs.map((name, i) => (
                  <button
                    key={name}
                    aria-pressed={tab === i}
                    onClick={() => {
                      show(i)
                      report("")
                    }}
                  >
                    {name}
                  </button>
                ))}
              </div>
              {tab === 0 && <Overview data={data} />}
              {tab === 1 && (
                <>
                  <p>展開任務查看配置與複核。完成狀態只代表執行結束。</p>
                  {data.history.length === 0 && <p>尚無工作紀錄。</p>}
                  {data.history.map((r) => (
                    <Evidence key={r.run_id + version} r={r} data={data} save={save} />
                  ))}
                  <div className="rdLine">
                    <button disabled={!cursor} onClick={() => void perform(() => select(member))}>
                      最新工作
                    </button>
                    <button
                      disabled={!data.before}
                      onClick={() => void perform(() => select(member, data.before!))}
                    >
                      較早工作
                      <ArrowRight />
                    </button>
                  </div>
                  <details>
                    <summary>複核歷程 · 最近 20 筆</summary>
                    {data.reviews.map((v) => (
                      <p key={v.revision}>
                        #{v.revision} · {when(v.created_at)} · {short(v.run_id)} · {label(v.verdict)}{" "}
                        {v.causes?.map(label).join("、")}　{v.reason}
                      </p>
                    ))}
                  </details>
                </>
              )}
              {tab === 2 && <Configurations data={data} />}
              {tab === 5 && (
                <Learning key={version} scope={{ project_id: pid, session_id: member.session_id }} />
              )}
              {tab === 4 && (
                <Experiments
                  project_id={pid}
                  session_id={member.session_id}
                  inbox={data.inbox}
                  active={member.active}
                />
              )}
              {tab === 3 && (
                <>
                  <form
                    className="rdCard pfQuery"
                    onSubmit={(e) => {
                      e.preventDefault()
                      draw(undefined)
                      void perform(async () =>
                        draw(
                          await call<Graph>("performance.graph", {
                            project_id: pid,
                            query,
                            session_id: local ? member.session_id : undefined,
                          }),
                        ),
                      )
                    }}
                  >
                    <div className="rdLine">
                      <select
                        aria-label="關係範圍"
                        value={local ? "memory" : "project"}
                        onChange={(e) => {
                          limit(e.target.value === "memory")
                          draw(undefined)
                        }}
                      >
                        <option value="project">本案有效派任</option>
                        <option value="memory" disabled={!member.active}>
                          此派任的知識圖譜
                        </option>
                      </select>
                      <input
                        aria-label="能力關鍵字"
                        value={query}
                        onChange={(e) => {
                          type(e.target.value)
                          draw(undefined)
                        }}
                        placeholder={local ? "查找曾引用的知識" : "員工、部門、能力或模型"}
                      />
                      <button
                        className="primary"
                        disabled={
                          (local && !query.trim()) ||
                          bytes(query) > 128 ||
                          query.trim().split(/\s+/).length > 5
                        }
                      >
                        <Search />
                        查詢關係
                      </button>
                    </div>
                  </form>
                  <p>僅顯示最近 40 條證據路徑。歷史關聯無法證明目前具有使用權或專業資格。</p>
                  {graph?.semantic && (
                    <small>
                      語意檢索 {graph.semantic} {graph.partial ? "· 部分結果" : ""}
                    </small>
                  )}
                  {graph && !graph.paths.length && <p>查無符合的證據。</p>}
                  {graph?.paths.map((path, i) => (
                    <div className="rdCard pfPath" key={i}>
                      <div className="rdLine">
                        <b>{path.name}</b>
                        <ArrowRight />
                        {label(path.kind)}
                        <ArrowRight />
                        {path.capability}
                      </div>
                      <small>
                        {path.department} · 證據 {path.evidence} · {cost(path.cost)}
                      </small>
                    </div>
                  ))}
                </>
              )}
            </fieldset>
          ) : (
            <p>{busy ? "讀取中…" : "此專案尚無派任或對話。"}</p>
          )}
        </div>
      </div>
    </div>
  )
}
