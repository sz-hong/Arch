// Only summarize a complete workflow echo. Other model responses stay verbatim.
export function workflowSummary(text: string): [string, string][] | null {
  const prefix = "Mock · "
  if (!text.startsWith(prefix)) return null
  try {
    const data = JSON.parse(text.slice(prefix.length))
    if (
      !data ||
      !["goal", "stage", "role", "objective", "acceptance", "task", "project", "department"].every(
        (key) => typeof data[key] === "string",
      ) ||
      !Array.isArray(data.prior) ||
      !data.prior.every((cp: unknown) => cp && typeof cp === "object" && "run" in cp && typeof cp.run === "string") ||
      !(data.feedback === null || typeof data.feedback === "string")
    ) return null

    const rows: [string, string][] = [
      ["任務目標", data.goal],
      ["負責職位", data.role],
      ["工作階段", data.stage],
      ["階段目標", data.objective],
      ["驗收條件", data.acceptance],
    ]
    if (data.prior.length) rows.push(["先前成果", `已引用 ${data.prior.length} 個階段檢查點`])
    if (data.feedback) {
      const feedback = data.feedback
        .replace(/^correct: /, "修正要求：")
        .replace(/^replan: /, "重新規劃：")
        .replace(/^escalate: /, "提請主管處理：")
      rows.push(["回饋", feedback])
    }
    return rows
  } catch {
    return null
  }
}
