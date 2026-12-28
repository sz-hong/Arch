<div align="center">
  <img src="apps/desktop/mark.svg" alt="Arch 標誌" width="96" height="96">
  <h1>Arch</h1>
  <p><strong>在一個桌面工作區裡，帶領 AI 團隊把產品需求做成可驗收的成果。</strong></p>
  <p>
    <a href="https://github.com/sz-hong/Arch/releases">下載 · v0.1.0 Alpha</a> ·
    <a href="docs/README.md">技術文件</a> ·
    <a href="docs/CHANGELOG.md">版本紀錄</a> ·
    <a href="CONTRIBUTING.md">參與開發</a>
  </p>
</div>

Arch 是以公司分工為核心的多 Agent 系統。你以 **Owner** 的身分向總經理提出產品目標，確認版本優先順序、預算和部署環境。你可以在 **Arch Studio** 查看部門分工、直接詢問員工，並沿著任務紀錄檢查 Git 變更與測試結果。

![Arch Studio 的產品驗收畫面](docs/v0.13.0/images/acceptance.png)

## 從一個產品需求開始

> 建立訂單管理系統。顧客只能看自己的訂單，重送請求不能重複下單，只有管理員能變更訂單狀態。

1. **確認交付範圍。** 建立專案，指定本版驗收條件和下一版目標。範例採用 Cloudflare Pages、Render API 與 PostgreSQL。
2. **檢查分工。** 在任務規劃選擇「訂單管理」，預覽團隊與相依任務，設定資源限制並啟用派送。
3. **驗證成果。** 在開發工作區提交門市菜單，回到計畫執行訂單測試。核對下單、重送與權限隔離結果，以及報告對應的 Git 提交。
4. **決定是否交付。** 檢查變更、審查意見及部署證據。雲端資源、正式發布及產品驗收由 Owner 決定。

[訂單範例](examples/orders/README.md) · [部署規劃](docs/v0.13.0/DEPLOYMENT.md) · [產品驗收](docs/v0.13.0/ACCEPTANCE.md)

## 下載與啟動

| 平台 | 目前可用版本 |
| --- | --- |
| Linux x86_64 | [單檔啟動器及手動解壓包](https://github.com/sz-hong/Arch/releases/tag/v0.1.0-alpha.1) |
| Windows 11 x64 | [Windows ZIP](https://github.com/sz-hong/Arch/releases/download/v0.1.0-alpha.2/Arch-Windows-x86_64.zip) |
| macOS Apple 晶片 | [Apple Silicon ZIP](https://github.com/sz-hong/Arch/releases/download/v0.1.0-alpha.2/Arch-macOS-arm64.zip) |
| macOS Intel | [Intel ZIP](https://github.com/sz-hong/Arch/releases/download/v0.1.0-alpha.2/Arch-macOS-x86_64.zip) |

### Windows 與 macOS 快速體驗

[alpha.2 發行頁](https://github.com/sz-hong/Arch/releases/tag/v0.1.0-alpha.2)提供各 ZIP 的 SHA-256 校驗檔。這批 ZIP 需要另外安裝 Git 和 PostgreSQL 16。請先依[桌面啟動指南](docs/NATIVE.md)備份既有資料並安裝依賴。

- Windows 請完整解壓並開啟 `arch-desktop.exe`，保留同一資料夾的 `arch-core.exe`。
- Mac 請依「關於這台 Mac」的晶片資訊選擇版本，解壓後把 `Arch Studio.app` 拖到「應用程式」。

這批預發行程式尚未經商業簽署或 Apple 公證。使用其他版本時請以[該版本的發行說明](https://github.com/sz-hong/Arch/releases)為準。

### Linux 快速體驗

請先閱讀[系統需求與備份注意事項](scripts/linux/README.md)。需要 Git、PostgreSQL 16、Python 3.10 以上及 WebKitGTK 4.1 等系統元件。已有公司資料時，請先停止舊版 Core 並完整備份。建議以全新的普通使用者帳號試用。

從發行頁下載 `Arch-Linux-x86_64.run` 和 `SHA256SUMS` 到同一目錄，執行以下指令。校驗與自測都成功後才會開啟桌面。

```sh
grep '  Arch-Linux-x86_64.run$' SHA256SUMS | sha256sum -c - &&
chmod +x Arch-Linux-x86_64.run &&
./Arch-Linux-x86_64.run --self-test &&
./Arch-Linux-x86_64.run --studio
```

自測會建立暫時的測試公司，透過 Mock 執行五個團隊節點和九項訂單檢查，全程無須 API 金鑰或雲端帳號。關閉視窗後 Core 可繼續運作。確認工作已儲存後，可執行 `./Arch-Linux-x86_64.run --stop` 停止服務。

## 系統如何運作

| 模組 | 用途 |
| --- | --- |
| [Arch Studio](docs/v0.1.0/STUDIO.md) | 使用 Tauri、React 和 TypeScript 呈現公司、專案、對話與開發工作區。 |
| [Arch Core](docs/v0.1.0/RUNTIME.md) | Rust 背景服務負責任務、模型請求、用量與事件。支援 Mock 及相容的 Chat Completions、Responses 文字端點。 |
| [工具與能力](docs/workbench.md) | 管理 Skill、MCP 連線與授權範圍。個別工具受平台和沙箱能力限制。 |
| [專案與資料](docs/v0.1.0/DATABASE.md) | PostgreSQL 保存公司狀態與任務紀錄，Git 追蹤專案版本。 |
| [監察與決策](docs/oversight.md) | Owner 可檢查決策、預算與風險。獨立監察的範圍包含總經理。 |

## 開發狀態

目前為 Alpha。首要目標是讓需求、開發、測試、審查與雲端交付可以逐項追溯。原生安裝、跨平台還原、真實模型與雲端供應商的端到端驗收仍在進行。各功能的完成範圍見 [v1.0 發布清單](docs/V1.md)。

想從原始碼建置，請從[開發指南](CONTRIBUTING.md)開始。每項功能或修復各自送出 PR，交由部門主管與總經理審查。回報安全問題前請閱讀[安全指引](SECURITY.md)，請勿附上 API 金鑰、登入碼或公司資料庫。
