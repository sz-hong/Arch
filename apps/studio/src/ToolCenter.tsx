import { useState } from "react"
import {
  Boxes,
  Calculator,
  FileText,
  History,
  Network,
  RefreshCw,
  Route,
  ShieldCheck,
  Wrench,
} from "lucide-react"
import type { Scope } from "@arch/protocol"
import { bytes, call, demo, money, type AgentPlan, type Profile } from "./client"
import { useResume } from "./pages"
import { Skills, type Skill } from "./Skills"
import {
  date,
  short,
  quote,
  kinds,
  message,
  useListing,
  Confirm,
  Duration,
  Empty,
  Expiry,
  PickGrant,
  type Grant,
  type Actions,
} from "./ToolControls"
import "./toolCenter.css"

const sections = [
  ["工具授權", Wrench],
  ["Skill", Boxes],
  ["MCP", Network],
  ["多步執行", Route],
  ["使用紀錄", History],
] as const

interface Connection extends Grant {
  mcp_id: string
  channel: { transport: string; port?: number }
}
interface Entry {
  seq: number
  at: string
  event: string
  actor: string
  data: { capability?: string; error?: string; quoted_usd_micro?: number; grant_id?: string }
}
interface Props {
  speaker: string
  scope: Scope
  project: string
  session: string
  paused: boolean
  archived: boolean
  profile?: Profile
  limit: number
  agent?: AgentPlan
  apply: (plan?: AgentPlan) => void
  startAgent: boolean
}
const probe = {
  input_tokens: 80,
  output_tokens: 50,
  input_micro_per_million: 250000,
  output_micro_per_million: 1000000,
}

function Probe({ item, actions }: { item: Grant | Connection; actions: Actions }) {
  const mcp = "mcp_id" in item ? item.mcp_id : undefined
  return (
    <button
      type="button"
      disabled={actions.paused}
      onClick={() =>
        actions.run(
          async () => {
            const result = await call<{ quoted_usd_micro: number }>("tool.invoke", {
              ...actions.scope,
              capability: quote,
              version: "1.0.0",
              grant_id: item.grant_id,
              ...(mcp ? { mcp_client_id: mcp } : {}),
              args: probe,
            })
            return `試算結果 ${money(result.quoted_usd_micro)} · 未呼叫模型`
          },
          { refresh: false },
        )
      }
    >
      測試試算
    </button>
  )
}

function Tools({ actions, archived, speaker }: { actions: Actions; archived: boolean; speaker: string }) {
  const { scope, run, grants } = actions
  const [kind, choose] = useState(quote)
  const [text, edit] = useState("")
  return (
    <>
      <h3>
        內建工具 <small>1.0.0</small>
      </h3>
      <div className="tcGrid">
        {[
          [quote, "本機計算 · 可供多步任務使用"],
          ["workspace.read", "固定文字 · 僅供本機使用"],
        ].map(([key, detail]) => (
          <button
            key={key}
            type="button"
            className="tcChoice"
            aria-pressed={kind === key}
            onClick={() => choose(key)}
          >
            {key === quote ? <Calculator /> : <FileText />}
            <span>
              <b>{kinds[key]}</b>
              <code>{key}</code>
              <small>{detail}</small>
            </span>
          </button>
        ))}
      </div>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          const ttl = Number(new FormData(e.currentTarget).get("ttl_seconds"))
          run(async () => {
            const g = await call<Grant>("tool.grant", {
              ...scope,
              capability: kind,
              version: "1.0.0",
              ttl_seconds: ttl,
              ...(kind === quote ? {} : { snapshot: text }),
            })
            edit("")
            return `已授權「${kinds[kind]}」· ${short(g.grant_id)}`
          })
        }}
      >
        {kind !== quote && (
          <>
            <label>
              快照文字 · {bytes(text)} / 32768 bytes
              <textarea
                rows={3}
                required
                value={text}
                onChange={(e) => edit(e.target.value)}
                placeholder="只貼上可保存在本機的文字，請勿輸入憑證。"
              />
            </label>
            <p>
              {demo
                ? "示範版只保留授權資訊，不保存快照文字。"
                : "快照會存入資料庫和備份。撤權後仍保留原文。讀取快照與授權單檔需使用 CLI。"}
            </p>
          </>
        )}
        <div className="tcForm">
          <Duration />
          <button
            className="primary"
            disabled={archived || (kind !== quote && (!text.trim() || bytes(text) > 32768))}
          >
            <ShieldCheck />
            授權給{speaker}
          </button>
        </div>
      </form>
      <h3>
        此對話的授權 <small>{grants.length}</small>
      </h3>
      {!grants.length && <Empty>尚無有效授權。授權只適用於上方對話。</Empty>}
      {grants.map((g) => (
        <div className="tcRow" key={g.grant_id}>
          <div>
            <b>{kinds[g.capability]}</b> <code title={g.grant_id}>{short(g.grant_id)}</code>
            <Expiry at={g.expires_at} />
            {(g.snapshot_hash || g.file_sha256) && (
              <small>SHA-256 · {g.snapshot_hash || g.file_sha256}</small>
            )}
          </div>
          {g.capability === quote && <Probe item={g} actions={actions} />}
          <Confirm
            label="撤權"
            reason="依賴此授權的 Skill、MCP 與多步執行將無法再使用它。"
            act={() =>
              run(async () => {
                await call("tool.revoke", { ...scope, grant_id: g.grant_id })
                return "已撤銷工具授權"
              })
            }
          />
        </div>
      ))}
      <p>測試試算使用固定範例，輸入 80、輸出 50 tokens，每百萬單價分別為 0.25 和 1 美元。</p>
    </>
  )
}

