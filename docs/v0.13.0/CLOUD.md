# Stage 42　跨部門部署決策、設定包與服務驗收

> [Stage 43 基礎設施](INFRA.md)已提供部分平台的連線操作與官方使用說明。本頁的手動驗收與費用流程仍為發布門檻。

Owner 進入「開發工作區 → 雲端規劃」後，可以在第一筆程式提交前比較平台、召集員工會審，並把選定架構和預算記錄到專案 Git。原有的[自訂部署環境](DEPLOYMENT.md)仍可直接使用。兩條路徑都需 Owner 確認環境才能開始開發。

![雲端方案比較及費用估算](images/cloud-plan.png)

## 比較方案

總經理採用可重現的本機規則，無須模型推理或雲端憑證。首次進入會從專案最近一筆未取消計畫的目標與 Git 檔名推測需求。例如 shop.json 或 backend.json 會提示全端，eas.json 提示行動端，計畫提到 LLM 則提示模型服務。比對只提供起點，不會送出目標原文。請依實際架構選定靜態、全端、全端加 AI、全端加 App 或五層全開。現有部署會優先沿用既有方案。

| 方案 | 靜態前端 | 常駐 HTTP 後端 | 資料庫 | 選配模型 |
| --- | --- | --- | --- | --- |
| Render + Vercel | Vercel | Render Web Service | Render Postgres | OpenAI API |
| Cloudflare + Render | Cloudflare Pages | Render Web Service | Neon Postgres | Cloudflare Workers AI |
| Google Cloud | Firebase Hosting | Cloud Run | Cloud SQL PostgreSQL | Vertex AI |
| AWS | Amplify | ECS | RDS PostgreSQL | Bedrock |

選擇 App 時另含 Expo EAS。靜態方案只使用前端。服務組合、延遲風險與容量建議是[內建假設](../../crates/runtime/src/cloud.rs)，沒有量測供應商效能、配額、可用區域或即時價格。需要 Serverless、自選資料庫、非靜態前端或其他架構時可走自訂設定。

1. 選擇環境、需求與每月上限。切換需求或環境會清除尚未核准的報價。
2. 為每個想比較的方案輸入各層每月美元估價。請自行納入流量、運算、磁碟、建置分鐘及模型用量。免費項目填 0，未填完整的方案不參與排序。圖中使用合成數字。
3. 總經理從完整且未超出上限的報價推薦總額最低者，同額依表列順序。Owner 可選其他符合預算的方案。準備核准時請核對運維假設與風險。
4. 按「核對部署決策 → 確認方案並記錄至 Git」。Core 重新核對專案、原始碼版本、前次部署決策、派任、方案與會議結果。更動後須重新評估。檔案 deployment.json 保留比較報價、選擇、風險及會審參照。部署規劃不等於正式發布授權。

## 員工會審與獨立監察

新增 DevOps 部與財務部模板。DevOps 追蹤復原與交付可靠性，財務檢查預估與實際帳單差異。兩者都沿用既有的專案派任與角色權限，沒有雲端操作權。

- **本機評估**可直接交給 Owner 決策，畫面會標明未經員工會審。
- **召集部署會審**需本案有工程、DevOps、財務各一名有效派任。優先主管，同職級按派任識別碼選定。總經理不得處於凍結狀態。會議議程只帶選定方案、需求類型、各層估價、上限與提案摘要。召集不會觸發模型。請到「協作與會議」使用原有的收集意見、外送預覽及裁決流程。Mock 意見只供演練。
- 回雲端規劃按「更新會審」。已召集的該份方案需採納後再由 Owner 確認。若人員換派、意見遭退回或未裁決而逾期，可重新召集。會議期限 24 小時。變更報價或需求是新提案，不沿用原裁決。此機制未強制所有專案開會。
- **獨立監察**在會議外檢查事件，避免把監察部門當成總經理下屬或一般受邀員工。監察中心可以追查召集、部署確認、填報及預算風險。會議意見仍保留在原協作範圍。

## 設定交接

