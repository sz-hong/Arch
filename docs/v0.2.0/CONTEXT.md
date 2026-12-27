# Stage 12 動態上下文與原文回查

[長期設計](../context.md) · [執行流程](../v0.1.0/RUNTIME.md) · [本機 API](../v0.1.0/API.md) · [安全邊界](../../SECURITY.md)

Core 在單輪呼叫前建立一份可核對的輸入。它保留當輪任務、系統訊息和輸出空間，再選取同一專案與對話內的歷史。全程由程式執行，沒有額外的模型呼叫。這一階段沒有啟用 GraphRAG、模型摘要、分支 Session 或供應商快取。

[Stage 15](../v0.3.0/MEMORY.md) 新增原生 CLI 的 `context.memory_ids`。引用的來源限本機模擬使用，會計入視窗，執行與回查時均須通過權限與版本檢查。

## 在 Studio 使用

1. 連接原生 Core，在「執行檢視」打開「輸入快照」。視窗條顯示輸入、輸出預留、格式與餘量及剩餘空間。展開「歷史取捨與原文」可以查看每一輪的保留或省略原因，按「查原文」讀取當時的問答。
2. 使用外部模型時，可在草稿旁勾選「不帶入歷史」。這次輸入就只包含系統訊息和草稿。這個選項不會刪除歷史，也不會禁止這次問答被未來的任務選入。
3. 送出前展開「核對將送出的訊息」，檢查預覽、目的地、輸出上限與預留金額。返回編輯不會向模型發出請求。若估價或內容變動，需重新確認。

離線網頁示範沿用簡化的 Mock。完整選取、雜湊驗證、HTTPS 測試與來源回查需原生 Core。舊版 Run 未保存取捨依據，仍可讀取原本的快照。

## 容量與選取

| 檢查 | 實作 |
| --- | --- |
| 快照上限 | 序列化後的訊息陣列 UTF-8 bytes 加上每個最大輸出 token 預留 4 bytes，合計至多 256 KiB |
| Mock | 每個序列化 Unicode 純量算 1 個模擬 token，預設視窗 262144。mock-metered 沿用現行模擬費率 |
| Chat Completions | 按設定的 context_tokens 控制容量。計算訊息陣列與 Gateway 請求外框的 UTF-8 bytes，每 byte 暫估 1 token，再扣除 256 tokens 餘量及輸出預留 |
| 經費 | 遠端仍以完整模型容量乘輸入單價，加上最大輸出費用預留。供應商回報的用量另行結算，缺少回報時沿用待對帳流程 |

遠端計數用於篩選輸入，無法保證和供應商 tokenizer 相符。估價的 input_tokens 保留 null。縮小視窗不會降低遠端預留金額。必要輸入放不下時回傳 context_limit，完整保留當輪原文。未指定 context 的免費 mock 沿用排隊後才組裝的行為，其他模式在受理前組裝。

[組裝器](../../crates/adapters/src/postgres/context.rs)從最新的 completed 輪次開始，依 created_at、id 排序。預設看 16 輪，最多 32 輪，先查索引、大小與公開範圍，累計讀取歷史正文最多 512 KiB。另查一筆判定 more_history。先保留最新的完全相同問答。若整輪放不下，嘗試折疊完全相同的連續行並標記省略行數。仍超限就略過該輪，繼續嘗試較小的舊輪次。輸入中問答順序保持由舊至新。

## 原生操作

依[開發指南](../../CONTRIBUTING.md)啟動測試公司的 Core，建立專案 P 和對話 S，設定一個執行名額並解除暫停。以下每行是一次 `target/debug/arch-core --request` 的輸入。將 start 回傳的 run_id 代入 R，從 run.get 的 context.history 選取含 sha256 的 run_id 代入 H。

