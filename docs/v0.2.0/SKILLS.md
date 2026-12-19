# Stage 10 本機 Skill 目錄與版本授權

[能力資產設計](../capabilities.md) · [工具授權](TOOLS.md) · [隔離 Worker](SANDBOX.md) · [範例 SKILL.md](../../examples/skills/quote-review/SKILL.md)

本機 Owner 可安裝一份純文字 Skill，按專案與對話綁定版本，搜尋摘要並按需讀取正文。Skill 不會自行建立授權、執行程式、載入其他檔案或向模型送出內容。使用者仍透過本機 CLI 指定操作。此階段沒有自動選用 Skill、注入模型上下文、部門管理或 Studio 編輯介面。

## 實際操作

用 Linux 非 root 帳號依[開發指南](../../CONTRIBUTING.md)準備 PostgreSQL。要在臨時測試公司走完以下流程，可執行 `cargo build --locked -p arch-core` 和 `python3 -B scripts/check_skills.py`。測試完成後自動清理資料。

手動操作請先啟動測試公司的 Core，依[工具範例](TOOLS.md)建立專案與對話，設定一個執行名額並解除暫停。在 repo 根目錄將檔案經標準輸入交給原生 CLI，參數 install-10 是這次安裝的請求 ID。

```sh
target/debug/arch-core --install-skill install-10 < examples/skills/quote-review/SKILL.md
```

這等同於透過 IPC v1 送出 `skill.install`，參數為 markdown 字串。將結果中的 skill_id 代入 V，將專案與對話 ID 代入 P、S。以下每行分別作為一次 `target/debug/arch-core --request` 的標準輸入。將 g10 回傳的 grant_id 代入 G，將 b10 回傳的 binding_id 代入 B。

```jsonl
{"v":1,"id":"c10","method":"skill.catalog","params":{"query":"費用"}}
{"v":1,"id":"g10","method":"tool.grant","params":{"project_id":"P","session_id":"S","capability":"cost.quote","version":"1.0.0","ttl_seconds":600}}
{"v":1,"id":"b10","method":"skill.bind","params":{"project_id":"P","session_id":"S","skill_id":"V","grant_ids":["G"],"ttl_seconds":300}}
{"v":1,"id":"l10","method":"skill.list","params":{"project_id":"P","session_id":"S","query":"quote"}}
{"v":1,"id":"r10","method":"skill.load","params":{"project_id":"P","session_id":"S","binding_id":"B","max_bytes":4096}}
{"v":1,"id":"i10","method":"tool.invoke","params":{"project_id":"P","session_id":"S","skill_binding_id":"B","grant_id":"G","capability":"cost.quote","version":"1.0.0","args":{"input_tokens":80,"output_tokens":50,"input_micro_per_million":250000,"output_micro_per_million":1000000}}}
{"v":1,"id":"u10","method":"skill.unbind","params":{"project_id":"P","session_id":"S","binding_id":"B"}}
{"v":1,"id":"d10","method":"skill.disable","params":{"skill_id":"V"}}
{"v":1,"id":"h10","method":"skill.history","params":{"skill_id":"V"}}
```

預期 l10 只列摘要，r10 才出現 body。i10 的報價為 70 微美元，實際執行成本 0。u10 解除這筆綁定，d10 永久停用整個版本，試用時可略過 d10。停用後仍能查閱 h10，重送 r10 或 i10 無法取得先前內容。請勿把金鑰或真實客戶資料寫入 Skill。

## SKILL.md 格式

[解析器](../../crates/runtime/src/skills.rs)只接受 Arch 的單行欄位子集。檔案使用 UTF-8，支援 LF 與 CRLF，開頭及標頭結尾各一行 `---`。含標頭最多 65536 bytes，標頭最多 4096 bytes，正文須有非空白內容。可用單引號或雙引號包住欄位值。拒絕重複鍵、未知欄位、未知工具和 NUL。未支援完整 YAML、隨附程式、外部引用解析或自動下載。

| 欄位 | 條件 |
| --- | --- |
| name | 必填。1 至 64 個小寫英文字母、數字或連字號。連字號不得連續或位於首尾 |
| description | 必填。單行用途摘要，最多 1024 bytes。公司目錄與綁定對話均可見 |
| version | 可省略，預設 1.0.0。三段非負整數，各段為 u32，不允許多餘前導零 |
| allowed-tools | 可省略，預設無工具。以空白分隔 cost.quote、workspace.read、workspace.file.read，不得重複。宣告的每一項都須綁定有效授權 |

## 版本、可見範圍與操作權

| 範圍 | Stage 10 行為 |
| --- | --- |
| 公司 | 由本機 Owner 管理整間公司的 skill.catalog、安裝、停用與版本歷史。相同 name 和 version 只能安裝一次。新版得到獨立 skill_id，舊綁定不會自動升級 |
| 部門 | 待部門與派任資料模型落地後，依公司分享規則、部門政策及專案派任取交集。現有接口拒絕自行指定部門或角色 |
| 員工 | 從 Session 取得總經理身分。未提供任意員工授權，後續轉調時須撤銷舊綁定並重新驗權 |
| 專案與對話 | skill.bind 限定現有專案、對話、版本、具體 grant_ids 及 1 至 86400 秒。無工具時傳空陣列。不同專案或對話須另行取得授權 |

- skill.catalog 和 skill.list 支援選填 query 與 cursor。以名稱及摘要做本機字串比對。每頁最多 20 筆，將 next_cursor 傳給下一次 cursor。skill.list 只列該對話尚未過期或撤銷且版本仍啟用的綁定。工具撤權後仍可能看見摘要，載入和執行會重新驗權。
- skill.load 的 max_bytes 為 1 至 65536。正文超限回 output_limit，不裁切。每次核對內容雜湊、工具契約、授權集合、過期時間、暫停與封存狀態。回滾時先解除新版綁定，再綁定仍有效的舊版本。停用不可復原，更正內容請使用新版本。
- 帶 skill_binding_id 的 tool.invoke 只能使用該綁定內的指定 grant_id，不能換用同一對話的其他授權。執行中的 Worker 在版本停用、解除綁定或任一相依授權撤銷時中止。解除綁定不會刪除 Owner 原有的工具授權。省略 skill_binding_id 仍是既有的 Owner 直接工具操作。後續 Agent 不應直接取得這個 Owner 入口。
- skill.history 依 skill_id 查閱安裝、綁定、載入、可定位至該綁定的拒絕、工具事件及停用紀錄。每頁最多 20 筆，以 next_before_seq 傳給 before_seq。重送請求會核對雜湊，已成功載入或執行的請求仍須重新驗權。已記錄的拒絕維持原結果，修正條件後請使用新 id。

## 儲存與驗證

[啟動 SQL](../../crates/adapters/src/skills.sql)在既有交易內建立 skill_version、skill_source、skill_binding 及查詢索引。完整內容保存在 PostgreSQL，綁定只記錄既有授權的 ID。搜尋不讀取 skill_source。收據和事件不保存正文，停用不刪除原始版本。回復前保存相容快照，還原舊庫後先核對後續停用及撤權紀錄，依[回復流程](../v0.1.0/CANDIDATE.md)確認再恢復。

[Skill 整合測試](../../scripts/check_skills.py)使用合成資料驗證跨專案與跨對話隔離、內容替換、版本衝突、停用、過期、無工具 Skill、分頁、重啟、零模型 Run 和零用量紀錄。[Linux Worker 測試](../../scripts/check_sandbox.py)在檔案讀取期間分別撤銷另一項相依工具、解除綁定和停用版本。三種情況都回收 Worker。未驗證 Windows 或 macOS 原生操作。
