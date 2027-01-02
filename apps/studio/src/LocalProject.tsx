import { invoke } from "@tauri-apps/api/core"
import { useEffect, useState } from "react"
import { FolderGit2, FolderOpen, FolderPlus, GitBranch, Plus, RefreshCw } from "lucide-react"
import { AgentJob, AssignJob, jobStates, type JobState, type Worker } from "./AgentJob"
import { call, type Project } from "./client"
import { useResume } from "./pages"
import "./localProject.css"

type Repo = {
  path: string
  created: boolean
  error: string | null
  branch: string
  head: string
  subject: string
  changes: number | null
  notes: ("submodules" | "lfs")[]
}
type Workspace = {
  workspace_id: string
  title: string
  state: "preparing" | "open" | "closing" | "failed"
  error: string | null
  branch: string
  source_branch: string
  base: string | null
  path: string
  missing: boolean
  job: { state: JobState; attempt: number } | null
}
type Status = { available: boolean; repo: Repo | null; workspaces: Workspace[] }

const errors: Record<string, string> = {
  git_unavailable: "找不到 Git。請先安裝 Git，再重新開啟 Arch。",
  repo_path: "請使用完整路徑，或按「選擇」。",
  repo_missing: "找不到這個資料夾。請確認它沒有被移動、改名或刪除。",
  repo_not_git: "這個資料夾沒有使用 Git。請改選 Git 專案，或建立新專案。",
  repo_not_root: "請選擇專案最上層的資料夾，也就是 .git 所在的位置。",
  repo_detached: "這個專案目前不在任何分支上。請先切換到分支。",
  repo_empty: "這個專案還沒有任何提交。請先提交一次。",
  repo_exists: "同名的資料夾已經存在。請換一個名稱，或改用「使用現有專案」。",
  repo_denied: "沒有權限在這裡建立資料夾。請選擇其他位置。",
  repo_name: '名稱不可使用 < > : " / \\ | ? *，也不可用句點開頭或結尾。',
  repo_reserved: "這個位置由 Arch 使用。請選擇其他資料夾。",
  repo_linked: "這個專案或資料夾已經連接。請重新整理。",
  repo_unlinked: "專案資料夾已變更。請重新整理。",
  repo_timeout: "讀取專案的時間過長。請稍候再試一次。",
  repo_failed: "Git 無法完成操作。請確認磁碟空間足夠，且你有權限讀取這個專案。",
  local_open: "請先刪除所有工作區，再中斷連接。",
  local_busy: "工作區正在處理中。請稍候再試一次。",
  local_limit: "每個專案最多保留 8 個工作區。請先刪除不需要的工作區。",
  local_remove: "無法刪除工作區。請關閉正在使用其中檔案的程式，再試一次。",
  local_assigned: "這個工作區已經交辦。請重新整理。",
  local_submitted: "員工已交付成果。需要修改時請填寫退回理由。",
  local_unsubmitted: "員工尚未交付成果。請重新整理。",
  rework_limit: "退回次數已用完。",
  needs_pending: "選擇的成果尚未交付。請重新整理。",
  assignment_expired: "這位員工的派任已結束。請重新選擇。",
  memory_denied: "這位員工的派任已結束，無法加入部門記憶。",
  note_limit: "這項工作的紀錄已達上限。",
  sensitive_input: "內容疑似包含金鑰或密碼。請移除後再送出。",
  interrupted: "Arch 在處理途中關閉。請刪除這個工作區。",
}
const explain = (code: string) => errors[code] ?? "無法完成操作，請重新整理後再試一次。"
const states = { preparing: "準備中", open: "可使用", closing: "刪除中", failed: "失敗" }

