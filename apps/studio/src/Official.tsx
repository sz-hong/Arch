import { useEffect, useState } from "react"
import {
  BookOpen,
  Blocks,
  CheckCircle2,
  Copy,
  FileText,
  GitBranch,
  RefreshCw,
  ShieldCheck,
} from "lucide-react"
import { call } from "./client"
import "./official.css"

type Person = {
  session_id: string
  department_id: string
  department: string
  name: string
  template: string
}
type Kind = "skill" | "mcp" | "api" | "index"
type Candidate = { name: string; type: string; digest: string }
type Proof = {
  target: Person
  author: Person
  qa: Person
  text: string
  evidence: string
  markdown?: string
  approval: string
}
type Entry = {
  key: string
  title: string
  guide: string
  url: string
  sha256: string
  provider: string
  kind: Kind
  marker: string
  skills?: Candidate[]
  version: string
}
type Snapshot = {
  skills: Candidate[]
  digest: string
  origin: string
  version: string
  compatible: boolean
  deprecated: boolean
}
type Item = {
  entry: Entry
  matched: boolean
  state: { snapshot: Snapshot; review?: Proof; pending?: boolean; revision: number; error?: string }
}
type Grant = {
  key: string
  name: string
  department: string
  department_id: string
  session_id: string
  digest: string
  binding_id?: string
  expires_at?: string
  visible: boolean
  bound: boolean
}
type Data = {
  team: Person[]
  items: Item[]
  grants: Grant[]
  archived: boolean
  history: {
    key: string
    action: string
    at: string
    revision: number
    digest: string
    version: string
    error?: string
    alert?: boolean
  }[]
}
type Props = { pid: string; paused: boolean }
const kinds = { skill: "Skill", mcp: "MCP", api: "技術文件", index: "技能索引" }
const icons = { skill: BookOpen, mcp: Blocks, api: FileText, index: Blocks }
const titles: Record<string, string> = {
  review: "研發與 QA 檢查",
  publish: "核准派發",
  withdraw: "撤回",
  sync: "要求更新",
  checked: "完成比對",
}
const errors: Record<string, string> = {
  official_denied: "請檢查專案狀態與收件人的派任。",
  official_staff: "需要本案有效的技術研發部與 QA 派任。",
  official_stale: "來源或派任已更新，請重新整理並再次審查。",
  official_blocked: "來源不相容或有棄用訊號，已停止新派發。",
  official_exists: "此部門已有指引，請先撤回舊版。",
  paused: "公司已暫停。",
}
export default function Official({ pid, paused }: Props) {
  const [data, set] = useState<Data>()
  const [selected, pick] = useState("")
  const [query, search] = useState("")
  const [kind, filter] = useState("")
  const [busy, lock] = useState(false)
  const [error, warn] = useState("")
  const pending = data?.items.some((i) => i.state.pending)
  async function load() {
    set(await call<Data>("official.list", { project_id: pid }))
  }
  async function run(fn?: () => Promise<unknown>) {
    if (busy) return
    lock(true)
    warn("")
    try {
      await fn?.()
      await load()
    } catch (e) {
      warn(errors[e instanceof Error ? e.message : ""] ?? "目前無法取得結果，請重新整理。")
    } finally {
      lock(false)
    }
  }
  useEffect(() => {
    void run()
  }, [])
  useEffect(() => {
    if (!pending || busy || error) return
    const timer = setTimeout(() => void run(), 1300)
    return () => clearTimeout(timer)
  }, [data, busy, error])
  const indices = data?.items.filter((i) => i.entry.kind === "index") ?? []
  const total = indices.reduce((n, i) => n + i.state.snapshot.skills.length, 0)
  const term = query.trim().toLowerCase()
  const rows =
    data?.items.filter(
      ({ entry: e, state }) =>
        (kind ? e.kind === kind : e.kind !== "index") &&
        [
          e.title,
          e.provider,
          e.guide,
          kinds[e.kind],
          e.url,
          ...(state.snapshot.skills ?? []).map((c) => c.name),
        ]
          .join(" ")
          .toLowerCase()
          .includes(term),
    ) ?? []
  const item = rows.find((i) => i.entry.key === selected) ?? rows[0]
  return (
    <div className="rdGrid official">
      <fieldset className="rdRail" disabled={busy}>
        <div className="offFilters">
          <div className="rdLine offSwitch">
            <button aria-pressed={kind !== "index"} onClick={() => filter("")}>
              工作指引
            </button>
            <button aria-pressed={kind === "index"} onClick={() => filter("index")}>
              技能索引 · {total}
            </button>
          </div>
          <input
            aria-label="搜尋官方來源"
            value={query}
            onChange={(e) => search(e.target.value)}
            placeholder="搜尋平台、服務或關鍵字"
          />
          {kind !== "index" && (
            <div className="rdLine">
              {["", "skill", "mcp", "api"].map((k) => (
                <button key={k} aria-pressed={kind === k} onClick={() => filter(k)}>
                  {k ? kinds[k as Kind] : "全部"}
                </button>
              ))}
            </div>
          )}
        </div>
        <div className="rdRows">
          {rows.map((i) => {
            const e = i.entry
            const Icon = icons[e.kind]
            const g = data?.grants.some((x) => x.key === e.key)
            return (
              <button
                key={e.key}
                aria-pressed={item === i}
                onClick={() => {
                  pick(e.key)
                  warn("")
                }}
              >
                <span>
                  <Icon />
                  {kinds[e.kind]}
                  <em>
                    {i.state.pending
                      ? "比對中"
                      : i.state.error
                        ? "更新失敗"
                        : i.state.snapshot.deprecated || !i.state.snapshot.compatible
                          ? "暫停派發"
                          : i.state.snapshot.digest !== e.sha256
                            ? "版本異動"
                            : g
                              ? "已派發"
                              : i.matched
                                ? "符合部署"
                                : ""}
                  </em>
                </span>
                <b>
                  {e.title}
                  {e.kind === "index" && " · " + i.state.snapshot.skills.length}
                </b>
              </button>
            )
          })}
          {data && !rows.length && <p>找不到符合條件的來源。</p>}
        </div>
        <div className="rdLine">
          <small>{rows.length} 個來源 · 本機搜尋</small>
          <button title="重新整理官方目錄" onClick={() => void run()}>
            <RefreshCw />
          </button>
        </div>
      </fieldset>
      <div className="rdBody">
        {error && (
          <p role="alert" className="rdError">
            {error}
          </p>
        )}
        {data && item ? (
          <Detail
            key={item.entry.key + item.state.revision}
            {...{ data, item, paused, pid, busy, run, term }}
          />
        ) : (
          <p>{data ? "調整搜尋條件以查看來源。" : "讀取官方目錄…"}</p>
        )}
      </div>
    </div>
  )
}

