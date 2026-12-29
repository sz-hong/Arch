# Arch 文件索引

[產品首頁](../README.md) · [版本紀錄](CHANGELOG.md) · [發布清單](V1.md)

## 第一次閱讀

[員工工作流程實驗版](employee-workflows.md)提供本機 Core 的操作範例與驗證限制。

先看[五大架構導覽](guide.md)，沿著訂單案例查看職責、程式碼與驗收證據。下方版本文件依開發階段保留，部分頁面描述早期限制或未實作的提案。

- 想了解模型如何工作，從[執行與記憶](guide.md#runtime)開始。
- 想了解團隊如何分工，對照[組織與協作](guide.md#organization)和[權限與監察](guide.md#permissions)。
- 想接入工具或服務，先查[工具與擴充](guide.md#capabilities)的支援範圍。
- 想驗證一份成果，依[專案交付](guide.md#lifecycle)追查版本、測試和發布紀錄。

## v0.1.0 開發入口

[候選版驗收紀錄](v0.1.0/CANDIDATE.md)彙整 Linux 實測數據、三平台待驗項目及回復步驟。正式版仍在驗收中。

[架構與交付缺口盤點](GAPS.md) 區分已決方向、待補契約與實作順序。

**[架構與開發手冊](v0.1.0/README.md)** 整理首版範圍、三平台桌面架構與開發順序。Arch 目前為暫名。首版以一名總經理的完整工作流程為目標，五角色協作的實作進度見 Stage 19。

| 設計與實作 | 驗證與治理 |
| --- | --- |
| [系統架構](v0.1.0/ARCHITECTURE.md) · [Studio](v0.1.0/STUDIO.md) | [版本路線](v0.1.0/ROADMAP.md) · [驗收矩陣](v0.1.0/ACCEPTANCE.md) |
| [資料庫](v0.1.0/DATABASE.md) · [API Protocol](v0.1.0/API.md) · [Agent Runtime](v0.1.0/RUNTIME.md) | [安全設計](../SECURITY.md) · [開發指南](../CONTRIBUTING.md) · [Agent 指引](../AGENTS.md) |

[公司資料匯出、匯入、備份與遷移](v0.1.0/PORTABILITY.md) 說明整間公司的資料範圍、還原與跨機交接設計。

## 全產品主題文件

- [桌面架構與開源核心](platform.md) 說明 Rust 與 TypeScript 分工、三平台支援目標、自適應資源管理及商業功能分界提案。
- [Arch 自主開發與維護](self-maintenance.md) 說明內部研發、隔離驗證、獨立監察與 Owner 發布權。
- [混合工作環境與人機協作](workspaces.md) 說明工作區配置、結對開發與依任務選擇開發方法。
- [動態通訊與跨部門會議](communication.md) 說明部門與專案通訊、Owner 直接對話和臨時召集。
- [動態上下文管理](context.md) 說明 Token 預算、快取、分支及恢復，並銜接 [GraphRAG 與本地 Embedding](memory.md)。
- [混合記憶架構](memory.md) 說明摘要、歷史檢索、知識圖譜與記憶強度如何協作。
- [獨立監察部門](oversight.md) 直屬 Owner，監察總經理及所有營運部門。
- [Planning Engine](v0.1.0/PLANNING.md) 說明分層委派、任務依賴、模板重用與局部重規劃。
- [成果驗證設計](v0.1.0/VERIFICATION.md) 說明完成條件、證據、獨立複核與產品驗收。
- [工具執行設計](v0.1.0/TOOLS.md) 涵蓋原生工具、檔案、Shell、瀏覽器、桌面、MCP、Sandbox 與授權。
- [Agent Harness 架構與執行提案](v0.1.0/HARNESS.md) 說明六個執行模組、模型呼叫上限、驗證與故障恢復。
- [模型分配與決策紀錄](decisions.md) 說明總經理如何選用模型，以及使用者如何查閱全部決策與驗收產品。
- [公司內部能力資產管理](capabilities.md) 說明公司集中管理與部門自治、跨部門重用、版本授權、研發成效與撤銷追蹤。
- [公司營運與自主優化](autonomy.md) 說明 Owner 提案、分層目標、營運報告與內部改善。
- [員工績效與能力成長](performance.md) 說明品質與成本、派工、培訓及人事異動。
- [自主培養與能力傳承](training.md) 說明新成員如何入職、補足能力缺口與交接技能。
- [單一公司、多專案與混合部署](projects.md) 說明部門模板、總經理調度及跨專案派任。
- [Studio 介面設計](UI_DESIGN.md) 整理 Arch 的品牌方向與公司總覽、開發、驗收之間的操作流程。
- [IDE 式工作台](workbench.md) 說明如何透過介面新增 Skill、連接 MCP Server 與管理授權。
- [組織與學習](organization.md) 記錄混合型自主組織的方向，以及如何驗證跨部門學習成效。
- [架構草案](architecture.md) 說明組織、任務、通訊、上下文與權限如何一起運作。
- [開發與驗證計畫](roadmap.md) 整理五個角色的 MVP、技術選項、評估方法與待決問題。

## 命名紀錄

暫沿用 repo 名稱 Arch。先前提議的 **A.R.C.H.** 可展開為 *Autonomous Role-based Collaborative Hierarchy*，呼應自主運作、角色分工與階層協作。正式名稱與英文全稱仍待確認。

其他候選包括 Arbor（組織樹與成長）、Synarch（共同治理）、Arvora（樹的品牌意象）、Mycelia（知識網絡）及 Strata（分層架構）。選名時考量發音、CLI 指令與品牌延伸。尚未查核同名專案、套件、網域與商標。