const transports: Record<string, string> = {
  client_stdio: "Client · 內建 stdio",
  client_http: "Client · 本機 HTTP",
  server_stdio: "Server · stdio",
}
function Mcp({ actions, archived }: { actions: Actions; archived: boolean }) {
  const { run, scope, grants, revision, paused } = actions
  const list = useListing<Connection>("mcp.list", scope, revision + ":" + paused)
  const [transport, choose] = useState("client_stdio")
  const [port, change] = useState("8080")
  return (
    <>
      <h3>新增本機連線</h3>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          const data = new FormData(e.currentTarget)
          run(async () => {
            await call("mcp.register", {
              ...scope,
              grant_id: data.get(quote),
              channel: { transport, ...(transport === "client_http" ? { port: Number(port) } : {}) },
            })
            return "已登記連線。尚未呼叫服務。"
          })
        }}
      >
        <div className="tcGrid">
          <label>
            連線類型
            <select value={transport} onChange={(e) => choose(e.target.value)}>
              {Object.entries(transports).map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
          </label>
          <PickGrant grants={grants} />
        </div>
        {transport === "client_http" && (
          <label>
            本機連接埠
            <input
              type="number"
              required
              min="1024"
              max="65535"
              value={port}
              onChange={(e) => change(e.target.value)}
            />
          </label>
        )}
        <p>
          {transport === "client_http"
            ? `僅連至 http://127.0.0.1:${port}/mcp，請確認本機服務可信。`
            : transport === "client_stdio"
              ? "僅啟動 Arch 內建的隔離試算程序。"
              : "登記後需從本機終端啟動 stdio Server，不開啟網路監聽。"}{" "}
          連線沿用試算授權的期限。
        </p>
        <button className="primary" disabled={paused || archived}>
          登記連線
        </button>
      </form>
      <h3>可用連線</h3>
      {list.empty && <Empty>尚無可用的 MCP 連線。</Empty>}
      {list.items.map((m) => (
        <div className="tcRow" key={m.mcp_id}>
          <div>
            <b>{transports[m.channel.transport]}</b> <code>{short(m.mcp_id)}</code>
            <small>授權 {short(m.grant_id)} · cost.quote</small>
            <Expiry at={m.expires_at} />
            {m.channel.port && <code>http://127.0.0.1:{m.channel.port}/mcp</code>}
            {m.channel.transport === "server_stdio" && <code>arch-core --mcp-serve {m.mcp_id}</code>}
          </div>
          {m.channel.transport !== "server_stdio" && <Probe item={m} actions={actions} />}
          <Confirm
            label="停用連線"
            reason="永久停用此連線，保留原工具授權。"
            act={() =>
              run(async () => {
                await call("mcp.disable", { ...scope, mcp_id: m.mcp_id })
                return "已停用 MCP 連線"
              })
            }
          />
        </div>
      ))}
      {list.footer}
      <p>
        這份清單不代表對端在線。按「測試試算」才會向該 Client 的服務傳送四個固定範例數字。Client 需要 Linux
        x86_64。
      </p>
    </>
  )
}

