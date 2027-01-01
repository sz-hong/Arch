import { useEffect, useState } from "react"
import { ArrowRight, CirclePause, Gauge, Network, RefreshCw, Settings2, Users } from "lucide-react"
import { bytes, call, money, reason, type Control } from "./client"
import { useResume } from "./pages"
import { Management } from "./Management"
import "./operations.css"

type Project = {
  project_id: string
  name: string
  revision: number
  priority: number
  cap: number | null
  suspended: boolean
}
type Summary = Project & {
  management_pending: boolean
  plans: number
  running: number
  blocked: number
  approval: number
  review: number
}
type Page = { items: Summary[]; after: string | null }
type Staff = {
  name: string
  model: string
  session_id: string
  load: number
  passed: number
  decided: number
}
type Node = {
  key: string
  title: string
  department: string
  employee: string
  model: string
  session_id: string
  load: number | null
  passed: number
  decided: number
  busy: boolean
  active: boolean
  disabled: boolean
  state: string
  run: string
  held: boolean
  usage: string
  reason: string | null
  needs: string[]
  candidate: Staff | null
  attempt: number
}
type Plan = { id: string; revision: number; goal: string; state: string; nodes: Node[] }
type Entry = {
  created_at: string
  reason: string
  action: string
  employee?: string
  priority: number
  cap: number | null
  suspended: boolean
  key?: string
}
type Detail = Project & {
  spent: number
  held: number
  pending: number
  forecast: number | null
  available: number
  plans: Plan[]
  after: string | null
  history: Entry[]
}
const priorities = ["低", "一般", "高"]
const states: Record<string, string> = {
  approval: "待核准",
  review: "待複核",
  verified: "已核對",
  blocked: "受阻",
  waiting: "可排程",
  running: "執行中",
  queued: "排隊中",
  cancelling: "取消中",
}
const errors: Record<string, string> = {
  management_stale: "目標、分工或費用已更新。請重新整理後確認策略或重新巡檢。",
  agent_suspended: "總經理已凍結，請先至監察中心查核。",
  project_budget: "上限低於已結算與預留總額，請核對費用。",
  operations_stale: "計畫、候選或政策已更新，請重新整理後核對。",
  operations_denied: "專案已失效，請重新整理。",
  sensitive_input: "請移除機密內容。",
  invalid_request: "請檢查金額與理由。",
}
const valid = (s: string) => !!s.trim() && bytes(s) <= 512
const capText = (v: number | null) => (v == null ? "未設上限" : money(v))
const priority = (p: { suspended: boolean; priority: number }) =>
  p.suspended ? "已暫停" : priorities[p.priority] + "優先"
function status(n: Node, paused: boolean) {
  if (n.state === "verified") return states.verified
  if (n.held) return "監察暫扣"
  if (n.usage === "pending") return "待對帳"
  if (n.disabled) return "模型已停用"
  if (!n.active) return "派任已失效"
  if (n.state === "submitted") return n.run === "queued" && paused ? "暫停派送" : (states[n.run] ?? "核對中")
  if (n.state === "waiting") {
    if (n.needs.length) return "等待上游"
    if (paused) return "暫停派送"
    if (n.busy) return "員工忙碌"
  }
  return states[n.state] ?? n.state
}

