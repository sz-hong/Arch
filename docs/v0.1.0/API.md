# 本機協議

[文件索引](../README.md) · [執行與模型](../runtime.md) · [資料庫](DATABASE.md)

Studio 與命令列透過本機 IPC 呼叫 Core，協議版本為 v1。目前沒有對外的 HTTP API。參數的正式定義在 [runtime](../../crates/runtime/src/lib.rs) 與 [protocol](../../crates/protocol/src/lib.rs)。

## 方法總覽

| 前綴 | 用途 |
| --- | --- |
| `system`、`limits`、`usage` | 連線、暫停、名額、預算與對帳 |
| `project`、`session`、`run`、`events` | 專案、對話、執行與事件訂閱 |
| `profile`、`routing`、`governance` | 模型設定、候選路由與部門授權 |
| `org`、`operations`、`management` | 組織、調度與總經理巡檢 |
| `plan`、`workflow` | 任務規劃與員工工作流程 |
| `collab`、`appeal`、`oversight` | 協作、申訴與監察 |
| `performance`、`experiment`、`autonomy`、`learning`、`research`、`training` | 履歷、實驗、研究與培訓 |
| `tool`、`skill`、`mcp`、`official` | 工具、Skill、MCP 與官方技術庫 |
| `memory` | 發布、檢索與索引 |
| `local` | 連接電腦上的 Git 專案與管理獨立工作區 |
| `workspace`、`build`、`web`、`frontend`、`backend`、`orders` | 編輯、測試與本機預覽 |
| `deployment`、`cloud`、`infra`、`release` | 部署決策、雲端操作與發布 |

## 連線與訊息

Windows 使用限目前帳號的 named pipe，Linux 與 macOS 使用私有目錄內的 Unix socket。同一條連線最多處理一個命令，事件訂閱會持續到工作結束、取消訂閱或斷線。

每則訊息由 4 bytes 大端序長度與 UTF-8 JSON 物件組成，長度不含前綴，上限 1 MiB。

| 訊息 | 欄位 |
| --- | --- |
| 請求 | `v`、`id`、`method`、`params` |
| 成功回應 | `v`、`id`、`result` |
| 失敗回應 | `v`、`id`、`error` |
| 事件 | `v`、`event`、`seq`、`run_id`、`at`、`data` |

- 未知的版本、方法與參數一律拒絕。客戶端可忽略不認識的回應欄位。
- 時間為 RFC 3339 UTC，金額為微美元，ID 為不透明字串，最多 128 bytes。
- `prompt` 最多 64 KiB，輸入快照與累積輸出各 256 KiB，長文以 `run.read` 分段讀取。

### 認證

1. 雙方檢查對端程序的帳號：Unix 核對 UID，Windows 核對 SID。
2. Core 每次啟動產生 32 bytes 隨機金鑰，存放在帳號專用的檔案。
3. 傳送 JSON 前，雙方交換 32 bytes 隨機數，再各自傳出 HMAC-SHA256 並驗證對方。輸入依序為 ASCII 字串 `server` 或 `client`、伺服端隨機數、客戶端隨機數。
4. 以 `system.hello` 協商版本。沒有共同版本時回傳 `unsupported_version`。

Core 最多同時處理 16 條連線。認證到首次回覆限 3 秒。連線金鑰不會交給 WebView。

### 命令列

| 參數 | 用途 |
| --- | --- |
| `--serve`、`--connect`、`--stop` | 啟動、檢查與停止 Core |
| `--request` | 從標準輸入送出一筆命令 |
| `--watch` | 送出 `events.subscribe` 並逐行輸出事件 |

`system.shutdown` 只供 `--stop` 與桌面殼層的 `quit` 使用。桌面殼層的 `studio_call` 只轉送白名單內的命令，Core 仍會重新檢查權限與專案範圍。

### 執行與費用

