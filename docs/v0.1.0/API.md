# Arch Protocol v1 草案

> Stage 49 plan.get 的 nodes 新增 dispatch_hold。待派送、待核准或已排隊的節點若受監察凍結影響，回傳 gm_suspended 或 lead_suspended，其餘為 null。凍結期間 plan.quote 和 authorize 會拒絕並回傳 plan_stale。

> 計畫預覽的 nodes[].department 與 plan.get 一致，子部門以「上層 / 子部門」呈現完整路徑。既有 preview_hash 包含該路徑及派任，建立時重新核對。

> governance.get 的 spent 與 held 包含同案子部門。department_remaining 回傳本部門與各級上限扣除支出及預留後的最低餘額，未設定任何部門上限時為 null，超支時可為負數。

> [訂單管理驗收](../v0.13.0/ACCEPTANCE.md#訂單管理的本機驗收)。新增交付類型 orders，orders.check 由 Owner 指定 project_id、plan_id、revision 與 head。驗收須帶最新 approval。

> [Stage 47 開發前確認版本](../v0.13.0/DEPLOYMENT.md#版本目標)。deployment.confirm 和 cloud.approve 首次需帶 roadmap，含 major 正整數、priority、acceptance、next_goal 三個非空單行字串，各限 512 UTF-8 bytes。不得跳版、倒退或帶入常見密鑰。省略時只沿用 previous 指向的目前紀錄。缺決策回 roadmap_required，內容不符回 invalid_roadmap。

> [Stage 46 公司備份](../v0.13.0/BACKUP.md)。profile.get 新增 vault_scope，供原生綁定工具比對 Core 與 CLI 的鑰匙圈範圍。備份由離線工具操作，不經模型或 IPC。

> [Stage 45 產品驗收](../v0.13.0/ACCEPTANCE.md)。plan.preview 與 plan.create.request 新增 deliverable、site_title。plan.get 回傳 delivery，accept 可帶 approval，網站必填。release.plan 可關聯 plan_id。

> [Stage 44 官方技術庫](../v0.13.0/OFFICIAL.md)。新增 official.list 和 official.change。sync 回傳未決收據，review、publish 和 withdraw 依專案及來源版本核對。

> [Stage 43 雲端基礎設施](../v0.13.0/INFRA.md)。新增 infra.status、infra.preview、infra.apply。外部操作回傳未決收據，最終狀態由 infra.status 查詢。

> [Stage 42 雲端規劃](../v0.13.0/CLOUD.md)。新增 cloud.status、compare、convene、approve、record、export。部署報價與填報使用整數美分。

> [GitHub 員工提案](../v0.13.0/RELEASE.md#github-員工提案)。release.plan 與 release.open.request 的 GitHub 員工提案需要 handoff。

> [Stage 41 發布中心](../v0.13.0/RELEASE.md)。新增 release.status、plan、open、inspect、act。deployment.confirm 可附各服務預算。非同步遠端操作請以 status 查詢最終結果。

> [Stage 40 部署環境](../v0.13.0/DEPLOYMENT.md)與[通用後端](../v0.13.0/BACKEND.md)。新增 deployment.confirm 和 backend.design、plan、start、status、token、call、stop。workspace.status 提供目標清單與目前決策。

> [Stage 39](../v0.13.0/ORDERS.md) 新增 orders.start、orders.status、orders.ticket 和 orders.stop。僅 Owner 可從本機協議簽發一次性試用登入碼。

> [Stage 38](../v0.13.0/FRONTEND.md) 新增 frontend.preview，接受 build 及 actions，回傳 tree、css 和 sha256。正式提交沿用 build.project，React 類型不使用 web.start、build.run。

> [Stage 37](../v0.13.0/WEB.md) 新增 web.start、web.status 和 web.stop。build.project 與 build.run 依清單選擇環境，建置失敗可附上已重測的 repair 建議。

> [Stage 36](../v0.13.0/PROJECTS.md) 新增 build.project、build.run、workspace.compare 和 workspace.restore。workspace.status 回傳 stacks、products.bundle_plans 與 products.project_report。

> [Stage 35](../v0.13.0/DEVELOPMENT.md) 新增 build.propose、build.launch、build.cancel。workspace.status 的 products.batches 列出工程交付。plan.get 的 developing 表示該計畫目前鎖定。

> [Stage 34](../v0.13.0/DELIVERY.md) plan.preview 和 plan.create 的目標物件可傳 team_review 布林值，預設關閉。plan.get 回傳總經理彙整、逐次審查與交接紀錄。

> [Stage 33](../v0.12.0/GOVERNANCE.md) 新增本機 Owner 方法 governance.get、governance.set。計畫目標可明確傳入 public_goal，預設關閉。計畫預覽與 run.get 提供授權證據。

> [Stage 32](../v0.12.0/ROUTING.md) 新增本機 Owner 方法 routing.get、routing.set。plan.quote 附帶候選證據，無可用模型時 approval 為 null。run.get 可追溯個別決策。

> [Stage 31](../v0.11.0/MANAGEMENT.md) 新增本機 Owner 方法 management.get、management.goal、management.strategy、management.run、management.decide。公司目標與專案策略各有獨立版本。

> [Stage 30](../v0.11.0/OPERATIONS.md) 新增本機 Owner 方法 operations.list、operations.get、operations.set、operations.transfer。限額和改派分別核對政策版本與計畫版本。

> [Stage 29](../v0.10.0/LEARNING.md) 新增本機 Owner 方法 learning.get、learning.decide、learning.assess，查詢同一派任、確認再培訓、發布部門摘要及複核 Skill 使用。

> [Stage 28](../v0.10.0/AUTONOMY.md) 新增本機 Owner 方法 autonomy.list、autonomy.open。沿用 experiment 系列方法，新增 endorse 核准建議，只有工作指引可部署。

> [Stage 27](../v0.9.0/EXPERIMENTS.md) 新增本機 Owner 方法 experiment.list、experiment.get、experiment.create、experiment.preview、experiment.run、experiment.decide。每次 HTTPS 試驗單獨核准，決策必須同時核對分支與部署版本。

> [Stage 26](../v0.9.0/PERFORMANCE.md) 新增本機 Owner 方法 performance.list、performance.get、performance.graph、performance.review、performance.refer。複核及轉交只追加證據，不改權限。

> [Stage 25](../v0.8.0/TRAINING.md) Owner 以 training.list 查看部門與考核，training.change 發布、撤回、授權、撤銷或重考，training.use 按指定派任與個人授權執行。

> [Stage 24](../v0.8.0/RESEARCH.md) 本機 Owner 以 research.list 查詢專案改善案，research.change 核准、擱置、停用或重驗，research.use 在原派任和核准版本內執行。

> [Stage 23](../v0.7.0/OVERSIGHT.md) 本機 Owner 可用 oversight.list、oversight.get、oversight.change 查詢及介入。system.status 增加 oversight_open。介入必須附帶監察版本及理由。

> [Stage 22](../v0.6.0/BUILD.md) 本機 Owner 新增 build.check 和 build.preview。workspace.status 提供最近報告和待驗收產品計畫，plan.get 提供 checks。

> [Stage 21](../v0.6.0/WORKSPACE.md) 本機 Owner 的 workspace.* 方法支援版本讀寫、選區報價、派送、提案、審查、整合及退回。

> [Stage 20](../v0.5.0/COLLABORATION.md) 本機 Owner 可透過 collab.* 管理協作、派送及決議，透過 appeal.* 直報監察並裁決。

> [Stage 19](../v0.5.0/PLANNING.md) 新增 plan.preview、plan.create、plan.list、plan.get、plan.quote 和 plan.decide，供本機 Owner 規劃、核准及驗收。

> [Stage 18](../v0.4.0/ORGANIZATION.md) 本機 IPC 新增 org.snapshot、org.change、org.audit，並擴充 session.list 和部門記憶範圍。

> [Stage 17](../v0.3.0/STUDIO.md) 新增 memory.list、memory.configure，並擴充搜尋篩選與 Worker 狀態。

[手冊首頁](README.md) · [Runtime](RUNTIME.md) · [資料庫](DATABASE.md)

> v0.2 開發進度請見 [Stage 08 原生工具契約與驗收](../v0.2.0/TOOLS.md)、[Stage 12 上下文與回查](../v0.2.0/CONTEXT.md)及 [Stage 13 多步執行](../v0.2.0/AGENT.md)。此頁保留首版基線與後續設計。

> [Stage 15](../v0.3.0/MEMORY.md) 本機 IPC 新增 memory.publish、memory.search、memory.get、memory.revoke 及 context.memory_ids。[Stage 16](../v0.3.0/BGE-M3.md) 新增 memory.index_status、memory.reindex 及 memory.reindex_requested 事件。

本頁定義 v0.1.0 本機協議。對外 REST、CLI、SDK、MCP Server 與遠端 Worker 的分工見[混合通訊協議](INTEGRATIONS.md)。下列長度前綴僅適用於本機 Core IPC。

## 連線與訊息

Studio 透過 Tauri 的受限命令呼叫原生端，原生端連到本機 Core。Windows 使用限目前使用者的 named pipe，macOS 與 Linux 使用私有目錄下的 Unix domain socket。首版無 HTTP 對外介面。每條連線先驗證 OS 對端身分及原生端持有的短效連線憑證，再協商版本。不得把連線憑證傳入 WebView。

每幀為 4 bytes 大端序無號長度加 UTF-8 JSON 物件，長度不含前綴。提案上限 1 MiB，超限或無效編碼時關閉連線。大結果分頁，單次輸入與供應商回應設大小上限。第一版設定文字輸入上限 64 KiB、可見輸入快照及累積回應各 256 KiB，按 UTF-8 bytes 計，回傳長文分片且須檢查 JSON 編碼後大小。時間 RFC 3339 UTC，ID 為不透明字串，金額微美元。整數限制在 JavaScript 安全整數範圍內。

請求欄位為 v、id、method、params。成功回應含 v、id、result，失敗含 v、id、error，兩者互斥。事件以 v、event、seq、run_id、at、data 傳送。命令可並行，依 id 配對，事件與回應可交錯。未知版本、方法及未宣告的命令參數均拒絕，客戶端可忽略新增的回應欄位。變更既有欄位意義須升主版本。

### 01-B 本機認證與握手

握手後可在同一連線送出一個原生端命令。事件訂閱會持續到任務終態、取消訂閱或斷線。

1. Linux 與 macOS 使用私有目錄下的 core.sock，核對對端有效 UID。Windows 使用拒絕遠端連線的 named pipe，DACL 限當前使用者，雙方檢查對端程序的帳號 SID。
2. 每次 Core 啟動產生 32 bytes 隨機金鑰，以目前帳號專用檔案保存。每條連線在 JSON 幀之前，雙方各寫出 32 bytes 隨機數，再讀取對端隨機數。雙方各寫出 32 bytes HMAC-SHA256，再驗證對端證明。輸入依序為發送方 ASCII 字串 server 或 client、伺服端隨機數、客戶端隨機數。金鑰不經線路傳送。只信任本機帳號，無法區分持有同一帳號權限的其他程式。
3. Core 最多並行處理 16 條連線。從認證到首個命令回覆限 3 秒，訂閱後每幀寫入另限 3 秒。認證失敗即斷線，無共同版本回 unsupported_version 並結束。core_hello 只傳回解碼後的握手結果或固定錯誤代碼。
4. 原生 --stop 在同一條已成功協商的連線送出第二幀，固定 v=1、id=stop、method=system.shutdown、params 為空物件。成功回傳 result.stopping=true，表示已接受停止要求。此命令未開放給 WebView。Core 停止監聽及排程後，將執行中工作標為 interrupted，保留排隊中的模擬工作，取消派送尚未送出的遠端工作。

### 02 原生端儲存命令

--request 先協商 v1，再送出一個請求。支援下表的 project.create、project.list、project.archive、session.create、session.list、session.get。只接受目前 OS Owner。id 上限 128 UTF-8 bytes，專案名稱上限 256 bytes，均不可全空白。列表按 ID 遞增，cursor 為上一頁末筆 ID，會重新檢查範圍。跨專案查詢回 not_found，錯置游標回 cursor_expired。已封存專案仍列出，建立新對話回 not_found。暫停期間允許管理專案與對話，暫停時拒絕 run.start。

### 03 已接入的模擬命令

- 原生 --request 支援 system.pause、system.resume、limits.set、run.start、run.get、run.read、run.list、run.cancel。暫停與恢復需要非空 reason，上限 512 bytes。limits.set 的現行限制見 05。
- run.start 支援 mock、mock-metered 及 06 的遠端設定，prompt 非空白且最多 64 KiB，max_output_tokens 為 1 至 65536。快照與輸出預留合計超限時任務以 context_limit 失敗。run.read 每次至多回傳 32 KiB，offset 落在多位元組字元內會回 invalid_request。
- 原生 --watch 接受 events.subscribe，每行一個 JSON 幀，先印訂閱回覆再印事件。每條連線只有一筆訂閱，subscription_id 僅在這條連線有效。after_seq 大於該 Run 的最後序號會回 cursor_expired。若終態已讀完，回覆 caught_up=true 後結束。可在同條 IPC 連線傳 events.unsubscribe，CLI 關閉連線也會解除訂閱。
- 最多 8 個訂閱，從 PostgreSQL 每批讀取 32 筆，每條通道最多暫存 8 幀。先監聽提交通知再依游標查詢，通知可合併，閒置每兩秒再核對一次。斷線不改變 Run 狀態。下表其餘能力仍為提案。

### 04 桌面橋接

studio_call 只放行專案建立、列表與封存，對話建立與列表，Run 操作、mock.status、暫停、恢復與 limits.set。05 另開放下列查詢與對帳命令。06 另開放模型管理與遠端設定 ID。Core 仍需驗證命令與專案範圍。studio_watch 將 events.subscribe 的回應和事件傳至 Channel，studio_detach 依訂閱請求 ID 關閉該連線。WebView 無法呼叫 system.shutdown。

- mock.status 使用空物件，回傳 paused、max_active 與 UTC 當月 period。此命令保留相容性。
- session.list 的 title 取第一筆 prompt 的前 40 個字元，空對話為 null。
- run.get 新增 prompt、profile_id 與 max_output_tokens。文字以純文字顯示，快照只在切換至該頁時讀取。使用者輸入無通用秘密掃描，請勿貼入金鑰。

### 05 經費與調度

- system.status 回傳 UTC 當月 period、paused、max_active、active_count、queue_depth、queue_reason、limits、enforcement、metrics、budget。ledger_mismatch 表示啟動核帳失敗，overrun 表示入帳曾超出預留且尚未重新確認上限。pending_count 計入所有月份，pending 依建立時間列最早 20 筆的 run_id、project、period、profile_id、reserved。
- queue_reason 無等待原因時為 null。公司或名額限制使用 paused、slots_disabled、busy。自動調度使用 memory_pressure、cpu_pressure、gpu_pressure。硬體上限使用 cpu、ram 或 gpu 加上 _limit 或 _unavailable。計費模擬另可能因 reconciliation_required 等待。
- limits.set 限 UTC 當月。硬體上限省略時保留原值，明確傳 null 清除。RAM 單位為 MiB，範圍 1 至 2147483647。名額 0 仍可排隊，正在執行的工作於下一個檢查點等待。system.pause 會取消公司任務並拒絕新任務。
- run.estimate 只計算輸入與金額上界。run.start 重新估算並在交易中預留，失敗不建立 Run。額度不足會留下 budget.rejected 事件。免費 mock 的預留固定為零。
- usage.resolve 只允許 pending。evidence_ref 為非空白的憑證編號，上限 256 UTF-8 bytes，會存入事件，禁止放入密鑰。免費 mock 只能以零對帳。同 id 同內容重試取得原收據，另用新 id 重結會回 not_found。usage.resolved 可晚於 Run 終態，重新訂閱時會補讀至回覆的 through_seq，原訂閱不會為日後的對帳保持連線。

### 06 相容文字端點

- profile.create 僅接受 chat_completions。endpoint 使用標準化的 ASCII HTTPS URL，最多 1024 bytes，路徑須以 /chat/completions 結尾，不可夾帶帳密、查詢參數、百分號編碼或片段。model 與 price_version 分別限 160 和 64 bytes，可用英數字及 . _ - : /。上下文容量為 1 至一億，最大輸出不超過上下文容量或 65536。兩項費率均須為正整數。
- 客戶端不能指定 secret_ref。Core 產生 profile_id 後，Owner 另用原生命令綁定憑證。profile.get 僅供原生客戶端核對完整 URL，Studio 可用 profile.check 查詢本機憑證。停用會取消使用該設定的排隊與執行中任務。
- 遠端 run.estimate 在本機計算，回傳 approval、messages 訊息數、input_bytes、max_output_tokens 與 reserved_usd_micro。未使用供應商 tokenizer，input_tokens 為 null。run.start 要求沿用該 approval，內容、範圍、費率、輸出上限或 UTC 月份有變會回 approval_required。請先重新估價並確認。傳輸結果未知時只可用原 id 及原參數查證。
- 每次請求只派送一次，模型端點需接受 stream_options.include_usage=true。run.get 的 model 為指定模型。run.provider 事件與 run.get 的 provider 提供 requested_model、reported_model、price_version、received_done、usage_status、overrun。未回報的模型保留 null，工作尚未進入結算或中途取消時 provider 可能為 null。

## Actor 與客戶端的界線

Studio 沿用 run.start、run.cancel 與事件訂閱。Core 由已授權的 Session 解析 Agent，客戶端不持有 Actor 位址。run.start 成功代表已持久受理，實際派送進度另查事件。若回覆途中斷線，沿用原 id 重送並以 run.get 取得最新狀態。內部信箱容量及 Actor 重建不改變公開協議。

## 命令目錄

下表欄位預設必填。ID、文字、時間使用字串，問號表示選填。清單共用 cursor? 與 limit?，預設 20、上限 100，回傳 items 和 next_cursor，末頁為 null。游標綁定範圍與排序，不能當作授權。

| method | params | 結果與限制 |
| --- | --- | --- |
| system.hello | versions 整數陣列 | version、core_version、capabilities、paused |
| system.status | 空物件 | paused、active_count、queue_depth、limits、metrics、budget |
| system.pause / system.resume | reason | paused。Owner 專用，重複設定同一狀態不再觸發取消 |
| limits.set | period、limit_usd_micro、max_active、cpu_percent?、ram_mib?、gpu_percent? | 回傳生效 limits 與各項 enforcement。首版 max_active 為 0 或 1，百分比 0–100，費用非負，低於已承諾費用時拒絕降額 |
| project.create / project.list | name / 分頁 | 建立回傳 project_id、name。列表僅回傳可見專案，附 archived 布林值 |
| project.archive | project_id | 封存後回傳 project_id、archived=true |
| session.get | project_id、session_id | 回傳 session_id、project_id、agent_id |
| session.create / session.list | project_id / project_id 加分頁 | 建立回傳 session_id、project_id、agent_id，首版自動指定總經理 |
| profile.create | kind、model、endpoint、limits | 回傳 profile_id。真實端點要求 HTTPS 與原生端建立的憑證引用。設定範例見下 |
| profile.list / profile.disable | 分頁 / profile_id | 列表含 ID、類型、模型、origin、limits 及停用狀態。停用回傳 disabled，阻止後續派送 |
| profile.get / profile.check | profile_id | 原生端取得 id、模型、完整端點及停用狀態 / 回傳 available 布林值 |
| run.estimate | 同 run.start，省略 approval | input_tokens、max_output_tokens、reserved_usd_micro |
| run.start | project_id、session_id、profile_id、prompt、max_output_tokens、approval? | run_id、state、reserved_usd_micro。id 作為 request_id |
| run.cancel | project_id、run_id | run_id、state。已結束時回傳既有狀態 |
| run.list | project_id、session_id、分頁 | 每項回傳 run_id、state、created_at、error_code，最新在前 |
| run.get | project_id、run_id | 同一讀取快照的 state、last_seq、usage、error_code、output_bytes、input_bytes |
| run.read | project_id、run_id、field、offset | field 為 input_snapshot 或 output，從有效 UTF-8 byte 邊界讀取，回傳 text、next_offset、eof，空快照回傳空字串 |
| events.subscribe | project_id、run_id、after_seq | 回傳 subscription_id。補送序號大於 after_seq 的事件並接續即時事件 |
| events.unsubscribe | subscription_id | removed。斷線自動清除訂閱 |
| usage.resolve | run_id、actual_usd_micro、evidence_ref | Owner 依對帳證據結算 pending，回傳更新後 usage，重複或矛盾結算拒絕 |

所有寫入命令的 id 由客戶端產生且跨重試固定。Core 在同一交易保存成功回應索引與變更。重送先驗證身分和範圍，再比對命令及參數雜湊。相同內容回傳原始結果，最新狀態另查。不同內容回 id_conflict。未受理的錯誤不占用預算，修正參數後使用新 id。訂閱為連線限定操作，斷線後重新訂閱。

### 回傳資料與計量單位

| 物件 | 欄位與語意 |
| --- | --- |
| limits | max_active、cpu_percent、ram_mib、gpu_percent。未設定的硬體上限由節點自適應。enforcement 逐項回報 scheduler 或 unavailable，hard 為後續提案 |
| metrics | cpu_percent、ram_mib、total_mib、gpu_percent、sampled_at、sampled_ms。未知值為 null，禁止推定為零 |
| budget | period 為 UTC 年月 YYYY-MM、limit_usd_micro、spent、held、available。可用額度為上限扣除已花費與預留，最小為零 |
| usage | reserved、actual、input_tokens、output_tokens、status。費用單位為微美元，status 取 held、pending、settled、released。尚未確認的數值為 null |
| run.get | last_seq 為該 run 目前最大事件序號，input_bytes 與 output_bytes 指可讀取的遮蔽後 UTF-8 長度，無錯誤時 error_code 為 null |

limits.set 更新本期上限與單機限制，未指定硬體欄位保持原設定，明確傳 null 解除該項手動上限。模型 profile 的 limits 只描述容量與計價，與 system.status 中的節點 limits 分開。首版不跨期自動提高付費額度。

### 計價與模型介面

```json
{"v":1,"id":"q1","method":"profile.create","params":{"kind":"chat_completions","endpoint":"https://provider.example/v1/chat/completions","model":"demo","limits":{"context_tokens":8192,"max_output_tokens":1024,"input_micro_per_million":1000000,"output_micro_per_million":2000000,"price_version":"demo-1"}}}
```

以上為假資料。只有能核對費率及輸入上界的設定才允許付費。預留金額取輸入上界乘輸入費率加輸出上限乘輸出費率，合計除以一百萬後向上取整。輸入上界涵蓋所有訊息格式成本。若無精準計數，可用已知模型完整輸入上限保守預留。涉及額外收費且無可靠上界的模型先拒絕。mock 使用內建設定與零費率。

Rust Adapter 需提供 capabilities、estimate、stream 及取消介面。首個遠端 Adapter 以 POST 送出 model、messages、stream=true、max_tokens，授權標頭僅由 Gateway 加入。只接文字，拒絕不支援的工具要求。解析 SSE 的 choices[0].delta.content、finish_reason、選用 usage 及 [DONE]，處理拆包和 UTF-8 跨界。正常 stop 且收到結尾才完成，length 回 output_limit 並保留部分輸出。usage 缺失時 token 欄位回 null，無帳單證據時保持 pending。模擬器可注入斷線、慢回應及限流。

## 一段完整對話

已透過 hello 且已建立專案 p1、對話 s1。下列每行代表一個獨立 JSON 幀的內容。

```jsonl
{"v":1,"id":"q2","method":"run.start","params":{"project_id":"p1","session_id":"s1","profile_id":"mock","prompt":"退款重試要驗證什麼？","max_output_tokens":128}}
{"v":1,"id":"q2","result":{"run_id":"r1","state":"queued","reserved_usd_micro":0}}
{"v":1,"id":"q3","method":"events.subscribe","params":{"project_id":"p1","run_id":"r1","after_seq":0}}
{"v":1,"id":"q3","result":{"subscription_id":"sub1"}}
{"v":1,"event":"run.queued","seq":11,"run_id":"r1","at":"2026-12-18T01:00:00Z","data":{}}
{"v":1,"event":"run.running","seq":12,"run_id":"r1","at":"2026-12-18T01:00:01Z","data":{"profile_id":"mock"}}
{"v":1,"event":"run.delta","seq":13,"run_id":"r1","at":"2026-12-18T01:00:02Z","data":{"offset":0,"end_offset":12}}
{"v":1,"event":"run.completed","seq":14,"run_id":"r1","at":"2026-12-18T01:00:03Z","data":{"usage_status":"settled"}}
{"v":1,"id":"q4","method":"run.read","params":{"project_id":"p1","run_id":"r1","field":"output","offset":0}}
{"v":1,"id":"q4","result":{"text":"退款一次","next_offset":12,"eof":true}}
```

事件名稱為 run 加狀態名，另有 run.delta、run.provider 與 usage.resolved。delta 指向持久化輸出的半開 byte 區間，不在事件表重複保存正文。全域 seq 允許跳號。訂閱先建立即時緩衝，再補讀到同一水位，依序送出後續事件。客戶端以 run_id 和 seq 去重。斷線後從已套用的游標補讀，或先取 run.get 及截至 output_bytes 的正文再從 last_seq 訂閱。eof 只表示當前已讀盡。無法補讀時回 cursor_expired，重新取快照。

## 錯誤契約

```json
{"v":1,"id":"q5","error":{"code":"budget_exceeded","message":"本期可用額度不足","retryable":false}}
```

| 類別 | code | 客戶端行為 |
| --- | --- | --- |
| 協議 | unsupported_version、invalid_request、id_conflict、invalid_endpoint、approval_required | 修正版本、欄位或識別碼 |
| 授權 | forbidden、not_found、paused | 隱藏越權資源存在性，不自動切換身分 |
| 排程 | busy、budget_exceeded、price_unknown、context_limit、reconciliation_required | 顯示原因，調整條件後重試 |
| 供應商 | auth_failed、rate_limited、timeout、invalid_stream、output_limit、provider_rejected、provider_unavailable、redirect_denied、connection_failed | 已受理的錯誤寫入 run 終態，提示檢查費用與輸出 |
| 本機 | unavailable、storage_error、cursor_expired、credential_missing、vault_unavailable、invalid_credential | 重連或補讀。結果未知先依原 id 查證 |

retryable 僅表示可重試傳輸或讀取。任何情況都不能據此另建付費請求。

## 遠端 Worker 協議提案

後續 Worker 主動透過雙向驗證的加密連線接入 Core，沿用版本化訊息格式，使用獨立的 Worker 身分與方法白名單。Worker 不得使用 Owner 命令。每次重連重新驗證節點及租約，伺服器時間決定期限。

| 訊息 | 必要資料 | Core 行為 |
| --- | --- | --- |
| worker.register | node_id、版本、平台、能力與隔離等級 | 核對核准節點與政策，回傳連線 ID 及心跳週期 |
| worker.claim | 連線 ID、可用資源、可接受工作類型 | 交易內預留，回傳 task_id、run_id、epoch、expires_at、派任版本與輸入引用，或回傳等待時間 |
| worker.heartbeat | run_id、epoch、最後確認的步驟 | 核對是否撤權或暫停，決定續租、停止或拒絕 |
| worker.progress | run_id、epoch、step_seq、operation_id、檢查點引用 | 以執行與步驟序號去重，保存後回 ACK。缺號要求補送 |
| worker.finish | run_id、epoch、狀態、成果雜湊、用量證據 | 核對租約和成果，原子提交一次。過期結果隔離待核對 |
| worker.stop | run_id、epoch、原因、生效時間 | Core 發出後 Worker 停止新操作，回報停止狀態及未確認副作用 |

租約到期僅代表失去執行資格，無法證明先前的外部動作已停止。遺失 ACK 時重送相同操作紀錄，不重做外部動作。
