import { lazy, Suspense, useEffect, useRef, useState } from "react"
import {
  ArrowLeft,
  Check,
  Code2,
  FileCode2,
  FilePlus2,
  FlaskConical,
  FolderOpen,
  GitBranch,
  GitCommitHorizontal,
  GitMerge,
  History,
  RefreshCw,
  Save,
  ShieldCheck,
  Upload,
  Users,
} from "lucide-react"
import { bytes, call, money, type Control, type Project, type Session } from "./client"
import { BuildPanel, type Products } from "./BuildPanel"
import Deployment, { type DeploymentState } from "./Deployment"
import "./code.css"

const Cloud = lazy(() => import("./Cloud"))
const Release = lazy(() => import("./Release"))
const ProjectBuild = lazy(() => import("./ProjectBuild"))
export type Draft = { path: string; text: string; original: string | null }
type Version = { oid: string; path: string; kind: "save" | "agent" | "integrate"; branch: string }
type Task = {
  base: string
  task_id: string
  name: string
  path: string
  state: string
  error: string | null
  usage: string
  live: boolean
  actual: number | null
  reserved: number
  branch: string | null
  proposal: string | null
  rejected: boolean
  integrated: string | null
}
export type Status = {
  deployment: DeploymentState
  stacks: string[]
  products: Products
  available: boolean
  directory: string | null
  head: string
  branch: string | null
  files: string[]
  tasks: Task[]
  versions: Version[]
}
type Review = {
  task_id: string
  head: string
  path: string
  original: string
  owner: string
  agent: string
  diff: string
  merged: string
  conflict: boolean
  review_hash: string
  proposal: string
  base: string
}
type Edit = {
  project_id: string
  session_id: string
  path: string
  head: string
  instruction: string
  start: number
  end: number
}
type Quote = {
  approval: string
  model: string
  messages: { role: string; content: string }[]
  reserved: number
  origin: string | null
  max_output_tokens: number
  request: Edit
}
type Props = { project: Project; sessions: Session[]; control: Control; drafts: Map<string, Draft> }
const labels = { save: "儲存", agent: "提案", integrate: "整合" }
const errors: Record<string, string> = {
  dependency_mismatch: "依賴檔與 arch.json 的 SHA-256 不符。請確認來源與鎖定版本。",
  invalid_infra: "請核對帳戶 ID、映像摘要、Git 提交及可用操作。",
  infra_pending: "雲端作業進行中，請稍後重新整理。",
  infra_staff: "追蹤建置需要本案的 DevOps 派任。",
  invalid_cloud: "請檢查部署需求、報價、服務和回報格式。",
  cloud_stale: "專案、派任或會審已更新，請重新整理工作區並再次核對。",
  cloud_dependency: "請先在「雲端規劃」驗收本次提交的前置服務。",
  cloud_staff: "會審需要本案的工程、DevOps 和財務人員。",
  cloud_review: "請先在「協作與會議」完成本案的部署會審。",
  invalid_release: "請核對來源、檔案、版本庫名稱及預算，並先處理衝突標記。",
  release_budget: "超過部署預算，請重新評估月費。",
  delivery_stale: "產品驗收與目前版本不符，請核對驗收檔案、部署環境及工程和 QA 派任。",
  release_stale: "送審內容或狀態已改變，請重新整理並核對。",
  release_isolation: "這個 Vercel 專案已綁定其他專案或環境。",
  release_static: "請選取已整合的 public/index.html 及 public/ 內的靜態文字檔。",
  release_ci: "請先確認遠端 CI 已通過。",
  release_step: "目前狀態無法進行這項操作，請先確認發布進度。",
  production_confirmation: "請輸入此版本的正式環境確認文字。",
  invalid_deployment: "請為各項服務選擇部署目標，至少啟用一項。",
  roadmap_required: "開發前請先確認當版優先項目、驗收條件和下一版目標。",
  invalid_roadmap: "請檢查版本順序、欄位長度、前後空白與敏感資訊。",
  deployment_required: "請先確認部署環境。",
  deployment_stale: "部署設定已更新，請重新整理後確認。",
  deployment_postgres: "此服務需要後端和 PostgreSQL，請先確認部署環境。",
  invalid_backend: "backend.json 格式不符。請檢查模型及角色授權。",
  invalid_model: "請使用 1 至 8 個不重複的模型名稱，每個模型 1 至 12 個欄位。",
  invalid_field: "欄位名稱重複、保留或型別不符。請使用 text、integer、boolean 或 ref。",
  invalid_relation: "找不到關聯目標。請將被引用的模型寫在前面。",
  invalid_grant: "請確認角色權限沒有重複，且具備關聯目標的讀取權。",
  backend_running: "請先停止執行中的後端。",
  backend_destructive: "禁止移除模型、修改既有欄位或新增必填欄位。請保留舊結構並新增選填欄位。",
  backend_stale: "核准內容或資料庫版本已改變。請重新預覽。",
  backend_input: "欄位型別、必填值或長度不符，請檢查表單。",
  backend_forbidden: "目前角色沒有此操作的權限。",
  backend_token: "試用憑證已失效，請重新選擇角色。",
  backend_conflict: "資料已更新或存在關聯衝突，請重新整理後確認關聯編號。",
  backend_check: "資料庫自動測試未通過，結構變更已回滾。",
  orders_stale: "訂單服務或版本已變更，請重新啟動。",
  orders_limit: "訂單與後端服務合計最多同時啟動三個。",
  orders_migration: "訂單資料庫版本或專案不符，請檢查備份與遷移。",
  invalid_catalog: "請檢查 shop.json 的店名、菜單、品項編號和價格。",
  frontend_unavailable: "請先以 pnpm build 建置前端執行環境，並核對 ARCH_FRONTEND_RUNTIME。",
  frontend_style: "樣式含有不支援的外部資源或規則。",
  node_unavailable: "找不到 Node.js 24，請核對 Core 的 ARCH_NODE_BIN。",
  web_unavailable: "無法啟動本機服務。",
  web_limit: "最多同時預覽四個專案，請先停止其他預覽。",
  web_stale: "服務或版本已變更，請重新整理後再試。",
  invalid_manifest: "請確認 arch.json 的執行環境、入口、模組名稱與測試格式。",
  missing_module: "找不到 arch.json 或其中宣告的檔案。",
  invalid_selection_json: "請輸入有效的 JSON。",
  development_active: "請先在「工程交付」完成或取消本批工作。",
  development_denied: "請確認本案有足夠的工程人員與獨立 QA，並檢查派任與模型。",
  unsupported_goal: "目前限含登入或 Todo 的產品計畫。",
  project_budget: "超過專案預算。",
  department_budget: "超過部門預算。",
  project_suspended: "本專案已暫停。",
  rework_limit: "已達修復上限，請取消本批交付再處理。",
  build_required: "請重新執行目前版本的測試。",
  plan_stale: "計畫狀態已變更，請重新整理再選擇計畫。",
  sandbox_unavailable: "隔離程序無法啟動。需要 Linux x86_64、libseccomp 及對應的執行引擎。",
  worker_interrupted: "工作已中止，請檢查公司派送及資源限制。",
  preview_failed: "預覽失敗，請檢查回傳資料或重新測試。",
  workspace_stale: "基準版本已變更。請重新整理後再核對，草稿已保留。",
  workspace_denied: "請檢查專案、員工派任與提交狀態。",
  workspace_io: "無法操作 Git，請檢查工作區及可用空間。",
  workspace_integrity: "工作區完整性檢查失敗。",
  workspace_path: "檔案路徑不合法、與目錄衝突或已達檔案上限。",
  invalid_request: "請檢查路徑及輸入長度。",
  invalid_text: "請使用 32 KiB 以內的 UTF-8 文字，控制字元只允許換行（LF）與 Tab。",
  invalid_selection: "請選取完整的文字片段。",
  unchanged: "回覆與原文相同，無需建立分支。",
  sensitive_input: "請先移除疑似金鑰或敏感內容。",
  budget_exceeded: "公司預算不足。",
  reconciliation_required: "請先到經費與資源完成對帳。",
  context_limit: "請縮小所選範圍。",
  approval_required: "預覽已過期，請重新核對。",
  busy: "員工有其他工作進行中。",
  workspace_limit: "提案或建置內容超過上限，請縮小範圍。",
  merge_conflict: "請先清除衝突標記。",
  paused: "公司已暫停派送。",
}
const running = (t: Task) => ["queued", "running", "cancelling"].includes(t.state)
const short = (s: string) => s.slice(0, 8)
const changed = (d: Draft) => d.text !== d.original
const clean = (s: string) => s.replace(/\r\n?/g, "\n")
function Editor({
  text,
  readOnly,
  change,
  select,
  label,
}: {
  text: string
  readOnly: boolean
  change: (s: string) => void
  select?: (a: number, b: number) => void
  label: string
}) {
  const numbers = useRef<HTMLPreElement>(null)
  return (
    <div className="cwEditor">
      <pre ref={numbers} aria-hidden>
        {text
          .split("\n")
          .map((_, i) => i + 1)
          .join("\n")}
      </pre>
      <textarea
        aria-label={label}
        spellCheck={false}
        wrap="off"
        value={text}
        readOnly={readOnly}
        onChange={(e) => change(e.target.value)}
        onScroll={(e) => {
          if (numbers.current) numbers.current.scrollTop = e.currentTarget.scrollTop
        }}
        onSelect={(e) => select?.(e.currentTarget.selectionStart, e.currentTarget.selectionEnd)}
        onKeyDown={(e) => {
          if (!readOnly && e.key === "Tab" && !e.shiftKey) {
            e.preventDefault()
            const el = e.currentTarget
            const n = el.selectionStart
            change(text.slice(0, n) + "  " + text.slice(el.selectionEnd))
            requestAnimationFrame(() => el.setSelectionRange(n + 2, n + 2))
          }
        }}
      />
    </div>
  )
}
function Diff({ value }: { value: string }) {
  return (
    <pre className="cwDiff" aria-label="Git 差異">
      {value.split("\n").map((line, i) => (
        <span
          key={i}
          className={
            line.startsWith("@@")
              ? "range"
              : line.startsWith("+")
                ? "plus"
                : line.startsWith("-")
                  ? "minus"
                  : ""
          }
        >
          {line || " "}
        </span>
      ))}
    </pre>
  )
}

