import { useEffect, useState } from "react"
import { ArrowLeft, GitPullRequest, History, ShieldCheck, Cloud, Files } from "lucide-react"
import { call } from "./client"
import { Keys } from "./Keys"
import type { Status } from "./CodeWorkspace"
import { Monthly, blankBudget, dollars, within, type Budget } from "./Deployment"
import "./release.css"

const reviewFields = {
  title: "工作項目", criteria: "驗收條件", evidence: "測試證據", rollback: "風險與回復",
  lead: "部門主管 GitHub 帳號", manager: "總經理 GitHub 帳號",
}
const emptyReview = { kind: "feat", title: "", criteria: "", evidence: "", rollback: "", lead: "", manager: "" }
type Plan = Budget & {
  handoff?: typeof emptyReview
  plan_id?: string
  project_id: string
  head: string
  source: string
  files: string[]
  provider: string
  repository: string
  vercel: string
}
type Artifact = {
  acceptance?: { plan_id: string; revision: number; approval: string }
  request: Plan
  source_branch: string
  total: number
  hash: string
  deployable: boolean
  snapshot: string
  branch: string
  reviews?: { lead: { review_id: number }; manager: { review_id: number } }
  remote?: { number: number; branch: string; commit: string }
}
type Preview = {
  artifact: Artifact
  approval: string
  files: [string, string][]
  over: boolean
  limit: number
  deployment: string
}
type Row = { revision: number; phase: string; action: string; at: string; source: string }
type State = {
  accepted: { plan_id: string; goal: string; revision: number; files: string[] }[]
  deployment: string
  current: Row & {
    artifact?: Artifact
    previous?: Artifact
    pending?: boolean
    error?: string
    deployment_id?: string
  }
  history: Row[]
}
type Props = {
  project_id: string
  status: Status
  busy: boolean
  work: (fn: () => Promise<void>) => Promise<void>
  back: () => void
}
const phases: Record<string, string> = {
  idle: "尚無送審紀錄",
  opening: "建立審查中",
  review: "待審查",
  approved: "已核准",
  submitted: "待健康檢查",
  healthy: "檢查通過",
  unhealthy: "檢查未通過",
  failed: "操作失敗",
  interrupted: "作業中斷",
  rejected: "已退回",
}
const actions: Record<string, string> = {
  open: "送審",
  approve: "核准",
  reject: "退回",
  deploy: "發布",
  check: "檢查",
  rollback: "回滾",
}
const issues: Record<string, string> = {
  release_reviews: "未能核對主管及總經理的 GitHub 審查順序、帳號與最新提交。",
  release_ci: "此提交尚無成功的 CI 紀錄，請核對遠端檢查結果。",
  release_unmerged: "請確認已合併到 main，並核對來源分支與提交。",
  credential_missing: "尚未綁定此目標的憑證。",
  vault_unavailable: "無法存取系統鑰匙圈。",
  release_health: "網站尚未就緒，或首頁內容與快照不同。",
}
const short = (oid: string) => oid.slice(0, 8)
function Contents({ files }: { files: [string, string][] }) {
  return (
    <>
      {files.map(([p, text]) => (
        <details key={p} open={files.length === 1}>
          <summary>{p}</summary>
          <pre>{text}</pre>
        </details>
      ))}
    </>
  )
}
export default function Release({ project_id, status, busy, work, back }: Props) {
  const env = status.deployment.current!
  const [state, setState] = useState<State>()
  const [editing, edit] = useState(false)
  const [source, pick] = useState(status.head)
  const [linked, link] = useState("")
  const [files, select] = useState<string[]>([])
  const [provider, choose] = useState("local")
  const [handoff, describe] = useState(emptyReview)
  const [repository, repo] = useState("")
  const [vercel, site] = useState("")
  const [budget, estimate] = useState<Budget>(env.budget ?? blankBudget())
  const [preview, show] = useState<Preview>()
  const [confirmation, confirm] = useState("")
  const [error, report] = useState("")
  const [view, inspect] = useState<[string, string][]>()
  const s = state?.current
  const a = s?.artifact
  const local = provider === "local"
  const demo = a?.request.provider === "local"
  const prod = env.targets.environment === "production"
  const config = editing || s?.phase === "idle"
  const plan: Plan = {
    ...(source !== status.head && provider === "github" ? { handoff } : {}),
    ...(linked ? { plan_id: linked } : {}),
    project_id,
    head: status.head,
    source,
    files,
    provider,
    repository: local ? "" : repository,
    vercel: local || source !== status.head ? "" : vercel,
    ...budget,
  }
  async function refresh() {
    const result = await call<State>("release.status", { project_id })
    if (result.deployment !== env.oid) throw new Error("release_stale")
    setState(result)
    report("")
  }
  useEffect(() => {
    let alive = true
    if (state && !s?.pending) return
    const timer = setTimeout(
      () => {
        call<State>("release.status", { project_id })
          .then((result) => {
            if (!alive) return
            if (result.deployment !== env.oid) report("部署設定已變更，請重新整理工作區。")
            else setState(result)
          })
          .catch(() => {
            if (alive) report("讀取失敗，請重新整理。")
          })
      },
      state ? 900 : 0,
    )
    return () => {
      alive = false
      clearTimeout(timer)
    }
  }, [state, env.oid, project_id])
  function action(name: string) {
    if (!s) return
    void work(async () => {
      await call("release.act", { project_id, revision: s.revision, action: name, confirmation })
      confirm("")
      inspect(undefined)
      await refresh()
    })
  }
  const rollback =
    s?.previous && ["submitted", "healthy", "unhealthy", "interrupted", "failed"].includes(s.phase)
  const promote = s?.phase === "approved" && a?.deployable
  const target = rollback ? s?.previous : a
  const phrase =
    prod && target && (promote || rollback)
      ? "PRODUCTION " + (rollback ? "rollback " : "deploy ") + short(target.snapshot)
      : ""
  return (
    <div className="rel">
      <div className="relHead">
        <button disabled={busy} onClick={back}>
          <ArrowLeft />
          返回工作區
        </button>
        <h2>發布中心</h2>
        <code>
          {env.targets.environment} · v{env.revision}
        </code>
        {state && (
          <button disabled={busy} onClick={() => void work(refresh)}>
            更新狀態
          </button>
        )}
      </div>
      {error && <p role="alert">{error}</p>}
      {state && s ? (
        <div className="relGrid">
          <section>
            {config ? (
              <fieldset disabled={busy || !!preview}>
                <small>01　/　SOURCE</small>
                <h3>
                  <GitPullRequest />
                  選擇送審版本
                </h3>
                <label>
                  Git 來源
                  <select
                    aria-label="Git 來源"
                    value={source}
                    onChange={(e) => {
                      link("")
                      pick(e.target.value)
                      const task = status.tasks.find((t) => t.proposal === e.target.value)
                      select(task ? [task.path] : [])
                      describe(emptyReview)
                      site("")
                    }}
                  >
                    <option value={status.head}>Owner · {short(status.head) || "尚無提交"}</option>
                    {status.tasks
                      .filter((t) => t.proposal && !t.rejected && !t.integrated && t.base === status.head)
                      .map((t) => (
                        <option key={t.task_id} value={t.proposal!}>
                          {t.name} · {short(t.proposal!)}
                        </option>
                      ))}
                  </select>
                </label>
                <label>
                  產品驗收
                  <select aria-label="關聯產品驗收" disabled={source !== status.head} value={linked}
                    onChange={(e) => {
                      const id = e.target.value
                      link(id)
                      select(state.accepted.find(x => x.plan_id === id)?.files ?? [])
                    }}>
                    <option value="">獨立送審 · 未關聯計畫</option>
                    {state.accepted.map(x => (
                      <option key={x.plan_id} value={x.plan_id}>{x.goal} · v{x.revision} · {short(x.plan_id)}</option>
                    ))}
                  </select>
                </label>
                <p>{linked ? "已鎖定驗收時的全部網站檔案。" : "只列出此 Git 版本與部署環境已驗收的靜態網站。獨立送審不產生產品驗收紀錄。"}</p>
                <div className="relPick">
                  {status.files.map((p) => (
                    <label key={p}>
                      <input
                        type="checkbox"
                        disabled={!!linked || source !== status.head}
                        checked={files.includes(p)}
                        onChange={(e) =>
                          select(e.target.checked ? [...files, p] : files.filter((x) => x !== p))
                        }
                      />
                      {p}
                    </label>
                  ))}
                  {!status.files.length && <p>請先回工作區儲存第一個版本。</p>}
                </div>
                <label>
                  送審位置
                  <select aria-label="送審位置" value={provider} onChange={(e) => choose(e.target.value)}>
                    <option value="local">本機演練</option>
                    <option value="github">GitHub · Pull Request</option>
                    <option value="gitlab">GitLab · Merge Request</option>
                  </select>
                </label>
                {!local && (
                  <>
                    <label>
                      版本庫
                      <input
                        value={repository}
                        placeholder="owner/repo"
                        onChange={(e) => repo(e.target.value)}
                      />
                    </label>
                    {plan.handoff && (
                      <>
                        <p>此提案只送出一位員工的一項修改。下列內容會寫入 GitHub PR。請勿填寫秘密或內部資料。</p>
                        <label>工作類型
                          <select value={handoff.kind} onChange={(e) => describe({ ...handoff, kind: e.target.value })}>
                            {["feat", "fix", "refactor", "test", "docs", "perf", "build", "ci", "chore", "revert", "security"].map((k) => <option key={k}>{k}</option>)}
                          </select>
                        </label>
                        {(Object.keys(reviewFields) as (keyof typeof reviewFields)[]).map((key) => (
                          <label key={key}>{reviewFields[key]}
                            <input aria-label={reviewFields[key]} value={handoff[key]} maxLength={key === "title" ? 120 : 512}
                              onChange={(e) => describe({ ...handoff, [key]: e.target.value })} />
                          </label>
                        ))}
                        <p>同一提交須由主管先核准，總經理再核准，並通過 CI。兩位都不能是 PR 作者。</p>
                      </>
                    )}
                    {env.targets.frontend === "Vercel" && source === status.head && (
                      <label>
                        Vercel 專案
                        <input
                          value={vercel}
                          placeholder="prj_…　留空只送審"
                          onChange={(e) => site(e.target.value)}
                        />
                      </label>
                    )}
                    <p>此處只填目標名稱，勿輸入金鑰。金鑰在系統視窗輸入，僅限本專案、環境與目標使用。</p>
                    <strong>版本庫金鑰</strong>
                    <Keys
                      key={provider + repository}
                      kind="release"
                      target={[project_id, env.targets.environment, provider, repository]}
                      disabled={!/^[^/\s]+\/[^/\s]+$/.test(repository)}
                    />
                    {plan.vercel && (
                      <>
                        <strong>Vercel 金鑰</strong>
                        <Keys
                          key={vercel}
                          kind="release"
                          target={[project_id, env.targets.environment, "vercel", vercel]}
                          disabled={!vercel.startsWith("prj_")}
                        />
                      </>
                    )}
                  </>
                )}
                <h3>
                  <Cloud />
                  每月部署費用 · USD
                </h3>
                <p>
                  請按服務估算，免費項目填 0。{env.budget ? "上限沿用部署決策。" : "不會查詢供應商帳單。"}
                </p>
                <Monthly targets={env.targets} value={budget} change={estimate} locked={!!env.budget} />
              </fieldset>
            ) : (
              a && (
                <>
                  <small>01　/　REVIEW</small>
                  <h3>
                    <GitPullRequest />
                    {demo ? "本機演練" : a.request.repository} · {s.pending ? "處理中" : phases[s.phase]}
                  </h3>
                  <p>
                    {demo ? "未連線到雲端。" : a.request.provider + " · " + (a.request.vercel || "僅送審")}
                  </p>
                  <dl>
                    <dt>驗收</dt>
                    <dd>{a.acceptance ? "計畫 " + short(a.acceptance.plan_id) + " · v" + a.acceptance.revision + " · " + short(a.acceptance.approval) : "獨立送審 · 未關聯計畫"}</dd>
                    <dt>來源</dt>
                    <dd>
                      {short(a.request.source)} · {a.source_branch}
                    </dd>
                    <dt>快照</dt>
                    <dd>
                      {short(a.snapshot)} · {a.branch}
                    </dd>
                    <dt>預估</dt>
                    <dd>{dollars(a.total)} / 月</dd>
                    {a.remote && (
                      <>
                        <dt>遠端</dt>
                        <dd>
                          #{a.remote.number} · {a.remote.branch} · {short(a.remote.commit)}
                        </dd>
                      </>
                    )}
                    {a.request.handoff && (
                      <>
                        <dt>主管</dt>
                        <dd>{a.request.handoff.lead} {a.reviews && "#" + a.reviews.lead.review_id}</dd>
                        <dt>總經理</dt>
                        <dd>{a.request.handoff.manager} {a.reviews && "#" + a.reviews.manager.review_id}</dd>
                      </>
                    )}
                    {s.deployment_id && (
                      <>
                        <dt>部署</dt>
                        <dd>{s.deployment_id}</dd>
                      </>
                    )}
                  </dl>
                  <p>{a.request.files.join("、")}</p>
                  <button
                    disabled={busy || s.pending}
                    onClick={() =>
                      void work(async () =>
                        inspect(
                          (
                            await call<{ files: [string, string][] }>("release.inspect", {
                              project_id,
                              revision: s.revision,
                            })
                          ).files,
                        ),
                      )
                    }
                  >
                    <Files />
                    核對快照內容
                  </button>
                  {view && <Contents files={view} />}
                  {s.error && (
                    <p role="alert">
                      {issues[s.error] ?? "請至供應商核對遠端結果，避免重複送出。"}（{s.error}）
                    </p>
                  )}
                  {!s.pending && (
                    <>
                      {phrase && (
                        <label className="relConfirm">
                          正式環境請輸入 {phrase}
                          <input
                            aria-label="正式環境確認"
                            value={confirmation}
                            onChange={(e) => confirm(e.target.value)}
                          />
                        </label>
                      )}
                      {!demo && s.phase === "review" && (
                        <p>
                          請先在遠端審查並合併。{a.deployable && "發布需要同一筆提交的 CI 通過。"}
                          退回只在本機記錄。
                        </p>
                      )}
                      {promote && !demo && (
                        <p role="alert">
                          即將把快照內的 public/ 檔案送至 Vercel 並自動檢查首頁，可能公開內容並產生費用。
                        </p>
                      )}
                      <div className="relActions">
                        {["approved", "review"].includes(s.phase) && (
                          <button disabled={busy} onClick={() => action("reject")}>
                            退回
                          </button>
                        )}
                        {s.phase === "review" && (
                          <button className="primary" disabled={busy} onClick={() => action("approve")}>
                            {demo ? "核准快照" : "驗證合併並核准"}
                          </button>
                        )}
                        {promote && (
                          <button
                            className="primary"
                            disabled={busy || confirmation !== phrase}
                            onClick={() => action("deploy")}
                          >
                            {demo ? "模擬發布" : "發布到 Vercel"}
                          </button>
                        )}
                        {["submitted", "healthy", "unhealthy"].includes(s.phase) && (
                          <button className="primary" disabled={busy} onClick={() => action("check")}>
                            {demo ? "驗證快照" : "檢查網站健康"}
                          </button>
                        )}
                        {rollback && (
                          <button
                            disabled={busy || confirmation !== phrase}
                            onClick={() => action("rollback")}
                          >
                            {demo ? "模擬回滾" : "回滾至"} · {short(target!.snapshot)}
                          </button>
                        )}
                      </div>
                      <button
                        disabled={busy}
                        onClick={() => {
                          show(undefined)
                          edit(true)
                          confirm("")
                          inspect(undefined)
                        }}
                      >
                        準備新版本
                      </button>
                    </>
                  )}
                </>
              )
            )}
          </section>
          <section>
            {config ? (
              <>
                <small>02　/　PREFLIGHT</small>
                <h3>
                  <ShieldCheck />
                  發布前檢查
                </h3>
                <p>
                  {local
                    ? "本機演練僅建立獨立 Git 快照，不會上傳。"
                    : "確認送審後會寫入遠端 arch/UUID 目錄並向 main 建立審查，可能觸發該版本庫的 CI 或自動部署。"}
                </p>
                {preview ? (
                  <>
                    <div className="relBox">
                      <b>
                        {preview.artifact.deployable
                          ? local
                            ? "可演練靜態發布"
                            : "可發布至 Vercel"
                          : "僅供程式碼審查"}
                      </b>
                      <p>
                        {provider}　{plan.repository}　{plan.vercel}
                      </p>
                      {files.length} 個檔案 · 每月 {dollars(preview.artifact.total)} ／{" "}
                      {dollars(preview.limit)}
                      <p>{preview.artifact.acceptance ? "驗收摘要 " + preview.artifact.acceptance.approval : "獨立送審 · 未關聯計畫"}</p>
                      {plan.handoff && (
                        <p>[{plan.handoff.kind}] {plan.handoff.title} · {plan.handoff.lead} → {plan.handoff.manager}</p>
                      )}
                      <p>SHA-256　{preview.artifact.hash}</p>
                    </div>
                    <Contents files={preview.files} />
                    <div className="relActions">
                      <button disabled={busy} onClick={() => show(undefined)}>
                        修改
                      </button>
                      <button
                        className="primary"
                        disabled={busy || preview.over}
                        onClick={() =>
                          void work(async () => {
                            await call("release.open", {
                              request: preview.artifact.request,
                              approval: preview.approval,
                            })
                            await refresh()
                            edit(false)
                            show(undefined)
                          })
                        }
                      >
                        {local ? "建立演練快照" : "確認上傳並送審"}
                      </button>
                    </div>
                  </>
                ) : (
                  <>
                    <div className="relBox">
                      <b>{files.length} / 16 個檔案</b>
                      <p>
                        總計上限 128 KiB。靜態網站需包含 public/index.html，並只選 public/ 下的
                        HTML、CSS、JS、SVG 或 TXT。排除 api/ 及 middleware.js。
                      </p>
                      <b>部署目標</b>
                      {Object.entries(env.targets)
                        .filter(([k, v]) => k !== "environment" && v !== "none")
                        .map(([k, v]) => (
                          <div key={k}>{v}</div>
                        ))}
                    </div>
                    {prod && <p role="alert">正式發布及回滾都需要 Owner 確認。</p>}
                    {editing && <p>新快照將取代目前待辦，既有紀錄會保留。</p>}
                    <div className="relActions">
                      {editing && (
                        <button disabled={busy} onClick={() => edit(false)}>
                          取消
                        </button>
                      )}
                      <button
                        className="primary"
                        disabled={
                          busy ||
                          !files.length ||
                          files.length > 16 ||
                          !within(budget) ||
                          (!local && !repository)
                        }
                        onClick={() =>
                          void work(async () => {
                            const result = await call<Preview>("release.plan", plan)
                            if (result.deployment !== env.oid) throw new Error("release_stale")
                            show(result)
                          })
                        }
                      >
                        預覽送審內容
                      </button>
                    </div>
                  </>
                )}
              </>
            ) : (
              <>
                <small>02　/　ACTIVITY</small>
                <h3>
                  <History />
                  本次部署設定的紀錄
                </h3>
                {state.history.map((row) => (
                  <div key={row.revision} className="relRow">
                    <code>{short(row.source)}</code>
                    <span>
                      {actions[row.action]} · {phases[row.phase]}
                    </span>
                    <time>{new Date(row.at).toLocaleTimeString("zh-TW", { hour12: false })}</time>
                  </div>
                ))}
              </>
            )}
          </section>
        </div>
      ) : (
        !error && <p>讀取發布紀錄…</p>
      )}
    </div>
  )
}
