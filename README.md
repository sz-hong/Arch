<div align="center">
  <img src="apps/desktop/mark.svg" alt="Arch 標誌" width="88" height="88">
  <h1>Arch</h1>
  <p><strong>用一間公司的方式，管理你的 AI Agent 團隊。</strong></p>
  <p>
    <a href="https://github.com/sz-hong/Arch/actions/workflows/check.yml"><img src="https://github.com/sz-hong/Arch/actions/workflows/check.yml/badge.svg?branch=main" alt="Check 工作流程狀態"></a>
    <a href="https://github.com/sz-hong/Arch/releases"><img src="https://img.shields.io/github/v/release/sz-hong/Arch?include_prereleases&label=release&color=7c5cfc" alt="最新發行版本"></a>
    <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-4c566a" alt="支援平台 Linux、macOS、Windows">
    <img src="https://img.shields.io/badge/Rust-1.93-b7410e?logo=rust" alt="Rust 1.93">
    <img src="https://img.shields.io/badge/Tauri-2-24c8db?logo=tauri&logoColor=white" alt="Tauri 2">
  </p>
  <p>
    <a href="#安裝">安裝</a> ·
    <a href="#開始第一個任務">開始使用</a> ·
    <a href="docs/README.md">文件</a> ·
    <a href="docs/roadmap.md">路線圖</a> ·
    <a href="CONTRIBUTING.md">參與開發</a>
  </p>
</div>

Arch 是在本機執行的多 Agent 桌面應用。你是老闆（Owner），把目標交給總經理，由總經理分派給各部門的 AI 員工。誰負責哪件事、用了什麼模型、花了多少錢、改了哪個版本，都留有紀錄可查。

![任務規劃畫面：總經理把開發客戶管理 App 的目標分派給五個部門，兩項已核對，產品部的工作等待核准，右側顯示送往模型的目的地、預留金額與內容](docs/images/plan.png)

<p align="center"><sub>任務規劃。送往模型前，先核對目的地、預留金額與內容。畫面使用本機合成模型與測試資料。</sub></p>

> [!WARNING]
> Arch 仍是 **Alpha** 預發行版，升級可能改變資料庫格式。請先備份，也不要用它處理無法重建的資料。各平台的完成度見[路線圖](docs/roadmap.md)。

## 為什麼用公司架構

多個 Agent 一起工作時，難處通常不在產生內容，而在分清責任。Arch 沿用公司已有的做法：

- **分工與交接**：任務依相依關係派給部門員工，下游只收到已核對的上游成果。
- **預算**：每次呼叫模型前先預留費用，額度不足就不送出。公司、專案與部門可各設上限。
- **權限**：每位員工只看得到自己專案的資料，工具要逐項授權，也能隨時撤回。
- **獨立監察**：監察部門直屬 Owner，可以暫停任務，也可以凍結包括總經理在內的任何員工。
- **版本與驗收**：每個專案都有自己的 Git 版本庫。驗收綁定當時的提交與測試報告，程式改了就要重驗。

最終驗收、正式發布和提高公司預算，都由你決定。

## 安裝

到 [Releases](https://github.com/sz-hong/Arch/releases) 下載對應的檔案：

| 平台 | 檔案 | 說明 |
| --- | --- | --- |
| Windows 11 x64 | [Arch-Windows-x86_64.zip](https://github.com/sz-hong/Arch/releases/download/v0.1.0-alpha.2/Arch-Windows-x86_64.zip) | [桌面版指南](docs/NATIVE.md) |
| macOS 13+，Apple 晶片 | [Arch-macOS-arm64.zip](https://github.com/sz-hong/Arch/releases/download/v0.1.0-alpha.2/Arch-macOS-arm64.zip) | [桌面版指南](docs/NATIVE.md) |
| macOS 13+，Intel | [Arch-macOS-x86_64.zip](https://github.com/sz-hong/Arch/releases/download/v0.1.0-alpha.2/Arch-macOS-x86_64.zip) | [桌面版指南](docs/NATIVE.md) |
| Linux x86_64 | [v0.1.0-alpha.1](https://github.com/sz-hong/Arch/releases/tag/v0.1.0-alpha.1) | [Linux 指南](scripts/linux/README.md) |

目前的下載檔需要先安裝 Git 與 PostgreSQL 16。Arch 會建立並管理自己的資料庫，不會動到你既有的 PostgreSQL。檔案尚未經商業簽署或 Apple 公證，下載後請核對 SHA-256。

<details>
<summary>從原始碼執行</summary>

需要 Git、[rustup](https://rustup.rs/)、Node.js 24、pnpm 10.28.2、PostgreSQL 16，以及 [Tauri 的平台依賴](https://v2.tauri.app/start/prerequisites/)。

```sh
git clone https://github.com/sz-hong/Arch.git
cd Arch
pnpm install --frozen-lockfile
pnpm desktop dev
```

如果 Core 找不到 PostgreSQL，請把 `ARCH_PG_BIN` 設為 `initdb`、`pg_ctl` 和 `postgres` 所在目錄的絕對路徑。

</details>

## 開始第一個任務

Arch 不附模型，需要你自己的 API。端點必須使用 HTTPS，並支援 OpenAI 相容的 Chat Completions 或 Responses 格式。

1. **接上模型。** 在「設定 → 模型設定」填入端點、模型名稱與費率，再依畫面指示綁定 API 金鑰。金鑰存放在作業系統的憑證庫，不會寫入資料庫。
2. **設定預算。** 在「公司管理 → 經費與資源」填入本月上限，並在「設定 → 工作區設定」啟用任務派送。
3. **建立專案與團隊。** 新增專案，到「組織與員工」建立部門、聘用員工並指定模型。
4. **交付目標。** 在「任務規劃」寫下目標與預算範圍，核對總經理提出的分工後啟動。
5. **檢查與驗收。** 逐項核對成果，需要時退回重做，最後結案。

每次送往外部模型之前，你都可以先看到實際內容、目的地與預留金額。詳細步驟見[組織與任務](docs/organization.md)。

## 運作方式

```mermaid
flowchart LR
    Owner([Owner]) --> Studio["Arch Studio<br/>React · Tauri"]
    Studio <-->|本機 IPC| Core["Arch Core<br/>Rust 背景服務"]
    Core --> DB[(PostgreSQL)]
    Core --> Git[(專案 Git)]
    Core --> Sandbox["隔離 Worker"]
    Core -->|HTTPS| Model["你的模型 API"]
```

Core 負責排程、權限、預算與紀錄。關閉 Studio 視窗後，Core 仍會在背景繼續工作。模型只能提出建議，能不能執行由 Core 判斷。

## 文件

| 想了解 | 閱讀 |
| --- | --- |
| 系統組成與程式結構 | [架構](docs/architecture.md) |
| 任務如何執行、計費與復原 | [執行與模型](docs/runtime.md) |
| 部門、派任、規劃、會議與監察 | [組織與任務](docs/organization.md) |
| 工具、Skill、MCP 與知識記憶 | [工具](docs/tools.md) · [記憶](docs/memory.md) |
| 從程式碼到測試、部署與驗收 | [專案交付](docs/delivery.md) |
| 備份、還原與升級 | [備份](docs/backup.md) |

## 參與

歡迎回報問題與提出想法，請先閱讀[貢獻指南](CONTRIBUTING.md)與[行為準則](CODE_OF_CONDUCT.md)。安全漏洞請依[安全政策](SECURITY.md)私下回報。

## 授權

授權條款尚未決定。在條款公布之前，本專案的程式碼保留所有權利。
