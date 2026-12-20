# Stage 13 總經理多步執行

[路線圖](../v0.1.0/ROADMAP.md) · [核准輸入](CONTEXT.md) · [工具授權](TOOLS.md) · [安全邊界](../../SECURITY.md)

Owner 可以核准總經理在同一次 Run 中向模型提問、執行費用試算，再把試算結果交給同一端點繼續回答。模型也可以直接回覆。可透過原生 CLI 或 [Studio 工具管理中心](STUDIO.md)啟用，Studio 的「執行檢視」可展開每次模型呼叫，查看用量、決策、試算參數、結果及停止原因。這些紀錄呈現可觀察的操作，沒有擷取模型內部推理。

未指定 `context.agent` 時沿用原本單輪流程。多步模式限支援非串流 function calling 的 HTTPS Chat Completions 設定，僅允許內建 `cost.quote@1.0.0`。Mock、工作區讀取、Skill、MCP 及其他 Agent 委派均未開放。核對已知數字時可直接用 [tool.invoke](TOOLS.md) 試算，模型費用為零。

## 先在本機重現

依[開發指南](../../CONTRIBUTING.md)準備 Linux 非 root 測試環境。第一組指令建立臨時公司、金鑰庫、PostgreSQL 和本機 HTTPS 模擬器。第二組加上 Chromium 與 CLI 測試橋接，驗證 Studio 顯示。兩者都不需要真實 API 金鑰。

```sh
cargo build --locked -p arch-core
python3 -B scripts/check_gateway.py --agent

pnpm build
python3 -B scripts/check_gateway.py --agent --studio
```

[測試案例](../../scripts/check_agent.py)中，前兩步各提出一次試算，結果分別為 70 與 71 微美元。第三步提供最終回答。模型每次回報輸入 101、輸出 20 tokens，每步按設定費率向上取整為 46 微美元，合計 138 微美元。試算結果不會記入帳單。

## 原生操作

以下請求若使用真實供應商會產生費用。先建立專案 P、總經理對話 S、已綁定金鑰的模型設定 M，確認公司已解除暫停、允許派送且當月預算足夠。範例採用視窗 8192、每步最大輸出 128，每百萬輸入及輸出 tokens 的單價分別為 250000 與 1000000 微美元。請依實際設定核對上限。

每行分別送到 `target/debug/arch-core --request` 的標準輸入。先取得授權，將回傳的 grant_id 代入 G，再估價。

```jsonl
{"v":1,"id":"grant13","method":"tool.grant","params":{"project_id":"P","session_id":"S","capability":"cost.quote","version":"1.0.0","ttl_seconds":600}}
{"v":1,"id":"estimate13","method":"run.estimate","params":{"project_id":"P","session_id":"S","profile_id":"M","prompt":"請用工具試算輸入 80、輸出 50 tokens 的費用。每百萬 tokens 的輸入與輸出單價分別為 250000 和 1000000 微美元。","max_output_tokens":128,"context":{"history_turns":0,"agent":{"grant_id":"G","allow_quote_result":true,"max_steps":3,"max_total_tokens":30000,"max_cost_usd_micro":6528,"timeout_seconds":60}}}}
```

檢查模型設定、preview 訊息、context.agent 中的政策、工具宣告、結果欄位以及 reserved_usd_micro。核准涵蓋初始輸入與後續可追加的資料種類。後續數值由執行時產生。確認後將 approval 代入 A，使用相同參數啟動。再將 run_id 代入 R 查閱。最後一行可在任何時候撤權。

```jsonl
{"v":1,"id":"start13","method":"run.start","params":{"project_id":"P","session_id":"S","profile_id":"M","prompt":"請用工具試算輸入 80、輸出 50 tokens 的費用。每百萬 tokens 的輸入與輸出單價分別為 250000 和 1000000 微美元。","max_output_tokens":128,"context":{"history_turns":0,"agent":{"grant_id":"G","allow_quote_result":true,"max_steps":3,"max_total_tokens":30000,"max_cost_usd_micro":6528,"timeout_seconds":60}},"approval":"A"}}
{"v":1,"id":"get13","method":"run.get","params":{"project_id":"P","run_id":"R"}}
{"v":1,"id":"answer13","method":"run.read","params":{"project_id":"P","run_id":"R","field":"output","offset":0}}
{"v":1,"id":"history13","method":"tool.history","params":{"project_id":"P","session_id":"S"}}
{"v":1,"id":"revoke13","method":"tool.revoke","params":{"project_id":"P","session_id":"S","grant_id":"G"}}
```

