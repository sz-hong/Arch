import { useEffect, useState, useRef, type FormEvent } from "react"
import type { Scope } from "@arch/protocol"
import {
  ArrowLeft,
  ArrowRight,
  BookOpen,
  Building2,
  Check,
  ChevronLeft,
  ChevronRight,
  Cpu,
  FilePlus2,
  Folder,
  History,
  Library,
  Link2,
  MessageSquare,
  Network,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  ShieldCheck,
  Trash2,
  TriangleAlert,
} from "lucide-react"
import { bytes, call, type Page } from "./client"
import { useResume } from "./pages"
import { date } from "./ToolControls"
import { MemoryIndex } from "./MemoryIndex"
import "./memoryCenter.css"

const access = { department: "部門內共用", session: "對話私有", project: "專案共用", company: "全公司" }
const icons = { department: Network, session: MessageSquare, project: Folder, company: Building2 }
function scopes(employee: boolean) {
  return Object.entries(access).filter(([v]) => v === "session" || (v === "department") === employee)
}
const relations = { supports: "支持", contradicts: "反駁", related: "相關" }
const reasons: Record<string, string> = { lexical: "文字", semantic: "語意", graph: "圖譜" }
const modes: Record<string, string> = {
  ready: "混合搜尋",
  indexing: "混合搜尋・索引未齊",
  disabled: "文字搜尋",
  unconfigured: "文字搜尋・未設定模型",
  warming: "文字搜尋・模型啟動中",
  busy: "文字搜尋・暫無資源",
  worker_unavailable: "文字搜尋・Worker 異常",
  vector_unavailable: "文字搜尋・向量庫不可用",
  model_changed: "模型已切換，請重新搜尋",
}
type Visibility = keyof typeof access
type Relation = keyof typeof relations
interface Item {
  source_id: string
  text: string
  visibility: Visibility
  version: number
  sha256: string
  run_id: string | null
  published_at: string
  superseded: boolean
  supersedes: string | null
  can_manage: boolean
  can_link: boolean
  reasons?: string[]
}
interface Result extends Page<Item> {
  semantic?: string
  partial?: boolean
  conflict?: boolean
  edges?: { source_id: string; target_id: string; relation: Relation }[]
}
interface Props {
  employee: boolean
  scope: Scope
  project: string
  session: string
  attached: string[]
  change: (ids: string[]) => void
  local: boolean
}
const errors: Record<string, string> = {
  memory_denied: "來源、範圍或任務不符，請重新整理並核對權限。",
  sensitive_input: "可能包含憑證，請移除敏感內容。",
  integrity_error: "原文驗證失敗，已停止讀取。",
  invalid_request: "請檢查內容長度、來源與欄位格式。",
  memory_timeout: "搜尋逾時，請縮小範圍。",
}
function problem(e: unknown) {
  return errors[e instanceof Error ? e.message : String(e)] ?? "無法完成操作，請檢查 Core 連線並重新整理。"
}

// Never render an old response while a different scope, page or source is loading.
function useRead<T>(method: string, params: object, revision: number) {
  const key = JSON.stringify([method, params, revision])
  const [result, set] = useState<{ key: string; data?: T; error?: string }>()
  useEffect(() => {
    let live = true
    const [name, args] = JSON.parse(key)
    call<T>(name, args)
      .then((data) => {
        if (live) set({ key, data })
      })
      .catch((e) => {
        if (live) set({ key, error: problem(e) })
      })
    return () => {
      live = false
    }
  }, [key])
  return result?.key === key ? result : undefined
}

function Badge({ scope }: { scope: Visibility }) {
  const Icon = icons[scope]
  return (
    <span className={"mcBadge " + scope}>
      <Icon />
      {access[scope]}
    </span>
  )
}

