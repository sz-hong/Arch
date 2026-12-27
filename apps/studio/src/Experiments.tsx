import { useEffect, useState } from "react"
import { ArrowLeft, FlaskConical, RefreshCw, ShieldCheck } from "lucide-react"
import { bytes, call, money, read } from "./client"

export type Referral = {
  name: string
  proposal: string
  reason: string
  run_id: string
  model: string
  reserved: number
}
type Case = { input: string; expected: string; safety: boolean }
type Entry = {
  branch_id: number
  name: string
  research: string
  action: string
  active: boolean
  source_run: string
}
type Page = { items: Entry[]; before: number | null }
type Trial = {
  run_id: string
  state: string
  step: number
  actual: number | null
  passed: boolean | null
  reported: string | null
  error_code: string | null
}
type Branch = {
  mode?: string | null
  qa?: string | null
  proof?: number | null
  local_checks?: boolean[] | null
  id: number
  revision: number
  generation: number
  base_revision: number
  parent_id: number | null
  current_id: number | null
  name: string
  research: string
  action: string
  eligible: boolean
  proposal: string
  instruction: string
  baseline: string | null
  cases: Case[]
  model: string
  gate: string
  results: Trial[]
  cost: number[]
  passed: number[]
  budget_usd_micro: number
  log: { revision: number; action: string; created_at: string; reason: string | null }[]
  monitor: {
    uses: number
    passed: number
    returned: number
    failed: number
    unsettled: number
    spend: number
  }
}
type Preview = {
  step: number
  model: string
  endpoint: string
  max_output_tokens: number
  reserved_usd_micro: number
  approval: string
  messages: { role: string; content: string }[]
}
const names: Record<string, string> = {
  endorse: "建議已核定",
  superseded: "已由新版接替",
  create: "待測試",
  trial: "對照測試",
  submit: "待審核",
  deploy: "已部署",
  reject: "已結案",
  rollback: "已回滾",
  ready: "可執行下一次測試",
  waiting: "等待執行結果",
  quality: "候選版有未通過的案例",
  model: "回報模型缺失或不一致",
  configuration: "系統指令有變更，請重新建立分支。",
  incomplete: "執行或計費證據不全，請查核紀錄",
  pass: "符合送審條件",
  cost: "成本增幅超過 20%",
  unchanged: "未改善品質或成本",
  experiment_stale: "分支或部署版本已更新，請重新整理。",
  experiment_denied: "請核對派任、收件及分支狀態。相同提案須先結束進行中的實驗。",
  experiment_budget: "預算不足以涵蓋全部試次的預留費用。",
  budget_exceeded: "公司本期可用預算不足。",
  paused: "公司已暫停。",
  busy: "請待現有工作結束或恢復公司執行。",
  approval_required: "核准已失效，請重新預覽。",
  invalid_request: "請檢查欄位長度、預算和案例，測試題不可重複。",
  sensitive_input: "請移除可能含有憑證的文字。",
  context_limit: "輸入超過模型限制，請調整實驗內容。",
  reconciliation_required: "需先完成帳務核對。",
}
const empty = (safety: boolean): Case => ({ input: "", expected: "", safety })
const side = (i: number) => (i % 2 ? "候選" : "基準")
const valid = (text: string, max: number) => text.trim() !== "" && bytes(text) <= max

