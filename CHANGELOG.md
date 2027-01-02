# 版本紀錄

[回到首頁](README.md) · [下載](https://github.com/sz-hong/Arch/releases) · [路線圖](docs/roadmap.md)

可下載的版本以 GitHub Releases 的標籤為準。

## 尚未發布

- **不相容變更**：移除內建的模擬模型與瀏覽器示範。執行任務前必須設定模型端點、金鑰與預算，仍使用模擬模型的員工要重新指定模型。
- 新增首次設定：依畫面完成模型、金鑰、預算與專案後，即可送出第一個任務。模型單價改以美元填寫。
- Core 無法啟動時說明原因與處理方式。Linux 會自動尋找 PostgreSQL 16 的預設安裝位置。
- 側欄整合為五個主要入口，功能改以分頁開啟，切換時保留未送出的內容。命令面板可搜尋功能。
- 員工工作流程可按任務授權累計支出上限，並可隨時撤銷。
- 員工工作流程（實驗功能）：依 SOP 分階段執行任務，保留提問、返工與跟進紀錄。
- 內附 Git 與 PostgreSQL 的 Windows、macOS 與 Linux 安裝檔。
- 日常使用不再需要終端機：三個平台都在系統視窗輸入模型、發布與雲端金鑰，並可在 Studio 移除金鑰。
- 「工作區設定」新增「結束 Arch」，會停止背景的 Core 與資料庫。更新或備份前不必再輸入指令。
- 訂單系統的九項服務驗收。
- 修正總經理遭凍結時，任務估價與核准誤報為計畫已過期。
- 重新整理全部文件。

## v0.1.0-alpha.2

[Windows 與 macOS 預發行版](https://github.com/sz-hong/Arch/releases/tag/v0.1.0-alpha.2)

- 提供 Windows x64、Apple 晶片與 Intel Mac 的 ZIP 及校驗檔。
- 需要另外安裝 Git 與 PostgreSQL 16，見[桌面版指南](docs/NATIVE.md)。

## v0.1.0-alpha.1

[Linux x86_64 預發行版](https://github.com/sz-hong/Arch/releases/tag/v0.1.0-alpha.1)

- 首次公開發行，包含 Core、Studio 與單檔啟動器。
- 尚未驗收真實的雲端部署。

## 發行前的開發階段

首次發行前的工作以 v0.1.0 到 v0.13.0 作為內部編號，不是可下載的版本。

| 內部編號 | 主要內容 |
| --- | --- |
| v0.1 | Core、本機協議、PostgreSQL、Studio、費用與模型端點 |
| v0.2 | 工具授權、隔離 Worker、Skill、MCP、上下文與多步執行 |
| v0.3 | 知識圖譜與 BGE-M3 向量檢索 |
| v0.4–v0.5 | 組織、派任、任務規劃、會議與申訴 |
| v0.6–v0.7 | 開發工作區、程式測試、監察與決策中心 |
| v0.8–v0.10 | 研究、培訓、履歷、實驗與長期學習 |
| v0.11–v0.12 | 營運中心、總經理巡檢、模型路由與部門預算 |
| v0.13 | 交付審查、多檔專案、訂單系統、雲端規劃、發布中心與加密備份 |

各階段的完整紀錄保留在[舊版文件](https://github.com/sz-hong/Arch/tree/f4b2ea7e517e297b110b3d7f7277911417a6f7bf/docs)。