function Settings({ d, save, close }: { d: Detail; save: (policy: object) => void; close: () => void }) {
  const [rank, setRank] = useState(d.priority)
  const [pause, setPause] = useState(d.suspended)
  const [cap, setCap] = useState(d.cap?.toString() ?? "")
  const [note, setNote] = useState("")
  const limit = cap === "" ? null : Number(cap)
  const ok = limit === null || (/^\d+$/.test(cap) && Number.isSafeInteger(limit) && limit >= d.spent + d.held)
  return (
    <div className="rdCard opsSettings">
      <div className="rdLine">
        <label>
          專案優先順序
          <select value={rank} onChange={(e) => setRank(Number(e.target.value))}>
            {priorities.map((s, i) => (
              <option value={i} key={i}>
                {s}
              </option>
            ))}
          </select>
        </label>
        <label>
          計畫累計上限（微美元）
          <input
            inputMode="numeric"
            placeholder="留白只受公司月預算限制"
            value={cap}
            onChange={(e) => setCap(e.target.value)}
          />
        </label>
        <label>
          <input type="checkbox" checked={pause} onChange={(e) => setPause(e.target.checked)} /> 暫停計畫派送
        </label>
      </div>
      <p>每級優先權相差 5 分鐘。暫停保留排隊與費用預留，已在執行的工作會繼續。</p>
      {!ok && <p className="rdError">請填寫整數，上限至少須為 {d.spent + d.held} 微美元。</p>}
      <textarea
        aria-label="調度理由"
        placeholder="說明排程或費用調整原因"
        value={note}
        onChange={(e) => setNote(e.target.value)}
      />
      <div className="rdLine">
        <small>
          {bytes(note)} / 512 bytes · {ok ? capText(limit) : "—"}
        </small>
        <button onClick={close}>取消</button>
        <button
          className="primary"
          disabled={!valid(note) || !ok}
          onClick={() =>
            save({
              project_id: d.project_id,
              revision: d.revision,
              priority: rank,
              suspended: pause,
              cap: limit,
              reason: note,
            })
          }
        >
          儲存調度設定
        </button>
      </div>
    </div>
  )
}

function Work({
  plan: p,
  detail: d,
  inspect,
  move,
}: {
  plan: Plan
  detail: Detail
  inspect: () => void
  move: (target: object) => void
}) {
  const [key, select] = useState("")
  const [note, edit] = useState("")
  return (
    <section className="rdCard opsPlan">
      <div className="rdLine">
        <b>{p.goal}</b>
        <small>
          {p.nodes.filter((n) => n.state === "verified").length} / {p.nodes.length} 已核對
        </small>
        <button onClick={inspect}>
          {p.state === "review" ? "前往驗收" : "查看計畫"}
          <ArrowRight />
        </button>
      </div>
      {p.nodes.map((n) => {
        const c = n.candidate
        const label = status(n, d.suspended)
        return (
          <div key={n.key} className="opsItem">
            <div className="opsNode">
              <div>
                <b>{n.title}</b>
                <small>{n.department}</small>
              </div>
              <div>
                {n.employee}
                <small>
                  {n.model}
                  {n.load != null ? " · 在手 " + n.load + " 件" : ""}
                </small>
              </div>
              <span
                data-state={n.state}
                className={n.held || !n.active || n.usage === "pending" ? "rdError" : ""}
              >
                {label}
              </span>
              {c ? (
                <button
                  aria-label={"改派" + n.title}
                  onClick={() => {
                    select(key === n.key ? "" : n.key)
                    edit("")
                  }}
                >
                  <Users />
                  改派
                </button>
              ) : (
                <span />
              )}
            </div>
            {n.needs.length > 0 && <small className="opsDeps">需先核對 · {n.needs.join("、")}</small>}
            {n.reason && <small className="rdError">阻塞原因 · {n.reason}</small>}
            {c && key === n.key && (
              <div className="opsCandidate">
                <div className="rdLine">
                  <Users />
                  <b>
                    {n.employee} → {c.name}
                  </b>
                  <small>
                    {c.model} · 在手 {c.load} 件
                  </small>
                </div>
                <p>
                  同案同部門 · 近期同類交付通過 {c.passed} / {c.decided}
                  {c.decided < 3 ? "（樣本不足）" : ""}。只轉移此節點，保留原紀錄。付費工作須重新核准。
                  {n.state === "blocked" && n.attempt > 0 ? "本次會消耗一次返工。" : ""}
                </p>
                <textarea
                  aria-label="改派理由"
                  placeholder="說明改派原因"
                  value={note}
                  onChange={(e) => edit(e.target.value)}
                />
                <div className="rdLine">
                  <small>{bytes(note)} / 512 bytes</small>
                  <button onClick={() => select("")}>取消</button>
                  <button
                    className="primary"
                    disabled={!valid(note)}
                    onClick={() =>
                      move({
                        project_id: d.project_id,
                        plan_id: p.id,
                        revision: p.revision,
                        node: n.key,
                        session_id: c.session_id,
                        reason: note,
                      })
                    }
                  >
                    確認改派
                  </button>
                </div>
              </div>
            )}
          </div>
        )
      })}
    </section>
  )
}