export function LocalProject({ project }: { project: Project }) {
  const project_id = project.project_id
  const [status, setStatus] = useState<Status>()
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  const [path, setPath] = useState("")
  const [parent, setParent] = useState("")
  const [name, setName] = useState(project.name)
  const [title, setTitle] = useState("")
  const [confirm, ask] = useState("")
  const [opened, open] = useState("")
  const [workers, setWorkers] = useState<Worker[]>([])

  async function load() {
    const [data, org] = await Promise.all([
      call<Status>("local.status", { project_id }),
      call<{
        employees: { agent_id: string; name: string; title: string }[]
        assignments: { session_id: string; agent_id: string; project_id: string }[]
      }>("org.snapshot"),
    ])
    setStatus(data)
    setWorkers(
      org.assignments.flatMap((a) => {
        const person = org.employees.find((e) => e.agent_id === a.agent_id)
        return person && a.project_id === project_id ? [{ ...person, session_id: a.session_id }] : []
      }),
    )
  }
  async function work(action: () => Promise<unknown>) {
    if (busy) return
    lock(true)
    report("")
    try {
      await action()
      ask("")
      await load()
    } catch (e) {
      report(explain(e instanceof Error ? e.message : String(e)))
    } finally {
      lock(false)
    }
  }
  const refresh = () => void work(async () => {})
  useEffect(refresh, [])
  useResume(refresh)
  const pending = status?.workspaces.some((w) => w.state === "preparing" || w.state === "closing")
  useEffect(() => {
    if (!pending || busy) return
    const timer = setTimeout(() => void load().catch(() => report(explain(""))), 1000)
    return () => clearTimeout(timer)
  }, [status, busy])

  async function choose(set: (path: string) => void) {
    report("")
    try {
      const folder = await invoke<string | null>("choose_folder")
      if (folder) set(folder)
    } catch (code) {
      if (code !== "busy") report(code === "repo_path" ? explain(code) : "無法開啟選擇視窗，請直接輸入路徑。")
    }
  }
  const field = (label: string, value: string, set: (value: string) => void, example: string) => (
    <label>
      {label}
      <span className="localPick">
        <input value={value} placeholder={example} spellCheck={false} onChange={(e) => set(e.target.value)} />
        <button type="button" disabled={busy} onClick={() => void choose(set)}>
          <FolderOpen />
          選擇
        </button>
      </span>
    </label>
  )
  const windows = navigator.platform.startsWith("Win")
  const repo = status?.repo
  const locked = busy || project.archived || !status?.available

  return (
    <div className="localProject">
      <div className="localBar">
        <b>{project.name}</b>
        <button disabled={busy} onClick={refresh}>
          <RefreshCw />
          重新整理
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
      {status && !status.available && <p role="alert">{explain("git_unavailable")}</p>}
      {project.archived && <p>專案已封存，不能再變更資料夾。</p>}

      {status && !repo && (
        <>
          <p>選擇這個專案的程式碼放在哪裡。Arch 會另外複製一份來開發，不會直接修改你的資料夾。</p>
          <div className="localCards">
            <form
              aria-label="使用現有專案"
              onSubmit={(e) => {
                e.preventDefault()
                void work(() => call("local.link", { project_id, path: path.trim() }))
              }}
            >
              <h2>
                <FolderGit2 />
                使用現有專案
              </h2>
              {field("專案資料夾", path, setPath, windows ? "C:\\projects\\shop" : "/home/me/shop")}
              <small>必須是 Git 專案，而且至少有一次提交。</small>
              <button className="primary" disabled={locked || !path.trim()}>
                連接專案
              </button>
            </form>
            <form
              aria-label="建立新專案"
              onSubmit={(e) => {
                e.preventDefault()
                void work(() =>
                  call("local.create", { project_id, parent: parent.trim(), name: name.trim() }),
                )
              }}
            >
              <h2>
                <FolderPlus />
                建立新專案
              </h2>
              {field("放在哪個資料夾", parent, setParent, windows ? "C:\\projects" : "/home/me")}
              <label>
                新資料夾名稱
                <input value={name} onChange={(e) => setName(e.target.value)} />
              </label>
              <button className="primary" disabled={locked || !parent.trim() || !name.trim()}>
                建立並連接
              </button>
            </form>
          </div>
        </>
      )}

      {repo && (
        <section aria-label="已連接的專案">
          <h2>
            <FolderGit2 />
            {repo.path}
          </h2>
          {repo.error ? (
            <p role="alert">{explain(repo.error)}</p>
          ) : (
            <>
              <p>
                <GitBranch />
                {repo.branch} · <code>{repo.head.slice(0, 8)}</code> {repo.subject}
              </p>
              {repo.changes === null && <p>專案較大，無法及時檢查是否有未提交的變更。</p>}
              {!!repo.changes && (
                <p role="note">
                  有 {repo.changes} 個項目尚未提交。新的工作區只包含已提交的內容。
                </p>
              )}
              {repo.notes.includes("submodules") && <p role="note">Git 子模組不會複製到工作區。</p>}
              {repo.notes.includes("lfs") && <p role="note">Git LFS 的大型檔案在工作區中只有指標檔。</p>}
            </>
          )}
          {confirm === "unlink" ? (
            <div className="localBar">
              <span>只會中斷連接，不會刪除資料夾。</span>
              <button disabled={busy} onClick={() => void work(() => call("local.unlink", { project_id }))}>
                確認中斷
              </button>
              <button onClick={() => ask("")}>取消</button>
            </div>
          ) : (
            <button disabled={busy || project.archived} onClick={() => ask("unlink")}>
              中斷連接
            </button>
          )}
        </section>
      )}

      {(repo || !!status?.workspaces.length) && (
        <section aria-label="獨立工作區">
          <h2>獨立工作區</h2>
          <p>每項工作使用一份獨立的複本與分支。在工作區中修改，不會影響你的資料夾。</p>
          {repo && !repo.error && (
            <form
              className="localPick"
              onSubmit={(e) => {
                e.preventDefault()
                void work(async () => {
                  await call("local.open", { project_id, title: title.trim() })
                  setTitle("")
                })
              }}
            >
              <input
                aria-label="工作名稱"
                maxLength={120}
                value={title}
                placeholder="工作名稱，例如：新增訂單頁面"
                onChange={(e) => setTitle(e.target.value)}
              />
              <button className="primary" disabled={locked || !title.trim()}>
                <Plus />
                建立工作區
              </button>
            </form>
          )}
          {status?.workspaces.map((w) => (
            <article key={w.workspace_id} aria-label={w.title}>
              <div className="localBar">
                <b>{w.title}</b>
                <small>
                  {w.missing
                    ? "找不到檔案"
                    : w.state === "open" && w.job
                      ? jobStates[w.job.state]
                      : states[w.state]}
                </small>
              </div>
              {w.error && <p role="alert">{explain(w.error)}</p>}
              {w.state === "open" && !w.missing && (
                <p>
                  <GitBranch />
                  {w.branch}，從 {w.source_branch} 的 <code>{w.base?.slice(0, 8)}</code> 開始
                  <small>{w.path}</small>
                </p>
              )}
              {w.state === "open" && w.job && (
                <AgentJob
                  scope={{ project_id, workspace_id: w.workspace_id }}
                  explain={explain}
                  locked={project.archived}
                  changed={() => void load().catch(() => {})}
                />
              )}
              {w.state === "open" &&
                !w.job &&
                !w.missing &&
                (opened === w.workspace_id ? (
                  <AssignJob
                    scope={{ project_id, workspace_id: w.workspace_id }}
                    explain={explain}
                    workers={workers}
                    results={status.workspaces.filter((x) => x.job?.state === "submitted")}
                    done={() => {
                      open("")
                      refresh()
                    }}
                    cancel={() => open("")}
                  />
                ) : (
                  <button
                    className="primary"
                    disabled={busy || project.archived}
                    onClick={() => open(w.workspace_id)}
                  >
                    交辦工作
                  </button>
                ))}
              {(w.state === "open" || w.state === "failed") &&
                (confirm === w.workspace_id ? (
                  <div className="localBar">
                    <span>工作區內的修改會一併刪除，無法復原。</span>
                    <button
                      disabled={busy}
                      onClick={() =>
                        void work(() =>
                          call("local.close", { project_id, workspace_id: w.workspace_id }),
                        )
                      }
                    >
                      確認刪除
                    </button>
                    <button onClick={() => ask("")}>取消</button>
                  </div>
                ) : (
                  <button disabled={busy} onClick={() => ask(w.workspace_id)}>
                    刪除工作區
                  </button>
                ))}
            </article>
          ))}
          {!status?.workspaces.length && <p>目前沒有工作區。</p>}
        </section>
      )}
    </div>
  )
}
