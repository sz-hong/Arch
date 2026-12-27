# Stage 44　官方技術庫

在「研發與能力資產」選擇專案，按「官方技術庫」。第一次開啟即可搜尋本機目錄。已在 [Git 確認部署目標](DEPLOYMENT.md)的專案會優先列出對應平台。沒有部署決策也能查資料。搜尋、排序、檢查與派發都採用固定規則，無須模型推理。

![工作指引、收件人與核准預覽](images/official.png)

## 兩種資料各有什麼用途

**工作指引**包含九份 Arch 撰寫的短文，每家平台各一份 Skill、MCP 使用說明和技術文件摘要。選定項目即可看見原始網址、工作指引、使用限制與版本資訊。只有這組內容進入本機審查及派發流程。

**技能索引**依照供應商的 Agent Skills Discovery 0.2.0 清單列出候選套件。可以搜尋名稱，例如 render-docker，並展開查看平台宣告的 SHA-256。這個摘要描述平台套件，可能與同名 SKILL.md 的摘要不同。Arch 未下載套件，也未驗證套件內容。候選項目沒有安裝、執行或派發按鈕。

![官方技能索引與候選格式](images/discovery.png)

| 平台與內建候選數 | Skill 參考來源 | MCP 參考來源 | 技術文件 |
| --- | --- | --- | --- |
| [Render · 22](https://render.com/.well-known/agent-skills/index.json) | [部署規劃](https://raw.githubusercontent.com/render-oss/skills/main/skills/render-deploy/SKILL.md) | [Render MCP](https://render.com/docs/mcp-server.md) | [REST API](https://render.com/docs/api.md) |
| [Cloudflare · 25](https://developers.cloudflare.com/.well-known/agent-skills/index.json) | [產品選型](https://raw.githubusercontent.com/cloudflare/skills/main/skills/cloudflare/SKILL.md) | [Cloudflare MCP](https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/index.md) | [Pages Direct Upload](https://developers.cloudflare.com/pages/get-started/direct-upload/index.md) |
| [Vercel · 9](https://vercel.com/.well-known/agent-skills/index.json) | [React 效能](https://raw.githubusercontent.com/vercel-labs/agent-skills/main/skills/react-best-practices/SKILL.md) | [Vercel MCP](https://vercel.com/docs/agent-resources/vercel-mcp.md) | [建立專案](https://vercel.com/docs/rest-api/projects/create-a-new-project.md) |

## 研發審查與派發

1. 在本案派任技術研發、QA，以及工程或 DevOps 人員。選擇工作指引與收件人，按「執行研發檢查」。Core 在有效的研發與 QA 派任中各選一人，主管優先，同職級按派任 ID 排序。兩個角色必須是不同員工。
2. 檢查由 Core 固定規則執行，會核對來源標記、棄用訊號、大小及敏感內容。Skill 另以現有解析器檢查本機產生的格式、內文與零工具宣告。員工身分用於職責歸屬，這一步沒有請兩個模型獨立閱讀或執行上游套件。
3. 展開「檢視寫入內容」核對目標、正文和證據。Owner 按「核准並派發」時，Core 重新計算檢查結果和核准摘要，並核對來源修訂序號及三方人員。更新來源、換派、凍結或內容改變可能使預覽失效。
4. 派發將本案部門可見的指引與來源寫入[記憶庫](../../crates/adapters/src/postgres/memory.rs)，透過 related 邊連結，沿用關鍵字、圖譜跳轉及已設定的向量索引。可用「Blueprint」搜尋範例中的 Render 指引。沒有設定向量模型時仍可用關鍵字和圖譜。
5. Skill 類另建立一份本機純文字版本，僅綁定指定員工的這次派任 24 小時，不附工具授權。其他同部門員工只能查閱部門記憶。MCP 與文件類只發布知識。遠端 MCP、CLI、腳本和雲端憑證不會自動接入。雲端寫入仍走[基礎設施](INFRA.md)的獨立核准。
6. 每案每部門每個來源可保留一份現行派發。由「撤回派發 → 確認撤回指引與來源」停止兩筆記憶的可見性及此版本的 Skill。之後如需換版或重新授權，重新審查及核准。撤回可在公司暫停時執行，不會刪除歷史審計資料或使用者另行撰寫的內容。單獨撤銷工具中心的 Skill 不會移除部門記憶。

## 比對版本

展開「版本比對與公開讀取 → 比對官方版本」。每次由 Owner 啟動，僅讀取目前選取的固定公開網址，不會定期爬取。若選擇平台索引，Core 解析當次清單並顯示相對內建版本的新增、異動與缺項。伺服器若只改變排版，也可能使整份文件的摘要改變。

- 上游內容與前次摘要不同、來源結構標記消失、出現可辨識的棄用訊號或檢查失敗時，獨立監察收到事件。版本資訊保留在本機。畫面從本案最近 30 筆操作篩出本來源的紀錄。
- Skill 版本嘗試讀取文件前 30 行的三段數字版號。API 依指定路徑標記辨識。棄用檢查包括 deprecated: true、sunset: 與特定英文 Markdown 標題，無法保證涵蓋所有異動。若辨識到棄用或格式不相容，停止新派發。已派發的版本由 Owner 決定是否撤回。
- 更新只記錄來源的狀態與摘要，不自動改寫工作指引。若上游與內建基準不同，請比對原文後再核准。來源記憶會分列指引依據與比對版本。讀取失敗保留前一筆有效資料，避免把失敗當成來源已刪除。
- 公開索引限制 1 至 128 筆。Core 只接收名稱、格式與平台宣告的摘要，拒絕重名、非法名稱、未知格式及版本不符的索引。對外連線限制 HTTPS、12 秒與 1 MiB，禁止跳轉，不帶專案資料、搜尋字詞或平台金鑰。上游和系統代理仍可能看到請求網址與網路資訊。

## 工程介面

| 方法 | 行為 |
| --- | --- |
| official.list | 傳入 project_id，回傳排序後的來源、各來源最新狀態、有效派任、未撤回的派發與最近紀錄 |
| official.change | [固定欄位](../../crates/runtime/src/official.rs)為 project_id、key、revision、action、session_id、approval。未使用的字串傳空字串 |
| sync | session_id、approval 留空，回傳 pending 收據。使用 official.list 查結果 |
| review、publish | session_id 指定本案收件派任。review 取得預覽，publish 帶最新 revision 與 review.approval |
| withdraw | session_id 對應原派發，approval 留空。授權、記憶與撤回審計在同一交易內更新 |

[目錄基準](../../crates/adapters/src/official.json)隨程式碼受 Git 管理。[主庫 v28](../../crates/adapters/src/official.sql)新增 official_log 和 official_grant。升級前先停妥 Core，[備份整個 Arch 資料目錄](../v0.1.0/PORTABILITY.md)。重啟會把未完成的讀取標為中斷，回退須還原升級前的完整備份。驗證步驟見[貢獻指南](../../CONTRIBUTING.md)。
