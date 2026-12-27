import { useEffect, useState } from "react"
import {
  ArrowLeft,
  Database,
  FileCode2,
  Check,
  RefreshCw,
  Play,
  Square,
  Pencil,
  Trash2,
  Plus,
  ChevronRight,
  ShieldCheck,
  Download,
} from "lucide-react"
import { call, bytes, type Session } from "./client"
import "./backend.css"

type Field = {
  name: string
  kind: "text" | "boolean" | "integer" | "ref"
  required: boolean
  target?: string
}
type Model = { name: string; fields: Field[] }
type Grant = { role: string; model: string; access: "read" | "write" | "manage" }
type Schema = { models: Model[]; grants: Grant[] }
type Proposal = { schema: Schema; repairs: string[] }
type Plan = {
  schema: Schema
  previous_grants: Grant[]
  version: number
  next: number
  sql: string[]
  approval: string
  head: string
}
type Running = {
  running: true
  head: string
  session_id: string
  remaining: number
  roles: string[]
  schema: number
}
type State = { running: false } | Running
type Props = {
  project_id: string
  head: string
  exists: boolean
  dirty: boolean
  busy: boolean
  paused: boolean
  work: (fn: () => Promise<void>) => Promise<void>
  refresh: () => Promise<void>
  back: () => void
  people: Session[]
  repair: (path: string, session: string, instruction: string) => void
  edit: (path: string, initial: string) => void
}
const labels = { read: "唯讀", write: "讀寫", manage: "管理" }
const path = "backend.json"
const format = (schema: Schema) => JSON.stringify(schema, null, 2) + "\n"
function Models({ schema }: { schema: Schema }) {
  return (
    <div className="beModels">
      {schema.models.map((m) => (
        <article key={m.name}>
          <h3>
            <Database />
            {m.name}
            <small>{m.fields.length} 欄</small>
          </h3>
          {m.fields.map((f) => (
            <div key={f.name}>
              <code>
                {f.name}
                {f.required && <em> *</em>}
              </code>
              <span>{f.target ? "→ " + f.target : f.kind}</span>
            </div>
          ))}
        </article>
      ))}
    </div>
  )
}
function Grants({ grants, change }: { grants: Grant[]; change?: (grants: Grant[]) => void }) {
  return (
    <div className="beGrants">
      {grants.map((g, i) => (
        <div key={i}>
          <code>{g.role}</code>
          <span>{g.model}</span>
          {change ? (
            <select
              aria-label={g.role + " " + g.model}
              value={g.access}
              onChange={(e) =>
                change(
                  grants.map((r, j) => (i === j ? { ...g, access: e.target.value as Grant["access"] } : r)),
                )
              }
            >
              {(["read", "write", "manage"] as const).map((k) => (
                <option value={k} key={k}>
                  {labels[k]}
                </option>
              ))}
            </select>
          ) : (
            <b>{labels[g.access]}</b>
          )}
        </div>
      ))}
    </div>
  )
}
export default function Backend(props: Props) {
  const { project_id, head, exists, busy, dirty, paused, edit, work, refresh, back } = props
  const [input, describe] = useState("client name email?\nticket title client_id priority:int done:bool?")
  const [employee, assign] = useState("")
  const [task, write] = useState("")
  const member = props.people.find((s) => s.session_id === employee) ?? props.people[0]
  const local = member?.employee?.profile_id.startsWith("mock")
  const instruction = local
    ? task
    : "修改 backend.json，僅回傳完整 JSON。保留現有模型、欄位、權限。可新增選填欄位或模型。依既有格式，kind 限 text、integer、boolean、ref，ref 的 target 必須為前面的模型，grants 只接受 read、write、manage。需求：" +
      task
  const [proposal, propose] = useState<Proposal>()
  const [plan, preview] = useState<Plan>()
  const [status, set] = useState<State>()
  const [failed, fail] = useState(false)
  const app = status?.running ? status : undefined
  const locked = busy || paused || dirty || !status
  useEffect(() => {
    if (busy) return
    let active = true,
      timer: number
    async function poll() {
      try {
        const state = await call<State>("backend.status", { project_id })
        if (!active) return
        set(state)
        fail(false)
        if (state.running) timer = window.setTimeout(poll, 3000)
      } catch {
        if (active) {
          fail(true)
          set(undefined)
        }
      }
    }
    void poll()
    return () => {
      active = false
      clearTimeout(timer)
    }
  }, [busy, project_id, head])
  function review() {
    void work(async () => {
      let oid = head
      if (!exists) {
        if (!proposal) return
        oid = (
          await call<{ oid: string }>("workspace.save", {
            project_id,
            head,
            path,
            content: format(proposal.schema),
          })
        ).oid
        await refresh()
      }
      preview({ ...(await call<Plan>("backend.plan", { project_id, head: oid })), head: oid })
    })
  }
  function start() {
    if (!plan || head !== plan.head) return
    void work(async () => {
      set(await call<State>("backend.start", { project_id, head, approval: plan.approval }))
      preview(undefined)
    })
  }
  return (
    <div className="be">
      <header>
        <button onClick={back} disabled={busy}>
          <ArrowLeft />
          返回建置
        </button>
        <b>通用後端</b>
        <span className="beTag">
          <Database /> PostgreSQL
        </span>
        <span className="beSpace" />
        {app ? (
          <>
            <span className="beLive">
              執行中 · v{app.schema} · {Math.floor(app.remaining / 60)}:
              {String(app.remaining % 60).padStart(2, "0")}
            </span>
            <button
              disabled={busy}
              onClick={() =>
                void work(async () =>
                  set(await call<State>("backend.stop", { project_id, session_id: app.session_id })),
                )
              }
            >
              <Square />
              停止服務
            </button>
          </>
        ) : (
          <button
            disabled={busy || (!exists && !proposal)}
            onClick={() => edit(path, proposal ? format(proposal.schema) : "")}
          >
            <FileCode2 />
            編輯 backend.json
          </button>
        )}
      </header>
      {failed && <p role="alert">無法確認服務狀態，請重新整理。</p>}
      {app ? (
        app.head === head && !paused ? (
          <Console key={app.session_id} {...props} session={app} />
        ) : (
          <p>預覽版本已變更，請重新整理。</p>
        )
      ) : plan && head === plan.head ? (
        <div className="beGrid">
          <section>
            <small>OWNER　/　{head.slice(0, 8)}</small>
            <h2>
              遷移預覽　v{plan.version} → v{plan.next}
            </h2>
            <Models schema={plan.schema} />
            <h3>資料表變更 · {plan.sql.length}</h3>
            {plan.sql.map((sql, i) => (
              <pre key={i}>{sql}</pre>
            ))}
            {!plan.sql.length && <p>保留現有資料表，請確認角色與權限。</p>}
          </section>
          <section>
            <h3>
              <ShieldCheck />
              核對角色權限
            </h3>
            {plan.previous_grants.length > 0 && (
              <>
                <h4>目前版本</h4>
                <Grants grants={plan.previous_grants} />
                <h4>套用後</h4>
              </>
            )}
            <Grants grants={plan.schema.grants} />
            <p>唯讀可查詢，讀寫可新增與更新，管理另可刪除。未列出的組合一律拒絕。</p>
            <p>
              核准後將{plan.version === 0 ? "建立獨立資料庫並" : ""}
              以合成資料測試各表。只保留結構變更和原有資料。停止服務不會回退遷移。
            </p>
            <div className="beActions">
              <button disabled={busy} onClick={() => preview(undefined)}>
                取消預覽
              </button>
              <button className="primary" disabled={locked} onClick={start}>
                <Play />
                核准並啟動
              </button>
            </div>
          </section>
        </div>
      ) : (
        <div className="beGrid">
          <section>
            <small>BACKEND　/　{exists ? head.slice(0, 8) : "NEW PROJECT"}</small>
            <h2>{exists ? "專案資料模型" : "設計資料模型"}</h2>
            {exists ? (
              <>
                <h3>
                  <FileCode2 />
                  backend.json
                </h3>
                <p>從 Owner 版本讀取模型。可以在工作區修改欄位和角色，儲存後再比較資料庫變更。</p>
                <button className="primary" disabled={locked} onClick={review}>
                  預覽遷移
                  <ChevronRight />
                </button>
                {member && (
                  <>
                    <h3>委派模型變更</h3>
                    <select
                      aria-label="模型負責人"
                      value={member.session_id}
                      disabled={busy}
                      onChange={(e) => {
                        assign(e.target.value)
                        write("")
                      }}
                    >
                      {props.people.map((s) => (
                        <option key={s.session_id} value={s.session_id}>
                          {s.employee?.name} · {s.employee?.title}
                        </option>
                      ))}
                    </select>
                    <textarea
                      aria-label="模型變更需求"
                      value={task}
                      disabled={busy}
                      onChange={(e) => write(e.target.value)}
                      rows={3}
                      placeholder={
                        local ? "Mock 模擬替換，請貼上完整 backend.json" : "例如，讓工單可填寫預估時數"
                      }
                    />
                    <p>
                      {local
                        ? "Mock 會原樣回傳你的 JSON。"
                        : "將預覽整份 backend.json、修改需求及預估費用。核准後才會呼叫模型。"}
                      整合後仍需另行核准遷移。
                    </p>
                    <button
                      disabled={locked || !task.trim() || bytes(instruction) > 4096}
                      onClick={() => props.repair(path, member.session_id, instruction)}
                    >
                      預覽派送
                    </button>
                  </>
                )}
              </>
            ) : (
              <>
                <p>每行一張表，先寫表名再列出欄位。以 ? 標記選填，結尾為 _id 的欄位會連到前面同名的表。</p>
                <textarea
                  aria-label="模型草稿"
                  rows={5}
                  disabled={busy}
                  value={input}
                  onChange={(e) => {
                    describe(e.target.value)
                    propose(undefined)
                  }}
                />
                <p>支援 text、integer、boolean。用 client_id 或 company:@client 指定關聯。欄位預設為文字。</p>
                <button
                  className="primary"
                  disabled={locked || !input.trim()}
                  onClick={() =>
                    void work(async () =>
                      propose(await call<Proposal>("backend.design", { project_id, input })),
                    )
                  }
                >
                  產生模型
                  <ChevronRight />
                </button>
              </>
            )}
            {dirty ? <p role="alert">請先儲存 backend.json 草稿。</p> : paused ? <p>公司已暫停。</p> : null}
          </section>
          <section>
            {proposal && !exists ? (
              <>
                <Models schema={proposal.schema} />
                {proposal.repairs.length > 0 && (
                  <p>
                    已修正型別並重新驗證
                    <br />
                    {proposal.repairs.join("　")}
                  </p>
                )}
                <h3>角色權限</h3>
                <Grants
                  grants={proposal.schema.grants}
                  change={(grants) => propose({ ...proposal, schema: { ...proposal.schema, grants } })}
                />
                <button disabled={locked} className="primary" onClick={review}>
                  儲存並預覽遷移
                  <ChevronRight />
                </button>
              </>
            ) : (
              <>
                <h3>
                  <ShieldCheck />
                  版本與資料保護
                </h3>
                <p>
                  每個專案使用專屬資料庫。允許新增表和選填欄位，禁止刪表、刪欄與改型。預覽不會修改資料庫。
                </p>
                <p>
                  可由工作區指派員工修改 backend.json。核准後用不同角色試用 React
                  表單，資料會保留，請只使用合成資料。
                </p>
              </>
            )}
          </section>
        </div>
      )}
      <footer>本機試用 · 每次最多 10 分鐘 · 更動 Owner 版本會停止服務</footer>
    </div>
  )
}
type Row = { id: number; revision: number } & Record<string, string | boolean | number | null>
type Connection = { role: string; token: string; schema: Schema }
type View = { model: Model; rows: Row[]; refs: Record<string, Row[]> }
function download(schema: Schema) {
  const lines = schema.models.map((m) => {
    const fields = m.fields.map(
      (f) =>
        "  " +
        f.name +
        ": " +
        (f.kind === "text" ? "string" : f.kind === "boolean" ? "boolean" : "number") +
        (f.required ? "" : " | null") +
        (f.target ? " // → " + f.target : ""),
    )
    return (
      "export interface Row_" +
      m.name +
      " {\n  readonly id: number\n  readonly revision: number\n" +
      fields.join("\n") +
      "\n}"
    )
  })
  lines.push(
    "export interface Models {\n" +
      schema.models.map((m) => "  " + m.name + ": Row_" + m.name).join("\n") +
      "\n}",
  )
  const url = URL.createObjectURL(new Blob([lines.join("\n\n") + "\n"], { type: "text/plain" }))
  const a = document.createElement("a")
  a.href = url
  a.download = "models.ts"
  a.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 60000)
}
function Console({ session, project_id, busy, work }: Props & { session: Running }) {
  const [user, connect] = useState<Connection>()
  const [view, display] = useState<View>()
  const [draft, change] = useState<Row>()
  const [removing, confirm] = useState<number>()
  const [message, notify] = useState("")
  const scope = { project_id, session_id: session.session_id }
  const request = <T,>(token: string, path: string, body?: object) =>
    call<T>("backend.call", { ...scope, token, path, ...(body ? { body } : {}) })
  async function load(connection: Connection, model: Model) {
    const list = async (name: string) => (await request<{ rows: Row[] }>(connection.token, name)).rows
    const rows = await list(model.name)
    const refs: Record<string, Row[]> = {}
    for (const f of model.fields) if (f.target && !refs[f.target]) refs[f.target] = await list(f.target)
    display({ model, rows, refs })
    connect(connection)
    change(undefined)
    confirm(undefined)
    notify("")
  }
  function login(role: string) {
    void work(async () => {
      connect(undefined)
      display(undefined)
      change(undefined)
      confirm(undefined)
      notify("")
      const { token } = await call<{ token: string }>("backend.token", { ...scope, role })
      const schema = await request<Schema>(token, "schema")
      await load({ role, token, schema }, schema.models[0])
    })
  }
  const access = user?.schema.grants.find((g) => g.model === view?.model.name)?.access
  const model = view?.model
  function submit() {
    if (!draft || !model || !user) return
    void work(async () => {
      const body: Record<string, unknown> = {}
      for (const f of model.fields) {
        const v = draft[f.name]
        body[f.name] =
          v == null || v === ""
            ? null
            : f.kind === "text"
              ? v
              : f.kind === "boolean"
                ? String(v) === "true"
                : Number(v)
      }
      if (draft.id) body.revision = draft.revision
      const row = await request<Row>(user.token, model.name + (draft.id ? "/" + draft.id : ""), body)
      change(undefined)
      await load(user, model)
      notify((draft.id ? "已更新" : "已新增") + " #" + row.id)
    })
  }
  function remove(r: Row) {
    if (!model || !user) return
    void work(async () => {
      await request(user.token, model.name + "/" + r.id + "/delete", { revision: r.revision })
      await load(user, model)
      notify("已刪除 #" + r.id)
    })
  }
  return (
    <div className="beConsole">
      <aside>
        <small>試用角色</small>
        {session.roles.map((role) => (
          <button key={role} disabled={busy} aria-pressed={role === user?.role} onClick={() => login(role)}>
            <ShieldCheck />
            {role}
          </button>
        ))}
        {user && (
          <>
            <small>資料表</small>
            {user.schema.models.map((m) => (
              <button
                key={m.name}
                disabled={busy}
                aria-pressed={m.name === model?.name}
                onClick={() => void work(() => load(user, m))}
              >
                <Database />
                {m.name}
              </button>
            ))}
            <button onClick={() => download(user.schema)}>
              <Download />
              匯出型別
            </button>
          </>
        )}
      </aside>
      <section>
        {user && model && view && access ? (
          <>
            <div className="beActions">
              <h2>{model.name}</h2>
              <span className="beTag">{labels[access]}</span>
              <span className="beSpace" />
              <button onClick={() => void work(() => load(user, model))} disabled={busy}>
                <RefreshCw />
                重新整理
              </button>
              {access !== "read" && (
                <button
                  className="primary"
                  disabled={busy}
                  onClick={() => {
                    confirm(undefined)
                    change({ id: 0, revision: 0 })
                    notify("")
                  }}
                >
                  <Plus />
                  新增資料
                </button>
              )}
            </div>
            <p>
              <code>GET　/api/{model.name}</code>　·　最近 50 筆　
              <span className="beLive" role="status">
                {message}
              </span>
            </p>
            {draft && (
              <form
                onSubmit={(e) => {
                  e.preventDefault()
                  submit()
                }}
              >
                <h3>{draft.id ? "編輯 #" + draft.id : "新增 " + model.name}</h3>
                <div className="beInputs">
                  {model.fields.map((f) => {
                    const set = (value: string) => change({ ...draft, [f.name]: value })
                    const value = String(draft[f.name] ?? "")
                    return (
                      <label key={f.name}>
                        <span>
                          {f.name}
                          {f.required && <em> *</em>}
                        </span>
                        {f.kind === "boolean" ? (
                          <select
                            required={f.required}
                            aria-label={f.name}
                            value={value}
                            onChange={(e) => set(e.target.value)}
                          >
                            <option value="">請選擇</option>
                            <option value="true">是</option>
                            <option value="false">否</option>
                          </select>
                        ) : (
                          <input
                            aria-label={f.name}
                            required={f.required}
                            type={f.kind === "text" ? "text" : "number"}
                            min={f.kind === "ref" ? 1 : undefined}
                            list={f.target ? "ref-" + f.name : undefined}
                            placeholder={f.target ? "→ " + f.target + " 編號" : f.kind}
                            value={value}
                            onChange={(e) => set(e.target.value)}
                          />
                        )}
                        {f.target && (
                          <datalist id={"ref-" + f.name}>
                            {view.refs[f.target].map((row) => (
                              <option key={row.id} value={row.id}>
                                {String(row.name ?? row.title ?? row.id)}
                              </option>
                            ))}
                          </datalist>
                        )}
                      </label>
                    )
                  })}
                </div>
                <div className="beActions">
                  <button type="button" disabled={busy} onClick={() => change(undefined)}>
                    取消
                  </button>
                  <button className="primary" disabled={busy} type="submit">
                    <Check />
                    儲存資料
                  </button>
                </div>
              </form>
            )}
            <div className="beTable">
              <table>
                <thead>
                  <tr>
                    <th>ID</th>
                    {model.fields.map((f) => (
                      <th key={f.name}>
                        {f.name}
                        <small>{f.target ? "→ " + f.target : f.kind}</small>
                      </th>
                    ))}
                    <th>版本</th>
                    {access !== "read" && <th>操作</th>}
                  </tr>
                </thead>
                <tbody>
                  {view.rows.map((row) => (
                    <tr key={row.id}>
                      <td>#{row.id}</td>
                      {model.fields.map((f) => (
                        <td key={f.name}>
                          {row[f.name] == null
                            ? "—"
                            : f.kind === "boolean"
                              ? row[f.name]
                                ? "是"
                                : "否"
                              : (f.target ? "#" : "") + String(row[f.name])}
                        </td>
                      ))}
                      <td>v{row.revision}</td>
                      {access !== "read" && (
                        <td>
                          <div className="beActions">
                            {removing === row.id ? (
                              <>
                                <button disabled={busy} onClick={() => confirm(undefined)}>
                                  保留
                                </button>
                                <button disabled={busy} onClick={() => remove(row)}>
                                  確認刪除
                                </button>
                              </>
                            ) : (
                              <>
                                <button
                                  disabled={busy}
                                  aria-label={"編輯 #" + row.id}
                                  onClick={() => {
                                    change(row)
                                    confirm(undefined)
                                    notify("")
                                  }}
                                >
                                  <Pencil />
                                </button>
                                {access === "manage" && (
                                  <button
                                    disabled={busy}
                                    aria-label={"刪除 #" + row.id}
                                    onClick={() => {
                                      confirm(row.id)
                                      change(undefined)
                                    }}
                                  >
                                    <Trash2 />
                                  </button>
                                )}
                              </>
                            )}
                          </div>
                        </td>
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            {!view.rows.length && <p>目前沒有資料。</p>}
          </>
        ) : (
          <>
            <h2>選擇試用角色</h2>
            <p>
              資料表已通過新增、讀取、更新與刪除測試。請從左側選擇角色，試用可存取的表單。切換會清除未送出的輸入。
            </p>
          </>
        )}
      </section>
    </div>
  )
}
