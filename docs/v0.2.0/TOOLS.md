# Stage 08 工具執行引擎

[路線圖](../v0.1.0/ROADMAP.md) · [完整工具設計](../v0.1.0/TOOLS.md) · [本機協議](../v0.1.0/API.md) · [安全邊界](../../SECURITY.md)

本階段先讓本機 Owner 在一個總經理對話中授權、呼叫與稽核兩項內建工具。解析、授權、去重和運算都由程式處理。每次呼叫的模型請求數與實際費用都為零。沿用 IPC v1，未變更發行版本及 Stage 07 驗收基線。

| 能力和版本 | 來源與實際操作 | 完成條件 |
| --- | --- | --- |
| workspace.read 1.0.0 | Owner 授權時提供一份最多 32768 UTF-8 bytes 的文字快照。grant_id 同時識別這份固定輸入，不接受主機路徑 | 重新計算 SHA-256，核對授權時的雜湊。完整內容須符合 max_bytes，超限回 output_limit，無截斷 |
| cost.quote 1.0.0 | 計算指定輸入與輸出 token 數按兩種費率的合計，費率單位為每百萬 tokens 的微美元 | 加總後除以一百萬，向上取整一次。各參數與結果均為 0 至 9007199254740991 的整數。回傳 quoted_usd_micro，不預留預算 |

## 在隔離環境重現

Linux 非 root 帳號依[開發指南](../../CONTRIBUTING.md)備妥 PostgreSQL 與 psycopg 後執行以下指令。測試會建立臨時公司、兩個專案和三個對話，使用獨立家目錄，結束時清理。首次試用建議跑這個測試，避免更動日常使用的公司。

```sh
cargo build --locked -p arch-core
python3 -B scripts/check_native_tools.py
```

### 手動操作

在測試公司啟動 Core。用 project.create、session.create 取得 P 和 S，以 limits.set 設定一個執行名額並以 system.resume 解除暫停。以下每行為一次 `arch-core --request` 的標準輸入，逐行執行並換入實際 ID。第一次授權回傳的 grant_id 代入 G。換一份內容時需使用新請求 ID 和新授權。請只使用合成文字。

```jsonl
{"v":1,"id":"g1","method":"tool.grant","params":{"project_id":"P","session_id":"S","capability":"workspace.read","version":"1.0.0","ttl_seconds":300,"snapshot":"報告🍵"}}
{"v":1,"id":"l1","method":"tool.list","params":{"project_id":"P","session_id":"S"}}
{"v":1,"id":"i1","method":"tool.invoke","params":{"project_id":"P","session_id":"S","grant_id":"G","capability":"workspace.read","version":"1.0.0","args":{"max_bytes":10}}}
{"v":1,"id":"r1","method":"tool.revoke","params":{"project_id":"P","session_id":"S","grant_id":"G"}}
{"v":1,"id":"i2","method":"tool.invoke","params":{"project_id":"P","session_id":"S","grant_id":"G","capability":"workspace.read","version":"1.0.0","args":{"max_bytes":10}}}
{"v":1,"id":"h1","method":"tool.history","params":{"project_id":"P","session_id":"S"}}
```

i1 收到 text、bytes=10、output_sha256、operation_id、agent_id、授權和目的地等資訊。撤權後 i2 及重送 i1 均回 tool_denied。h1 可查到 tool.granted、tool.completed、tool.revoked、tool.denied 與時間，事件按新到舊排列。重送既有請求不新增操作。

以下另以報價授權回傳的 grant_id 代入 Q。這組測資預期報價 70 微美元，執行費用 cost_usd_micro 為 0。

```jsonl
{"v":1,"id":"g2","method":"tool.grant","params":{"project_id":"P","session_id":"S","capability":"cost.quote","version":"1.0.0","ttl_seconds":300}}
{"v":1,"id":"i3","method":"tool.invoke","params":{"project_id":"P","session_id":"S","grant_id":"Q","capability":"cost.quote","version":"1.0.0","args":{"input_tokens":80,"output_tokens":50,"input_micro_per_million":250000,"output_micro_per_million":1000000}}}
```

