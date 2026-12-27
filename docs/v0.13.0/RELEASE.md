# Stage 41　發布中心

[開發前的部署決策](DEPLOYMENT.md)保留在專案 Git。Owner 可先按服務估算月費和設定預算，再從「開發工作區 → 發布中心」選擇要送審的版本。預設是本機演練。選取 GitHub、GitLab 或 Vercel 仍需分別確認外送與發布。

![演練前核對檔案、Git 版本與費用](images/release.png)

> [Stage 42 雲端規劃](CLOUD.md)新增開發前方案比較及會審。使用比較流程核准的方案，在發布前會檢查前置服務驗收。超過當月環境上限會阻擋新發布。

## 第一次演練

1. 建立專案，先確認各服務的環境。勾選「設定每月部署預算」可填各項預估與總上限，例如前端 5、後端 7、資料庫 6，合計每月 18 美元，上限 20 美元。這是示範數字。實際估算請納入流量、儲存、CI 分鐘和模型用量。預算不會查詢帳單或限制供應商扣款。
2. 在工作區建立 public/index.html，寫入 `<h1>Orbit</h1>` 並儲存到 Git。發布中心只讀提交，請先處理草稿。選 Owner 版本並勾選該檔。
3. 保持「本機演練」，按「預覽送審內容」。逐檔核對內容、費用及來源，按「建立演練快照」。快照是沒有父提交的 review/UUID 分支。它只含選取檔案，不會取代工作區版本。
4. 按「核對快照內容」可重新讀取 Git。核准後依次按「模擬發布」與「驗證快照」。演練檢查檔案摘要和靜態入口，不會啟動網站。修改首頁、儲存並重複流程，可演練回滾到上一個不同內容且通過檢查的快照。
5. 正式環境包括演練都要分別輸入畫面上的確認文字。回滾會重新送出舊快照，並再次檢查。它不會變更工作區程式、撤回 Git 合併或還原資料庫。

![發布與健康檢查的歷程](images/release-history.png)

## 遠端送審

使用已存在、有 main 分支的 GitHub.com 或 GitLab.com 版本庫。建議使用專用私人庫，先檢查分支保護、CI、Webhook、公開範圍和自動部署規則。外部系統可能在推送或合併時自行部署或收費。請先關閉會繞過 Owner 核准的外部自動發布。

| 選擇 | 實際效果 |
| --- | --- |
| 本機演練 | 只操作受管 Git 與 PostgreSQL |
| GitHub / GitLab | 確認後以 main 為基底，在新的 arch/UUID 分支寫入 arch/UUID/ 下的選取檔案，建立 PR / MR。沒有推送本機歷史或直接覆寫遠端產品根目錄 |
| 另填 Vercel 專案 ID | 僅限部署設定的前端為 Vercel。送審時先綁定目標，審查通過後由 Owner 另外啟動實際發布 |
| 其他前端、後端、資料庫、模型、行動端 | 記錄平台、預算及 Git 審查。尚無這些服務的部署器 |

每份快照最多 16 個專案文字檔，每檔 32 KiB，合計 128 KiB。Core 重新讀取 Git、檢查敏感內容與衝突標記。掃描不能辨識所有機密，送出前務必人工複核。員工提案必須來自本案、目前部署決策及目前 Owner 基準，尚未被退回或整合，並選入修改檔案。員工的獨立分支可以送審，真正發布前請先在工作區整合，再用 Owner 提交重新送審。

請在遠端完成審查及合併，回 Studio 按「驗證合併並核准」。Core 核對遠端來源分支、提交 SHA、main 目標與合併狀態。不要在遠端改寫送審提交。修改後請建立新快照。退回、重新送審或更換部署決策只影響 Arch 後續操作，不會刪除遠端分支、已傳檔案或關閉 PR / MR。

### 憑證

從 project.list 取得專案 UUID。以下為命令格式，請替換示例值。依所選服務個別綁定，在隱藏提示輸入權杖。GitHub 需選定版本庫的內容與 PR 讀寫、Checks 讀取，GitLab 需能存取該專案提交、MR 和管線的專案 API 權杖。Vercel 需能讀取目標專案、建立及查詢部署。請採用最小權限並定期撤銷。