## 限額與停止條件

[執行政策](../../crates/runtime/src/agent.rs)要求下列欄位齊全。修改政策、工作內容、目的地或費率需重新估價。每次發送前都會重建初始輸入並比對核准。

| 欄位 | Core 如何處理 |
| --- | --- |
| grant_id | 核對公司、專案、對話、總經理、能力、版本、契約、期限與撤權狀態。模型無法指定授權 |
| allow_quote_result | 必須明確設為 true，同意向相同端點追加標準化試算要求與數字結果 |
| max_steps | 2 至 6 次模型請求，包含最終回答。最後一步仍要求工具時以 step_limit 停止 |
| max_total_tokens | 1 至 10 億，累計每次回報的輸入與輸出。剩餘量需容納完整模型視窗加最大輸出，否則回 token_limit |
| max_cost_usd_micro | 1 至 9007199254740991。一次預留所有步驟的最高估價，超限回 budget_exceeded。範例為 2176 × 3 = 6528 微美元 |
| timeout_seconds | 1 至 300 秒，涵蓋開始執行後的憑證查詢、派送檢查和所有模型往返。排隊時間另計。逾時回 deadline_exceeded，個別連線也可能提早逾時 |

- [Gateway](../../crates/adapters/src/gateway/functions.rs) 送出 `stream:false`、`tool_choice:"auto"`、`parallel_tool_calls:false`，僅宣告 `cost_quote`。要求單一選項、完整 JSON、有效 usage，回應上限 512 KiB。只接受文字結尾或單一結構化函式要求，拒絕夾帶文字、多工具、額外參數或其他函式。
- [Core](../../crates/adapters/src/postgres/agent.rs) 在取得回應後重新驗權。重複呼叫 ID 或相同的標準化參數會觸發 loop_detected。通過檢查才執行本機計算。後續訊息只追加核對過的函式名稱、呼叫 ID、四個整數及工具回覆 `{"quoted_usd_micro":70}`。每一步都會計入新的請求大小，超過視窗回 context_limit，不會悄悄刪改初始輸入。
- 最終純文字回答一次寫入並產生 run.delta。中途的工具要求不會成為回答。歷史選取仍依 [Stage 12](CONTEXT.md) 處理，後續 Run 可能帶入本次已完成的問答。

## 稽核與復原

[資料表](../../crates/adapters/src/agent.sql)以 run_id 和 step 配對。應用角色可讀取與新增，無更新及刪除權。單輪任務的 run.get.agent_steps 為空陣列。

| 時點 | 可查證紀錄 |
| --- | --- |
| 請求前 | agent_call 與 run.model_requested 記下 operation_id、請求 SHA-256、步數和時間。此紀錄不能證明供應商已收到請求 |
| 收到有效用量 | agent_observation 與 run.model_observed 保存該步輸入、輸出、金額與決策。agent_steps 依序列出 tool、answer 或 stopped。沒有觀察結果時 decision 和費用皆為 null |
| 處理工具 | run.tool_completed 或 run.tool_denied 可由 events.subscribe 與 tool.history 查詢。工具本身費用為零。成功試算的參數和結果可在 run.get 展開 |
| 結束 | run.provider 記錄 requested_steps 和 observed_steps。非串流模式沒有 SSE 完成標記。完整回報按步計費後加總，仍可能因供應商超量而超出預留 |

取消、缺少有效用量、網路中斷或程序崩潰時，Core 不會自動重送可能已計費的請求。正常結束且未登記請求時釋放預留。若已有請求缺少回報，保留全額預留並標記 pending。程序重啟時沿用 interrupted 與待對帳流程。核對供應商帳單後，以 usage.resolve 提交整個 Run 的實際總額和憑據引用，金額不得低於已記錄的費用合計。撤權無法收回已發送的請求。