// One hop at a time keeps the relationship direction readable on narrow screens.
function Graph({ result, item, open }: { result: Result; item: Item; open: (id: string) => void }) {
  const links = result.edges ?? []
  return (
    <section className="mcGraph">
      <div className="mcRow">
        <h3>
          <Network />
          證據圖譜
        </h3>
        <small>
          {links.length} 條直接關係{result.partial ? "（僅顯示部分結果）" : ""}
        </small>
        {result.conflict && (
          <span className="mcDanger">
            <TriangleAlert />
            證據衝突
          </span>
        )}
      </div>
      {links.length ? (
        <div className="mcCanvas">
          <div className="mcRoot">
            <span>目前來源 · v{item.version}</span>
            <b>{item.text}</b>
          </div>
          <div className="mcBranches">
            {links.map((edge) => {
              const outgoing = edge.source_id === item.source_id
              const other = result.items.find(
                (n) => n.source_id === (outgoing ? edge.target_id : edge.source_id),
              )
              if (!other) return null
              const Arrow = outgoing ? ArrowRight : ArrowLeft
              return (
                <div className={"mcBranch " + edge.relation} key={other.source_id}>
                  <span>
                    <Arrow />
                    {relations[edge.relation]}
                  </span>
                  <button
                    type="button"
                    title={other.text}
                    aria-label={
                      (outgoing
                        ? "目前來源" + relations[edge.relation]
                        : "此筆" + relations[edge.relation] + "目前來源") +
                      " · " +
                      other.text
                    }
                    onClick={() => open(other.source_id)}
                  >
                    <b>{other.text}</b>
                    <ChevronRight />
                  </button>
                </div>
              )
            })}
          </div>
        </div>
      ) : (
        <div className="mcNoEdges">尚無可見關係。新增關聯記憶，即可對照支持或反駁這筆結論的資料。</div>
      )}
      {links.length > 0 && <small>箭頭由提出關係的一方指向對象。選取節點可接著查看它的關係。</small>}
    </section>
  )
}

