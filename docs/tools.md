# 工具

[文件索引](README.md) · [安全政策](../SECURITY.md)

員工預設沒有任何工具。授權由 Owner 逐項給予，限定專案、對話、版本與期限（1 秒到 24 小時），可隨時撤回。Core 在執行前與回傳結果前都會重新檢查授權。

## 內建工具

| 工具 | 功能 | 平台 |
| --- | --- | --- |
| `cost.quote` | 以整數計算模型費用 | 全部 |
| `workspace.read` | 讀取 Owner 提供的文字快照，最多 32 KiB | 全部 |
| `workspace.file.read` | 讀取指定的單一檔案，須符合授權時的 SHA-256 | Linux x86_64 |

目前沒有任意 Shell、瀏覽器控制或外部 Agent。模型可在[多步執行](runtime.md#多步執行)中呼叫的工具只有 `cost.quote`。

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

## MCP

支援 MCP `2025-06-18` 的工具子集，目前只開放 `cost.quote`。

| 方向 | 連線方式 |
| --- | --- |
| Arch 呼叫外部 | 內建 stdio，或 `127.0.0.1` 上指定連接埠的 HTTP |
| 其他程式呼叫 Arch | stdio：`./arch-core --mcp-serve MCP_ID` |

兩個方向各自綁定與撤銷。尚不支援遠端 MCP 伺服器。