```jsonl
{"v":1,"id":"estimate12","method":"run.estimate","params":{"project_id":"P","session_id":"S","profile_id":"mock","prompt":"檢查上次測試失敗的原因","max_output_tokens":1024,"context":{"window_tokens":8192,"history_turns":16}}}
{"v":1,"id":"start12","method":"run.start","params":{"project_id":"P","session_id":"S","profile_id":"mock","prompt":"檢查上次測試失敗的原因","max_output_tokens":1024,"context":{"window_tokens":8192,"history_turns":16}}}
{"v":1,"id":"get12","method":"run.get","params":{"project_id":"P","run_id":"R"}}
{"v":1,"id":"source12","method":"run.source","params":{"project_id":"P","run_id":"R","source_run_id":"H","field":"output","offset":0}}
```

run.estimate 和 run.start 的 context 為選填物件。省略不需要的欄位，拒絕未知欄位與 null。

| 欄位 | 用途 |
| --- | --- |
| agent | 原生 CLI 或 [Studio](STUDIO.md) 指定[多步執行政策](AGENT.md)，僅支援外部 Chat Completions 設定。估價計入工具宣告，後續每一步重新檢查容量 |
| window_tokens | 可自行縮小至 1 以上，不能超過模型視窗 |
| history_turns | 0 至 32，設為 0 不讀取歷史正文 |
| local_only | 僅允許本機模型，整輪不再自動帶入後續輸入。仍保存在本機與備份 |
| skill_binding_id | 本機 CLI 指定一個有效的 [Skill 綁定](SKILLS.md)。核對原始文件及相依授權後，僅帶入描述 |
| mcp_client_id | 本機 CLI 指定一個同對話的 [MCP Client 綁定](MCP.md)。僅帶入已核准的工具宣告，不連線、不執行工具 |

帶有能力描述的輪次自動標為 local_only。這些描述按資料處理，無法賦予執行權。排隊派送和讀取輸入快照時都會再次驗權。已經讀取的文字無法收回。Studio 可指定 history_turns 與 agent。把本機 Skill 或 MCP 描述加入上下文仍限 CLI。

## 取捨紀錄與安全

- [run_context](../../crates/adapters/src/context.sql) 與 Run 在同一交易保存選取政策、manifest 和遠端核准雜湊。免費 mock 延後組裝時在領取交易寫入。既有串流 checkpoint_json 繼續只記錄輸出進度。原始問答保留在各自的 Run。
- run.estimate 與 run.get 回傳 context。before_units 為必要輸入和可用歷史在去重、折疊、容量篩選前的總計，input_units 是最終訊息用量。兩者均不含請求外框與輸出預留。history 由新至舊列出 kept、folded、capacity、duplicate、local_only、sensitive 或 read_limit。omitted 只統計本次候選中的略過筆數。
- run.source 只允許目前未封存專案、同對話且選取紀錄有雜湊的已完成來源。每頁重新核對原問答的 SHA-256，內容有變回 integrity_error。field 限 prompt 或 output，offset 為 UTF-8 byte 邊界。每次回傳最多 32 KiB，使用 next_offset 續讀直到 eof。未讀或受保護來源不能從此入口取得。
- 遠端估價回傳 preview。常見憑證標記出現在當輪時回 sensitive_input，出現在歷史時排除該輪。強制外送本機內容會回 context_denied。派送前取得金鑰後再檢查完整金鑰原文，重建輸入並比對核准、快照與預留。若不一致，停止送出並釋放預留。規則可能誤判或漏判，請勿輸入真實秘密。

## 驗證

Linux 非 root 帳號執行以下測試。測試使用臨時資料庫、合成資料與本機 HTTPS 模擬器。

```sh
cargo build --locked -p arch-core
python3 -B scripts/check_context.py
python3 -B scripts/check_gateway.py
pnpm build
python3 -B scripts/check_gateway.py --studio
```

Linux x86_64 實測以 950 行完全相同的合成日誌和一行未解問題組成歷史輸入。8,192 視窗預留 1,024 輸出，候選問答加必要輸入從 26,779 降至 295 個模擬單位，兩頁完整取回 36,120 bytes 原始提示。這組特例只驗證重複行處理，不代表一般任務的節費比例。
