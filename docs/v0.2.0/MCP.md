# Stage 11 本機 MCP 試算

[通訊設計](../v0.1.0/INTEGRATIONS.md) · [原生工具](TOOLS.md) · [隔離 Worker](SANDBOX.md) · [安全邊界](../../SECURITY.md)

Owner 可以讓 Arch 擔任 MCP Client，向指定的測試服務試算模型費用。也可以讓 Arch 擔任 stdio Server，供本機程式呼叫同一項試算。兩個方向各有自己的綁定與撤權。預設不提供任何工具。

Linux x86_64 已用合成資料驗證 MCP 2025-06-18 的工具子集。只允許 `cost.quote` 1.0.0。一次試算只傳四個整數，無模型呼叫、預留或扣款。不接受工作區內容、任意執行檔、遠端網址或模型提出的操作。

## 快速驗證

依[開發指南](../../CONTRIBUTING.md)準備 PostgreSQL 與 psycopg。以下測試以非 root 帳號建立暫時公司和本機 HTTP 測試服務，驗證完成後自動清理。

```sh
cargo build --locked -p arch-core
python3 -B scripts/check_mcp.py
```

## Owner 設定

依[工具操作流程](TOOLS.md)啟動測試公司的 Core，建立專案 P 與對話 S，設定一個執行名額並解除暫停。以下每行分別送給一次 `target/debug/arch-core --request`。依序將 g11 回傳的 grant_id 代入 G，將 c11 和 s11 回傳的 mcp_id 分別代入 C 與 E。

```jsonl
{"v":1,"id":"g11","method":"tool.grant","params":{"project_id":"P","session_id":"S","capability":"cost.quote","version":"1.0.0","ttl_seconds":600}}
{"v":1,"id":"c11","method":"mcp.register","params":{"project_id":"P","session_id":"S","grant_id":"G","channel":{"transport":"client_stdio"}}}
{"v":1,"id":"s11","method":"mcp.register","params":{"project_id":"P","session_id":"S","grant_id":"G","channel":{"transport":"server_stdio"}}}
{"v":1,"id":"l11","method":"mcp.list","params":{"project_id":"P","session_id":"S"}}
{"v":1,"id":"d11","method":"mcp.describe","params":{"mcp_id":"C"}}
{"v":1,"id":"i11","method":"tool.invoke","params":{"project_id":"P","session_id":"S","grant_id":"G","mcp_client_id":"C","capability":"cost.quote","version":"1.0.0","args":{"input_tokens":80,"output_tokens":50,"input_micro_per_million":250000,"output_micro_per_million":1000000}}}
```

- `mcp.register` 在 PostgreSQL 建立不可改派的 mcp_binding。只核准固定介面，註冊時不連線。到期日繼承自 tool_grant，同一次操作不能混用 Client、Server 或 Skill 綁定。
- `mcp.list` 只列指定專案和對話目前可用的摘要，每頁 20 筆，使用 next_cursor 接續。Owner 可按 ID 用 `mcp.describe` 讀取本地核准的完整 Schema。兩者均不代表對端在線。
- i11 透過內建隔離測試服務試算，結果為 quoted_usd_micro 等於 70，cost_usd_micro 等於 0。帶相同請求 ID 與內容重送時會重查授權，成功後沿用原收據，不再連線。

## 本機程式使用 Arch

將 E 代入 `target/debug/arch-core --mcp-serve E`，在同一程序的標準輸入逐行傳送以下訊息。每行結尾需換行，通知不回覆。

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"example","version":"1"},"capabilities":{}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"cost.quote","arguments":{"input_tokens":80,"output_tokens":50,"input_micro_per_million":250000,"output_micro_per_million":1000000}}}
```

工具只回傳試算數字的 structuredContent 和相同資料的文字表示。程式無法從這條管道讀取內部 ID、指定其他專案或執行 Owner 命令。每次有效的 tools/call 都使用獨立的 Core 請求 ID。JSON-RPC id 僅用於配對回覆，重送會再做一次零費用純計算。尚未支援具副作用的委派。stdio 入口沿用目前 OS 帳號的信任範圍，mcp_id 是設定識別碼，不是外部應用憑證。

## Arch 連接測試服務

| channel.transport | 實際行為 |
| --- | --- |
| client_stdio | 只啟動同一份 arch-core 的內建報價程序，以 stdio 執行四步交換後回收 |
| client_http | 需另在 channel 提供整數 port，範圍 1024 至 65535。只向 `http://127.0.0.1:<port>/mcp` 傳送 Streamable HTTP 的無狀態 POST，通知限 202 空回覆，請求限 200 JSON |
| server_stdio | 啟用上述本機 stdio 入口，不開啟 HTTP 監聽 |

Client 每次派送都先握手，再探索工具，最後才傳送試算參數。interface_sha256 固定握手結果和單一工具宣告，包含服務名稱、版本、工具名、描述與輸入輸出 Schema。回覆須符合[固定契約](../../crates/adapters/src/mcp.rs)。錯誤身分宣告、額外工具、重複 JSON 欄位、夾帶文字、金額不符均拒絕。服務名稱與版本可被仿冒，HTTP 僅適合可信的本機測試服務及合成數字。未提供 TLS、憑證、SSE 或跨請求 Session。

Core 控制 HTTP 目的地和請求內容，停用代理、重新導向及自動重試。HTTP 正文交給隔離程序檢查，程序只能從標準輸入讀取及寫入標準輸出。沿用 Stage 09 的資源限制與系統呼叫探測，另准許 brk 配置受限的堆積記憶體。每則訊息最多 16 KiB，交換限時 1200 毫秒，隔離程序最多 96 MiB 虛擬位址空間與 1 秒 CPU。Client 只在 Linux x86_64 啟用。其他平台的 Server 尚未驗收。

## 撤權與查核

```jsonl
{"v":1,"id":"x11","method":"mcp.disable","params":{"project_id":"P","session_id":"S","mcp_id":"C"}}
{"v":1,"id":"r11","method":"tool.revoke","params":{"project_id":"P","session_id":"S","grant_id":"G"}}
{"v":1,"id":"h11","method":"tool.history","params":{"project_id":"P","session_id":"S"}}
```

x11 只停用 C。r11 使所有依附 G 的綁定失效，即使 stdio 已連線也無法再列出或呼叫工具。撤權會中止相符的待處理工作，已傳出的數字無法收回。公司暫停、專案封存、授權到期或介面已變更時禁止使用。重新啟動沿用工具派送復原流程，不自動重送。

h11 可查 tool.mcp.registered、tool.mcp.disabled，以及派送、拒絕、中斷與完成事件。事件保留授權範圍、通道、雜湊和試算結果，不保存對端原始正文。常見失敗包括 mcp_denied（綁定不適用）、mcp_mismatch（對端不符）、output_limit、worker_timeout 和 worker_interrupted。Studio 操作介面及模型自主選用另依[路線圖](../v0.1.0/ROADMAP.md)排程。