```sh
arch-core --bind-release-key PROJECT_UUID staging github owner/repo
arch-core --bind-release-key PROJECT_UUID staging gitlab group/repo
arch-core --bind-release-key PROJECT_UUID staging vercel prj_EXAMPLE
arch-core --forget-release-key PROJECT_UUID staging github owner/repo
```

憑證保存在作業系統鑰匙圈，依專案、環境、服務和精確目標分開。刪除本機項目後仍須向供應商撤銷權杖。API 不接受任意主機、權杖、雲端環境變數或部署命令。尚無團隊參數、子群組、自架 Git、應用程式 Secrets 同步或金鑰輪替服務。

## Vercel 靜態網站

- 使用預先建立且憑證可直接存取的專案。開發、預備與正式環境使用不同的 Vercel 專案 ID。同一 ID 在這個 Arch 主庫只可綁定一個專案的一種環境，首次送審即保留，即使遠端連線失敗。切換部署決策會建立獨立歷程，不會沿用舊核准、健康狀態或回滾候選。
- 檔案必須位於 public/，包含非空的 public/index.html。僅接受 ASCII 英數、底線、連字號、點及斜線組成的路徑，副檔名為 html、css、js、svg 或 txt。排除 public/api/ 和 public/middleware.js。送出時移除 public/ 前綴。這條路徑不執行 npm 或編譯 TSX。請先自行備妥靜態輸出。
- 帶 Vercel 的審查另需 CI 證據。GitHub 查來源提交最新的 Check Runs，須有 1 至 100 筆且全數成功。GitLab 查同一 SHA 最新一條 Pipeline，須成功。請配置能測試 arch/UUID/ 內容的受信任 CI。Core 不建立工作流或判斷測試涵蓋範圍。只對合併產生的另一個提交跑測試不會通過。
- Owner 按「發布到 Vercel」後，Core 核對專案 ID，送出核准的 Git 快照。開發與預備使用 Preview，正式指定 production。正式發布可能立即影響流量。記下部署 ID 後自動檢查狀態，排隊或建置中最多再查三次。READY 後對供應商回傳的單層 vercel.app 主機發出無憑證 GET，須為成功回應且首頁位元組與快照一致。需登入、轉址、內容轉換的網站可能無法通過。可稍後重新檢查。
- 回滾只使用同一部署決策、同一版本庫和同一目標最近一次通過檢查的不同快照。檢查失敗不會自動切換正式流量。中斷、超時或回應遺失時先到供應商核對，Core 不會自動重送寫入。

## 本機協議與儲存

[型別](../../crates/runtime/src/release.rs)及[狀態轉換](../../crates/adapters/src/postgres/release.rs)由 Core 控制，只有本機 Owner 介面能操作。金額使用非負整數美分。部署設定可加 budget，含 costs 與 limit。costs 依序為前端、行動端、後端、資料庫、模型，未用的服務填 0。送審採本次上限與部署上限中較低者。

| 方法 | 輸入與結果 |
| --- | --- |
| release.status | project_id，取得目前部署決策、最新狀態及最近 20 筆歷程 |
| release.plan | project_id、head、source、provider、repository、vercel、files、costs、limit。回傳選取檔案全文、估算、相容性及 approval。無外送 |
| release.open | request 為上述參數，approval 綁定該內容、部署提交與目前發布序號。產生獨立快照 |
| release.inspect | project_id、revision，重新核對並顯示當前快照 |
| release.act | project_id、revision、action、confirmation。action 可用 approve、reject、deploy、check、rollback。正式發布與回滾輸入 PRODUCTION、動作和目標快照前八碼，以空格分隔，其餘傳空字串 |

遠端寫入先提交收據與待辦，回傳 pending。使用 release.status 讀取完成結果，重送原請求 ID 只會取得原收據。監察可查 build.release_opened、build.release_action、build.release_finished。資料庫記錄目標、檔名、摘要、估算與動作，檔案內容在 Git。升級主庫至 v25 前，請停止 Core 並共同[備份整個 Arch 資料目錄](../v0.1.0/PORTABILITY.md)。鑰匙圈需另外管理。

目前驗證包含本機演練、模擬供應商協議及缺少憑證的失敗路徑。實際雲端帳戶、費率、真實 CI、公開流量切換與災難復原仍須在獨立測試環境驗收。跨部門會議與自動比價尚未接入發布流程。