function Agent({ props, grants }: { props: Props; grants: Grant[] }) {
  const { profile, limit, agent, apply } = props
  const [steps, setSteps] = useState(agent?.max_steps ?? 3)
  if (!profile) return <Empty>請先回到對話，在輸入框下方選取已設定的外部模型。</Empty>
  const l = profile.limits
  const per =
    (BigInt(l.context_tokens) * BigInt(l.input_micro_per_million) +
      BigInt(limit) * BigInt(l.output_micro_per_million) +
      999999n) /
    1000000n
  const cost = Number(per * BigInt(steps))
  const tokens = l.context_tokens + limit
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        const data = new FormData(e.currentTarget)
        apply({
          grant_id: String(data.get(quote)),
          max_steps: steps,
          max_total_tokens: Number(data.get("tokens")),
          max_cost_usd_micro: Number(data.get("cost")),
          timeout_seconds: Number(data.get("seconds")),
          allow_quote_result: true,
        })
      }}
    >
      <h3>
        下一次任務{" "}
        <small>
          {profile.model} · {profile.origin}
        </small>
      </h3>
      <p>
        此對話的 Agent
        可以呼叫本機費用試算，將結果交回同一模型繼續作答。只套用一次，切換模型、對話或輸出上限即重設。
      </p>
      <PickGrant grants={grants} id={agent?.grant_id} />
      <div className="tcGrid">
        <label>
          模型呼叫上限
          <select value={steps} onChange={(e) => setSteps(Number(e.target.value))}>
            {[2, 3, 4, 5, 6].map((n) => (
              <option value={n} key={n}>
                {n} 步
              </option>
            ))}
          </select>
        </label>
        <label>
          執行期限（秒）
          <input
            type="number"
            required
            min="1"
            max="300"
            name="seconds"
            defaultValue={agent?.timeout_seconds ?? 60}
          />
        </label>
        <label>
          總 Token 上限
          <input
            type="number"
            required
            min={tokens}
            max="1000000000"
            name="tokens"
            key={steps}
            defaultValue={agent?.max_total_tokens ?? tokens * steps}
          />
        </label>
        <label>
          費用上限（微美元）
          <input
            key={steps}
            type="number"
            required
            min={cost}
            max={Number.MAX_SAFE_INTEGER}
            name="cost"
            defaultValue={Math.max(cost, agent?.max_cost_usd_micro ?? 0)}
          />
        </label>
      </div>
      <p>
        每步最多輸出 {limit} tokens，下一步至少需剩餘 {tokens.toLocaleString()} tokens。按完整視窗估算，總預留{" "}
        {Number.isSafeInteger(cost) ? money(cost) : "已超出可計費範圍，請減少步數或調整模型設定"}。送出前由
        Core 重新核對。
      </p>
      <label className="tcConsent">
        <input type="checkbox" required />
        允許將試算參數及數字結果送回此端點
      </label>
      <button className="primary" disabled={props.archived || !Number.isSafeInteger(cost)}>
        套用至下一次任務
      </button>
      {agent && (
        <button type="button" onClick={() => apply()}>
          恢復單輪
        </button>
      )}
    </form>
  )
}

