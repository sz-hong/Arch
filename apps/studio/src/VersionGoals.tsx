export type Roadmap = {
  major: number
  priority: string
  acceptance: string
  next_goal: string
}

export const blankGoals = (): Roadmap => ({ major: 1, priority: "", acceptance: "", next_goal: "" })

export function goalsReady(goals: Roadmap) {
  return [goals.priority, goals.acceptance, goals.next_goal].every(
    (s) => !!s.trim() && s.trim() === s && new TextEncoder().encode(s).length <= 512,
  )
}

export function VersionGoals({ current, value, change }: {
  current?: Roadmap | null
  value: Roadmap
  change: (value: Roadmap) => void
}) {
  const fields = [
    ["priority", "優先開發項目", "先解決哪個問題？"],
    ["acceptance", "驗收條件", "如何確認這一版達到目標？"],
    ["next_goal", "下一版目標", "下一版應達成什麼？若無規劃請明寫暫無下一版"],
  ] as const
  return (
    <fieldset className="versionGoals">
      <legend>Owner 確認版本目標</legend>
      <label>
        當前版本
        <select aria-label="當前版本" value={value.major} onChange={(e) => {
          const major = Number(e.target.value)
          change(major === current?.major ? current : {
            ...blankGoals(), major, priority: current?.next_goal ?? "",
          })
        }}>
          {(current ? [current.major, current.major + 1] : [1]).filter(n => n <= 999).map(
            n => <option key={n} value={n}>v{n}.0</option>,
          )}
        </select>
      </label>
      {fields.map(([key, label, placeholder]) => (
        <label key={key}>
          <span>v{value.major + Number(key === "next_goal")}.0 {label}</span>
          <input aria-label={label} value={value[key]} required maxLength={512} placeholder={placeholder}
            onChange={(e) => change({ ...value, [key]: e.target.value })} />
        </label>
      ))}
      <p>每欄限 512 UTF-8 bytes，請勿填入密鑰。確認後與部署設定一併存入 Git。</p>
    </fieldset>
  )
}