type Draft = { kind: "new" } | { kind: "edit" | "link"; source: Item }
function Editor({
  employee,
  draft,
  save,
  cancel,
  busy,
}: {
  employee: boolean
  draft: Draft
  save: (params: object) => void
  cancel: () => void
  busy: boolean
}) {
  const source = draft.kind === "new" ? undefined : draft.source
  const edit = draft.kind === "edit"
  const [visibility, setVisibility] = useState<Visibility>(source?.visibility ?? "session")
  const [text, setText] = useState(edit ? draft.source.text : "")
  const [relation, setRelation] = useState<Relation>("supports")
  const [confirm, setConfirm] = useState(false)
  const [run, setRun] = useState(edit ? (draft.source.run_id ?? "") : "")
  const size = bytes(text)
  const company = visibility === "company"
  function submit(e: FormEvent) {
    e.preventDefault()
    save({
      text,
      visibility,
      ...(company ? { confirm_company_share: confirm } : {}),
      ...(visibility === "session" && run.trim() ? { run_id: run.trim() } : {}),
      ...(edit ? { supersedes: source?.source_id } : {}),
      ...(draft.kind === "link" ? { links: [{ target_id: draft.source.source_id, relation }] } : {}),
    })
  }
  return (
    <form className="mcEditor" onSubmit={submit}>
      <fieldset disabled={busy}>
        <h3>
          <FilePlus2 />
          {edit ? "建立新版" : source ? "新增關聯記憶" : "新增記憶"}
        </h3>
        {edit && <p>新版會取代 v{source?.version}。舊版保留供查核，原有關係不會自動轉移。</p>}
        {draft.kind === "link" && (
          <>
            <blockquote>{draft.source.text}</blockquote>
            <label>
              新記憶與上方來源的關係
              <select value={relation} onChange={(e) => setRelation(e.target.value as Relation)}>
                {Object.entries(relations).map(([id, name]) => (
                  <option value={id} key={id}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
          </>
        )}
        <label>
          記憶內容
          <textarea
            autoFocus
            rows={5}
            required
            value={text}
            placeholder="記下已驗收的結論、依據與適用條件…"
            onChange={(e) => {
              setText(e.target.value)
              setConfirm(false)
            }}
          />
        </label>
        <small className={size > 1024 ? "mcDanger" : ""}>{size} / 1024 位元組</small>
        <label>
          可見範圍
          <select
            disabled={!!source}
            value={visibility}
            onChange={(e) => {
              setVisibility(e.target.value as Visibility)
              setConfirm(false)
            }}
          >
            {scopes(employee).map(([id, name]) => (
              <option value={id} key={id}>
                {name}
              </option>
            ))}
          </select>
        </label>
        {visibility === "session" && (
          <label>
            來源任務 ID（選填）
            <input
              value={run}
              onChange={(e) => setRun(e.target.value)}
              placeholder="同一對話內已完成、未限制於本機的任務"
            />
          </label>
        )}
        {company && (
          <label className="mcCheck">
            <input
              type="checkbox"
              required
              checked={confirm}
              onChange={(e) => setConfirm(e.target.checked)}
            />
            我已去識別並同意讓所有專案讀取這筆內容
          </label>
        )}
        <div className="mcRow">
          <button type="button" onClick={cancel}>
            取消
          </button>
          <button className="primary" disabled={!text.trim() || size > 1024 || (company && !confirm)}>
            {edit ? "發布新版" : "發布記憶"}
          </button>
        </div>
      </fieldset>
    </form>
  )
}

function Detail({
  id,
  scope,
  open,
  edit,
  attached,
  change,
  local,
  busy,
  revoke,
  revision,
}: Props & {
  id: string
  open: (id: string) => void
  edit: (draft: Draft) => void
  busy: boolean
  revoke: (id: string) => void
  revision: number
}) {
  const [history, view] = useState("")
  const [confirm, ask] = useState(false)
  const result = useRead<Result>(
    "memory.search",
    { ...scope, query: id, limit: 1, hops: 1, semantic: false },
    revision,
  )
  const current = result?.data?.items.find((item) => item.source_id === id)
  const checked = attached.includes(id)
  if (!result) return <p>正在核對來源…</p>
  if (!current) return <p role="alert">{result.error ?? "來源已停用或已被取代，請重新整理清單。"}</p>
  if (history) return <Past scope={scope} id={history} back={() => view("")} previous={view} />
  return (
    <>
      <div className="mcRow">
        <Badge scope={current.visibility} />
        <small>
          v{current.version} · {date(current.published_at)}
        </small>
        {current.supersedes && (
          <button disabled={busy} className="mcPush" onClick={() => view(current.supersedes!)}>
            <History />
            查看舊版
          </button>
        )}
      </div>
      <div className="mcText">{current.text}</div>
      <div className="mcRow">
        <button
          className={checked ? "mcChecked" : "primary"}
          disabled={busy || !local || (!checked && attached.length >= 4)}
          onClick={() => change(checked ? attached.filter((i) => i !== id) : [...attached, id])}
        >
          {checked ? <Check /> : <Plus />}
          {checked ? "取消引用" : "引用到對話"}
        </button>
        {current.can_link && (
          <button disabled={busy} onClick={() => edit({ kind: "link", source: current })}>
            <Link2 />
            新增關聯
          </button>
        )}
        {current.can_manage && (
          <>
            <button disabled={busy} onClick={() => edit({ kind: "edit", source: current })}>
              <Pencil />
              編輯
            </button>
            <button className="mcDanger mcPush" disabled={busy} onClick={() => ask(true)}>
              <Trash2 />
              撤銷
            </button>
          </>
        )}
      </div>
      {confirm && (
        <div className="mcConfirm" role="alert">
          撤銷後，這筆記憶和引用它的輸入快照將無法再讀取。此操作無法復原。
          <div className="mcRow">
            <button disabled={busy} onClick={() => ask(false)}>
              取消
            </button>
            <button className="mcDanger" disabled={busy} onClick={() => revoke(id)}>
              確認撤銷
            </button>
          </div>
        </div>
      )}
      <small>
        {local
          ? "下次本機任務已選 " + attached.length + " / 4 筆"
          : "僅可在本機模擬模式、未送出任務時加入引用。"}
        {!current.can_manage && " · 僅原對話可編輯與撤銷"}
      </small>
      <Graph result={result.data!} item={current} open={open} />
      <details className="mcMeta">
        <summary>來源與完整性</summary>
        <Metadata item={current} />
      </details>
    </>
  )
}
function Metadata({ item }: { item: Item }) {
  return (
    <dl>
      <dt>來源 ID</dt>
      <dd>{item.source_id}</dd>
      <dt>SHA-256</dt>
      <dd>{item.sha256}</dd>
      {item.run_id && (
        <>
          <dt>來源任務</dt>
          <dd>{item.run_id}</dd>
        </>
      )}
    </dl>
  )
}
function Past({
  scope,
  id,
  back,
  previous,
}: {
  scope: Scope
  id: string
  back: () => void
  previous: (id: string) => void
}) {
  const result = useRead<Item>("memory.get", { ...scope, source_id: id }, 0)
  const item = result?.data
  return (
    <div className="mcMeta">
      <button onClick={back}>
        <ArrowLeft />
        回到現行版本
      </button>
      {item ? (
        <>
          <h3>
            <History />
            歷史版本 v{item.version} · 僅供查核
          </h3>
          <small>{date(item.published_at)}</small>
          <div className="mcText">{item.text}</div>
          <Metadata item={item} />
          {item.supersedes && <button onClick={() => previous(item.supersedes!)}>更早的版本</button>}
        </>
      ) : (
        <p>{result?.error ?? "讀取中…"}</p>
      )}
    </div>
  )
}

export function MemoryCenter(props: Props) {
  const { scope, project, session, attached, change, employee } = props
  const [index, showIndex] = useState(false)
  const [visibility, filter] = useState("")
  const [input, setInput] = useState("")
  const [query, search] = useState("")
  const [semantic, mix] = useState(true)
  const [pages, setPages] = useState<string[]>([])
  const [selected, select] = useState("")
  const [draft, edit] = useState<Draft>()
  const [busy, lock] = useState(false)
  const [error, fail] = useState("")
  const [revision, refresh] = useState(0)
  const panel = useRef<HTMLDivElement>(null)
  const listing = useRead<Result>(
    query ? "memory.search" : "memory.list",
    {
      ...scope,
      ...(visibility ? { visibility } : {}),
      ...(query ? { query, semantic, limit: 16, hops: 0 } : pages.length ? { cursor: pages.at(-1) } : {}),
    },
    revision,
  )
  const data = listing?.data
  const focus = selected || data?.items[0]?.source_id
  const reset = (id = "", cursors: string[] = []) => {
    setPages(cursors)
    select(id)
    edit(undefined)
    fail("")
    refresh((v) => v + 1)
  }
  const open = (id: string) => {
    select(id)
    edit(undefined)
    fail("")
    panel.current?.scrollTo(0, 0)
  }
  async function write(params: object, remove?: string) {
    if (busy) return
    lock(true)
    fail("")
    try {
      const receipt = await call<{ source_id: string }>(remove ? "memory.revoke" : "memory.publish", {
        ...scope,
        ...params,
      })
      const old = remove ?? (draft?.kind === "edit" ? draft.source.source_id : "")
      if (old && attached.includes(old)) change(attached.filter((i) => i !== old))
      search("")
      setInput("")
      filter("")
      reset(remove ? "" : receipt.source_id)
    } catch (e) {
      fail(problem(e))
    } finally {
      lock(false)
    }
  }
  const blocked = busy || !!draft
  useResume(() => refresh((v) => v + 1))
  return (
    <div className="mc">
      <div className="mcTop mcRow">
        <button
          disabled={blocked}
          aria-pressed={!index}
          onClick={() => {
            showIndex(false)
            reset()
          }}
        >
          <Library />
          知識庫
        </button>
        <button disabled={blocked} aria-pressed={index} onClick={() => showIndex(true)}>
          <Cpu />
          模型與索引
        </button>
        <small className="mcPush">
          {project}　/　{session || "新對話"}
        </small>
      </div>
      {index ? (
        <MemoryIndex scope={scope} employee={employee} />
      ) : (
        <>
          <div className="mcBar mcRow">
            <form
              onSubmit={(e) => {
                e.preventDefault()
                if (!blocked && bytes(input.trim()) <= 256) {
                  search(input.trim())
                  reset()
                }
              }}
            >
              <input
                type="search"
                placeholder="搜尋文字、語意或來源 ID"
                aria-label="搜尋記憶"
                disabled={blocked}
                value={input}
                onChange={(e) => {
                  setInput(e.target.value)
                  if (!e.target.value && query) {
                    search("")
                    reset()
                  }
                }}
              />
              <button title="搜尋記憶" disabled={blocked || bytes(input.trim()) > 256}>
                <Search />
              </button>
            </form>
            <select
              aria-label="篩選範圍"
              disabled={blocked}
              value={visibility}
              onChange={(e) => {
                filter(e.target.value)
                reset()
              }}
            >
              <option value="">所有範圍</option>
              {scopes(employee).map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
            <label className="mcCheck">
              <input
                type="checkbox"
                checked={semantic}
                disabled={blocked}
                onChange={(e) => {
                  mix(e.target.checked)
                  reset()
                }}
              />
              語意搜尋
            </label>
            <button title="重新整理記憶" disabled={blocked} onClick={() => reset()}>
              <RefreshCw />
            </button>
            <button
              className="primary mcPush"
              disabled={blocked}
              onClick={() => {
                fail("")
                edit({ kind: "new" })
              }}
            >
              <Plus />
              新增記憶
            </button>
          </div>
          {bytes(input.trim()) > 256 && <span className="mcDanger">搜尋限 256 位元組</span>}
          <div className="mcLayout">
            <div className="mcList">
              <div className="mcCaption">
                {query ? (modes[data?.semantic ?? ""] ?? "搜尋結果") : "最近發布"} · {data?.items.length ?? 0}{" "}
                筆{data?.partial ? "（部分結果）" : ""}
              </div>
              {!listing ? (
                <p>讀取中…</p>
              ) : listing.error ? (
                <p role="alert">{listing.error}</p>
              ) : !data?.items.length ? (
                <p>{query ? "找不到可見的記憶。" : "此範圍尚無記憶。"}</p>
              ) : (
                data.items.map((item) => (
                  <button
                    key={item.source_id}
                    disabled={blocked}
                    className="mcEntry"
                    aria-pressed={focus === item.source_id}
                    onClick={() => open(item.source_id)}
                  >
                    <span className="mcRow">
                      <Badge scope={item.visibility} />
                      <small>v{item.version}</small>
                      {attached.includes(item.source_id) && <Check />}
                      <small className="mcPush">
                        {item.reasons?.map((r) => reasons[r]).join("・") ??
                          date(item.published_at).split(" ")[0]}
                      </small>
                    </span>
                    <b>{item.text}</b>
                  </button>
                ))
              )}
              {!query && (pages.length > 0 || data?.next_cursor) && (
                <div className="mcRow mcPage">
                  <button disabled={blocked || !pages.length} onClick={() => reset("", pages.slice(0, -1))}>
                    <ChevronLeft />
                    上一頁
                  </button>
                  <button
                    disabled={blocked || !data?.next_cursor}
                    onClick={() => reset("", [...pages, data!.next_cursor!])}
                  >
                    下一頁
                    <ChevronRight />
                  </button>
                </div>
              )}
            </div>
            <div className="mcDetail" ref={panel} key={draft?.kind ?? focus}>
              {error && <p role="alert">{error}</p>}
              {draft ? (
                <Editor
                  employee={props.employee}
                  draft={draft}
                  cancel={() => {
                    edit(undefined)
                    fail("")
                  }}
                  busy={busy}
                  save={write}
                />
              ) : focus ? (
                <Detail
                  {...props}
                  id={focus}
                  revision={revision}
                  open={open}
                  edit={edit}
                  busy={busy}
                  revoke={(id) => write({ source_id: id }, id)}
                />
              ) : (
                <div className="mcBlank">
                  <BookOpen />
                  <h3>{query ? "沒有符合條件的來源" : "建立第一筆知識"}</h3>
                  <p>
                    {query
                      ? "請嘗試其他詞彙或可見範圍。"
                      : "記錄已驗收的經驗，連結相關證據，供後續任務引用。"}
                  </p>
                </div>
              )}
            </div>
          </div>
          <div className="mcFoot">
            <ShieldCheck />
            記憶只供本機模擬使用，無法附加至外部模型。
          </div>
        </>
      )}
    </div>
  )
}
