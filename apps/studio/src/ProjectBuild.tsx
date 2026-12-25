import { lazy, Suspense, useEffect, useState } from "react"
import {
  ArrowLeft,
  Box,
  CheckCircle2,
  CircleX,
  FileCode2,
  Globe,
  History,
  Layers,
  Play,
  ShieldCheck,
  Trash2,
} from "lucide-react"
import type { Draft, Status } from "./CodeWorkspace"
import { bytes, call } from "./client"
import manifest from "../../../examples/quote/arch.json?raw"
import main from "../../../examples/quote/src/main.py?raw"
import pricing from "../../../examples/quote/src/pricing.py?raw"
import shipping from "../../../examples/quote/vendor/shipping.py?raw"
import "./projectBuild.css"
import webManifest from "../../../examples/web/arch.json?raw"
import webMain from "../../../examples/web/src/main.ts?raw"
import delivery from "../../../examples/web/vendor/delivery.ts?raw"
import frontConfig from "../../../examples/frontend/arch.json?raw"
import frontApp from "../../../examples/frontend/src/App.tsx?raw"
import frontDrink from "../../../examples/frontend/src/Drink.tsx?raw"
import frontMenu from "../../../examples/frontend/src/menu.ts?raw"
import frontStyle from "../../../examples/frontend/src/theme.css?raw"

const frontSample = {
  "arch.json": frontConfig,
  "src/App.tsx": frontApp,
  "src/Drink.tsx": frontDrink,
  "src/menu.ts": frontMenu,
  "src/theme.css": frontStyle,
}
const Frontend = lazy(() => import("./Frontend"))
const WebPreview = lazy(() => import("./WebPreview"))
const webSample: Record<string, string> = {
  "arch.json": webManifest,
  "src/main.ts": webMain,
  "vendor/delivery.ts": delivery,
}

const sample: Record<string, string> = {
  "arch.json": manifest,
  "src/main.py": main,
  "src/pricing.py": pricing,
  "vendor/shipping.py": shipping,
}
export type Change = {
  path: string
  content: string
  original: string | null
  remove?: boolean
  proposal?: { task_id: string; review_hash: string }
}
export type Report = {
  suite: string
  repair?: { index: number; from: string; to: string; verified: boolean }
  oid: string
  report_id?: string
  plan_id?: string
  passed: boolean
  applied: boolean
  error?: string
  line?: number
  module?: number | null
  elapsed_ms: number
  modules: number
  dependencies: number
  tests: { index: number; passed: boolean }[]
}
type Comparison = {
  request: { project_id: string; head: string; target: string }
  approval: string
  changes: Record<string, string>
}
type Props = {
  project_id: string
  status: Status
  drafts: Map<string, Draft>
  paused: boolean
  busy: boolean
  work: (fn: () => Promise<void>) => Promise<void>
  back: () => void
  refresh: () => Promise<void>
  edit: (path: string) => void
}
const reasons: Record<string, string> = {
  frontend_tree: "請核對元件標籤、按鈕識別碼與回傳文字。",
  compile: "模組語法錯誤",
  runtime: "無法載入模組或執行 run",
  worker_failed: "觸及資源或隔離限制",
  worker_timeout: "執行逾時",
  invalid_output: "無效的 JSON 回覆",
  output_limit: "回覆超過 16 KiB",
}
const operations: Record<string, string> = { add: "新增", remove: "移除", modify: "修改" }

function parse(text: string) {
  try {
    const spec = JSON.parse(text)
    if (
      spec.runtime === "react-vite-v1" &&
      (!Array.isArray(spec.tests) ||
        !spec.tests.every(
          (t: { name: unknown; input: unknown; expected: unknown }) =>
            typeof t.name === "string" && Array.isArray(t.input) && typeof t.expected === "string",
        ) ||
        !spec.npm ||
        typeof spec.npm !== "object" ||
        !Object.values(spec.npm).every((v) => typeof v === "string"))
    )
      return null
    const names = spec.tests.map((t: { name: unknown }) => String(t.name))
    const paths = [...spec.modules, ...spec.dependencies.map((d: { path: unknown }) => d.path)].map(String)
    return {
      runtime: String(spec.runtime ?? ""),
      tests: spec.tests,
      style: spec.style,
      npm: spec.npm,
      names,
      paths,
      input: JSON.stringify(spec.tests[1]?.input ?? spec.tests[0]?.input ?? {}, null, 2),
    }
  } catch {
    return null
  }
}