export function CodeWorkspace({ project, sessions, control, drafts }: Props) {
  const project_id = project.project_id
  const people = sessions.filter((s) => s.employee && !s.employee.ended)
  const key = (p: string) => project_id + "/" + p
  const [settings, configure] = useState(false)
  const [bundle, showBundle] = useState(false)
  const [cloud, showCloud] = useState(false)
  const [releasing, showRelease] = useState(false)
  const [building, showBuild] = useState(false)
  const [status, setStatus] = useState<Status>()
  const [file, setFile] = useState<Draft>()
  const [stale, setStale] = useState<string>()
  const [newPath, name] = useState("")
  const [imported, put] = useState("")
  const pick = useRef<HTMLInputElement>(null)
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  const [session_id, assign] = useState(people[0]?.session_id ?? "")
  const [range, mark] = useState([0, 0])
  const [instruction, write] = useState("")
  const [quote, preview] = useState<Quote>()
  const [review, compare] = useState<Review>()
  const [view, tab] = useState("diff")
  const [resolution, resolve] = useState("")
  const [old, history] = useState<{ version: Version; text: string }>()
  const [confirm, ask] = useState("")
  const [notice, notify] = useState("")
  const [head, current] = useState("")
  const path = file?.path ?? ""
  const dirty = file && changed(file)
  const selected = people.find((s) => s.session_id === session_id)
  const mock = selected?.employee?.profile_id.startsWith("mock")
  const text = file?.text ?? ""
  const files = () => [
    ...new Set([
      ...(status?.files ?? []),
      ...Array.from(drafts.keys())
        .filter((k) => k.startsWith(key("")))
        .map((k) => k.slice(key("").length)),
    ]),
  ]
  const read = async (p: string, oid: string) =>
    (await call<{ content: string }>("workspace.read", { project_id, path: p, head: oid })).content
  function reset() {
    showBundle(false)
    showBuild(false)
    preview(undefined)
    compare(undefined)
    history(undefined)
    ask("")
    write("")
    mark([0, 0])
    setStale(undefined)
    report("")
    notify("")
  }
  async function work(fn: () => Promise<void>) {
    if (busy) return
    lock(true)
    report("")
    notify("")
    try {
      await fn()
    } catch (e) {
      report(errors[e instanceof Error ? e.message : String(e)] ?? "無法完成操作，請重新整理。")
    } finally {
      lock(false)
    }
  }
  function edit(d: Draft) {
    if (changed(d)) drafts.set(key(d.path), d)
    else drafts.delete(key(d.path))
    setFile(d)
    preview(undefined)
    mark([0, 0])
    notify("")
    ask("")
  }
  async function load(wanted?: string) {
    const data = await call<Status>("workspace.status", { project_id })
    const p =
      wanted ??
      (Array.from(drafts.keys())
        .find((k) => k.startsWith(key("")))
        ?.slice(key("").length) ||
        data.files[0] ||
        "")
    const original = data.files.includes(p) ? await read(p, data.head) : null
    const cached = drafts.get(key(p))
    reset()
    setStatus(data)
    current(data.head)
    name("")
    put("")
    setFile(p ? (cached ?? { path: p, text: original ?? "", original }) : undefined)
    if (cached && original !== cached.original) setStale(original ?? "")
  }
  useEffect(() => {
    void work(() => load())
  }, [])
  useEffect(() => {
    if (
      !status ||
      busy ||
      (!status.tasks.some(running) && !status.products.batches.some((b) => b.state === "running"))
    )
      return
    let alive = true
    const t = setTimeout(async () => {
      try {
        const fresh = await call<Status>("workspace.status", { project_id })
        if (alive) setStatus(fresh)
      } catch {
        if (alive) report("同步失敗，請重新整理。")
      }
    }, 950)
    return () => {
      alive = false
      clearTimeout(t)
    }
  }, [status, busy])
  function save() {
    if (!dirty || stale !== undefined || status?.head !== head || project.archived || bytes(text) > 32768)
      return
    void work(async () => {
      await call("workspace.save", { project_id, path, content: text, head })
      if (drafts.get(key(path)) === file) drafts.delete(key(path))
      await load(path)
      notify("已儲存至新的 Owner 版本。")
    })
  }
  function newFile() {
    reset()
    setFile(undefined)
    name("")
    put("")
  }
  function create() {
    const p = newPath.trim()
    if (
      files().includes(p) ||
      !p ||
      bytes(p) > 240 ||
      p.split("/").length > 12 ||
      p.split("/").some((part) => !part || part.trim() !== part || /^[.-]|[^\p{L}\p{N}_. -]/u.test(part))
    ) {
      report("請使用未重複的相對路徑，例如 src/login.ts。")
      return
    }
    report("")
    edit({ path: p, original: null, text: imported })
    current(status?.head ?? "")
    name("")
    put("")
  }
  function openTarget(path: string, initial: string) {
    if (files().includes(path)) return void work(() => load(path))
    reset()
    edit({ path, original: null, text: initial })
    current(status?.head ?? "")
  }
  function repair(path: string, session_id: string, instruction: string) {
    void work(async () => {
      if (!status || drafts.has(key(path))) throw Error("workspace_stale")
      const body = await read(path, status.head)
      const request = {
        project_id,
        head: status.head,
        path,
        session_id,
        instruction,
        start: 0,
        end: bytes(body),
      }
      const result = await call<Quote>("workspace.quote", request)
      reset()
      setFile({ path, original: body, text: body })
      current(status.head)
      assign(session_id)
      write(instruction)
      mark([0, body.length])
      preview({ ...result, request })
      notify(
        path === "backend.json"
          ? "請核對整份模型定義與費用。整合後請返回通用後端預覽遷移。"
          : "修復範圍為整個檔案。請核對內容與費用，整合後重新測試。",
      )
    })
  }
  function propose() {
    const request = {
      project_id,
      path,
      head,
      session_id,
      instruction,
      start: bytes(text.slice(0, range[0])),
      end: bytes(text.slice(0, range[1])),
    }
    void work(async () => preview({ ...(await call<Quote>("workspace.quote", request)), request }))
  }
  async function inspect(t: Task) {
    const ref = { project_id, task_id: t.task_id }
    if (!t.proposal) await call("workspace.stage", ref)
    await load(t.path)
    const result = await call<Review>("workspace.review", ref)
    compare({ ...result, task_id: t.task_id })
    resolve(result.merged)
    tab("diff")
  }
  function integrate() {
    if (!review || dirty || status?.head !== review.head || drafts.has(key(review.path))) return
    void work(async () => {
      await call("workspace.integrate", {
        project_id,
        task_id: review.task_id,
        review_hash: review.review_hash,
        content: resolution,
      })
      await load(review.path)
      notify("已整合至新的 Owner 分支，原始版本仍可查閱。")
    })
  }
  const unavailable = project.archived || !status?.available
  const pending = status?.tasks.filter((t) => !t.rejected && !t.integrated) ?? []
  function explorer() {
    return (
      <div className="cwExplore">
        <div className="cwRow">
          <b>
            <FolderOpen />
            專案檔案
          </b>
          <button title="新增檔案" disabled={busy || unavailable} onClick={newFile}>
            <FilePlus2 />
          </button>
        </div>
        <div className="cwFiles">
          {files().map((p) => (
            <button
              key={p}
              title={p}
              disabled={busy}
              aria-pressed={p === path && !old}
              onClick={() => void work(() => load(p))}
            >
              <FileCode2 />
              <span>{p}</span>
              {drafts.has(key(p)) && <i />}
            </button>
          ))}
        </div>
        <div className="cwRow">
          <b>
            <History />
            版本紀錄
          </b>
        </div>
        <div className="cwLog">
          {status?.versions.map((v) => (
            <button
              key={v.oid}
              title={v.branch}
              aria-pressed={old?.version.oid === v.oid}
              disabled={busy}
              onClick={() =>
                void work(async () => {
                  const body = await read(v.path, v.oid)
                  compare(undefined)
                  preview(undefined)
                  ask("")
                  history({ version: v, text: body })
                })
              }
            >
              <GitCommitHorizontal />
              <span>
                {labels[v.kind]} · <code>{short(v.oid)}</code>
                <small>{v.path}</small>
              </span>
            </button>
          ))}
        </div>
      </div>
    )
  }
  function blank() {
    return (
      <div className="cwBlank">
        <Code2 />
        <h2>建立專案檔案</h2>
        <p>新增文字檔，或匯入一份本機副本。儲存後會建立獨立的 Git 版本，原檔保持不變。</p>
        <label>
          檔案路徑
          <input placeholder="src/login.ts" value={newPath} onChange={(e) => name(e.target.value)} />
        </label>
        <input
          ref={pick}
          type="file"
          aria-label="匯入文字檔"
          hidden
          onChange={(e) => {
            const f = e.target.files?.[0]
            e.target.value = ""
            if (!f) return
            void work(async () => {
              if (f.size > 32768) throw Error("invalid_text")
              let body: string
              try {
                body = new TextDecoder("utf-8", { fatal: true }).decode(await f.arrayBuffer())
              } catch {
                throw Error("invalid_text")
              }
              if (/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/.test(body))
                throw Error("invalid_text")
              name(f.name)
              put(clean(body))
            })
          }}
        />
        {imported && <small>已載入 {bytes(imported)} bytes · UTF-8 / LF</small>}
        <div className="cwActions">
          <button disabled={busy || unavailable} onClick={() => pick.current?.click()}>
            <Upload />
            匯入副本
          </button>
          <button className="primary" disabled={busy || unavailable || !newPath.trim()} onClick={create}>
            建立草稿
          </button>
        </div>
      </div>
    )
  }
  function center() {
    if (old)
      return (
        <>
          <div className="cwRow">
            <button disabled={busy} onClick={() => history(undefined)}>
              <ArrowLeft />
              返回
            </button>
            <b>{old.version.path}</b>
            <small>唯讀 · {short(old.version.oid)}</small>
          </div>
          <Editor text={old.text} readOnly change={() => {}} label="歷史版本" />
        </>
      )
    if (!file) return blank()
    if (review) {
      const conflict = /^(<<<<<<<|=======|>>>>>>>|\|{7})/m.test(resolution)
      const content: Record<string, string> = {
        original: review.original,
        owner: review.owner,
        agent: review.agent,
        merge: resolution,
      }
      return (
        <>
          <div className="cwRow">
            <button
              disabled={busy}
              onClick={() => {
                compare(undefined)
                ask("")
              }}
            >
              <ArrowLeft />
              返回編輯
            </button>
            <b>{review.path}</b>
            <small>
              {short(review.base)} → {short(review.proposal)}
            </small>
          </div>
          <div className="cwTabs">
            {Object.entries({
              diff: "差異",
              original: "基準",
              owner: "Owner",
              agent: "Agent",
              merge: "整合結果",
            }).map(([v, label]) => (
              <button key={v} aria-pressed={view === v} onClick={() => tab(v)}>
                {label}
              </button>
            ))}
          </div>
          {view === "diff" ? (
            <Diff value={review.diff} />
          ) : (
            <Editor
              key={view}
              label={view === "merge" ? "整合結果" : "版本內容"}
              text={content[view]}
              change={(s) => {
                resolve(s)
                ask("")
              }}
              readOnly={view !== "merge" || busy || !!dirty}
            />
          )}
          <div className="cwMerge">
            <p>
              {dirty
                ? "存在未儲存的草稿。請先返回編輯並儲存，再重新核對差異。"
                : review.head !== status?.head
                  ? "版本已改變，請重新核對。"
                  : conflict
                    ? "修改重疊。請在整合結果中編輯內容，移除所有衝突標記。"
                    : confirm === "merge"
                      ? "確認將整合結果儲存為新的 Owner 版本？"
                      : "請核對整合結果。原始分支會保留。"}
            </p>
            {view !== "merge" ? (
              <button className="primary" onClick={() => tab("merge")}>
                檢查整合結果
              </button>
            ) : (
              <button
                className="primary"
                disabled={
                  busy || !!dirty || conflict || bytes(resolution) > 32768 || review.head !== status?.head
                }
                onClick={() => (confirm === "merge" ? integrate() : ask("merge"))}
              >
                <GitMerge />
                {confirm === "merge" ? "確認整合" : "整合至 Owner"}
              </button>
            )}
          </div>
        </>
      )
    }
    return (
      <>
        <div className="cwRow">
          <b>
            <FileCode2 />
            {path}
          </b>
          <small>{dirty ? "未儲存" : "已儲存"}</small>
          {dirty && (
            <button
              disabled={busy}
              onClick={() => {
                if (confirm !== "discard") return ask("discard")
                drafts.delete(key(path))
                void work(() => load(status?.files.includes(path) ? path : undefined))
              }}
            >
              {confirm === "discard" ? "確認捨棄" : "捨棄草稿"}
            </button>
          )}
          <button
            className="primary"
            disabled={
              !dirty ||
              unavailable ||
              busy ||
              stale !== undefined ||
              head !== status?.head ||
              bytes(text) > 32768
            }
            onClick={save}
          >
            <Save />
            儲存版本
          </button>
        </div>
        {stale !== undefined && (
          <div className="cwMerge">
            <p>其他視窗已儲存不同內容。草稿已保留，請先核對最新版本。</p>
            <details>
              <summary>查看最新內容</summary>
              <pre>{stale}</pre>
            </details>
            <button
              disabled={busy}
              onClick={() => {
                edit({ ...file, original: stale })
                setStale(undefined)
              }}
            >
              保留草稿並以新版為基準
            </button>
          </div>
        )}
        <Editor
          key={path}
          label="程式碼編輯器"
          text={text}
          readOnly={busy || unavailable}
          change={(s) => edit({ ...file, text: s })}
          select={(a, b) => {
            if (range[0] !== a || range[1] !== b) {
              preview(undefined)
              mark([a, b])
            }
          }}
        />
        <div className="cwRow">
          <small>{bytes(text)} / 32768 bytes</small>
          <small>UTF-8 · LF</small>
          <small>已選 {bytes(text.slice(range[0], range[1]))} bytes</small>
        </div>
      </>
    )
  }
  function agent() {
    return (
      <div className="cwTeam">
        <div className="cwRow">
          <b>
            <Users />
            結對開發
          </b>
        </div>
        {!review && !old && file && (
          <div className="cwForm">
            {quote ? (
              <>
                <b>
                  {selected?.employee?.name} · {quote.model}
                </b>
                <small>
                  {quote.origin ?? "本機模擬"} · 預留 {money(quote.reserved)} · 上限 {quote.max_output_tokens}{" "}
                  tokens
                </small>
                {mock && (
                  <pre>
                    原文（本機）{"\n"}
                    {text.slice(range[0], range[1])}
                  </pre>
                )}
                {quote.messages.map((m, i) => (
                  <pre key={i}>
                    {m.role}
                    {"\n"}
                    {m.content}
                  </pre>
                ))}
                <div className="cwActions">
                  <button disabled={busy} onClick={() => preview(undefined)}>
                    返回
                  </button>
                  <button
                    className="primary"
                    disabled={busy || control.paused || dirty}
                    onClick={() =>
                      void work(async () => {
                        await call("workspace.start", { request: quote.request, approval: quote.approval })
                        await load(path)
                      })
                    }
                  >
                    核准並派送
                  </button>
                </div>
              </>
            ) : (
              <>
                {people.length ? (
                  <>
                    <select
                      aria-label="指定員工"
                      value={session_id}
                      onChange={(e) => {
                        assign(e.target.value)
                        write("")
                      }}
                    >
                      {people.map((s) => (
                        <option key={s.session_id} value={s.session_id}>
                          {s.employee?.name} · {s.employee?.title}
                        </option>
                      ))}
                    </select>
                    <label>
                      {mock ? "Mock 模擬替換文字" : "修改要求"}
                      <textarea
                        value={instruction}
                        placeholder={mock ? "直接輸入替換內容" : "說明希望員工修改的部分"}
                        onChange={(e) => write(e.target.value)}
                      />
                    </label>
                    <small>
                      {dirty
                        ? "請先儲存草稿，再選取片段。"
                        : control.paused
                          ? "公司已暫停派送。"
                          : mock
                            ? "選取程式片段。模擬只回顯你提供的替換文字。"
                            : "將傳送選取的程式片段、修改要求與部署目標。模型不會取得其他檔案。"}
                    </small>
                    <button
                      disabled={
                        busy ||
                        unavailable ||
                        !instruction.trim() ||
                        bytes(instruction) > 4096 ||
                        range[1] <= range[0] ||
                        dirty ||
                        head !== status?.head
                      }
                      onClick={propose}
                    >
                      <ShieldCheck />
                      預覽派送
                    </button>
                  </>
                ) : (
                  <small>請先在「組織與員工」新增專案派任。</small>
                )}
              </>
            )}
          </div>
        )}
        <div className="cwRow">
          <b>
            <GitBranch />
            修改提案
          </b>
          <small>{pending.length} 待處理</small>
        </div>
        {status?.tasks.map((t) => {
          const closed = t.rejected || t.integrated
          const ready = t.state === "completed" && t.usage === "settled"
          const state = t.rejected
            ? "已退回"
            : t.integrated
              ? "已整合"
              : !t.live
                ? "派任已失效"
                : t.proposal
                  ? "待審查"
                  : ready
                    ? "已回覆"
                    : t.usage === "pending"
                      ? "待對帳"
                      : running(t)
                        ? "執行中"
                        : (t.error ?? "未完成")
          return (
            <div className="cwTask" key={t.task_id} data-current={review?.task_id === t.task_id}>
              <div>
                <b>{t.name}</b>
                <small>{state}</small>
              </div>
              <span>{t.path}</span>
              <small title={t.branch ?? t.task_id}>
                {t.branch?.slice(0, 14) ?? short(t.task_id)} ·{" "}
                {t.actual !== null ? money(t.actual) : "預留 " + money(t.reserved)}
              </small>
              {!closed && (
                <div className="cwActions">
                  {confirm === t.task_id ? (
                    <>
                      <button disabled={busy} onClick={() => ask("")}>
                        返回
                      </button>
                      <button
                        disabled={busy}
                        onClick={() =>
                          void work(async () => {
                            await call("workspace.reject", { project_id, task_id: t.task_id })
                            await load(path)
                          })
                        }
                      >
                        確認退回
                      </button>
                    </>
                  ) : (
                    <>
                      <button disabled={busy} onClick={() => ask(t.task_id)}>
                        {running(t) ? "取消" : "退回"}
                      </button>
                      {ready && t.live && (
                        <button disabled={busy} onClick={() => void work(() => inspect(t))}>
                          {t.proposal ? "查看差異" : "建立分支"}
                        </button>
                      )}
                    </>
                  )}
                </div>
              )}
            </div>
          )
        })}
        {!status?.tasks.length && <p>員工回覆後可建立隔離分支，核對差異再決定是否整合。</p>}
      </div>
    )
  }
  return (
    <div
      className="cw"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
          e.preventDefault()
          if (
            !cloud &&
            !releasing &&
            !building &&
            !review &&
            !old &&
            !busy &&
            !settings &&
            status?.deployment.current
          )
            save()
        }
      }}
    >
      <div className="cwTop">
        <b>{project.name}</b>
        <span title={status?.directory ?? ""}>本機 Git</span>
        <span title={status?.branch ?? ""}>
          <GitBranch />
          {status?.branch?.slice(0, 14) ?? "尚無版本"}
        </span>
        {!cloud && !releasing && !building && status && (
          <button
            disabled={busy || unavailable || !!review || !!old}
            onClick={() => {
              report("")
              notify("")
              showCloud(true)
            }}
          >
            雲端規劃
          </button>
        )}
        {!cloud && !releasing && !building && !settings && status?.deployment.current?.roadmap && (
          <>
            <button
              disabled={busy || unavailable || !!review || !!old}
              onClick={() => {
                report("")
                notify("")
                showRelease(true)
              }}
            >
              發布中心
            </button>
            <button disabled={busy || !!review || !!old} onClick={() => configure(true)}>
              部署環境 · v{status.deployment.current.revision}
            </button>
          </>
        )}
        {!cloud && !releasing && !building && !settings && status?.deployment.current?.roadmap && (
          <button
            className="cwBuild"
            disabled={busy || unavailable || !!review || !!old}
            onClick={() => {
              report("")
              notify("")
              showBuild(true)
            }}
          >
            <FlaskConical />
            建置與預覽
          </button>
        )}
        <button
          disabled={busy}
          title="重新整理工作區"
          onClick={() => void work(() => load(path || undefined))}
        >
          <RefreshCw />
        </button>
      </div>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      {notice && (
        <p className="cwNotice">
          <Check />
          {notice}
        </p>
      )}
      {status?.available === false ? (
        <p>找不到 Git。Windows 請使用 Git for Windows 預設安裝位置，macOS 請安裝 Command Line Tools 或 Homebrew Git，Linux 請安裝 /usr/bin/git。</p>
      ) : (
        status &&
        (cloud ? (
          <Suspense fallback="讀取雲端規劃…">
            <Cloud
              key={project_id + status.head + status.deployment.current?.oid}
              project_id={project_id}
              head={status.head}
              previous={status.deployment.current?.oid ?? ""}
              busy={busy}
              work={work}
              back={() => {
                showCloud(false)
                report("")
              }}
              done={async () => {
                await load(path || undefined)
                configure(false)
                showCloud(false)
                notify("已核准部署方案並存入 Git，尚未建立雲端資源。")
              }}
            />
          </Suspense>
        ) : !status.deployment.current?.roadmap || settings ? (
          <Deployment
            key={status.deployment.current?.oid ?? "first"}
            state={status.deployment}
            busy={busy}
            cancel={() => configure(false)}
            confirm={(targets, roadmap, budget) =>
              void work(async () => {
                await call("deployment.confirm", {
                  project_id,
                  targets,
                  roadmap,
                  ...(budget ? { budget } : {}),
                  head: status.head,
                  previous: status.deployment.current?.oid ?? "",
                })
                await load(path || undefined)
                configure(false)
                notify("部署設定已提交到專案 Git，尚未建立雲端資源。")
              })
            }
          />
        ) : releasing ? (
          <Suspense fallback="讀取發布紀錄…">
            <Release
              key={project_id + status.deployment.current.oid + status.head}
              project_id={project_id}
              status={status}
              work={work}
              busy={busy}
              back={() => {
                showRelease(false)
                report("")
              }}
            />
          </Suspense>
        ) : bundle ? (
          <Suspense fallback="讀取多檔案專案…">
            <ProjectBuild
              project_id={project_id}
              status={status}
              drafts={drafts}
              busy={busy}
              paused={control.paused}
              work={work}
              back={() => {
                showBundle(false)
                report("")
              }}
              edit={(target) => void work(() => load(target))}
              refresh={async () => setStatus(await call<Status>("workspace.status", { project_id }))}
            />
          </Suspense>
        ) : building ? (
          <BuildPanel
            bundle={() => {
              report("")
              showBundle(true)
            }}
            project_id={project_id}
            head={status.head}
            source={path}
            files={status.files}
            products={status.products}
            people={people}
            dirty={(p) => drafts.has(key(p))}
            busy={busy}
            paused={control.paused}
            work={work}
            back={() => {
              if (head !== status.head) {
                void work(() => load(status.files.includes(path) ? path : undefined))
                return
              }
              showBuild(false)
              report("")
            }}
            edit={openTarget}
            repair={repair}
            refresh={async () => setStatus(await call<Status>("workspace.status", { project_id }))}
          />
        ) : (
          <div className="cwGrid">
            {explorer()}
            <div className="cwMain">{center()}</div>
            {agent()}
          </div>
        ))
      )}
    </div>
  )
}
