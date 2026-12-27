import { useState } from "react"
import { bytes, call } from "./client"
import { short, useListing, Confirm, Duration, Empty, Expiry, PickGrant, type Actions } from "./ToolControls"

export interface Skill {
  skill_id: string
  name: string
  version: string
  description: string
  tools: string[]
  sha256: string
  disabled_at: string | null
}
interface Binding extends Skill {
  binding_id: string
  grant_ids: string[]
  expires_at: string
}
const example = `---
name: quote-review
description: 複核每次模型請求的預估費用
version: 1.0.0
allowed-tools: cost.quote
---
確認輸入及輸出用量，將試算結果與剩餘預算比較。`

export function Skills({
  actions,
  audit,
  archived,
}: {
  actions: Actions
  audit: (s: Skill) => void
  archived: boolean
}) {
  const { grants, scope, revision, run, paused } = actions
  const [markdown, edit] = useState("")
  const [query, search] = useState("")
  const [selected, select] = useState("")
  const [loaded, read] = useState<{ id: string; body: string }>()
  const catalog = useListing<Skill>("skill.catalog", { query }, revision)
  const bindings = useListing<Binding>("skill.list", scope, revision)
  return (
    <>
      <details className="tcImport">
        <summary>安裝 SKILL.md</summary>
        <p>安裝至公司目錄。純文字上限 64 KiB，原文存入資料庫及備份。請先移除憑證。</p>
        <label>
          選取本機檔案
          <input
            type="file"
            accept=".md"
            onChange={(e) => {
              const file = e.target.files?.[0]
              e.target.value = ""
              if (file)
                run(
                  async () => {
                    if (file.size > 65536) throw Error("檔案超過 64 KiB")
                    edit(new TextDecoder("utf-8", { fatal: true }).decode(await file.arrayBuffer()))
                    return "請核對內容後再安裝"
                  },
                  { refresh: false },
                )
            }}
          />
        </label>
        <textarea
          aria-label="SKILL.md 內容"
          rows={7}
          placeholder="貼上含名稱與摘要的 SKILL.md"
          value={markdown}
          onChange={(e) => edit(e.target.value)}
        />
        <button onClick={() => edit(example)} disabled={!!markdown}>
          填入範例
        </button>
        <button
          className="primary"
          disabled={!markdown.trim() || bytes(markdown) > 65536}
          onClick={() =>
            run(async () => {
              const skill = await call<Skill>("skill.install", { markdown })
              edit("")
              select(skill.skill_id)
              search("")
              return `已安裝 ${skill.name} · ${skill.version}`
            })
          }
        >
          安裝版本
        </button>
      </details>
      <h3>公司版本目錄</h3>
      <input
        type="search"
        aria-label="搜尋 Skill"
        placeholder="搜尋名稱或摘要"
        value={query}
        onChange={(e) => search(e.target.value)}
      />
      {catalog.empty && <Empty>{query ? "沒有符合的版本" : "尚無版本，請先安裝 SKILL.md。"}</Empty>}
      {catalog.items.map((s) => (
        <div className="tcRow" key={s.skill_id}>
          <div>
            <b>{s.name}</b> <code>v{s.version}</code>
            <small>{s.description}</small>
            <small>{s.tools.join(" · ") || "無工具需求"}</small>
          </div>
          <button onClick={() => audit(s)}>版本紀錄</button>
          {s.disabled_at ? (
            <small>已停用</small>
          ) : (
            <>
              <button disabled={archived} onClick={() => select(selected === s.skill_id ? "" : s.skill_id)}>
                {selected === s.skill_id ? "收合" : "綁定"}
              </button>
              <Confirm
                label="停用版本"
                reason={`永久停用全公司 ${s.name} v${s.version}，所有對話的綁定都會失效。`}
                act={() =>
                  run(async () => {
                    await call("skill.disable", { skill_id: s.skill_id })
                    return "已停用公司版本"
                  })
                }
              />
              {selected === s.skill_id && (
                <form
                  className="tcFull"
                  onSubmit={(e) => {
                    e.preventDefault()
                    const data = new FormData(e.currentTarget)
                    run(async () => {
                      await call("skill.bind", {
                        ...scope,
                        skill_id: s.skill_id,
                        grant_ids: s.tools.map((k) => data.get(k)),
                        ttl_seconds: Number(data.get("ttl_seconds")),
                      })
                      select("")
                      return "已綁定至此對話"
                    })
                  }}
                >
                  <small>SHA-256 · {s.sha256}</small>
                  {s.tools.map((k) => (
                    <PickGrant key={k} kind={k} grants={grants} />
                  ))}
                  <div className="tcForm">
                    <Duration />
                    <button className="primary" disabled={archived}>
                      綁定至此對話
                    </button>
                  </div>
                </form>
              )}
            </>
          )}
        </div>
      ))}
      {catalog.footer}
      <h3>對話綁定</h3>
      {bindings.empty && <Empty>尚未綁定任何版本。</Empty>}
      {bindings.items.map((b) => {
        const missing = b.grant_ids.some((id) => !grants.some((g) => g.grant_id === id))
        return (
          <div className="tcRow" key={b.binding_id}>
            <div>
              <b>
                {b.name} · {b.version}
              </b>
              <Expiry at={b.expires_at} />
              <small>
                {b.grant_ids.map(short).join(" · ")} {missing && "相依授權不可用或尚未載入"}
              </small>
            </div>
            <button
              disabled={paused || missing}
              onClick={() =>
                run(
                  async () => {
                    read(undefined)
                    const r = await call<{ body: string }>("skill.load", {
                      ...scope,
                      binding_id: b.binding_id,
                      max_bytes: 65536,
                    })
                    read({ id: b.binding_id, body: r.body })
                    return "已在本機載入正文，未送給模型"
                  },
                  { refresh: false },
                )
              }
            >
              讀取正文
            </button>
            <Confirm
              label="解除綁定"
              reason="解除此對話的綁定，保留公司版本與工具授權。"
              act={() =>
                run(async () => {
                  await call("skill.unbind", { ...scope, binding_id: b.binding_id })
                  return "已解除綁定"
                })
              }
            />
            {!paused && !missing && loaded?.id === b.binding_id && <pre>{loaded.body}</pre>}
          </div>
        )
      })}
      {bindings.footer}
    </>
  )
}