export default function ProjectBuild({
  project_id,
  status,
  drafts,
  busy,
  paused,
  work,
  back,
  edit,
  refresh,
}: Props) {
  const { files, head, products, tasks, versions } = status
  const prefix = project_id + "/"
  const [changes, update] = useState<Change[]>(() =>
    Array.from(drafts.entries())
      .filter(([k]) => k.startsWith(prefix))
      .map(([, d]) => ({ path: d.path, original: d.original, content: d.text })),
  )
  const [front, openFront] = useState(false)
  const [web, openWeb] = useState(false)
  const [planId, link] = useState("")
  const [saved, remember] = useState("")
  const [attempt, show] = useState<Report>()
  const [input, type] = useState<string>()
  const [answer, output] = useState<string>()
  const [compare, inspect] = useState<Comparison>()
  const [notice, say] = useState("")
  const [target, choose] = useState("")
  const previous = versions.filter((v) => v.kind !== "agent" && v.oid !== head)
  const plan = products.bundle_plans.find((p) => p.plan_id === planId)
  const active = products.batches.some((b) => ["running", "failed"].includes(b.state))
  const pending = tasks.filter(
    (t) =>
      t.proposal &&
      !t.integrated &&
      !t.rejected &&
      t.live &&
      t.path !== "arch.json" &&
      !t.path.startsWith("vendor/"),
  )
  const report = attempt ?? (changes.length ? null : products.project_report)
  const available = report?.oid === head && report.passed && !!report.report_id && !changes.length
  const changed = (path: string) => changes.find((c) => c.path === path)
  const config = changed("arch.json")?.content ?? saved
  const spec = parse(config)
  const paths = [...new Set([...files, ...changes.map((c) => c.path)])].sort()
  const read = async (path: string) =>
    (await call<{ content: string }>("workspace.read", { project_id, head, path })).content
  useEffect(() => {
    let alive = true
    remember("")
    if (files.includes("arch.json"))
      void read("arch.json")
        .then((body) => {
          if (alive) remember(body)
        })
        .catch(() => {
          if (alive) say("無法載入 arch.json，請重新整理。")
        })
    return () => {
      alive = false
    }
  }, [head])
  function revise(next: Change[]) {
    update(next)
    show(undefined)
    inspect(undefined)
    say("")
    output(undefined)
    type(undefined)
  }
  function seed(template: Record<string, string>) {
    const next = Object.entries(template).map(([path, content]) => ({ path, content, original: null }))
    for (const c of next) drafts.set(prefix + c.path, { path: c.path, text: c.content, original: null })
    revise([...changes, ...next])
  }
  function fix() {
    const repair = report?.repair
    const path = repair && spec?.paths[repair.index]
    if (!path || !repair || !repair.verified || report.oid !== head) return
    void work(async () => {
      const existing = changed(path)
      const source = existing?.content ?? (await read(path))
      if (!source.includes(repair.from)) throw Error("workspace_stale")
      const content = source.replace(repair.from, repair.to)
      const item = existing ? { ...existing, content } : { path, original: source, content }
      if (!existing?.proposal) drafts.set(prefix + path, { path, text: content, original: item.original })
      revise([...changes.filter((c) => c.path !== path), item])
      say("已套用修復草稿，請核對變更並重新測試。")
    })
  }
  function toggle(task_id: string) {
    if (changes.some((c) => c.proposal?.task_id === task_id)) {
      revise(changes.filter((c) => c.proposal?.task_id !== task_id))
      return
    }
    void work(async () => {
      const result = await call<{
        head: string
        path: string
        review_hash: string
        owner: string
        merged: string
      }>("workspace.review", { project_id, task_id })
      if (result.head !== head) throw Error("workspace_stale")
      revise([
        ...changes,
        {
          path: result.path,
          content: result.merged,
          original: result.owner,
          proposal: { task_id, review_hash: result.review_hash },
        },
      ])
    })
  }
  const conflict = changes.some((c) => /^(<<<<<<<|\|{7}|=======|>>>>>>>)/m.test(c.content))
  function build() {
    void work(async () => {
      say("")
      output(undefined)
      const data = await call<Report>("build.project", {
        project_id,
        head,
        changes,
        ...(plan ? { plan: { plan_id: plan.plan_id, revision: plan.revision } } : {}),
      })
      if (data.applied) {
        for (const c of changes) {
          if (drafts.get(prefix + c.path)?.text === c.content) drafts.delete(prefix + c.path)
        }
        update([])
      }
      show(data)
      await refresh()
    })
  }
  const payload = input ?? spec?.input ?? "{}"
  function run() {
    void work(async () => {
      output(undefined)
      try {
        JSON.parse(payload)
      } catch {
        throw Error("invalid_selection_json")
      }
      const result = await call<{ value: unknown }>("build.run", {
        project_id,
        head,
        report_id: report?.report_id,
        input: payload,
      })
      output(JSON.stringify(result.value, null, 2))
    })
  }
  function restore() {
    if (!compare) return
    void work(async () => {
      const r = await call<{ oid: string }>("workspace.restore", {
        request: compare.request,
        approval: compare.approval,
      })
      revise([])
      choose("")
      say("已還原為 " + r.oid.slice(0, 8) + "，請重新測試。")
      await refresh()
    })
  }
  const last = products.project_report
  const react = spec?.runtime === "react-vite-v1"
  if (front && react)
    return (
      <Suspense fallback="載入前端工作台…">
        <Frontend
          project_id={project_id}
          head={head}
          changes={changes}
          files={[...spec.paths, ...(typeof spec.style === "string" ? [spec.style] : [])]}
          approved={available && last?.suite === "react-vite-v1" ? last.report_id : undefined}
          tests={spec.tests}
          paused={paused || active}
          read={read}
          back={() => openFront(false)}
          update={(item) => {
            if (!item.proposal) {
              if (item.original === item.content) drafts.delete(prefix + item.path)
              else
                drafts.set(prefix + item.path, {
                  path: item.path,
                  text: item.content,
                  original: item.original,
                })
            }
            const rest = changes.filter((c) => c.path !== item.path)
            revise(!item.proposal && item.original === item.content ? rest : [...rest, item])
          }}
        />
      </Suspense>
    )
  if (web && last?.report_id && last.oid === head && last.passed)
    return (
      <Suspense fallback="載入預覽…">
        <WebPreview
          project_id={project_id}
          head={head}
          report_id={last.report_id}
          busy={busy}
          paused={paused}
          back={() => openWeb(false)}
          work={work}
        />
      </Suspense>
    )
  return (
    <div className="bp projectBuild">
      <aside>
        <button disabled={busy} className="bpBack" onClick={back}>
          <ArrowLeft />
          返回建置
        </button>
        <h3>
          <Layers />
          多檔案專案
        </h3>
        <div className="pbTags">
          {status.stacks.map((s) => (
            <span key={s}>{s}</span>
          ))}
        </div>
        <small>
          {head ? "Owner " + head.slice(0, 8) : "尚無提交"} · {files.length} 個檔案
        </small>
        {Object.keys(frontSample).every((p) => !paths.includes(p)) && (
          <button disabled={busy || active} className="bpDispatch" onClick={() => seed(frontSample)}>
            <Layers />
            載入 React 範例草稿
          </button>
        )}
        {Object.keys(webSample).every((p) => !paths.includes(p)) && (
          <button disabled={busy || active} className="bpDispatch" onClick={() => seed(webSample)}>
            <Globe />
            載入 Web 範例草稿
          </button>
        )}
        {Object.keys(sample).every((p) => !paths.includes(p)) && (
          <button disabled={busy || active} className="bpDispatch" onClick={() => seed(sample)}>
            <Box />
            載入報價範例草稿
          </button>
        )}
        {paths.map((path) => {
          const change = changed(path)
          return (
            <div className="pbFile" key={path}>
              <button
                title={path}
                disabled={busy || !!change?.proposal || !!change?.remove}
                onClick={() => edit(path)}
              >
                <FileCode2 />
                <span>{path}</span>
                {change && <i>{change.remove ? "刪" : change.proposal ? "分支" : "稿"}</i>}
              </button>
              {path !== "arch.json" && (!change || change.remove) && (
                <button
                  disabled={busy}
                  title={(change ? "撤銷移除 " : "移除 ") + path}
                  onClick={() =>
                    change
                      ? revise(changes.filter((c) => c.path !== path))
                      : void work(async () =>
                          revise([
                            ...changes,
                            { path, content: "", original: await read(path), remove: true },
                          ]),
                        )
                  }
                >
                  {change ? <History /> : <Trash2 />}
                </button>
              )}
            </div>
          )
        })}
        {!!pending.length && (
          <>
            <h3>員工分支</h3>
            {pending.map((t) => (
              <label className="pbPick" key={t.task_id}>
                <input
                  type="checkbox"
                  checked={changed(t.path)?.proposal?.task_id === t.task_id}
                  disabled={
                    busy ||
                    (!!changed(t.path) && changed(t.path)?.proposal?.task_id !== t.task_id) ||
                    !files.includes(t.path)
                  }
                  onChange={() => toggle(t.task_id)}
                />
                {t.name} · {t.path}
              </label>
            ))}
          </>
        )}
        {!!previous.length && (
          <div className="pbHistory">
            <h3>
              <History />
              版本還原
            </h3>
            <select
              aria-label="還原目標"
              disabled={busy || !!changes.length || active}
              value={target}
              onChange={(e) => {
                choose(e.target.value)
                inspect(undefined)
              }}
            >
              <option value="">選擇 Owner 版本</option>
              {previous.map((v) => (
                <option key={v.oid} value={v.oid}>
                  {v.oid.slice(0, 8)} · {v.path}
                </option>
              ))}
            </select>
            <button
              className="bpDispatch"
              disabled={busy || !!changes.length || !target || active}
              onClick={() =>
                void work(async () =>
                  inspect(await call<Comparison>("workspace.compare", { project_id, head, target })),
                )
              }
            >
              比較還原內容
            </button>
          </div>
        )}
      </aside>
      <section>
        <h3>
          <ShieldCheck />
          建置與測試
        </h3>
        {compare ? (
          <div className="pbReview">
            <b>整個專案將還原至 {compare.request.target.slice(0, 8)}</b>
            {Object.entries(compare.changes).map(([path, action]) => (
              <p key={path}>
                {operations[action]} · {path}
              </p>
            ))}
            <small>保留現有歷史並建立新提交。現有建置報告會失效。</small>
            <button disabled={busy} className="primary" onClick={restore}>
              確認還原整個專案
            </button>
            <button disabled={busy} onClick={() => inspect(undefined)}>
              取消還原
            </button>
          </div>
        ) : (
          <>
            <div className="bpNote">
              <b>{spec?.runtime || "Python · Node.js · TypeScript"}</b>
              {react ? (
                <small>
                  React 元件 · Vite 隔離環境 · TSX
                  <br />
                  {Object.entries(spec.npm ?? {})
                    .map(([k, v]) => k + "@" + String(v))
                    .join(" · ")}
                </small>
              ) : (
                <small>
                  由 arch.json 指定入口與案例。依賴經 SHA-256 核對後載入記憶體。僅限本機隔離執行。
                </small>
              )}
            </div>
            <label>
              連結工程計畫
              <select
                aria-label="連結工程計畫"
                value={planId}
                disabled={busy}
                onChange={(e) => link(e.target.value)}
              >
                <option value="">獨立建置</option>
                {products.bundle_plans.map((p) => (
                  <option key={p.plan_id} value={p.plan_id}>
                    {p.goal}
                  </option>
                ))}
              </select>
            </label>
            {!!changes.length && (
              <div className="pbChanges">
                <b>待提交 · {changes.length} 個檔案</b>
                {changes.map((c) => (
                  <details key={c.path}>
                    <summary>
                      {c.remove ? "移除" : c.original === null ? "新增" : "修改"} · {c.path}
                    </summary>
                    {c.original !== null && (
                      <>
                        <small>目前版本</small>
                        <pre>{c.original}</pre>
                      </>
                    )}
                    {c.proposal ? (
                      <>
                        <small>整合內容，可直接解決衝突</small>
                        <textarea
                          aria-label={"整合 " + c.path}
                          disabled={busy}
                          value={c.content}
                          onChange={(e) =>
                            revise(changes.map((x) => (x === c ? { ...c, content: e.target.value } : x)))
                          }
                        />
                      </>
                    ) : (
                      !c.remove && <pre>{c.content}</pre>
                    )}
                  </details>
                ))}
                <small>
                  全部案例通過後一併提交上列變更。僅測試清單宣告的模組。離開此頁會清除分支選取、衝突編輯與移除設定。
                </small>
              </div>
            )}
            {active && <p>請先完成或取消進行中的工程交付。</p>}
            {conflict && <p role="alert">請展開修改內容並解決衝突標記。</p>}
            {notice && <p role="status">{notice}</p>}
            {!paths.includes("arch.json") && <small>請先載入範例，或在工作區新增 arch.json。</small>}
            <button
              className="primary"
              onClick={build}
              disabled={busy || paused || active || conflict || !paths.includes("arch.json")}
            >
              {changes.length ? "測試並提交整批變更" : "執行專案測試"}
            </button>
            {report && (
              <div className="pbReport" data-ok={report.passed}>
                <h3>
                  {report.passed ? <CheckCircle2 /> : <CircleX />}
                  {report.oid !== head
                    ? "版本已變更，請重測"
                    : report.passed
                      ? "測試通過"
                      : "測試未通過"} · {report.tests.filter((t) => t.passed).length} / {report.tests.length}
                </h3>
                <small>
                  {report.modules} 個模組 · {report.dependencies} 個依賴 · {report.elapsed_ms} ms
                </small>
                {report.report_id && report.plan_id && <small>已連結計畫 {report.plan_id.slice(0, 8)}</small>}
                {report.error && (
                  <p>
                    {react && report.error === "runtime"
                      ? "請檢查預設匯出、匯入名稱及 data-action。"
                      : (reasons[report.error] ?? report.error)}{" "}
                    {report.module != null && spec?.paths[report.module]}{" "}
                    {report.line ? "第 " + report.line + " 行" : ""}
                  </p>
                )}
                {report.oid === head && report.repair?.verified && (
                  <>
                    <small>
                      本機試修已通過全部案例。{report.repair.from} → {report.repair.to}
                    </small>
                    <button className="bpDispatch" disabled={busy} onClick={fix}>
                      套用已驗證修復
                    </button>
                  </>
                )}
                {report.oid === head &&
                  report.tests.map((t) => (
                    <div className="bpCase" key={t.index} data-ok={t.passed}>
                      {t.passed ? <CheckCircle2 /> : <CircleX />}
                      {spec?.names[t.index] ?? "案例 " + (t.index + 1)}
                    </div>
                  ))}
                {!report.passed && !!changes.length && <small>Owner 版本保持不變。</small>}
              </div>
            )}
          </>
        )}
      </section>
      <section>
        <h3>
          <Play />
          執行預覽
        </h3>
        {react ? (
          <>
            <button
              className="bpDispatch"
              disabled={busy || active || paused || conflict}
              onClick={() => openFront(true)}
            >
              <Globe />
              開啟前端工作台
            </button>
            <small>可直接試用本次草稿、編輯元件與執行瀏覽器檢查。離開工作台後再核對差異與提交。</small>
          </>
        ) : (
          <>
            {last?.suite !== "react-vite-v1" && last?.report_id && last.passed && last.oid === head && (
              <button className="bpDispatch" disabled={busy} onClick={() => openWeb(true)}>
                <Globe />
                開啟 Web 預覽
              </button>
            )}
            <small>輸入合成 JSON，請勿使用敏感資料。每次執行都會重新載入模組。</small>
            <textarea
              aria-label="專案輸入"
              disabled={busy}
              value={payload}
              onChange={(e) => {
                type(e.target.value)
                output(undefined)
              }}
            />
            <button
              className="primary"
              disabled={busy || paused || active || !available || !!compare || bytes(payload) > 8192}
              onClick={run}
            >
              執行 run
            </button>
            {answer !== undefined ? (
              <>
                <h3>回傳結果</h3>
                <pre className="pbOutput">{answer}</pre>
              </>
            ) : (
              <small>{available ? "可調整輸入再執行。" : "目前版本通過測試後即可試用。"}</small>
            )}
          </>
        )}
      </section>
    </div>
  )
}