- `limits.set` 只能設定當月。省略硬體欄位會保留原值，傳 `null` 則清除。名額為 0 時仍可排隊。
- 遠端工作先以 `run.estimate` 取得 `approval`，再原樣交給 `run.start`。內容、費率、輸出上限或月份改變時回傳 `approval_required`。
- `queue_reason` 說明等待原因，例如 `paused`、`slots_disabled`、`busy`、`memory_pressure` 或 `cpu_limit`。
- `usage.resolve` 只能結算待對帳的用量。`evidence_ref` 填帳單編號，不可放入金鑰。
- `run.get` 的 `provider` 記錄供應商回報的模型與用量狀態。未回報的欄位為 `null`。

### 模型端點

- `kind` 為 `chat_completions` 或 `responses`，路徑須分別以 `/chat/completions` 或 `/responses` 結尾。
- 端點必須是 HTTPS，不可夾帶帳密、查詢參數或片段，最多 1,024 bytes。
- 上下文容量為 1 至一億，最大輸出不得超過上下文容量或 65,536。費率須為正整數。
- `chat_completions` 端點須支援 `stream_options.include_usage=true`。
- 金鑰不經過本機協議，協議也不接受憑證引用。桌面殼層的 `manage_key` 接受用途、目標與金鑰，經標準輸入交給 Core 輔助程序（`--bind-key-stdin` 等）寫入憑證庫，只回傳成功或錯誤代碼。沒有讀回金鑰的命令。

### 事件訂閱

每條連線一筆訂閱，全部最多 8 筆。以 `after_seq` 指定最後收到的序號，先補送舊事件，再接續新事件。游標失效時回傳 `cursor_expired`，請先以 `run.get` 與 `run.read` 取得快照。斷線不影響執行中的工作。

## 命令目錄

下表列出基本命令，其餘方法見原始碼。欄位預設必填。ID、文字、時間使用字串，問號表示選填。清單共用 cursor? 與 limit?，預設 20、上限 100，回傳 items 和 next_cursor，末頁為 null。游標綁定範圍與排序，不能當作授權。

