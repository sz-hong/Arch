/// <reference types="vite/client" />
import { lazy, Suspense, useState } from "react"
import {
  ArrowLeft,
  CircleCheck,
  CircleX,
  Code2,
  Database,
  FlaskConical,
  ListChecks,
  LockKeyhole,
  Play,
  Plus,
  ShieldCheck,
  Trash2,
  Wrench,
  Workflow,
} from "lucide-react"
import login from "../../../examples/products/login.py?raw"
import todo from "../../../examples/products/todo.py?raw"
import { bytes, call, type Session } from "./client"
import "./build.css"

import type { Batch } from "./Development"
const Backend = lazy(() => import("./Backend"))
const Orders = lazy(() => import("./Orders"))
const Development = lazy(() => import("./Development"))
const examples = { login, todo }
export type Recipe = keyof typeof examples
type Item = [string, boolean]
type Report = {
  report_id: string
  recipe: Recipe
  oid: string
  sha256: string
  plan_id: string | null
  at: string
  elapsed_ms: number
  passed: boolean
  error?: string
  line?: number
  tests: { name: string; passed: boolean }[]
}
export type Products = {
  bundle_plans: { plan_id: string; revision: number; goal: string; template: string }[]
  project_report: import("./ProjectBuild").Report | null
  batches: Batch[]
  plans: { plan_id: string; revision: number; goal: string; engineer: string }[]
  reports: Report[]
}
type Props = {
  project_id: string
  head: string
  source: string
  files: string[]
  products: Products
  people: Session[]
  busy: boolean
  paused: boolean
  dirty: (path: string) => boolean
  work: (fn: () => Promise<void>) => Promise<void>
  refresh: () => Promise<void>
  bundle: () => void
  back: () => void
  edit: (path: string, initial: string) => void
  repair: (path: string, session: string, instruction: string) => void
}
const errors: Record<string, string> = {
  compile: "Python 語法錯誤",
  runtime: "執行時發生例外，請核對函式名稱、參數及實作",
  worker_failed: "程序中止，可能觸及隔離或資源限制",
  worker_timeout: "執行逾時",
  output_limit: "輸出超過 16 KiB",
  invalid_output: "回傳格式錯誤，請移除額外輸出",
}
function diagnostic(r: Report) {
  if (r.error) return (errors[r.error] ?? "執行失敗") + (r.line ? " · 第 " + r.line + " 行" : "")
  return r.tests
    .filter((t) => !t.passed)
    .map((t) => t.name)
    .join("、")
}
const contract = {
  login:
    "login(account, code) 回傳布林值。帳號去除首尾空白並轉為小寫，僅接受 guest@example.test 搭配字串 246810。",
  todo: "todo(items, action, value) 回傳 [文字, 布林值] 的清單。add 移除首尾空白、略過空字串並新增未完成項目。toggle 或 remove 依字串形式的零起始索引切換或刪除指定項目。",
}

function Preview({
  report,
  project_id,
  busy,
  work,
}: Pick<Props, "project_id" | "busy" | "work"> & { report: Report }) {
  const [account, choose] = useState("guest@example.test")
  const [code, enter] = useState("")
  const [verified, verify] = useState<boolean>()
  const [items, update] = useState<Item[]>([])
  const [value, write] = useState("")
  const invoke = async <T,>(input: object) =>
    (
      await call<{ value: T }>("build.preview", {
        project_id,
        head: report.oid,
        report_id: report.report_id,
        input,
      })
    ).value
  function act(action: string, v: string) {
    void work(async () => {
      const next = await invoke<Item[]>({ kind: "todo", action, value: v, items })
      update(next)
      if (action === "add") write("")
    })
  }
  if (report.recipe === "login")
    return (
      <form
        className="bpDemo"
        onSubmit={(e) => {
          e.preventDefault()
          verify(undefined)
          void work(async () => verify(await invoke<boolean>({ kind: "login", account, code })))
        }}
      >
        <LockKeyhole />
        <h2>登入示範</h2>
        <small>限測試帳號，請勿輸入真實憑證。</small>
        <label>
          示範帳號
          <select
            disabled={busy}
            value={account}
            onChange={(e) => {
              choose(e.target.value)
              verify(undefined)
            }}
          >
            <option>guest@example.test</option>
            <option>other@example.test</option>
          </select>
        </label>
        <label>
          六位數驗證碼
          <input
            value={code}
            autoComplete="off"
            inputMode="numeric"
            maxLength={6}
            placeholder="示範碼 246810"
            disabled={busy}
            onChange={(e) => {
              enter(e.target.value)
              verify(undefined)
            }}
          />
        </label>
        <button className="primary" disabled={busy || !/^\d{6}$/.test(code)}>
          登入
        </button>
        {verified !== undefined && (
          <strong role="status" data-ok={verified}>
            {verified ? "登入成功" : "帳號或驗證碼錯誤"}
          </strong>
        )}
      </form>
    )
  return (
    <div className="bpDemo">
      <ListChecks />
      <h2>待辦清單</h2>
      <small>
        已完成 {items.filter((i) => i[1]).length} / {items.length}　·　僅保留於這次預覽
      </small>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          act("add", value)
        }}
      >
        <input
          aria-label="新增待辦"
          placeholder="新增待辦事項"
          value={value}
          onChange={(e) => write(e.target.value)}
          disabled={busy}
        />
        <button
          className="primary"
          aria-label="加入清單"
          disabled={busy || !value.trim() || bytes(value) > 120 || items.length >= 20}
        >
          <Plus />
        </button>
      </form>
      {items.map(([text, done], i) => (
        <div className="bpItem" key={i}>
          <label>
            <input type="checkbox" checked={done} disabled={busy} onChange={() => act("toggle", String(i))} />
            {done ? <s>{text}</s> : text}
          </label>
          <button aria-label={"刪除 " + text} disabled={busy} onClick={() => act("remove", String(i))}>
            <Trash2 />
          </button>
        </div>
      ))}
      {!items.length && <small>加入一項工作，試試勾選與刪除。</small>}
    </div>
  )
}

