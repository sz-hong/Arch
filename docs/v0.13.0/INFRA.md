# Stage 43　雲端基礎設施

在「開發工作區 → 雲端規劃 → 基礎設施」選擇已列入部署決策的服務。預設本機演練，不會讀取憑證或連線。官方使用說明可展開並複製網址，Studio 不載入外部頁面。這版以本機規則產生請求和解析平台狀態，不呼叫模型。

![合成專案的資源、作業紀錄與 Vercel 費用](images/infra.png)

## 建立第一套環境

1. 在開始開發前，先用[雲端規劃](CLOUD.md)或[自訂部署環境](DEPLOYMENT.md)確認各層平台並設定預算。部署決策與程式碼分別寫入 Git。建立資源前至少要有一筆程式提交。
2. 先在「本機演練」選擇資料庫，按「預覽請求」。核對 HTTP 方法、目的地、參數、環境與已填報金額，按「執行演練」。可繼續測試後端、前端與費用。合成結果不會讓連線模式取得資源或通過相依服務驗收。
3. 真實操作時，先到平台核對工作區、方案、區域、費用和配額。切到「連線模式」，輸入帳戶 ID，展開「在本機鑰匙圈管理憑證」。終端機指令由本案產生，Token 僅在隱藏提示中輸入。替換憑證可重新綁定，移除本機副本後仍須另到供應商撤銷。
4. 逐次核對預覽。真實建立、部署和回復都需要輸入畫面上的動作、環境與資源名。先確認平台提供的服務，再到「服務與費用」填報狀態及累計支出。實際建立與更新要求已配置正的月費上限、手動填報未超支，且本次提交的前置服務都已驗收。未使用的層可在規劃時選 none。
5. 若請求逾時、中斷或無法解析，先到平台查找預覽中的資源名與部署紀錄。平台可能已接受請求。Core 不重送寫入。若平台僅回傳排隊通知而沒有部署 ID，須到平台核對。資源刪除、帳戶移轉、重新認領或停用計費均需在平台處理。

### 官方資料與支援範圍