| method | params | 結果與限制 |
| --- | --- | --- |
| system.hello | versions 整數陣列 | version、core_version、capabilities、paused |
| system.status | 空物件 | paused、active_count、queue_depth、limits、metrics、budget |
| system.pause / system.resume | reason | paused。Owner 專用，重複設定同一狀態不再觸發取消 |
| limits.set | period、limit_usd_micro、max_active、cpu_percent?、ram_mib?、gpu_percent? | 回傳生效 limits 與各項 enforcement。max_active 為 0 至 2，百分比 0–100，費用非負，低於已承諾費用時拒絕降額 |
| project.create / project.list | name / 分頁 | 建立回傳 project_id、name。列表僅回傳可見專案，附 archived 布林值 |
| project.archive | project_id | 封存後回傳 project_id、archived=true |
| local.status | project_id | available、repo、workspaces。repo 為 null 或含 path、branch、head、subject、changes、notes、error。檢查未提交變更逾時時 changes 為 null |
| local.link | project_id、path | 連接 Git 專案的最上層資料夾。須為絕對路徑、位於分支上且至少有一次提交 |
| local.create | project_id、parent、name | 建立新資料夾與第一次提交，並連接 |
| local.unlink | project_id | 中斷連接，不刪除資料夾。仍有工作區時回傳 local_open |
| local.open | project_id、title | 回傳 workspace_id。複製在背景進行，狀態由 preparing 變為 open 或 failed |
| local.close | project_id、workspace_id | 在背景刪除工作區，包含其中的修改 |
| local.assign | project_id、workspace_id、session_id、goal、acceptance、needs、reworks | 把工作區交給一位員工。needs 為最多 8 個已交付的工作區，reworks 為 0 至 5。每個工作區只能交辦一次 |
| local.log | project_id、workspace_id | job 與最近 60 筆 notes。不含存取識別碼 |
| local.tell | project_id、workspace_id、text | 傳訊息給員工，提問中的工作恢復為 assigned。已交付時回傳 local_submitted |
| local.return | project_id、workspace_id、text | 附理由退回已交付的工作。超過次數回傳 rework_limit |
| local.remember | project_id、note_id | 把員工建議的發現發布為部門記憶 |
| role.list | 空物件 | 各職位的 tools 與 skills。skill_id 為 null 表示內建 |
| role.attach / role.detach | role、skill_id | 為職位加入或移除 Skill，每個職位最多 16 項。同名 Skill 會換成新加入的版本 |
| agent.describe / agent.call | access_id／加 tool、arguments | 只供 `arch-core --agent-serve` 使用，Studio 會拒絕。專案、對話與職位由 access_id 決定，失效時回傳 agent_denied |
| session.get | project_id、session_id | 回傳 session_id、project_id、agent_id |
| session.create / session.list | project_id / project_id 加分頁 | 建立回傳 session_id、project_id、agent_id，預設指定總經理 |
| profile.create | kind、model、endpoint、limits | 回傳 profile_id。金鑰另行儲存，不放在此命令。範例見下 |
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
| limits | max_active、cpu_percent、ram_mib、gpu_percent。未設定的硬體上限由節點自適應。enforcement 逐項回報 scheduler 或 unavailable |
| metrics | cpu_percent、ram_mib、total_mib、gpu_percent、sampled_at、sampled_ms。未知值為 null，禁止推定為零 |
| budget | period 為 UTC 年月 YYYY-MM、limit_usd_micro、spent、held、available。可用額度為上限扣除已花費與預留，最小為零 |
| usage | reserved、actual、input_tokens、output_tokens、status。費用單位為微美元，status 取 held、pending、settled、released。尚未確認的數值為 null |
| run.get | last_seq 為該 run 目前最大事件序號，input_bytes 與 output_bytes 指可讀取的遮蔽後 UTF-8 長度，無錯誤時 error_code 為 null |

limits.set 更新本期上限與單機限制，未指定硬體欄位保持原設定，明確傳 null 解除該項手動上限。模型 profile 的 limits 只描述容量與計價，與 system.status 中的節點 limits 分開。

### 計價與模型介面

```json
{"v":1,"id":"q1","method":"profile.create","params":{"kind":"chat_completions","endpoint":"https://provider.example/v1/chat/completions","model":"demo","limits":{"context_tokens":8192,"max_output_tokens":1024,"input_micro_per_million":1000000,"output_micro_per_million":2000000,"price_version":"demo-1"}}}
```

以上為假資料。預留金額為輸入上界乘輸入費率，加上輸出上限乘輸出費率，再除以一百萬並向上取整。輸入上界採模型的完整上下文容量。

串流收到正常結束才算完成。達到輸出上限時回傳 `output_limit` 並保留已收到的內容。沒有用量回報時，費用維持待對帳。

## 一段完整對話

已透過 hello 建立連線，並已有專案 p1、對話 s1、模型設定 m1 與估價取得的 approval a1。下列每行代表一個獨立 JSON 幀的內容。

```jsonl
{"v":1,"id":"q2","method":"run.start","params":{"project_id":"p1","session_id":"s1","profile_id":"m1","prompt":"退款重試要驗證什麼？","max_output_tokens":128,"approval":"a1"}}
{"v":1,"id":"q2","result":{"run_id":"r1","state":"queued","reserved_usd_micro":8448}}
{"v":1,"id":"q3","method":"events.subscribe","params":{"project_id":"p1","run_id":"r1","after_seq":0}}
{"v":1,"id":"q3","result":{"subscription_id":"sub1"}}
{"v":1,"event":"run.queued","seq":11,"run_id":"r1","at":"2026-12-18T01:00:00Z","data":{}}
{"v":1,"event":"run.running","seq":12,"run_id":"r1","at":"2026-12-18T01:00:01Z","data":{"profile_id":"m1"}}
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
