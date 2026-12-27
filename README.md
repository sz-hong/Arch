# Arch

Arch 是一套讓 AI 團隊共同探索市場、研發技術、開發與推廣產品的多 Agent 系統。使用者向總經理提出目標，總經理在授權範圍內組建與調整團隊。核心成員保留長期身分，臨時成員依任務加入。

> 已有 [v0.1.0 工程骨架](docs/v0.1.0/ENGINEERING.md)、背景 Core、經身分驗證的本機握手及受管 PostgreSQL 專案與對話儲存。[Arch Studio](docs/v0.1.0/STUDIO.md) 與原生 CLI 支援免費 Mock、計費模擬與 [Chat Completions 與 Responses 文字串流 HTTPS 端點](docs/v0.1.0/STUDIO.md)，可預留公司月預算、核對用量、按主機負載調度、取消及重播事件。參閱[建置步驟](CONTRIBUTING.md)。正式 Agent 執行引擎尚未完成。

## v0.13.0 開發進度

[v1.0 發布清單](docs/V1.md)依原定功能與驗收證據追蹤。目前仍在系統整合階段。

**Stage 47　[開發前確認版本](docs/v0.13.0/DEPLOYMENT.md#版本目標)** 手動及雲端方案都須由 Owner 確認優先項目、驗收條件與下一版目標，並記入專案 Git。既有專案需補齊決策才能繼續開發。

**Stage 46　[公司加密備份](docs/v0.13.0/BACKUP.md)** 可在 Linux 手動預覽、匯出、驗證及還原整個受管叢集與專案 Git。已實測同機異目錄還原、暫停與鑰匙圈隔離。跨主機交接待驗。

**Stage 45　[產品驗收](docs/v0.13.0/ACCEPTANCE.md)** 串起計畫、測試、Git 與部署設定。[驗收紀錄](docs/v0.13.0/images/acceptance.png)可追查靜態網站發布，區分本機演練及獨立送審。

[Stage 01–44 技術審核](docs/v0.13.0/AUDIT.md)涵蓋各階段的驗收範圍、模擬限制、跨模組重現案例與下一階段建議。

**Stage 44　[官方技術庫](docs/v0.13.0/OFFICIAL.md)** 可搜尋 Render、Cloudflare 與 Vercel 的[官方技能索引](docs/v0.13.0/images/discovery.png)，按專案部署目標推薦指引。經研發與 QA 的本機規則檢查、[Owner 核准](docs/v0.13.0/images/official.png)後，可將 Arch 指引與來源加入部門記憶，向指定員工派發限時文字 Skill。索引套件未自動安裝。

**Stage 43　[雲端基礎設施](docs/v0.13.0/INFRA.md)** 新增[服務操作與費用畫面](docs/v0.13.0/images/infra.png)，可查閱官方指引、預覽請求、演練或逐次核准 Render、Cloudflare Pages 與 Vercel 作業。含 DevOps 短期追蹤及 Vercel 專案費用推估。已做離線規格和模擬測試，未使用真實雲端帳戶。

**Stage 42　[雲端規劃與服務驗收](docs/v0.13.0/CLOUD.md)** 可在開發前[比較四組架構與報價](docs/v0.13.0/images/cloud-plan.png)，由總經理召集工程、DevOps、財務會審，Owner 核准後寫入 Git。可下載部署設定草稿、[追蹤各層驗收與當月支出](docs/v0.13.0/images/cloud-cost.png)。費用與驗收由 Owner 填報，監察追蹤異常。部分服務可從 Stage 43 基礎設施操作。

**Stage 41　[發布中心](docs/v0.13.0/RELEASE.md)** 支援開發前的服務月費預算、[送審預覽](docs/v0.13.0/images/release.png)、GitHub PR 與 GitLab MR。預設[本機演練](docs/v0.13.0/images/release-history.png)。雲端發布先支援 Vercel 靜態網站，核對合併與 CI 後由 Owner 啟動，並提供健康檢查及回滾。遠端 API 以模擬回應驗證，尚未實測真實帳戶。

**Stage 40　每個專案都使用 Git，開發前先[確認部署環境](docs/v0.13.0/DEPLOYMENT.md)。** Owner 可[分層選擇雲端目標](docs/v0.13.0/images/deployment.png)。選擇會記錄在獨立 Git 分支，並納入工程派送預覽，尚不會部署或收費。

[通用後端](docs/v0.13.0/BACKEND.md)支援模型、關聯與自訂角色。從[遷移審查](docs/v0.13.0/images/backend-plan.png)核准結構和權限後，透過[React 表單](docs/v0.13.0/images/backend.png)試用本機 PostgreSQL CRUD API，並匯出角色可見的 TypeScript 型別。

[Stage 39 全端訂單服務](docs/v0.13.0/ORDERS.md)在「建置與預覽」加入可自訂菜單的本機門市。用兩位[顧客下單](docs/v0.13.0/images/orders.png)，再到[門市後台](docs/v0.13.0/images/order-admin.png)接單與更新狀態。每個專案有獨立 PostgreSQL 資料庫。可匯出固定網頁、Rust API 和遷移，訂單與憑證留在本機。

[Stage 38 前端工作台](docs/v0.13.0/FRONTEND.md)支援 React 元件與本機 TSX 轉譯。可從[咖啡店範例](docs/v0.13.0/images/frontend.png)重播瀏覽器點擊流程、下載 PNG、[即時編輯與試用手機寬度](docs/v0.13.0/images/frontend-mobile.png)。通過測試的 Owner 版本可匯出為 Vite 專案。工作台限受控元件和預先封裝的套件。

[Stage 37 多語言執行與 Web 預覽](docs/v0.13.0/WEB.md)支援 Node.js、TypeScript 與 Python 同步 JSON 函式。Owner 可套用本機驗證過的入口修復，在 Studio [試用訂單網站](docs/v0.13.0/images/web.png)，切換[手機寬度及查看執行紀錄](docs/v0.13.0/images/terminal.png)。限本機固定表單與專案內鎖定的依賴。

[Stage 36 多檔案專案](docs/v0.13.0/PROJECTS.md)可一起測試工作區草稿與多個員工分支，通過後一次提交。從[購物車試算](docs/v0.13.0/images/project.png)開始，試用自己的 Python 模組、雜湊鎖定的本機依賴及 JSON 案例。可在[還原預覽](docs/v0.13.0/images/restore.png)核對整版變更，保留原始歷史。

[Stage 35 工程交付](docs/v0.13.0/DEVELOPMENT.md)可從待驗收的產品計畫建立登入與 Todo 兩個 Python 原型。Owner [核准分工與費用](docs/v0.13.0/images/dispatch.png)後，工程人員分支工作，QA 在本機隔離測試。整批通過才[整合到 Owner 版本](docs/v0.13.0/images/integrated.png)。付費修復及最終驗收仍需 Owner 核准。

[Stage 34 跨部門交付審查](docs/v0.13.0/DELIVERY.md)讓 Owner 在新計畫啟用主管與 QA 的本機規則。總經理彙整[數值分歧](docs/v0.13.0/images/conflict.png)與補件，並記錄[上游版本及分享範圍](docs/v0.13.0/images/handoff.png)。啟用後仍由 Owner 裁決風險、核准付費補件與最終驗收。

**升級前先停妥 Core，[備份整個 Arch 資料目錄](docs/v0.1.0/PORTABILITY.md)，包含 postgres、database.key、managed-v1 與 studio。** 本版將 schema v1 至 v29 升至 v30，回退須還原升級前的備份。

## v0.12.0 開發進度

[Stage 33 自主派送與成本治理](docs/v0.12.0/GOVERNANCE.md)支援[部門預算與當月授權](docs/v0.12.0/images/budget.png)。Owner 在[計畫預覽](docs/v0.12.0/images/clearance.png)核對公開目標與模型範圍後，可讓已授權的市場或研發專員自動派送首輪工作。預設關閉，異常費用與回報模型變更會交由監察追蹤。

[Stage 32 計畫模型路由](docs/v0.12.0/ROUTING.md)支援[逐項派任授權](docs/v0.12.0/images/policy.png)。總經理依任務難度、同類工作紀錄、健康與預留金額選擇模型，Owner 可在[外送預覽](docs/v0.12.0/images/routing.png)查看候選與排除原因。新增 Responses 單一文字訊息串流。預設沿用派任模型，未預授權的工作仍須逐次核准。

## v0.11.0 開發進度

[Stage 30 公司營運中心](docs/v0.11.0/OPERATIONS.md)可[跨專案檢視工作與預算](docs/v0.11.0/images/operations.png)、調整計畫優先順序、暫停派送及[確認同部門改派](docs/v0.11.0/images/transfer.png)。調度採本機規則。Owner 可開啟第二個執行名額，限不同專案和不同員工的計畫工作。

[Stage 31 總經理營運決策](docs/v0.11.0/MANAGEMENT.md)可設定公司目標和[逐案授權](docs/v0.11.0/images/strategy.png)，手動或定期檢視[部門進度與負載](docs/v0.11.0/images/report.png)。同部門自動改派預設關閉，啟用後須通過監察檢查。[預算風險](docs/v0.11.0/images/review.png)交由 Owner 裁決。

**升級前先停妥 Core 並[備份整個 Arch 資料目錄](docs/v0.1.0/PORTABILITY.md)。** 本版將 schema v1 至 v14 升至 v15，回退須還原升級前的備份。

## v0.10.0 開發進度

[Stage 28 自主研發](docs/v0.10.0/AUTONOMY.md)從已結算工作找出重複、費用與品質線索，於本機產生[候選方案](docs/v0.10.0/images/opportunities.png)並驗證保留題。Owner 可逐次核准 API 比較、[檢閱費用與結果](docs/v0.10.0/images/workflow.png)。僅工作指引可部署及回滾，模型、Skill 和本機流程比較只產生建議。

[Stage 29 長期學習](docs/v0.10.0/LEARNING.md)在員工履歷加入[實務趨勢與再培訓追蹤](docs/v0.10.0/images/learning.png)、同類工作配置比較與[Skill 使用複核](docs/v0.10.0/images/skills.png)。Owner 可將驗證後的方法整理到同案部門記憶。

## v0.9.0 開發進度

[Stage 26 員工能力與履歷](docs/v0.9.0/PERFORMANCE.md)新增按派任區分的[能力總覽](docs/v0.9.0/images/profile.png)、工作複核、配置與資產證據、能力關係查詢和再培養建議。員工只能提出配置改善建議，Owner 可[轉交研發](docs/v0.9.0/images/proposal.png)。

[Stage 27 研發實驗](docs/v0.9.0/EXPERIMENTS.md)可由原研發收件派任[建立工作指引分支](docs/v0.9.0/images/experiment-draft.png)。Owner 逐次核准對照測試、[查看品質與費用](docs/v0.9.0/images/experiment-comparison.png)、部署及逐版回滾。實驗限同一模型的文字指引。

## v0.8.0 開發進度

[Stage 24 研發部自主改善](docs/v0.8.0/RESEARCH.md)從已結算工作辨識重複輸入格式，有同案研發與獨立 QA 派任時自動進行[隔離驗證](docs/v0.8.0/images/trial.png)。Owner 可在「研發與能力資產」比較費用與測試證據、核准[本機執行](docs/v0.8.0/images/asset.png)、停用及重測。首版限庫存、加總與兩種報價格式。一般 Skill 建議待人工評估。

[Stage 25 成員培養與能力傳承](docs/v0.8.0/TRAINING.md)讓 Owner 將已採用的版本發布到同案部門。新舊成員自動排入[隔離考核](docs/v0.8.0/images/training.png)，通過後逐人核准[本機使用](docs/v0.8.0/images/handover.png)。考核只驗證本機能力重現，未評估模型熟練度。

## v0.7.0 開發進度

[Stage 23 獨立監察與決策中心](docs/v0.7.0/OVERSIGHT.md)已接入 Core 和 Studio。Owner 可以跨專案查核總經理與員工的決策、[追蹤改善](docs/v0.7.0/images/review.png)、暫停排程及[凍結身分](docs/v0.7.0/images/freeze.png)。監察規則無須呼叫模型。多步模型反覆越權時的自動凍結預設關閉。

## v0.6.0 開發進度

[Stage 21 開發工作區](docs/v0.6.0/WORKSPACE.md)支援在 Studio 編輯文字檔、指定員工修改選取片段、查看 Git 差異和三方整合結果。限 Linux 與 Arch 管理的本機副本。可查看[編輯畫面](docs/v0.6.0/images/editor.png)及[差異審查](docs/v0.6.0/images/diff.png)。

[Stage 22 受控建置與互動預覽](docs/v0.6.0/BUILD.md)支援 Linux x86_64 記憶體內編譯及測試兩個 Python 範例。Owner 可查看[失敗報告與修復入口](docs/v0.6.0/images/repair.png)、操作[登入](docs/v0.6.0/images/login.png)與 [Todo 清單](docs/v0.6.0/images/todo.png)，並將測試結果連結到五角色產品計畫。

## v0.5.0 開發進度

[Stage 19 任務規劃與驗收](docs/v0.5.0/PLANNING.md)已接入 Core 與 Studio。Owner 可在專案內預覽總經理的五角色分工、檢查模型派送費用、追蹤相依工作、局部退回或改派，最後逐版驗收。規劃採固定模板，免費 Mock 可試跑流程。

[Stage 20 協作與會議](docs/v0.5.0/COLLABORATION.md)支援同案員工直接問答、跨部門請求、指定員工獨立提交意見、跨案摘要、決議追蹤及監察申訴。

## v0.4.0 開發進度

[Stage 18 組織與員工](docs/v0.4.0/ORGANIZATION.md)已接入 Core 與 Studio。Owner 可使用七種模板建立營運團隊，讓總經理依規則配置職務與模型，直接與員工對話，查閱調職、撤權和任務紀錄。獨立監察目前提供唯讀查核。此階段引入 schema v2。

## v0.3.0 開發進度

[Stage 15 知識圖譜與記憶](docs/v0.3.0/MEMORY.md)已接入本機 Core。Owner 可透過 CLI 發布經驗、查詢證據關係、修訂與撤權，並指定本機模擬任務可讀的來源。預設使用 PostgreSQL 文字與圖譜查詢。Linux x86_64 可選用 pgvector 和獨立 ONNX Runtime Worker，Stage 15 以合成模型驗證。

[Stage 16 本機 BGE-M3 與繁中檢索驗收](docs/v0.3.0/BGE-M3.md)已實測 INT8 與 FP16。CLI 可查索引進度、補建當前版本缺少的向量。兩種精度在十題繁中改寫中都於前三筆命中九題，INT8 的 Worker 尖峰 RSS 約少 64%。

[Stage 17 Studio 知識與記憶](docs/v0.3.0/STUDIO.md)可瀏覽公司、專案與私有記憶，沿證據圖譜查核衝突，編輯版本、撤銷與引用至本機任務。可切換預先設定的向量模型，觀察索引進度與 Worker 記憶體用量。

## v0.2.0 開發進度

[Stage 08 工具執行引擎](docs/v0.2.0/TOOLS.md)已接入原生 Core。Owner 可按專案與對話授權費用試算或文字快照讀取，查閱使用紀錄並撤權。可從桌面工具中心或本機 CLI 管理授權。

[Stage 09 隔離 Worker](docs/v0.2.0/SANDBOX.md)在 Linux x86_64 可依預授權讀取專案內一份指定雜湊的文字檔。限制讀取大小、時間和記憶體，禁止網路及子程序。其他平台停用此能力。

[Stage 10 Skill 目錄](docs/v0.2.0/SKILLS.md)支援從 SKILL.md 安裝固定版本、搜尋摘要、按需讀取與撤銷綁定。可透過[報價複核範例](examples/skills/quote-review/SKILL.md)驗證工具權限與使用紀錄。

[Stage 11 本機 MCP](docs/v0.2.0/MCP.md)支援獨立授權的 Client 和 stdio Server。Linux x86_64 已驗證內建 stdio 試算與本機 HTTP 測試服務，限 `cost.quote`。

[Stage 12 動態上下文](docs/v0.2.0/CONTEXT.md)會按模型視窗選取歷史，去重並折疊重複行。Studio 可回查原文、預覽外送訊息，或只送系統指令與當輪草稿。

[Stage 13 總經理多步執行](docs/v0.2.0/AGENT.md)支援經 Owner 核准的費用試算與後續回答。Core 限制步數、時間、Token 和預算，Studio 可逐步核對模型用量、試算結果與停止原因。

[Stage 14 Studio 工具管理中心](docs/v0.2.0/STUDIO.md)可設定對話授權、安裝與綁定公司 Skill、管理本機 MCP、查閱紀錄及撤權。選擇外部模型後可為下一次任務設定多步執行上限。

## v0.1.0 開發入口

[候選版驗收紀錄](docs/v0.1.0/CANDIDATE.md)彙整 Linux 實測數據、三平台待驗項目及回復步驟。v0.1.0 尚未發布。

[架構與交付缺口盤點](docs/GAPS.md) 區分已決方向、待補契約與實作順序。

**[架構與開發手冊](docs/v0.1.0/README.md)** 整理首版範圍、三平台桌面架構與開發順序。Arch 目前為暫名。首版以一名總經理的完整工作流程為目標，五角色協作的實作進度見 Stage 19。

| 設計與實作 | 驗證與治理 |
| --- | --- |
| [系統架構](docs/v0.1.0/ARCHITECTURE.md) · [Studio](docs/v0.1.0/STUDIO.md) | [版本路線](docs/v0.1.0/ROADMAP.md) · [驗收矩陣](docs/v0.1.0/ACCEPTANCE.md) |
| [資料庫](docs/v0.1.0/DATABASE.md) · [API Protocol](docs/v0.1.0/API.md) · [Agent Runtime](docs/v0.1.0/RUNTIME.md) | [安全設計](SECURITY.md) · [開發指南](CONTRIBUTING.md) · [Agent 指引](AGENTS.md) |

[公司資料匯出、匯入、備份與遷移](docs/v0.1.0/PORTABILITY.md) 說明整間公司的資料範圍、還原與跨機交接設計。

## 全產品主題文件

- [桌面架構與開源核心](docs/platform.md) 說明 Rust 與 TypeScript 分工、三平台支援目標、自適應資源管理及商業功能分界提案。
- [Arch 自主開發與維護](docs/self-maintenance.md) 說明內部研發、隔離驗證、獨立監察與 Owner 發布權。
- [混合工作環境與人機協作](docs/workspaces.md) 說明工作區配置、結對開發與依任務選擇開發方法。
- [動態通訊與跨部門會議](docs/communication.md) 說明部門與專案通訊、Owner 直接對話和臨時召集。
- [動態上下文管理](docs/context.md) 說明 Token 預算、快取、分支及恢復，並銜接 [GraphRAG 與本地 Embedding](docs/memory.md)。
- [混合記憶架構](docs/memory.md) 說明摘要、歷史檢索、知識圖譜與記憶強度如何協作。
- [獨立監察部門](docs/oversight.md) 直屬 Owner，監察總經理及所有營運部門。
- [Planning Engine](docs/v0.1.0/PLANNING.md) 說明分層委派、任務依賴、模板重用與局部重規劃。
- [成果驗證設計](docs/v0.1.0/VERIFICATION.md) 說明完成條件、證據、獨立複核與產品驗收。
- [工具執行設計](docs/v0.1.0/TOOLS.md) 涵蓋原生工具、檔案、Shell、瀏覽器、桌面、MCP、Sandbox 與授權。
- [Agent Harness 架構與執行提案](docs/v0.1.0/HARNESS.md) 說明六個執行模組、模型呼叫上限、驗證與故障恢復。
- [模型分配與決策紀錄](docs/decisions.md) 說明總經理如何選用模型，以及使用者如何查閱全部決策與驗收產品。
- [公司內部能力資產管理](docs/capabilities.md) 說明公司集中管理與部門自治、跨部門重用、版本授權、研發成效與撤銷追蹤。
- [公司營運與自主優化](docs/autonomy.md) 說明 Owner 提案、分層目標、營運報告與內部改善。
- [員工績效與能力成長](docs/performance.md) 說明品質與成本、派工、培訓及人事異動。
- [自主培養與能力傳承](docs/training.md) 說明新成員如何入職、補足能力缺口與交接技能。
- [單一公司、多專案與混合部署](docs/projects.md) 說明部門模板、總經理調度及跨專案派任。
- [Studio 介面設計](docs/UI_DESIGN.md) 整理 Arch 的品牌方向與公司總覽、開發、驗收之間的操作流程。
- [IDE 式工作台](docs/workbench.md) 說明如何透過介面新增 Skill、連接 MCP Server 與管理授權。
- [組織與學習](docs/organization.md) 記錄混合型自主組織的方向，以及如何驗證跨部門學習成效。
- [架構草案](docs/architecture.md) 說明組織、任務、通訊、上下文與權限如何一起運作。
- [開發與驗證計畫](docs/roadmap.md) 整理五個角色的 MVP、技術選項、評估方法與待決問題。

## 命名紀錄

暫沿用 repo 名稱 Arch。先前提議的 **A.R.C.H.** 可展開為 *Autonomous Role-based Collaborative Hierarchy*，呼應自主運作、角色分工與階層協作。正式名稱與英文全稱仍待確認。

其他候選包括 Arbor（組織樹與成長）、Synarch（共同治理）、Arvora（樹的品牌意象）、Mycelia（知識網絡）及 Strata（分層架構）。選名時考量發音、CLI 指令與品牌延伸。尚未查核同名專案、套件、網域與商標。
