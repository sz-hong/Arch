import { createContext, useContext, useEffect, useRef } from "react"

// "session" pages are rendered by Workspace because they share its draft attachments.
export const pages = {
  planning: { title: "任務規劃", scope: "project" },
  folder: { title: "專案資料夾", scope: "project" },
  code: { title: "開發工作區", scope: "project" },
  collab: { title: "協作與會議", scope: "project" },
  employeeFlow: { title: "員工工作流程", scope: "project" },
  operations: { title: "公司營運中心", scope: "company" },
  organization: { title: "組織與員工", scope: "company" },
  oversight: { title: "監察與決策", scope: "company" },
  resources: { title: "經費與資源", scope: "company" },
  performance: { title: "員工能力與履歷", scope: "project" },
  research: { title: "研發與能力資產", scope: "project" },
  autonomy: { title: "自主研發", scope: "project" },
  memory: { title: "知識與記憶", scope: "session" },
  tools: { title: "工具管理中心", scope: "session" },
  settings: { title: "工作區設定", scope: "company" },
  models: { title: "模型設定", scope: "company" },
} as const
export type PageName = keyof typeof pages

export const sections = [
  { title: "專案工作", pages: ["planning", "folder", "code", "collab", "employeeFlow"] },
  { title: "公司管理", pages: ["operations", "organization", "oversight", "resources", "performance"] },
  { title: "研發", pages: ["research", "autonomy"] },
  { title: "知識與工具", pages: ["memory", "tools"] },
  { title: "設定", pages: ["settings", "models"] },
] as const satisfies readonly { title: string; pages: readonly PageName[] }[]
export type SectionTitle = (typeof sections)[number]["title"]

export function sectionOf(name: PageName) {
  return sections.find((s) => (s.pages as readonly PageName[]).includes(name))!
}

// Visited pages stay mounted while hidden, so drafts and selections survive navigation.
export const Visible = createContext(true)

/** Runs when a kept page is shown again. Use it to refresh data without resetting input. */
export function useResume(refresh: () => void) {
  const visible = useContext(Visible)
  const before = useRef(visible)
  useEffect(() => {
    if (visible && !before.current) refresh()
    before.current = visible
  }, [visible])
  return visible
}