const events: Record<string, string> = {
  "tool.granted": "工具授權",
  "tool.revoked": "撤銷授權",
  "tool.completed": "工具完成",
  "tool.denied": "拒絕工具操作",
  "run.tool_completed": "模型工具完成",
  "run.tool_denied": "拒絕模型工具要求",
  "tool.mcp.registered": "登記 MCP",
  "tool.mcp.disabled": "停用 MCP",
  "skill.installed": "安裝版本",
  "skill.disabled": "停用版本",
  "skill.bound": "綁定版本",
  "skill.unbound": "解除綁定",
  "skill.loaded": "讀取正文",
  "skill.denied": "拒絕操作",
}
function Audit({ actions, skill, reset }: { actions: Actions; skill?: Skill; reset: () => void }) {
  const list = useListing<Entry>(
    skill ? "skill.history" : "tool.history",
    skill ? { skill_id: skill.skill_id } : actions.scope,
    actions.revision,
    true,
  )
  return (
    <>
      <h3>
        {skill ? `公司版本 · ${skill.name} v${skill.version}` : "此對話的工具與 MCP 紀錄"}
        {skill && <button onClick={reset}>回到對話紀錄</button>}
      </h3>
      {list.empty && <Empty>尚無使用紀錄。</Empty>}
      {list.items.map((item) => (
        <details key={item.seq} className="tcEvent">
          <summary>
            {events[item.event] ?? item.event} <code>{item.data.capability}</code>{" "}
            <small>
              {date(item.at)} · {item.actor}
            </small>
          </summary>
          <pre>
            #{item.seq} · {item.event}
            {"\n"}
            {JSON.stringify(item.data, null, 2)}
          </pre>
        </details>
      ))}
      {list.footer}
    </>
  )
}

export function ToolCenter(props: Props) {
  const [tab, select] = useState(props.startAgent ? 3 : 0)
  const [skill, audit] = useState<Skill>()
  const [revision, reload] = useState(0)
  const [pending, lock] = useState(false)
  const [feedback, notify] = useState<{ text: string; error?: boolean }>()
  const { scope, project, session, archived, paused } = props
  useResume(() => reload((n) => n + 1))
  const grants = useListing<Grant>("tool.list", scope, revision)
  const actions: Actions = {
    scope,
    revision,
    paused,
    grants: grants.items,
    run: async (work, { refresh = true } = {}) => {
      if (pending) return
      lock(true)
      notify(undefined)
      try {
        const text = await work()
        notify({ text })
        if (refresh) reload((n) => n + 1)
      } catch (e) {
        notify({ text: message(e), error: true })
      } finally {
        lock(false)
      }
    },
  }
  return (
    <div className="tc">
      <div className="tcScope">
        <span title={project + " / " + (session || "新對話")}>
          {project} / {session || "新對話"} · {props.speaker}
        </span>
        <code title={scope.session_id}>{short(scope.session_id)}</code>
        <button
          aria-label="重新整理工具"
          disabled={pending}
          onClick={() => {
            reload((n) => n + 1)
            notify(undefined)
          }}
        >
          <RefreshCw />
        </button>
      </div>
      <fieldset disabled={pending}>
        <div className="tcTabs">
          {sections.map(([label, Icon], i) => (
            <button
              key={i}
              aria-pressed={tab === i}
              onClick={() => {
                select(i)
                audit(undefined)
                notify(undefined)
              }}
            >
              <Icon />
              {label}
            </button>
          ))}
        </div>
        {demo && <p>網頁示範僅暫存授權、試算和紀錄。Skill、MCP 與多步任務請使用桌面版。</p>}
        {paused && <p className="tcWarning">公司已暫停。恢復派送後才能載入正文、檢視可用連線或試算。</p>}
        {archived && <p>專案已封存，仍可查閱紀錄。</p>}
        {feedback && <div role={feedback.error ? "alert" : "status"}>{feedback.text}</div>}
        {pending && <p>處理中…</p>}
        {tab !== 4 && grants.footer}
        {tab === 0 && <Tools speaker={props.speaker} actions={actions} archived={archived} />}
        {demo && (tab === 1 || tab === 2) ? (
          <Empty>需要連接桌面版 Arch Core。</Empty>
        ) : (
          <>
            {tab === 1 && (
              <Skills
                actions={actions}
                archived={archived}
                audit={(s) => {
                  audit(s)
                  select(4)
                  notify(undefined)
                }}
              />
            )}
            {tab === 2 && <Mcp actions={actions} archived={archived} />}
          </>
        )}
        {tab === 3 && <Agent props={props} grants={actions.grants} />}
        {tab === 4 && <Audit actions={actions} skill={skill} reset={() => audit(undefined)} />}
      </fieldset>
    </div>
  )
}
