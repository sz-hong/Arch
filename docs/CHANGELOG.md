# Arch 版本紀錄

[回到 Arch](../README.md) · [發行檔](https://github.com/sz-hong/Arch/releases) · [文件索引](README.md)

## v0.1.0-alpha.2

[Windows 與 macOS 預發行版](https://github.com/sz-hong/Arch/releases/tag/v0.1.0-alpha.2)提供 Windows x64、Apple Silicon 及 Intel Mac 的 ZIP 和校驗檔。內含 Studio 和 Core，Git 與 PostgreSQL 16 需另外安裝。詳見[安裝位置及停止服務的方法](NATIVE.md)。Linux 使用者可使用 alpha.1。

## v0.1.0-alpha.1

[Linux x86_64 預發行版](https://github.com/sz-hong/Arch/releases/tag/v0.1.0-alpha.1)來自提交 `e101dc4`。提供 Arch Core、內嵌桌面介面、單檔啟動器、手動解壓包和校驗檔。已通過本機 Git、PostgreSQL、五個模擬節點與九項訂單測試。尚未驗收實際雲端交付。

## 工程里程碑

以下 v0.1.0 到 v0.13.0 為原始設計與開發文件的編號。可下載版本以 GitHub Releases 的標籤為準。各階段保留當時的範圍與限制。

## v0.13.0 開發進度

[v1.0 發布清單](V1.md)依原定功能與驗收證據追蹤。目前仍在系統整合階段。

**Stage 47　[開發前確認版本](v0.13.0/DEPLOYMENT.md#版本目標)** 手動及雲端方案都須由 Owner 確認優先項目、驗收條件與下一版目標，並記入專案 Git。既有專案需補齊決策才能繼續開發。

**Stage 46　[公司加密備份](v0.13.0/BACKUP.md)** 可在 Linux 手動預覽、匯出、驗證及還原整個受管叢集與專案 Git。已實測同機異目錄還原、暫停與鑰匙圈隔離。跨主機交接待驗。

**Stage 45　[產品驗收](v0.13.0/ACCEPTANCE.md)** 串起計畫、測試、Git 與部署設定。[驗收紀錄](v0.13.0/images/acceptance.png)可追查靜態網站發布，區分本機演練及獨立送審。

[Stage 01–44 技術審核](v0.13.0/AUDIT.md)涵蓋各階段的驗收範圍、模擬限制、跨模組重現案例與下一階段建議。

**Stage 44　[官方技術庫](v0.13.0/OFFICIAL.md)** 可搜尋 Render、Cloudflare 與 Vercel 的[官方技能索引](v0.13.0/images/discovery.png)，按專案部署目標推薦指引。經研發與 QA 的本機規則檢查、[Owner 核准](v0.13.0/images/official.png)後，可將 Arch 指引與來源加入部門記憶，向指定員工派發限時文字 Skill。索引套件未自動安裝。

**Stage 43　[雲端基礎設施](v0.13.0/INFRA.md)** 新增[服務操作與費用畫面](v0.13.0/images/infra.png)，可查閱官方指引、預覽請求、演練或逐次核准 Render、Cloudflare Pages 與 Vercel 作業。含 DevOps 短期追蹤及 Vercel 專案費用推估。已做離線規格和模擬測試，未使用真實雲端帳戶。

**Stage 42　[雲端規劃與服務驗收](v0.13.0/CLOUD.md)** 可在開發前[比較四組架構與報價](v0.13.0/images/cloud-plan.png)，由總經理召集工程、DevOps、財務會審，Owner 核准後寫入 Git。可下載部署設定草稿、[追蹤各層驗收與當月支出](v0.13.0/images/cloud-cost.png)。費用與驗收由 Owner 填報，監察追蹤異常。部分服務可從 Stage 43 基礎設施操作。

**Stage 41　[發布中心](v0.13.0/RELEASE.md)** 支援開發前的服務月費預算、[送審預覽](v0.13.0/images/release.png)、GitHub PR 與 GitLab MR。預設[本機演練](v0.13.0/images/release-history.png)。雲端發布先支援 Vercel 靜態網站，核對合併與 CI 後由 Owner 啟動，並提供健康檢查及回滾。遠端 API 以模擬回應驗證，尚未實測真實帳戶。

**Stage 40　每個專案都使用 Git，開發前先[確認部署環境](v0.13.0/DEPLOYMENT.md)。** Owner 可[分層選擇雲端目標](v0.13.0/images/deployment.png)。選擇會記錄在獨立 Git 分支，並納入工程派送預覽，尚不會部署或收費。

[通用後端](v0.13.0/BACKEND.md)支援模型、關聯與自訂角色。從[遷移審查](v0.13.0/images/backend-plan.png)核准結構和權限後，透過[React 表單](v0.13.0/images/backend.png)試用本機 PostgreSQL CRUD API，並匯出角色可見的 TypeScript 型別。

[Stage 39 全端訂單服務](v0.13.0/ORDERS.md)在「建置與預覽」加入可自訂菜單的本機門市。用兩位[顧客下單](v0.13.0/images/orders.png)，再到[門市後台](v0.13.0/images/order-admin.png)接單與更新狀態。每個專案有獨立 PostgreSQL 資料庫。可匯出固定網頁、Rust API 和遷移，訂單與憑證留在本機。

[Stage 38 前端工作台](v0.13.0/FRONTEND.md)支援 React 元件與本機 TSX 轉譯。可從[咖啡店範例](v0.13.0/images/frontend.png)重播瀏覽器點擊流程、下載 PNG、[即時編輯與試用手機寬度](v0.13.0/images/frontend-mobile.png)。通過測試的 Owner 版本可匯出為 Vite 專案。工作台限受控元件和預先封裝的套件。

[Stage 37 多語言執行與 Web 預覽](v0.13.0/WEB.md)支援 Node.js、TypeScript 與 Python 同步 JSON 函式。Owner 可套用本機驗證過的入口修復，在 Studio [試用訂單網站](v0.13.0/images/web.png)，切換[手機寬度及查看執行紀錄](v0.13.0/images/terminal.png)。限本機固定表單與專案內鎖定的依賴。

[Stage 36 多檔案專案](v0.13.0/PROJECTS.md)可一起測試工作區草稿與多個員工分支，通過後一次提交。從[購物車試算](v0.13.0/images/project.png)開始，試用自己的 Python 模組、雜湊鎖定的本機依賴及 JSON 案例。可在[還原預覽](v0.13.0/images/restore.png)核對整版變更，保留原始歷史。

[Stage 35 工程交付](v0.13.0/DEVELOPMENT.md)可從待驗收的產品計畫建立登入與 Todo 兩個 Python 原型。Owner [核准分工與費用](v0.13.0/images/dispatch.png)後，工程人員分支工作，QA 在本機隔離測試。整批通過才[整合到 Owner 版本](v0.13.0/images/integrated.png)。付費修復及最終驗收仍需 Owner 核准。

[Stage 34 跨部門交付審查](v0.13.0/DELIVERY.md)讓 Owner 在新計畫啟用主管與 QA 的本機規則。總經理彙整[數值分歧](v0.13.0/images/conflict.png)與補件，並記錄[上游版本及分享範圍](v0.13.0/images/handoff.png)。啟用後仍由 Owner 裁決風險、核准付費補件與最終驗收。

**升級前先停妥 Core，[備份整個 Arch 資料目錄](v0.1.0/PORTABILITY.md)，包含 postgres、database.key、managed-v1 與 studio。** 本版將 schema v1 至 v29 升至 v30，回退須還原升級前的備份。

## v0.12.0 開發進度

[Stage 33 自主派送與成本治理](v0.12.0/GOVERNANCE.md)支援[部門預算與當月授權](v0.12.0/images/budget.png)。Owner 在[計畫預覽](v0.12.0/images/clearance.png)核對公開目標與模型範圍後，可讓已授權的市場或研發專員自動派送首輪工作。預設關閉，異常費用與回報模型變更會交由監察追蹤。

[Stage 32 計畫模型路由](v0.12.0/ROUTING.md)支援[逐項派任授權](v0.12.0/images/policy.png)。總經理依任務難度、同類工作紀錄、健康與預留金額選擇模型，Owner 可在[外送預覽](v0.12.0/images/routing.png)查看候選與排除原因。新增 Responses 單一文字訊息串流。預設沿用派任模型，未預授權的工作仍須逐次核准。

## v0.11.0 開發進度

[Stage 30 公司營運中心](v0.11.0/OPERATIONS.md)可[跨專案檢視工作與預算](v0.11.0/images/operations.png)、調整計畫優先順序、暫停派送及[確認同部門改派](v0.11.0/images/transfer.png)。調度採本機規則。Owner 可開啟第二個執行名額，限不同專案和不同員工的計畫工作。

[Stage 31 總經理營運決策](v0.11.0/MANAGEMENT.md)可設定公司目標和[逐案授權](v0.11.0/images/strategy.png)，手動或定期檢視[部門進度與負載](v0.11.0/images/report.png)。同部門自動改派預設關閉，啟用後須通過監察檢查。[預算風險](v0.11.0/images/review.png)交由 Owner 裁決。

**升級前先停妥 Core 並[備份整個 Arch 資料目錄](v0.1.0/PORTABILITY.md)。** 本版將 schema v1 至 v14 升至 v15，回退須還原升級前的備份。

## v0.10.0 開發進度

[Stage 28 自主研發](v0.10.0/AUTONOMY.md)從已結算工作找出重複、費用與品質線索，於本機產生[候選方案](v0.10.0/images/opportunities.png)並驗證保留題。Owner 可逐次核准 API 比較、[檢閱費用與結果](v0.10.0/images/workflow.png)。僅工作指引可部署及回滾，模型、Skill 和本機流程比較只產生建議。

[Stage 29 長期學習](v0.10.0/LEARNING.md)在員工履歷加入[實務趨勢與再培訓追蹤](v0.10.0/images/learning.png)、同類工作配置比較與[Skill 使用複核](v0.10.0/images/skills.png)。Owner 可將驗證後的方法整理到同案部門記憶。

## v0.9.0 開發進度

[Stage 26 員工能力與履歷](v0.9.0/PERFORMANCE.md)新增按派任區分的[能力總覽](v0.9.0/images/profile.png)、工作複核、配置與資產證據、能力關係查詢和再培養建議。員工只能提出配置改善建議，Owner 可[轉交研發](v0.9.0/images/proposal.png)。

[Stage 27 研發實驗](v0.9.0/EXPERIMENTS.md)可由原研發收件派任[建立工作指引分支](v0.9.0/images/experiment-draft.png)。Owner 逐次核准對照測試、[查看品質與費用](v0.9.0/images/experiment-comparison.png)、部署及逐版回滾。實驗限同一模型的文字指引。

## v0.8.0 開發進度

[Stage 24 研發部自主改善](v0.8.0/RESEARCH.md)從已結算工作辨識重複輸入格式，有同案研發與獨立 QA 派任時自動進行[隔離驗證](v0.8.0/images/trial.png)。Owner 可在「研發與能力資產」比較費用與測試證據、核准[本機執行](v0.8.0/images/asset.png)、停用及重測。首版限庫存、加總與兩種報價格式。一般 Skill 建議待人工評估。

[Stage 25 成員培養與能力傳承](v0.8.0/TRAINING.md)讓 Owner 將已採用的版本發布到同案部門。新舊成員自動排入[隔離考核](v0.8.0/images/training.png)，通過後逐人核准[本機使用](v0.8.0/images/handover.png)。考核只驗證本機能力重現，未評估模型熟練度。

## v0.7.0 開發進度

[Stage 23 獨立監察與決策中心](v0.7.0/OVERSIGHT.md)已接入 Core 和 Studio。Owner 可以跨專案查核總經理與員工的決策、[追蹤改善](v0.7.0/images/review.png)、暫停排程及[凍結身分](v0.7.0/images/freeze.png)。監察規則無須呼叫模型。多步模型反覆越權時的自動凍結預設關閉。

## v0.6.0 開發進度

[Stage 21 開發工作區](v0.6.0/WORKSPACE.md)支援在 Studio 編輯文字檔、指定員工修改選取片段、查看 Git 差異和三方整合結果。限 Linux 與 Arch 管理的本機副本。可查看[編輯畫面](v0.6.0/images/editor.png)及[差異審查](v0.6.0/images/diff.png)。

[Stage 22 受控建置與互動預覽](v0.6.0/BUILD.md)支援 Linux x86_64 記憶體內編譯及測試兩個 Python 範例。Owner 可查看[失敗報告與修復入口](v0.6.0/images/repair.png)、操作[登入](v0.6.0/images/login.png)與 [Todo 清單](v0.6.0/images/todo.png)，並將測試結果連結到五角色產品計畫。

## v0.5.0 開發進度

[Stage 19 任務規劃與驗收](v0.5.0/PLANNING.md)已接入 Core 與 Studio。Owner 可在專案內預覽總經理的五角色分工、檢查模型派送費用、追蹤相依工作、局部退回或改派，最後逐版驗收。規劃採固定模板，免費 Mock 可試跑流程。

[Stage 20 協作與會議](v0.5.0/COLLABORATION.md)支援同案員工直接問答、跨部門請求、指定員工獨立提交意見、跨案摘要、決議追蹤及監察申訴。

## v0.4.0 開發進度

[Stage 18 組織與員工](v0.4.0/ORGANIZATION.md)已接入 Core 與 Studio。Owner 可使用七種模板建立營運團隊，讓總經理依規則配置職務與模型，直接與員工對話，查閱調職、撤權和任務紀錄。獨立監察目前提供唯讀查核。此階段引入 schema v2。

## v0.3.0 開發進度

[Stage 15 知識圖譜與記憶](v0.3.0/MEMORY.md)已接入本機 Core。Owner 可透過 CLI 發布經驗、查詢證據關係、修訂與撤權，並指定本機模擬任務可讀的來源。預設使用 PostgreSQL 文字與圖譜查詢。Linux x86_64 可選用 pgvector 和獨立 ONNX Runtime Worker，Stage 15 以合成模型驗證。

[Stage 16 本機 BGE-M3 與繁中檢索驗收](v0.3.0/BGE-M3.md)已實測 INT8 與 FP16。CLI 可查索引進度、補建當前版本缺少的向量。兩種精度在十題繁中改寫中都於前三筆命中九題，INT8 的 Worker 尖峰 RSS 約少 64%。

[Stage 17 Studio 知識與記憶](v0.3.0/STUDIO.md)可瀏覽公司、專案與私有記憶，沿證據圖譜查核衝突，編輯版本、撤銷與引用至本機任務。可切換預先設定的向量模型，觀察索引進度與 Worker 記憶體用量。

## v0.2.0 開發進度

[Stage 08 工具執行引擎](v0.2.0/TOOLS.md)已接入原生 Core。Owner 可按專案與對話授權費用試算或文字快照讀取，查閱使用紀錄並撤權。可從桌面工具中心或本機 CLI 管理授權。

[Stage 09 隔離 Worker](v0.2.0/SANDBOX.md)在 Linux x86_64 可依預授權讀取專案內一份指定雜湊的文字檔。限制讀取大小、時間和記憶體，禁止網路及子程序。其他平台停用此能力。

[Stage 10 Skill 目錄](v0.2.0/SKILLS.md)支援從 SKILL.md 安裝固定版本、搜尋摘要、按需讀取與撤銷綁定。可透過[報價複核範例](../examples/skills/quote-review/SKILL.md)驗證工具權限與使用紀錄。

[Stage 11 本機 MCP](v0.2.0/MCP.md)支援獨立授權的 Client 和 stdio Server。Linux x86_64 已驗證內建 stdio 試算與本機 HTTP 測試服務，限 `cost.quote`。

[Stage 12 動態上下文](v0.2.0/CONTEXT.md)會按模型視窗選取歷史，去重並折疊重複行。Studio 可回查原文、預覽外送訊息，或只送系統指令與當輪草稿。

[Stage 13 總經理多步執行](v0.2.0/AGENT.md)支援經 Owner 核准的費用試算與後續回答。Core 限制步數、時間、Token 和預算，Studio 可逐步核對模型用量、試算結果與停止原因。

[Stage 14 Studio 工具管理中心](v0.2.0/STUDIO.md)可設定對話授權、安裝與綁定公司 Skill、管理本機 MCP、查閱紀錄及撤權。選擇外部模型後可為下一次任務設定多步執行上限。

## v0.1.0 工程骨架

建立 [Core 與 Studio 工程骨架](v0.1.0/ENGINEERING.md)、本機握手及受管 PostgreSQL 儲存。[開發入口](README.md)收錄架構、協議、執行環境與驗收文件。