核准後進入「雲端規劃 → 下載部署設定包」。ZIP 內含 arch-plan.json、README.md 及適用的設定草稿。產生前核對目前部署提交與 Git HEAD。尚未寫程式時來源提交為空。請將草稿連同受審查的原始碼納入產品版本庫，經供應商端驗證與授權後才套用。

| 目標 | 設定檔與待確認事項 |
| --- | --- |
| Render | render.yaml 依環境分組。後端預期 backend/Dockerfile、PORT 與 /health。自動部署預設關閉。搭配 Render Postgres 使用 fromDatabase 及空 IP 允許清單，需同區域同工作區。新資源可能預設收費，先核對名稱、地區、規格及連線方式 |
| Cloudflare Pages、Vercel | wrangler.jsonc 或 vercel.json，預期 public/ 已建置完成 |
| Google Cloud | firebase.json、cloud-run.json。替換容器映像摘要，另配 IAM、Secret Manager、資料庫連線及擴縮上限 |
| AWS | amplify.yml、ecs-service.json。CloudFormation 需既有 ECS 叢集、Fargate 任務、私有子網及安全群組，另配入口、權限、RDS 與健康檢查 |
| Expo | eas.json，預備環境對應 preview，正式採 store。另備 App 原始碼、簽章及商店設定 |

設定包不含應用程式、資料庫內容或任何金鑰。沒有設定檔的目標只列入清單，包含模型與多數資料庫。平台登入、建立資源、實際遷移、綁定網域、流量切換與跨雲自動回滾未接入此流程。現有[發布中心](RELEASE.md)可另外啟動 Vercel 靜態部署。Render 草稿通過[官方結構驗證](https://render.com/schema/render.yaml.json)，尚未進行真實帳戶部署。其他設定只做本機匯出及結構檢查。

## 服務與費用

![逐層驗收、費用與預算警示](images/cloud-cost.png)

在供應商端檢查後，Owner 選擇服務，填入狀態及本月累計支出。狀態由 Owner 回報，沒有主動探測遠端服務或同步帳單。請先驗證資料庫及模型，再驗收依賴它們的後端，最後驗收前端與行動端。上游發生異常或回到待驗收時，下游須在上游恢復後重新驗收。程式提交或部署決策變動會使舊驗收失效。

- 費用以 UTC 月份、專案、環境、服務層及供應商分開計算。每次輸入本月累計值，最新值取代同一項的已填報金額，保留舊紀錄。多個同類資源請先合計。更換部署決策保留相同環境的當月支出，舊方案中已停用的供應商仍計入總額。
- 進入 80% 預警或超支區間時建立監察事件。服務異常亦會列入警示。未填報的費用不列入總額。上限只約束 Arch 的新發布，無法阻止供應商繼續收費。
- 對照核准方案，發布中心在新部署前檢查前端的前置服務。已回報的環境支出超過部署預算也會阻擋新發布。健康檢查與復原仍可操作。自訂路徑維持原本的依賴規則。

## 協議與資料

[請求型別](../../crates/runtime/src/cloud.rs)採整數美分。[Core](../../crates/adapters/src/postgres/cloud.rs)只接受固定欄位，不提供任意網址、指令、憑證或指定會議成員。

| 方法 | 內容 |
| --- | --- |
| cloud.status | project_id 取得需求提示、最近會議提案、目前部署、各層驗收、當月費用與警示 |
| cloud.compare | project_id、head、previous、environment、workload、limit、quotes。四筆報價依表列順序，每筆可為 null 或前端、行動端、後端、資料庫、模型五個美分值，未用的服務填 0 |
| cloud.convene、cloud.approve | 傳入原 request、從 0 起算的 option，以及該選項回傳的 approval。召集後重新查詢才能取得最新核准值 |
| cloud.record | project_id、deployment、head、revision、period、service、status、spent。狀態為 pending、ready 或 failed |
| cloud.export | project_id、deployment、head 取得供 Studio 生成 ZIP 的服務清單 |

[主庫 v26](../../crates/adapters/src/cloud.sql)新增 ws_deployment.assessment、cloud_review 及 cloud_observation。先停妥 Core，再[備份整個 Arch 資料目錄](../v0.1.0/PORTABILITY.md)。舊部署不會自動補造報價、會議或健康結果。回退須還原升級前的備份。