| 服務 | Arch 可執行的操作 | 平台限制與官方說明 |
| --- | --- | --- |
| Render Postgres | 建立及查詢。預設 Oregon、PostgreSQL 16、0.1c-256mb，空 IP 允許清單 | [建立資料庫](https://api-docs.render.com/reference/create-postgres)、[私有網路](https://render.com/docs/private-network)。請配合同工作區和區域的服務，自行安排連線、備份及遷移。此規格可能收費 |
| Render Web Service | 建立映像服務、更新、查詢指定部署、重新部署上次可用的映像。Oregon、Starter、健康檢查路徑 /health，關閉自動跟隨映像更新 | [建立服務](https://api-docs.render.com/reference/create-service)、[映像部署](https://render.com/docs/deploying-an-image)、[觸發部署](https://api-docs.render.com/reference/create-deploy)。限公開 docker.io/組織/映像@sha256: 加 64 位小寫十六進位字元。更新只能換摘要，回復需原映像仍可取得。建立時會啟動公開服務 |
| Cloudflare Pages | 建立 Direct Upload 專案、查詢正式部署、回復到先前觀察過的成功正式部署 | [Direct Upload](https://developers.cloudflare.com/pages/get-started/direct-upload/) 建立後無法切換為 Git 整合。正式分支 main，檔案上傳由平台處理。需 Git 整合請勿使用這個建立選項。[回復](https://developers.cloudflare.com/pages/configuration/rollbacks/)不接受預覽或已刪除版本 |
| Vercel | 建立獨立專案、查詢最近部署、讀取當月可歸屬費用 | [建立專案](https://vercel.com/docs/rest-api/projects/create-a-new-project)。將傳回的 prj_ ID 用於[發布中心](RELEASE.md)，沿用送審、合併與 CI 檢查、靜態發布及健康檢查。發布憑證另綁，回復前核對[官方限制](https://vercel.com/docs/deployments/rollback-production-deployment) |

表中規格是 Arch 選定的初始值。若需要其他區域、規格或 Git 整合，可下載 Stage 42 設定包後在平台調整。其他平台仍走設定包或手動填報。建立應用時只設定非機密的 ARCH_ENVIRONMENT。映像需由受信任的建置流程產出，Owner 應核對摘要與來源提交的關係。Core 不建置容器，也沒有驗證容器供應鏈證明。資料庫密碼、模型金鑰等機密請使用平台的機密管理。

### 帳戶與憑證

| 平台參數 | 帳戶 ID | 使用的權限 |
| --- | --- | --- |
| render | tea- 或 usr- 開頭的 workspace ID | [Render API](https://render.com/docs/api) 的資料庫或服務建立與查詢，更新時須能部署 |
| cloudflare | 32 位十六進位 account ID | 限指定帳戶的 [Pages API](https://developers.cloudflare.com/api/pages/methods/create/) 讀取或編輯 |
| vercel | team_ 開頭的團隊 ID | 對應團隊的專案權限。查費用另需[帳務讀取資格](https://vercel.com/docs/rest-api/billing/list-focus-billing-charges) |

```sh
arch-core --bind-cloud-key PROJECT ENV PROVIDER ACCOUNT_ID
arch-core --forget-cloud-key PROJECT ENV PROVIDER ACCOUNT_ID
```

PROJECT 是本機專案 UUID。ENV 為 development、staging 或 production。即使同一個帳戶也要按專案和環境分別綁定。資源名由專案、服務層和平台推導，另加環境名。相同環境重訂預算時沿用已建立的資源。換平台會看到該平台自己的紀錄，原服務仍可能收費。識別碼與公開映像路徑會留在本機，不能在這些欄位貼上機密。

### 監控與帳單

- 「重新整理」讀取本機紀錄。「查詢狀態」需經預覽後才聯絡平台。若建立或更新回報建置中，Core 保存 ID 後會自動查詢一次。可選「DevOps 追蹤建置」交給本案有效派任，建置中每隔 5 秒再查一次，共最多 3 次。每次都重查派任及總經理的監察限制。這是限定次數的規則作業，沒有常駐監控或自動切換流量。
- 狀態欄顯示最近一次作業結果。平台顯示可用時仍應測試實際應用程式。Vercel 查最近部署，可能是預覽版。Cloudflare 查正式部署。監察中心能檢視核准摘要、模式、資源、Git 及結果，並追蹤失敗、中斷或無法確認的狀態。
- [Vercel FOCUS 費用](https://vercel.com/docs/rest-api/billing/list-focus-billing-charges)按團隊取得 JSONL。查詢範圍為 UTC 月初至次日零時，不含終點。供應商以洛杉磯當地午夜按日彙整，可能有時差、入帳延遲及月界差異。Core 比對 SubAccountId 與 Tags.ProjectId，僅加總符合的 USD BilledCost，含負數調整，最後四捨五入至美分。月底推估依累計額除以當月已過日數（含當日），乘以全月天數。
- 無對應列、非美元、超出 4 MiB 或解析失敗時不採用新讀值。若曾同步成功，保留上次的月份和金額。共用支出與無專案標籤的費用不會分攤。自動同步結果僅供比對，預算檢查依然使用 Owner 填報的環境總額。Render 和 Cloudflare 支出由 Owner 填報。

## 協議、儲存與驗證

| 方法 | 參數與結果 |
| --- | --- |
| infra.status | project_id 取得當前部署、Git HEAD、DevOps、各層兩種模式的最新狀態及最近 20 筆作業 |
| infra.preview | [Request](../../crates/runtime/src/infra.rs) 包含 project_id、deployment、head、service、revision、mode、account、action、image。mode 為 simulate 或 live。演練的 account 與不適用的 image 填空字串。action 可用 create、check、watch、deploy、rollback 或 billing |
| infra.apply | 原 request 加上 approval 和 confirmation。核准摘要涵蓋目的地、操作、版本、資源、費用、適用的派任及期間。連線模式回傳 pending 收據，用 infra.status 查結果。同一請求 ID 重放只取回原收據 |

[主庫 v27](../../crates/adapters/src/infra.sql) 新增唯增的 infra_log。升級前停妥 Core，[備份整個 Arch 資料目錄](../v0.1.0/PORTABILITY.md)。回退須還原備份。恢復備份後請先核對遠端資源，還原本機狀態不會撤銷雲端變更。

[供應商介面](../../crates/adapters/src/postgres/infra/provider.rs)限制目的地、請求和可保存欄位。[整合測試](../../scripts/check_infra.py)使用臨時 PostgreSQL、Git、合成回應與不可用的鑰匙圈。可指定官方 OpenAPI 檔案做離線格式檢查，見[測試說明](../../CONTRIBUTING.md)。尚未以真實帳戶測試建立、發布、回復或費用同步。
