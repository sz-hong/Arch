# Stage 40　專案 Git 與部署環境

每個 Arch 專案都有自己的 Git 版本庫。**開始寫程式、派送工程工作或建置前，Owner 必須先確認部署環境。** 市場研究、需求討論和專案規劃可以先進行。這項設定只記錄要支援的執行環境，不會登入供應商、建立資源、推送 Git 或部署程式。

![Studio 中的跨平台部署決策與 Git 確認](images/deployment.png)

> [Stage 41 發布中心](RELEASE.md)另提供部署預算、遠端 Git 審查與 Vercel 靜態發布。以下描述 Stage 40 的基線。環境設定本身仍不會連線。

> [Stage 42 雲端規劃](CLOUD.md)提供跨部門會審、候選方案與服務驗收。也可繼續自行選擇部署環境。

## 版本目標

Stage 47 將[使用者決策](../roadmap.md)加入現有部署確認。先討論需求與比較雲端方案。進入開發工作區，在部署設定中填入當版優先項目、可驗收條件及下一版目標。雲端會審路徑在「核對部署決策」後填寫。只有 Owner 確認寫入 Git 後才可開始程式編輯、工程派送與建置。無下一版時明寫「暫無下一版」。

- 新專案從 v1.0 開始。修改已確認的版本時會帶入既有決策。切換到下一個主要版本會將原下版目標帶入新的優先項目供修訂，清空驗收條件與再下一版目標，由 Owner 重新確認。
- 手動 deployment.confirm 和 cloud.approve 都可帶入 roadmap，存入部署分支的 deployment.json。文字不會加入發給模型的部署目標。每次確認都產生新的部署修訂，舊版測試不能沿用於產品驗收。
- 舊案升級保留原始分支和資料，不推測歷史決策。若有舊版未完成工程派工，須先取消或核對未完成工作，補齊目標再派送。清單與讀取仍可用。
- 範例為訂單管理系統。v1.0 優先完成下單，確認不同顧客只能看到自己的訂單、顧客不能改狀態。部署選擇 Cloudflare Pages、Render Web Service 和 Render Postgres。範例僅供參考，系統不替其他專案自動填入答案。

## 第一次開發

1. 建立專案。Core 會在 Arch 資料目錄的 studio 下建立獨立的 Git 裸版本庫。現有 Linux 工程環境需要 /usr/bin/git。建庫失敗時不會確認專案建立。
2. 進入「開發工作區」。先選開發、預備上線或正式環境，再逐一選擇各層服務。若不需要某一層，請明確選「不使用」。至少要指定一項服務。
3. 核對右側摘要，按「確認並記錄至 Git」。此時才開放編輯、員工派送、建置與預覽。
4. 需要更換平台時，按「部署環境 · vN」。更動會產生新的部署版本，停止這個專案的本機服務預覽，保留資料與程式碼。工程批次或程式編輯任務執行中請先完成或取消。變更平台不會搬移既有資料。

| 服務 | 可選目標舉例 |
| --- | --- |
| 前端 | Vercel、Cloudflare Pages、Render Static Site、AWS Amplify |
| 行動端 | Expo EAS |
| 後端 | Render Web Service、Google Cloud Run、AWS ECS、AWS Lambda、Cloudflare Workers、Vercel Functions |
| 資料庫 | Render Postgres、Google Cloud SQL PostgreSQL、AWS RDS PostgreSQL、Supabase Postgres、Neon Postgres、Cloudflare D1、MongoDB Atlas |
| 模型服務 | AWS Bedrock、AWS SageMaker、Google Cloud Vertex AI、Cloudflare Workers AI、Hugging Face、OpenAI API、Anthropic API |

模型服務指產品本身會使用的供應商。公司員工的推理模型仍由原有的派任、預算與路由規則決定。選項可跨平台組合，完整清單由 [Core](../../crates/adapters/src/postgres/deployment.rs) 提供。選擇某個平台不代表已驗證該供應商的網路、執行環境、配額、費率或程式相容性。[全端訂單](ORDERS.md)與[通用後端](BACKEND.md)的實測環境是本機 PostgreSQL，需要選後端與 PostgreSQL 目標，其他資料庫目前只支援記錄規劃。

## 版本與權限

- workspace.status 回傳 directory、deployment.options 及 deployment.current。未確認時 current 為 null。
- deployment.confirm 是本機 Owner 操作。傳入 project_id、head、previous 和 targets。head 是目前程式提交，previous 是上次部署提交，首次各用空字串表示尚未有該類提交。targets 必須逐一指定 environment、frontend、mobile、backend、database、model，值取自 options。禁止任意 URL、帳號、金鑰、命令或額外欄位。
- Core 核對兩個版本及封存狀態，確認後將 deployment.json 存入 deployment/UUID 分支，新提交以上一次部署提交為父節點。程式分支不會混入設定檔。PostgreSQL 的 [ws_deployment](../../crates/adapters/src/deployment.sql) 保留決策歷史。workspace.deployment_confirmed 供監察查詢。新程式版本透過 ws_version.deployment_oid 對應當時的決策。
- 未確認的專案會收到 deployment_required。部分欄位漏填、未知選項與全部停用會收到 invalid_deployment。更新衝突會收到 workspace_stale 或 deployment_stale，請重新整理並核對。
- 工程派送和程式編輯的非 Mock 提示會包含這六個設定值。外送前請核對實際提示、模型、來源與費用。部署變更會使先前的派送報價和後端遷移核准失效。
- 每個專案同時保留一組目前目標。此版未管理遠端 Git、CI/CD、雲端憑證、區域、帳單、正式資料遷移或多環境發布。部署供應商選擇不授予 Agent 雲端權限。

## 舊版升級

先停妥 Core，[備份整個 Arch 資料目錄](../v0.1.0/PORTABILITY.md)。主庫 schema v1 至 v23 會升級為 v24。Linux 上會為缺少版本庫紀錄的舊專案補建 Git。既有的版本庫和歷史保留，舊提交不會套用事後的環境選擇。若實際 Git 檔案遺失，請從一致的備份還原。

升級後先為各專案確認環境。舊版已排隊的程式編輯與工程工作在確認前不會開始，已核准的舊提示仍保留當初的內容。如需採用新部署目標，請取消舊派送並重新預覽。回退需還原升級前的備份。