## 命令與權限

- 每次由 Core 依 project_id 與 session_id 查出總經理。不得指定身分、主機、憑證或外送目的地。現階段信任已通過本機 IPC 認證的 OS 帳號。同帳號程式也可能取得 Owner 權限。[Stage 14 桌面橋接](STUDIO.md)可管理授權，tool.invoke 只接受固定範例試算。
- tool.grant 的 ttl_seconds 為 1 至 86400 秒，期間可多次呼叫。工具版本與[契約字串](../../crates/runtime/src/tools.rs)的 SHA-256 都需相符。契約雜湊只識別宣告，無法驗證執行檔真偽。tool.revoke 永久撤銷這一筆授權，公司暫停時仍能撤權。重送舊 grant 只回原始收據，當下資格以重新驗權為準。
- tool.list 按 grant_id 遞增，每頁至多 20 筆符合範圍的有效授權。以 next_cursor 作下一次 cursor。tool.history 以 next_before_seq 作下一次 before_seq，每頁至多 20 筆。下一頁值為 null 時結束。跨範圍游標回 cursor_expired。封存專案仍可查歷史。
- tool.invoke 缺權、過期、跨範圍、版本失效、撤權或專案封存回 tool_denied。公司暫停回 paused，名額關閉、主機負載受限或已有模型正在執行回 busy。快照雜湊不符回 integrity_error。這些結果不觸發模型或自動重試。解除阻塞後以新 id 提出新操作。
- 拒絕未知方法、工具、欄位與錯誤型別。原生入口與 IPC 在建構 JSON 物件前拒絕重複鍵，該幀無法安全判定 id 時直接結束。未通過格式檢查的輸入不產生工具事件。

## 收據與復原

[PostgreSQL Adapter](../../crates/adapters/src/postgres/tools.rs)沿用 request_id 交易鎖與規範化請求雜湊。工具執行前鎖定公司、專案與授權列，重查到期時間。只有受限的同步運算可在這筆交易內完成。收據與事件共同提交之後才回傳結果。提交失敗回 storage_error，沒有已提交收據時可重送原請求。相同 id 更改內容回 id_conflict。

重送已完成請求仍須重新驗權。報價從收據讀取，文字須重查授權與快照雜湊，重啟也沿用同一 operation_id。已拒絕的請求固定回原錯誤。事件的 actor 是 Owner，agent_id 對應該對話的總經理。工具結果只交還本機呼叫者，沒有送進模型上下文、提示詞或 run 事件流。

[新增 SQL](../../crates/adapters/src/tools.sql)在 Core 啟動交易內增加 tool_grant、索引、投影函式與撤權保護，保留既有 v1 結構。文字保存在 tool_grant.snapshot，事件及收據只含中繼資料。撤權和過期會阻止 API 讀取，原文仍留在資料庫與備份。請勿輸入金鑰。回復舊版前保存稽核資料並依[回復流程](../v0.1.0/CANDIDATE.md)使用相容備份。恢復舊快照須先暫停，逐筆核對後來的撤權，再決定是否恢復。

## 驗收與下一階段

[Linux 整合測試](../../scripts/check_native_tools.py)已驗證範圍隔離、授權期限、拒絕未宣告參數、重複鍵、UTF-8 上限、併發去重、重啟、篡改快照與契約、撤權、封存、稽核分頁、事件寫入失敗回滾以及零帳務變更。測試使用受管 PostgreSQL 與實際 Core。模型、Shell、外部檔案、MCP 和其他作業系統均未參與這條測試。

08 目前由 Owner 發起獨立操作，沒有自動模型選工具、Run 步驟、外部副作用或背景工具佇列。[Stage 09](SANDBOX.md) 已加入 Linux x86_64 固定用途的單檔讀取 Worker。其他外部程式仍需個別驗證隔離及回收。外部 I/O 必須離開交易並另行處理取消和未知結果。