export function BuildPanel({
  project_id,
  head,
  source,
  files,
  products,
  dirty,
  busy,
  paused,
  work,
  refresh,
  edit,
  back,
  bundle,
  repair,
  people,
}: Props) {
  const [recipe, pick] = useState<Recipe>(source === "todo.py" ? "todo" : "login")
  const [planId, link] = useState("")
  const [backend, openBackend] = useState(false)
  const [orders, shop] = useState(false)
  const [developing, develop] = useState(false)
  const [employee, assign] = useState("")
  const [checking, run] = useState(false)
  const plan = products.plans.find((p) => p.plan_id === planId)
  const file = recipe + ".py"
  const exists = files.includes(file)
  const report = products.reports.find((r) => r.recipe === recipe)
  const current = report?.oid === head && !dirty(file)
  const valid = current && report?.passed
  const member = people.find((s) => s.session_id === (employee || plan?.engineer)) ?? people[0]
  const mock = member?.employee?.profile_id.startsWith("mock")
  const check = () =>
    void work(async () => {
      run(true)
      try {
        await call("build.check", {
          project_id,
          head,
          recipe,
          ...(plan ? { plan: { plan_id: plan.plan_id, revision: plan.revision } } : {}),
        })
        await refresh()
      } finally {
        run(false)
      }
    })
  if (backend)
    return (
      <Suspense fallback="載入通用後端…">
        <Backend
          key={project_id}
          people={people}
          repair={repair}
          project_id={project_id}
          head={head}
          exists={files.includes("backend.json")}
          dirty={dirty("backend.json")}
          busy={busy}
          paused={paused}
          work={work}
          refresh={refresh}
          back={() => openBackend(false)}
          edit={edit}
        />
      </Suspense>
    )
  if (orders)
    return (
      <Suspense fallback="載入全端訂單…">
        <Orders
          project_id={project_id}
          head={head}
          exists={files.includes("shop.json")}
          dirty={dirty("shop.json")}
          busy={busy}
          paused={paused}
          work={work}
          refresh={refresh}
          back={() => shop(false)}
          edit={edit}
        />
      </Suspense>
    )
  if (developing)
    return (
      <Suspense fallback="讀取工程交付…">
        <Development
          project_id={project_id}
          head={head}
          products={products}
          selected={planId}
          busy={busy}
          paused={paused}
          dirty={dirty}
          work={work}
          refresh={refresh}
          back={(target) => {
            if (target) pick(target)
            develop(false)
          }}
        />
      </Suspense>
    )
  return (
    <div className="bp">
      <aside>
        <button className="bpBack" disabled={busy} onClick={back}>
          <ArrowLeft />
          返回工作區
        </button>
        <button className="bpDispatch" disabled={busy} onClick={bundle}>
          <Code2 />
          多檔案專案
        </button>
        <button className="bpDispatch" disabled={busy} onClick={() => develop(true)}>
          <Workflow />
          工程交付
        </button>
        <button className="bpDispatch" disabled={busy} onClick={() => shop(true)}>
          <ListChecks />
          全端訂單
        </button>
        <button className="bpDispatch" disabled={busy} onClick={() => openBackend(true)}>
          <Database /> 通用後端
        </button>
        <h3>建置目標</h3>
        {(["login", "todo"] as const).map((k) => (
          <button
            key={k}
            className="bpTarget"
            disabled={busy}
            aria-pressed={recipe === k}
            onClick={() => pick(k)}
          >
            {k === "login" ? <LockKeyhole /> : <ListChecks />}
            <span>
              {k === "login" ? "登入驗證" : "Todo 清單"}
              <small>{k}.py</small>
            </span>
          </button>
        ))}
        <button className="bpBack" disabled={busy} onClick={() => edit(file, examples[recipe])}>
          <Code2 />
          {exists || dirty(file) ? "編輯檔案" : "建立範例草稿"}
        </button>
        <label>
          連結五角色計畫
          <select
            aria-label="連結五角色計畫"
            disabled={busy}
            value={plan?.plan_id ?? ""}
            onChange={(e) => {
              link(e.target.value)
              assign("")
            }}
          >
            <option value="">獨立測試</option>
            {products.plans.map((p) => (
              <option key={p.plan_id} value={p.plan_id}>
                {p.goal}
              </option>
            ))}
          </select>
        </label>
        <small>
          {plan
            ? "連結後須通過此目標的測試才能驗收。僅附上報告，不會派送程式碼。"
            : "可選擇本專案待驗收的產品開發計畫。"}
        </small>
        <button className="primary" onClick={check} disabled={busy || paused || !exists || dirty(file)}>
          <Play />
          {checking ? "執行中…" : "建置並測試"}
        </button>
        <small>
          {paused
            ? "請先恢復公司派送。"
            : dirty(file)
              ? "請先儲存目標檔案。"
              : !exists
                ? "請先建立並儲存範例。"
                : "只執行已儲存的 " + file}
        </small>
      </aside>
      <section>
        <h3>
          <FlaskConical />
          測試報告
        </h3>
        {report ? (
          <div className="bpResult">
            <strong data-ok={report.passed}>
              {!current ? "版本已變更 · " : ""}
              {report.passed ? "全部通過" : "未通過"}
              {"　"}
              {report.tests.length > 0 &&
                report.tests.filter((t) => t.passed).length + " / " + report.tests.length}
            </strong>
            <small title={report.sha256}>
              {report.oid.slice(0, 8)}　·　{report.elapsed_ms} ms　·　
              {report.plan_id ? "計畫 " + report.plan_id.slice(0, 8) : "獨立測試"}
            </small>
            {report.tests.map((t) => (
              <div className="bpCase" key={t.name} data-ok={t.passed}>
                {t.passed ? <CircleCheck /> : <CircleX />}
                {t.name}
              </div>
            ))}
            {report.error && <p>{diagnostic(report)}</p>}
            {current && !report.passed && member && (
              <div className="bpFix">
                <label>
                  修復負責人
                  <select value={member.session_id} onChange={(e) => assign(e.target.value)} disabled={busy}>
                    {people.map((s) => (
                      <option key={s.session_id} value={s.session_id}>
                        {s.employee?.name} · {s.employee?.title}
                      </option>
                    ))}
                  </select>
                </label>
                <small>
                  {mock
                    ? "Mock 會用內建範例替換整個檔案。"
                    : "會預覽整份目標檔案、錯誤摘要及修正要求，再由你決定是否外送。"}
                </small>
                <button
                  disabled={busy || paused}
                  onClick={() =>
                    repair(
                      file,
                      member.session_id,
                      mock
                        ? examples[recipe]
                        : "請修復以下失敗項目並回傳完整 Python 程式，勿使用 import、讀寫檔案或列印。" +
                            diagnostic(report) +
                            "。" +
                            contract[recipe],
                    )
                  }
                >
                  <Wrench />
                  預覽修復提案
                </button>
              </div>
            )}
            <details>
              <summary>驗證紀錄</summary>
              <small>
                {new Date(report.at).toLocaleString("zh-TW")}
                <br />
                報告　{report.report_id}
                <br />
                SHA-256　{report.sha256}
              </small>
            </details>
          </div>
        ) : (
          <p>尚無測試報告。儲存程式碼後，執行建置以檢查語法及行為。</p>
        )}
        <div className="bpNote">
          <b>
            <ShieldCheck />
            本機隔離執行
          </b>
          <small>
            Python 3 · seccomp · 96 MiB · 1.2 秒<br />
            無網路、檔案或子程序權限
          </small>
          <p>{contract[recipe]}</p>
        </div>
      </section>
      <section>
        <h3>
          <Play />
          互動預覽
        </h3>
        {valid && !paused ? (
          <Preview key={report.report_id} report={report} project_id={project_id} busy={busy} work={work} />
        ) : (
          <div className="bpEmpty">
            <LockKeyhole />
            <b>預覽尚未開放</b>
            <small>恢復派送並通過目前版本的測試後，即可在此操作。</small>
          </div>
        )}
      </section>
    </div>
  )
}
