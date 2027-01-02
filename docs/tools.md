# 工具

[文件索引](README.md) · [安全政策](../SECURITY.md)

員工預設沒有任何工具。授權由 Owner 逐項給予，限定專案、對話、版本與期限（1 秒到 24 小時），可隨時撤回。Core 在執行前與回傳結果前都會重新檢查授權。

## 內建工具

| 工具 | 功能 | 平台 |
| --- | --- | --- |
| `cost.quote` | 以整數計算模型費用 | 全部 |
| `workspace.read` | 讀取 Owner 提供的文字快照，最多 32 KiB | 全部 |
| `workspace.file.read` | 讀取指定的單一檔案，須符合授權時的 SHA-256 | Linux x86_64 |

這些工具供 Arch 呼叫的模型使用，沒有任意 Shell 或瀏覽器控制。模型可在[多步執行](runtime.md#多步執行)中呼叫的工具只有 `cost.quote`。

## 隔離 Worker

Linux 上的檔案讀取與程式測試在獨立程序中執行。程序清空環境變數、限制 CPU 與記憶體，並以 seccomp 阻擋網路及開啟其他檔案。無法套用保護時拒絕執行。沙箱尚未經過獨立安全審查，不要用來執行惡意程式。

## Skill

Skill 是一份純文字的 `SKILL.md`，說明員工處理某類工作的方法。安裝 Skill 不會執行程式，也不會增加權限。

```markdown
---
name: quote-review
description: 核對模型費用估算
version: 1.0.0
allowed-tools: cost.quote
---

說明內容
```

檔案上限為 64 KiB。可在 Studio 的「工具中心」選取檔案，或從命令列安裝：

```sh
./arch-core --install-skill REQUEST_ID < SKILL.md
```

`REQUEST_ID` 是自訂的請求編號，重送時沿用。安裝後綁定到對話才會生效。新版本不會自動取代既有綁定。完整範例見 [quote-review](../examples/skills/quote-review/SKILL.md)。

### 官方技術庫

「官方技術庫」整理 Render、Cloudflare 與 Vercel 的公開說明，並依專案的部署目標推薦 Arch 自行編寫的指引。指引經研發與 QA 的規則檢查、由你核准後，以 24 小時效期發給員工。Arch 不會直接安裝外部 Skill。

## 外部 Agent 的工具

在「專案資料夾」把工作區交給員工後，外部 Agent 透過 MCP 領取工作。可用的工具與 Skill 由該員工的職位決定，不能自行更改。

| 工具 | 功能 | 職位 |
| --- | --- | --- |
| `task_get` | 取得目標、驗收條件、退回理由、前置成果與 Skill 清單 | 全部 |
| `task_report` | 回報進度，並取得你的新訊息 | 全部 |
| `task_ask` | 提問，等待你回覆 | 全部 |
| `task_submit` | 交付成果、測試結果與限制 | 全部 |
| `memory_search` | 搜尋該員工可讀取的記憶 | 全部 |
| `memory_propose` | 建議記住一項發現，由你核准後成為部門記憶 | 全部 |
| `skill_read` | 讀取職位的 Skill | 全部 |
| `history_search` | 搜尋專案過去的退回理由與發現 | 工程、研發、測試、維運 |
| `deployment_get` | 讀取已確認的部署目標與驗收條件 | 工程、產品、測試、維運、財務 |
| `cost_quote` | 計算模型費用 | 研發、產品、維運、財務 |

每個職位內建一份 Arch 編寫的 Skill。你可以在「組織與員工 → 職位工具與 Skill」加入自己安裝的 Skill，變更立即生效。Skill 宣告的 `allowed-tools` 不會增加職位的工具。

存取權只屬於一次執行。交付、退回、結束派任、凍結、封存專案或刪除工作區後，原本的連線立即失效。公司暫停期間也無法使用。

已用 Codex 0.180.0 與 Claude Code 2.1.358 搭配合成模型，確認能領取、讀取 Skill 與交付。Arch 目前不會自動啟動它們，也尚未以真實帳號驗證。

## MCP

支援 MCP `2025-06-18` 的工具子集。下列綁定只開放 `cost.quote`，與外部 Agent 的工作分開。

| 方向 | 連線方式 |
| --- | --- |
| Arch 呼叫外部 | 內建 stdio，或 `127.0.0.1` 上指定連接埠的 HTTP |
| 其他程式呼叫 Arch | stdio：`./arch-core --mcp-serve MCP_ID` |

兩個方向各自綁定與撤銷。尚不支援遠端 MCP 伺服器。