function Detail({
  data,
  item,
  paused,
  pid,
  busy,
  run,
  term,
}: Props & {
  term: string
  data: Data
  item: Item
  busy: boolean
  run: (fn: () => Promise<unknown>) => Promise<void>
}) {
  const { entry: e, state: s } = item
  const snap = s.snapshot
  const grants = data.grants.filter((g) => g.key === e.key)
  const recipients = data.team.filter(
    (t) =>
      ["engineering", "devops"].includes(t.template) &&
      !grants.some((g) => g.department_id === t.department_id),
  )
  const [session, choose] = useState(s.review?.target.session_id ?? recipients[0]?.session_id ?? "")
  const [confirm, ask] = useState("")
  const [copied, copy] = useState(false)
  const proof = s.review?.target.session_id === session ? s.review : undefined
  const staff = ["research", "qa"].every((role) => data.team.some((p) => p.template === role))
  const blocked = !snap.compatible || snap.deprecated
  const disabled = paused || data.archived
  function change(action: string, session_id = "", approval = "") {
    void run(() =>
      call("official.change", {
        project_id: pid,
        key: e.key,
        revision: s.revision,
        action,
        session_id,
        approval,
      }),
    )
  }
  return (
    <fieldset disabled={busy || s.pending}>
      <div className="rdLine rdTitle">
        <span>{kinds[e.kind]}</span>
        <small>
          {e.provider} · {item.matched ? "符合本案部署" : "官方目錄"}
        </small>
        <em>
          {snap.origin === "builtin" ? "內建基準" : "已讀取官方來源"} ·{" "}
          {snap.version || snap.digest.slice(0, 10)}
        </em>
      </div>
      <h2>{e.title}</h2>
      <div className="offSource">
        <code>{e.url}</code>
        <button
          title="複製官方網址"
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(e.url)
              copy(true)
            } catch {
              copy(false)
            }
          }}
        >
          {copied ? <CheckCircle2 /> : <Copy />}
        </button>
      </div>
      {e.kind !== "index" && (
        <div className="rdCard">
          <h3>Arch 工作指引</h3>
          <p>{e.guide}</p>
          <div className="rdLine offStatus">
            <ShieldCheck />
            {e.kind === "skill"
              ? "純文字 Skill · 不附工具權限"
              : e.kind === "mcp"
                ? "僅提供使用說明 · 不註冊遠端 MCP"
                : "僅提供參考資料 · 不呼叫平台 API"}
          </div>
        </div>
      )}
      {s.pending && <p>正在比對公開來源…</p>}
      {s.error && <p className="rdError">更新失敗 · {s.error}，保留上次資料。</p>}
      {blocked ? (
        <p className="rdError">{errors.official_blocked}</p>
      ) : (
        snap.digest !== e.sha256 && (
          <p className="rd-verified">來源與內建版本不同。請先比對官方文件，內建指引未自動更新。</p>
        )
      )}
      <details>
        <summary>版本比對與公開讀取</summary>
        <p>
          格式標記　<code>{e.marker}</code>
          <br />
          內建 SHA-256　<code>{e.sha256}</code>
          <br />
          目前 SHA-256　<code>{snap.digest}</code>
        </p>
        <p>僅向上方固定網址讀取一次公開資料。保留版本、摘要與棄用訊號，更新後需重新審查。</p>
        <button disabled={disabled} onClick={() => change("sync")}>
          <RefreshCw />
          比對官方版本
        </button>
      </details>
      {e.kind === "index" && <Discovery entry={e} snap={snap} term={term} />}
      {grants.map((g) => (
        <div key={g.session_id} className="rdCard">
          <div className="rdLine">
            <CheckCircle2 />
            <b>已派發至{g.department}</b>
            <em>{g.name}</em>
          </div>
          <p>
            部門記憶 · {g.visible && !data.archived ? "已發布" : "非現行"} · {g.digest.slice(0, 12)}{" "}
            {g.digest !== snap.digest && "（有新版）"}
            {g.binding_id && (
              <>
                <br />
                Skill ·{" "}
                {g.bound && g.expires_at ? "有效至 " + new Date(g.expires_at).toLocaleString() : "已失效"}
              </>
            )}
          </p>
          {confirm === g.session_id ? (
            <div className="rdLine">
              <button onClick={() => change("withdraw", g.session_id)}>確認撤回指引與來源</button>
              <button onClick={() => ask("")}>取消</button>
            </div>
          ) : (
            <button onClick={() => ask(g.session_id)}>撤回派發</button>
          )}
        </div>
      ))}
      {e.kind !== "index" && !!recipients.length && (
        <div className="rdCard offReview">
          <h3>審查與派發</h3>
          <p>
            核准後，指引與來源會連結到本案的部門記憶。
            {e.kind === "skill" && "指定員工另取得 24 小時文字 Skill。"}
          </p>
          <div className="rdLine">
            <select aria-label="指引收件人" value={session} onChange={(ev) => choose(ev.target.value)}>
              {recipients.map((t) => (
                <option key={t.session_id} value={t.session_id}>
                  {t.department} · {t.name}
                </option>
              ))}
            </select>
            <button
              disabled={disabled || !staff || blocked || !session}
              onClick={() => change("review", session)}
            >
              執行研發檢查
            </button>
          </div>
          {!staff && <p className="rd-verified">{errors.official_staff}</p>}
          {proof && (
            <div className="offProof">
              <div className="rdTests">
                <span className="rdLine">
                  <CheckCircle2 />
                  {proof.author.name} · 格式與來源
                </span>
                <span className="rdLine">
                  <CheckCircle2 />
                  {proof.qa.name} · 權限與內容
                </span>
              </div>
              <p>本機規則通過 · 無模型呼叫 · 核准摘要 {proof.approval.slice(0, 12)}</p>
              <details>
                <summary>檢視寫入內容</summary>
                <pre>
                  {proof.markdown || proof.text}
                  {"\n\n"}
                  {proof.evidence}
                </pre>
              </details>
              <button
                className="primary"
                disabled={disabled || !staff || blocked}
                onClick={() => change("publish", session, proof.approval)}
              >
                <GitBranch />
                核准並派發
              </button>
            </div>
          )}
        </div>
      )}
      {e.kind !== "index" && !recipients.length && !grants.length && (
        <p>請先在本專案派任工程或 DevOps 員工。</p>
      )}
      <details>
        <summary>本來源最近紀錄</summary>
        {data.history
          .filter((h) => h.key === e.key)
          .map((h) => (
            <p key={h.revision}>
              {new Date(h.at).toLocaleString()} · {titles[h.action]} · {h.digest.slice(0, 12)}{" "}
              {h.error || (h.alert ? "版本告警" : "")}
            </p>
          ))}
      </details>
    </fieldset>
  )
}

function Discovery({ entry, snap, term }: { entry: Entry; snap: Snapshot; term: string }) {
  const original = new Map(entry.skills?.map((c) => [c.name, c]))
  const matches = snap.skills.filter((c) => c.name.includes(term))
  const removed = entry.skills?.filter((c) => !snap.skills.some((next) => next.name === c.name)) ?? []
  return (
    <div className="offCandidates">
      <div className="rdCard">
        <h3>待審查候選 · {snap.skills.length}</h3>
        <p>{entry.guide}</p>
        {removed.length > 0 && (
          <p className="rd-verified">目前索引未列出　{removed.map((c) => c.name).join("、")}</p>
        )}
      </div>
      {(matches.length ? matches : snap.skills).map((c) => {
        const prior = original.get(c.name)
        const status = !prior ? "新增" : prior.digest !== c.digest || prior.type !== c.type ? "異動" : ""
        return (
          <details key={c.name}>
            <summary>
              <b>{c.name}</b>
              <span>
                {status}　{c.type === "archive" ? "封裝檔" : "SKILL.md"}
              </span>
            </summary>
            <code>{c.digest}</code>
          </details>
        )
      })}
    </div>
  )
}
