import { useEffect, useState } from "react"
import { Wrench } from "lucide-react"
import { call } from "./client"
import { useResume } from "./pages"
import type { Skill } from "./Skills"

type Role = {
  role: string
  department: string
  title: string
  focus: string
  tools: { name: string; description: string }[]
  skills: { name: string; description: string; version: string; skill_id: string | null }[]
}
const errors: Record<string, string> = {
  role_limit: "每個職位最多加入 16 項 Skill。",
  skill_denied: "這項 Skill 已停用，或只能在原本的專案中使用。",
}

export function Roles() {
  const [roles, setRoles] = useState<Role[]>([])
  const [catalog, setCatalog] = useState<Skill[]>([])
  const [chosen, choose] = useState<Record<string, string>>({})
  const [busy, lock] = useState(false)
  const [error, report] = useState("")
  async function load() {
    const [list, skills] = await Promise.all([
      call<{ items: Role[] }>("role.list", {}),
      call<{ items: Skill[] }>("skill.catalog", { query: "" }),
    ])
    setRoles(list.items)
    setCatalog(skills.items.filter((s) => !s.disabled_at))
  }
  async function work(action?: () => Promise<unknown>) {
    lock(true)
    report("")
    try {
      await action?.()
      await load()
    } catch (e) {
      report(errors[e instanceof Error ? e.message : ""] ?? "無法完成操作，請重新整理後再試一次。")
    } finally {
      lock(false)
    }
  }
  useEffect(() => void work(), [])
  useResume(() => void work())
  return (
    <div className="orgRoles">
      <h2>
        <Wrench />
        職位工具與 Skill
      </h2>
      <p>外部 Agent 只能使用所屬職位的工具與 Skill。變更會立即套用到進行中的工作。</p>
      {error && <p role="alert">{error}</p>}
      {roles.map((r) => {
        const rest = catalog.filter((s) => !r.skills.some((x) => x.skill_id === s.skill_id))
        return (
          <section key={r.role} aria-label={r.title}>
            <h3>
              {r.title}
              <small>{r.department}</small>
            </h3>
            <p>{r.focus}</p>
            <div className="orgTags" aria-label="工具">
              {r.tools.map((t) => (
                <code key={t.name} title={t.description}>
                  {t.name}
                </code>
              ))}
            </div>
            <ul>
              {r.skills.map((s) => (
                <li key={s.name}>
                  <span>
                    <b>{s.name}</b> v{s.version}　{s.description}
                  </span>
                  {s.skill_id ? (
                    <button
                      aria-label={`移除 ${s.name}`}
                      disabled={busy}
                      onClick={() =>
                        void work(() => call("role.detach", { role: r.role, skill_id: s.skill_id }))
                      }
                    >
                      移除
                    </button>
                  ) : (
                    <small>內建</small>
                  )}
                </li>
              ))}
            </ul>
            {!!rest.length && (
              <form
                onSubmit={(e) => {
                  e.preventDefault()
                  void work(async () => {
                    await call("role.attach", { role: r.role, skill_id: chosen[r.role] })
                    choose({ ...chosen, [r.role]: "" })
                  })
                }}
              >
                <select
                  aria-label="加入 Skill"
                  value={chosen[r.role] ?? ""}
                  onChange={(e) => choose({ ...chosen, [r.role]: e.target.value })}
                >
                  <option value="">選擇已安裝的 Skill</option>
                  {rest.map((s) => (
                    <option key={s.skill_id} value={s.skill_id}>
                      {s.name} v{s.version}
                    </option>
                  ))}
                </select>
                <button disabled={busy || !chosen[r.role]}>加入</button>
              </form>
            )}
          </section>
        )
      })}
      {!catalog.length && <p>要加入自己的 Skill，請先到「工具管理中心」安裝 SKILL.md。</p>}
    </div>
  )
}
