# 混合通訊協議與外部整合

## 已確認的方向

Arch 採用混合通訊協議（D），支援 Public API、CLI、SDK，並可作為 MCP Server 讓其他工具在授權範圍內調用公司能力。各入口共用 Core 的命令、授權、預算、事件與錯誤語意。

v0.1.0 先驗證 Studio、本機 Core 和模型端點的流程。對外服務與開發工具是後續交付目標。以下路徑、工具名稱、SDK 語言及推出順序均為提案。

[Stage 11 本機 MCP](../v0.2.0/MCP.md)已驗證試算工具的雙向授權。下方 Run 與外部身分範例仍為提案。

## 通訊分工

| 呼叫方向 | 協議與責任 |
| --- | --- |
| React → Tauri → 本機 Core | 受限 Tauri IPC，原生端使用 Unix domain socket 或 Windows named pipe，沿用[本機協議](API.md) |
| CLI → Core | 本機沿用 IPC，遠端使用 HTTPS。支援人工閱讀與 JSON 輸出 |
| Web、SDK、外部程式 → Core | 版本化 REST API，先用 SSE 訂閱事件，需要雙向即時控制時再評估 WebSocket |
| Core ↔ 遠端 Worker | gRPC 與雙向 TLS。採用節點身分、租約與心跳，沿用 [Worker 訊息語意](API.md)，以 Protobuf 編碼 |
| Agent ↔ Agent | Actor 信箱及內部事件，受[通訊與隱私政策](../communication.md)限制 |
| Arch → 模型供應商 | Gateway 轉換供應商 API，文字串流首選 HTTPS 與 SSE |
| Arch → 外部 MCP Server | Arch 是 MCP Client，經工具授權後使用外部能力 |
| 外部 MCP Client → Arch | Arch 是 MCP Server，提供經篩選的工具。先支援本機 stdio，再評估遠端 Streamable HTTP |

## 同一個工作如何從不同入口操作

以下範例使用既有專案 p1、對話 s1 與執行 r1。SDK 可先從 TypeScript 或 Python 擇一，依 OpenAPI 產生型別並共用測試資料。MCP 工具使用標準 tools/list 與 tools/call。表內示意名稱尚未實作。

| Core 命令 | HTTPS 路徑 | CLI 子命令 | SDK 方法 | MCP 工具 |
| --- | --- | --- | --- | --- |
| run.start | POST /v1/projects/p1/runs | run start | runs.start | arch_run_start |
| run.get | GET /v1/projects/p1/runs/r1 | run get | runs.get | arch_run_get |
| run.read | GET /v1/projects/p1/runs/r1/output | run output | runs.output | arch_run_output |
| run.cancel | POST /v1/projects/p1/runs/r1/cancel | run cancel | runs.cancel | arch_run_cancel |

例如外部工具要請總經理分析退款流程，可先提交下列請求。範例省略授權標頭。profile_id 只能引用已授權的模型設定，不能藉此改變公司的模型分配。

```http
POST /v1/projects/p1/runs HTTP/1.1
Host: arch.example
Content-Type: application/json
Idempotency-Key: refund-review-01

{"session_id":"s1","profile_id":"mock","prompt":"列出退款重試的驗證項目","max_output_tokens":128}
```

1. 轉接層將路徑參數與本文轉成 run.start。Core 完成授權與預留後回 HTTP 202，包含 run_id、state、reserved_usd_micro。受理不代表完成。
2. SDK 或 CLI 可訂閱 GET /v1/projects/p1/runs/r1/events，SSE 的 id 對應 seq，Last-Event-ID 對應 after_seq。MCP 可直接查狀態並分段取回輸出。關閉連線不會取消工作。
3. 會改變狀態的請求使用穩定的操作鍵。REST 使用 Idempotency-Key，CLI、SDK 與 MCP 以參數傳入。Core 依公司、已驗證的呼叫者及操作鍵建立內部 request_id，不能只用 MCP 傳輸層的 JSON-RPC id。相同身分及操作鍵跨入口重送時，參數相同回原結果，參數衝突回 id_conflict。回傳前重查權限。
4. REST 錯誤保留 Core 的 code、message 與 retryable。驗證失敗回 401，越權回 403 或隱藏資源的 404，id_conflict 回 409，限流回 429。SDK、CLI 與 MCP 保留相同業務錯誤碼。

## 授權與驗收

- 遠端入口預設關閉。外部應用有獨立身分、到期與撤銷機制、專案範圍、操作權限、頻率及費用上限。本機 stdio 同樣檢查呼叫者權限。Worker、外部應用及 Owner 的憑證不可互用。
- 啟動、查詢、讀取輸出、讀取原始輸入與取消分別授權。此處 output 固定對應 run.read 的 output 欄位。工具探索只列可用項目，實際呼叫再次驗證。預設不向外部工具提供 Owner 專屬核准、內部監察紀錄、金鑰或任意命令執行。
- 記錄直接呼叫者與委派來源，限制委派深度，避免 Arch 透過另一個 MCP Server 反覆呼叫自身。撤權後停止後續事件投遞，禁止用舊游標重新讀取。
- 驗收時以同一測試身分從 CLI 與 SDK 重送一次操作，只能產生一筆 Run 和預留。另以唯讀 MCP 身分觀察該 Run，確認不可取消、讀取私人輸入或跨專案存取。測試斷線補讀、撤權與失效 Worker 租約。