export function Operations({
  current,
  control,
  inspect,
}: {
  current: string
  control: Control
  inspect: (pid: string, planId: string) => void
}) {
  const [page, setPage] = useState<Page>({ items: [], after: null })
  const [d, setDetail] = useState<Detail>()
  const [busy, lock] = useState(false)
  const [managing, manage] = useState(false)
  const [editing, toggle] = useState(false)
  const [error, report] = useState("")
  const [notice, notify] = useState("")
  const [after, mark] = useState<string>()
  const [plans, markPlans] = useState<string>()
  const [version, replace] = useState(0)
  async function load(pid?: string, cursor?: string, planCursor?: string, method?: string, params?: object, keep = false) {
    lock(true)
    report("")
    notify("")
    try {
      if (method) await call(method, params ?? {})
      const list = await call<Page>("operations.list", cursor ? { after: cursor } : {})
      list.items.sort(
        (a, b) =>
          Number(a.suspended) - Number(b.suspended) ||
          b.priority - a.priority ||
          a.name.localeCompare(b.name),
      )
      const target = list.items.find((i) => i.project_id === pid)?.project_id ?? list.items[0]?.project_id
      const next = target
        ? await call<Detail>("operations.get", {
            project_id: target,
            after: target === pid ? planCursor : undefined,
          })
        : undefined
      setPage(list)
      setDetail(next)
      if (!keep) toggle(false)
      mark(cursor)
      markPlans(target === pid ? planCursor : undefined)
      if (!keep) replace((v) => v + 1)
      if (method) {
        const messages: Record<string, string> = {
          "operations.set": "已更新專案調度",
          "operations.transfer": "已記錄改派",
          "management.goal": "已更新公司目標，請逐案確認策略",
          "management.strategy": "已儲存本案策略",
          "management.run": "已產生營運報告",
          "management.decide": "已記錄 Owner 裁決",
        }
        notify(messages[method])
      }
    } catch (e) {
      report(errors[e instanceof Error ? e.message : ""] ?? "無法確認操作，請重新整理後核對紀錄。")
    } finally {
      lock(false)
    }
  }
  useEffect(() => {
    void load(current)
  }, [])
  useResume(() => void load(d?.project_id ?? current, after, plans, undefined, undefined, true))
  const save = (method: string, params: object) => void load(d?.project_id, after, plans, method, params)
  const warn =
    d &&
    d.forecast != null &&
    (d.forecast > d.available || (d.cap != null && d.spent + d.held + d.forecast > d.cap))
  return (
    <div className="rd pf ops">
      <fieldset disabled={busy} className="rdTop rdLine">
        <span>
          <Gauge />
          執行 {control.active_count} / {control.max_active}
        </span>
        <span>公司本月可用 {money(control.budget.available)}</span>
        <small>
          {control.paused ? "公司已暫停" : control.queue_reason ? reason(control.queue_reason) : "可派送"}
        </small>
        <button aria-label="重新整理營運中心" onClick={() => void load(d?.project_id, after, plans)}>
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
            <Network />
            專案調度 · 本頁 {page.items.length} 案
          </div>
          <div className="rdRows">
            {page.items.map((item) => (
              <button
                key={item.project_id}
                aria-pressed={item.project_id === d?.project_id}
                onClick={() => void load(item.project_id, after)}
              >
                <span>
                  <b>{item.name}</b>
                  <em className={item.suspended ? "rd-verified" : item.priority === 2 ? "rd-adopt" : ""}>
                    {priority(item)}
                  </em>
                </span>
                <small>
                  {item.plans} 份計畫 · {item.running} 執行中 · {item.approval} 待核准
                </small>
                {item.management_pending && <small className="gmPending">有營運建議待裁決</small>}
                {(item.blocked > 0 || item.review > 0) && (
                  <small>
                    {item.blocked} 受阻 · {item.review} 待驗收
                  </small>
                )}
              </button>
            ))}
          </div>
          <div className="rdLine">
            <button disabled={!after} onClick={() => void load()}>
              首頁
            </button>
            <button disabled={!page.after} onClick={() => void load(undefined, page.after!)}>
              更多專案
              <ArrowRight />
            </button>
          </div>
        </fieldset>
        <div className="rdBody" key={version}>
          {d ? (
            <fieldset disabled={busy}>
              <div className="rdLine opsHeading">
                <h2>{d.name}</h2>
                <span>{priority(d)}</span>
                <button
                  aria-pressed={managing}
                  onClick={() => {
                    manage(!managing)
                    toggle(false)
                    notify("")
                    report("")
                  }}
                >
                  {managing ? "返回調度" : "總經理報告"}
                </button>
                {!managing && (
                  <button onClick={() => toggle(!editing)}>
                    <Settings2 />
                    調度設定
                  </button>
                )}
              </div>
              {d.suspended && (
                <p className="opsPause">
                  <CirclePause />
                  專案暫停派送 · 已排隊工作保留
                </p>
              )}
              {notice && <p role="status">{notice}</p>}
              {managing ? (
                <Management project={d.project_id} save={save} paused={control.paused} />
              ) : (
                <>
                  {editing && (
                    <Settings d={d} close={() => toggle(false)} save={(p) => save("operations.set", p)} />
                  )}
                  <div className="rdStats">
                    {[
                      ["累計已結算", money(d.spent)],
                      ["預留與待對帳", money(d.held)],
                      ["後續估算上限", d.forecast == null ? "無法估算" : money(d.forecast)],
                      ["專案計畫上限", capText(d.cap)],
                    ].map(([k, v]) => (
                      <div key={k}>
                        <small>{k}</small>
                        <b>{v}</b>
                      </div>
                    ))}
                  </div>
                  {warn && <p className="rdError">後續估算超出可用額度，請核對預算後再派送。</p>}
                  <details>
                    <summary>費用估算與限制 · {d.pending} 筆待對帳</summary>
                    <p>
                      累計費用涵蓋本案所有計畫及歷次嘗試。後續估算包含等待、待核准及受阻節點各一次的預留上限，未計未來返工。實際費用依授權與結算為準。
                    </p>
                  </details>
                  {d.plans.map((p) => (
                    <Work
                      plan={p}
                      detail={d}
                      key={p.id}
                      inspect={() => inspect(d.project_id, p.id)}
                      move={(p) => save("operations.transfer", p)}
                    />
                  ))}
                  {!d.plans.length && <p>尚無進行中或待驗收計畫。可在「任務規劃」提出目標。</p>}
                  {(plans || d.after) && (
                    <div className="rdLine">
                      <button onClick={() => void load(d.project_id, after)}>第一頁</button>
                      <button disabled={!d.after} onClick={() => void load(d.project_id, after, d.after!)}>
                        更多計畫
                      </button>
                    </div>
                  )}
                  <details>
                    <summary>調度紀錄 · 最近 {d.history.length} 筆</summary>
                    {d.history.map((entry) => (
                      <p key={entry.created_at}>
                        {new Date(entry.created_at).toLocaleString()} ·{" "}
                        {entry.action === "policy"
                          ? priority(entry) + " · " + capText(entry.cap)
                          : entry.key + " 改派給 " + entry.employee}
                        <br />
                        {entry.reason}
                      </p>
                    ))}
                  </details>
                </>
              )}
            </fieldset>
          ) : (
            <p>{busy ? "讀取中…" : "請先建立專案。"}</p>
          )}
        </div>
      </div>
    </div>
  )
}