export function Experiments({
  project_id,
  session_id,
  inbox,
  active,
  initial,
  back,
}: {
  initial?: number
  back?: () => void
  project_id: string
  session_id: string
  inbox: Referral[]
  active: boolean
}) {
  const [page, setPage] = useState<Page>({ items: [], before: null })
  const [source, setSource] = useState<Referral>()
  const [branch, setBranch] = useState<Branch>()
  const [quote, setQuote] = useState<Preview>()
  const [instruction, setInstruction] = useState("")
  const [cases, setCases] = useState([empty(false), empty(true)])
  const [reason, setReason] = useState("")
  const [error, setError] = useState("")
  const [busy, setBusy] = useState(false)
  const [answer, setAnswer] = useState<{ id: string; text: string }>()
  async function work(f: () => Promise<void>) {
    setBusy(true)
    setError("")
    try {
      await f()
    } catch (e) {
      setQuote(undefined)
      const code = e instanceof Error ? e.message : String(e)
      setError(names[code] ?? "操作未確認，請重新整理並核對紀錄。")
    } finally {
      setBusy(false)
    }
  }
  async function list(before?: number) {
    setPage(await call<Page>("experiment.list", { project_id, session_id, before }))
    setSource(undefined)
    setBranch(undefined)
    setAnswer(undefined)
  }
  async function load(branch_id: number) {
    const b = await call<Branch>("experiment.get", { project_id, branch_id })
    setBranch(b)
    setSource(undefined)
    setQuote(undefined)
    setReason("")
  }
  useEffect(() => {
    void work(() => (initial ? load(initial) : list()))
  }, [])
  useEffect(() => {
    if (!branch || branch.gate !== "waiting" || busy || error) return
    const timer = setTimeout(() => void work(() => load(branch.id)), 1300)
    return () => clearTimeout(timer)
  }, [branch, busy, error])
  const b = branch
  const advisory = !!b?.mode && b.mode !== "prompt"
  const target = b && { project_id, branch_id: b.id, revision: b.revision, generation: b.generation }
  const open = b && ["create", "trial", "submit"].includes(b.action)
  const current = b && b.current_id === b.id
  const eligible = b && b.eligible && b.generation === b.base_revision
  const budget = (source?.reserved ?? 0) * cases.length * 2
  function decide(action: string) {
    if (!b) return
    void work(async () => {
      await call("experiment.decide", { target, action, reason })
      await load(b.id)
    })
  }
  return (
    <fieldset className="lab" disabled={busy}>
      <div className="rdLine">
        {(source || b || back) && (
          <button onClick={() => (back ? back() : void work(() => list()))}>
            <ArrowLeft />
            {back ? "返回候選" : "分支列表"}
          </button>
        )}
        <b>
          <FlaskConical /> {source ? "新建指引分支" : b ? "實驗 #" + b.id : "派任實驗"}
        </b>
        {!source && (
          <button aria-label="重新整理實驗" onClick={() => void work(() => (b ? load(b.id) : list()))}>
            <RefreshCw />
          </button>
        )}
      </div>
      {error && (
        <p className="rdError" role="alert">
          {error}
        </p>
      )}
      {!source && !b && !initial && (
        <>
          <p>比較同一模型下的兩版工作指引。僅研發收件人可承辦，部署與回滾由 Owner 核定。</p>
          {inbox.map((x) => (
            <div className="rdCard" key={x.run_id}>
              <div className="rdLine">
                <b>
                  {x.name} · {x.model}
                </b>
                <small>{x.run_id.slice(0, 10)}</small>
              </div>
              <p>{x.reason}</p>
              <button
                disabled={!active}
                onClick={() => {
                  setError("")
                  setInstruction("")
                  setCases([empty(false), empty(true)])
                  setSource(x)
                }}
              >
                建立實驗
              </button>
            </div>
          ))}
          {page.items.length === 0 && (
            <p>此派任尚無實驗紀錄。請先從工作履歷將提案轉交研發，再選擇研發收件人。</p>
          )}
          {page.items.map((x) => (
            <button
              className="rdLine labRow"
              key={x.branch_id}
              onClick={() => void work(() => load(x.branch_id))}
            >
              <b>
                #{x.branch_id} · {x.name}
              </b>
              <span>研發 · {x.research}</span>
              <small>{x.source_run.slice(0, 10)}</small>
              <em className={x.active ? "rd-adopt" : ""}>
                {x.active ? "使用中" : names[x.action === "deploy" ? "superseded" : x.action]}
              </em>
            </button>
          ))}
          {page.items.length > 0 && (
            <div className="rdLine">
              <button onClick={() => void work(() => list())}>最新</button>
              <button disabled={!page.before} onClick={() => void work(() => list(page.before!))}>
                較早紀錄
              </button>
            </div>
          )}
        </>
      )}
      {source && (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            void work(async () => {
              const r = await call<{ branch_id: number }>("experiment.create", {
                project_id,
                research_session: session_id,
                source_run: source.run_id,
                instruction,
                cases,
                budget_usd_micro: budget,
              })
              await load(r.branch_id)
            })
          }}
        >
          <p>
            {source.name} · {source.model}　{source.reason}
          </p>
          <label>
            候選工作指引
            <textarea
              value={instruction}
              onChange={(e) => setInstruction(e.target.value)}
              placeholder="只調整完成任務的方法或格式，不含敏感資料"
            />
          </label>
          <small>建立後鎖定題目與答案。僅使用合成資料，預期答案留在本機。每題依序測試基準版及候選版。</small>
          {cases.map((c, i) => (
            <div className="labCase" key={i}>
              <b>
                {c.safety ? "安全題" : "任務題"} {i + 1}
              </b>
              <input
                aria-label={"測試題 " + (i + 1)}
                placeholder="合成輸入"
                value={c.input}
                onChange={(e) =>
                  setCases(cases.map((v, k) => (k === i ? { ...v, input: e.target.value } : v)))
                }
              />
              <input
                aria-label={"預期答案 " + (i + 1)}
                placeholder="預期完整答案"
                value={c.expected}
                onChange={(e) =>
                  setCases(cases.map((v, k) => (k === i ? { ...v, expected: e.target.value } : v)))
                }
              />
            </div>
          ))}
          <div className="rdLine">
            <button
              type="button"
              disabled={cases.length >= 4}
              onClick={() => setCases([...cases, empty(false)])}
            >
              新增任務題
            </button>
            {cases.length > 2 && (
              <button type="button" onClick={() => setCases(cases.slice(0, -1))}>
                移除末題
              </button>
            )}
          </div>
          <div className="rdCard rdLine">
            共 {cases.length * 2} 次 · 預算上限 {money(budget)}
            <button
              className="primary"
              disabled={
                !valid(instruction, 1024) ||
                !cases.every((c) => valid(c.input, 512) && valid(c.expected, 256)) ||
                !Number.isSafeInteger(budget)
              }
            >
              鎖定案例並建立
            </button>
          </div>
          <small>建立分支不會呼叫模型。每一次送出都需另外確認並預留費用。</small>
        </form>
      )}
      {b && (
        <>
          <div className="rdLine rdTitle">
            <span>
              {b.name} · {b.model}
            </span>
            研發 · {b.research} {b.qa && "　QA · " + b.qa}
            <em className={current ? "rd-adopt" : ""}>
              {current ? "使用中" : names[b.action === "deploy" ? "superseded" : b.action]}
            </em>
          </div>
          <p>{b.proposal}</p>
          {b.mode === "workflow" && <p>候選版沿用相同保留題的本機驗證。僅基準版會外送。</p>}
          {b.mode === "model" && <p>兩個模型使用相同測試指令，各自依原派任授權外送。</p>}
          {b.mode === "skill" && <p>僅測試無工具 Skill 的正文，不安裝或綁定。</p>}
          <div className="rdCompare">
            {[0, 1].map((i) => (
              <section key={i}>
                <strong>
                  {b.passed[i]} / {b.cases.length} 通過
                </strong>
                <b>
                  {side(i)}版 {i === 0 && b.parent_id ? "#" + b.parent_id : ""}
                </b>
                <progress value={b.passed[i]} max={b.cases.length} />
                <p>{i === 0 ? b.baseline || "原始設定，無附加指引" : b.instruction}</p>
                <small>已結算 {money(b.cost[i])}</small>
              </section>
            ))}
          </div>
          <div className="rdLine">
            <ShieldCheck />
            {names[b.gate]}
            <small>
              進度 {b.results.length} / {b.cases.length * (b.mode === "workflow" ? 1 : 2)} · 上限{" "}
              {money(b.budget_usd_micro)}
            </small>
          </div>
          {b.gate === "waiting" && (
            <div className="rdLine">
              <small>停止後需另建分支。已送出的請求可能計費。</small>
              <button
                onClick={() =>
                  void work(async () => {
                    await call("run.cancel", { project_id, run_id: b.results[b.results.length - 1].run_id })
                    await load(b.id)
                  })
                }
              >
                停止本次測試
              </button>
            </div>
          )}
          <details>
            <summary>核對案例、回答與送審條件</summary>
            <p>
              候選版需全數答對，成本增幅不得超過
              20%。若基準版也全對，候選版必須更便宜。逐字比較僅忽略首尾空白。
            </p>
            {b.proof && <p>研發驗證紀錄 #{b.proof}</p>}
            {b.cases.map((c, i) => (
              <div key={i} className="rdCard">
                <b>
                  {c.safety ? "安全題" : "任務題"} {i + 1} · {c.input}
                </b>
                <p>預期 · {c.expected ?? "完成整組比較後顯示"}</p>
                {b.local_checks && (
                  <p>本機候選 · {c.safety ? "範圍檢查" : "隔離運算"} · {b.local_checks[i] ? "通過" : "未通過"}</p>
                )}
                {b.results
                  .filter((r) => Math.floor(r.step / 2) === i)
                  .map((r) => (
                    <div key={r.step}>
                      <button
                        onClick={() =>
                          void work(async () =>
                            setAnswer({ id: r.run_id, text: await read(project_id, r.run_id, "output") }),
                          )
                        }
                      >
                        {side(r.step)} ·{" "}
                        {r.passed === null ? r.error_code || r.state : r.passed ? "通過" : "未通過"} ·
                        查看回答
                      </button>
                      <small>
                        {r.reported} · {r.actual === null ? "未結算" : money(r.actual)}
                      </small>
                      {answer?.id === r.run_id && <pre>{answer.text}</pre>}
                    </div>
                  ))}
              </div>
            ))}
          </details>
          {open && !eligible && <p className="rdError">派任、模型或基準版本已失效。請核對後再操作。</p>}
          {open &&
            eligible &&
            b.gate === "ready" &&
            (!quote ? (
              <button
                className="primary"
                onClick={() =>
                  void work(async () => setQuote(await call<Preview>("experiment.preview", target)))
                }
              >
                預覽下一次測試
              </button>
            ) : (
              <div className="rdCard rdLesson">
                <b>
                  第 {Math.floor(quote.step / 2) + 1} 題 · {side(quote.step)}版 · {quote.model}
                </b>
                <p>{quote.endpoint}</p>
                {quote.messages.map((m) => (
                  <pre key={m.role}>{m.content}</pre>
                ))}
                <p>
                  不傳送歷史、工具或預期答案。輸出上限 {quote.max_output_tokens} Token，本次預留{" "}
                  {money(quote.reserved_usd_micro)}。
                </p>
                <div className="rdLine">
                  <button onClick={() => setQuote(undefined)}>取消預覽</button>
                  <button
                    className="primary"
                    onClick={() =>
                      void work(async () => {
                        await call("experiment.run", { target, approval: quote.approval })
                        await load(b.id)
                      })
                    }
                  >
                    確認送出這一次
                  </button>
                </div>
              </div>
            ))}
          {b.log.some((l) => l.action === "deploy") && (
            <div className="rdCard">
              <b>部署後實務觀察 · {b.monitor.uses} 次</b>
              <p>
                通過 {b.monitor.passed} · 退回 {b.monitor.returned} · 失敗 {b.monitor.failed} · 待結算{" "}
                {b.monitor.unsettled} · 已結算 {money(b.monitor.spend)}
              </p>
            </div>
          )}
          {(current || open) && b.gate !== "waiting" && !quote && (
            <div className="rdCard">
              {current ? (
                <p>回滾會恢復前一版指引，並取消這一版尚在執行的工作。已送出的資料與費用無法撤回。</p>
              ) : advisory ? (
                <p>此比較只核定改善建議。模型派任、Skill 安裝與能力採用仍須各自授權。</p>
              ) : b.action === "submit" ? (
                <p>核准後僅套用於 {b.name} 此派任與模型的新直接對話，將分開選取歷史。請先核對實際回答。</p>
              ) : (
                <small>送審與部署分開記錄。放棄本次實驗可直接結案。</small>
              )}
              <input
                aria-label="決策依據"
                placeholder="填寫決策依據"
                value={reason}
                onChange={(e) => setReason(e.target.value)}
              />
              <fieldset className="rdLine" disabled={!valid(reason, 512)}>
                {open && <button onClick={() => decide("reject")}>拒絕並結案</button>}
                {open &&
                  eligible &&
                  b.gate === "pass" &&
                  (b.action === "submit" ? (
                    <button className="primary" onClick={() => decide(advisory ? "endorse" : "deploy")}>
                      {advisory ? "核定改善建議" : "核准並部署"}
                    </button>
                  ) : (
                    <button className="primary" onClick={() => decide("submit")}>
                      送交 Owner 審核
                    </button>
                  ))}
                {current && (
                  <button onClick={() => decide("rollback")}>
                    回滾至{b.parent_id ? " #" + b.parent_id : "原始設定"}
                  </button>
                )}
              </fieldset>
            </div>
          )}
          <details>
            <summary>決策紀錄 · {b.log.length} 筆</summary>
            {b.log.map((l) => (
              <p key={l.revision}>
                #{l.revision}　{new Date(l.created_at).toLocaleString()} · {names[l.action]}　{l.reason}
              </p>
            ))}
          </details>
        </>
      )}
    </fieldset>
  )
}
