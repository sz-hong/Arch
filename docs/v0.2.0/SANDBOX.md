# Stage 09 隔離 Worker 與檔案讀取

[工具引擎](TOOLS.md) · [工具策略](../v0.1.0/TOOLS.md) · [安全設計](../../SECURITY.md) · [整合測試](../../scripts/check_sandbox.py)

本階段提供 Linux x86_64 單檔唯讀能力 `workspace.file.read` 1.0.0。Owner 透過原生 IPC 指定專案、對話、相對路徑、有效秒數與預期內容的 SHA-256。每次新呼叫啟動一次 Worker。回傳只交給本機呼叫者，無模型請求或預算預留。其他平台不開放這項能力，原本兩項內建工具仍可使用。

## 實際使用

使用獨立測試公司及合成資料。按照[原生工具操作](TOOLS.md)建立專案和對話，開啟一個執行名額並解除暫停。將以下範例的 P 換成 project_id，S 換成 session_id。檔案位於 Core 的 Arch 資料目錄下，路徑固定為 `workspaces/<project_id>/<relative_path>`。工作區目錄由 Owner 準備。只有該專案下明確授權的單一檔案可讀。

在與 Core 相同的 Linux 帳號和資料目錄設定下，選一個新測試專案，在 Bash 執行以下指令建立範例。以 noclobber 避免覆寫既有檔案。

```sh
project_id=P
folder="${XDG_DATA_HOME:-$HOME/.local/share}/Arch/workspaces/$project_id"
mkdir -p -m 700 "$folder"
(set -C; printf 'Arch Stage 09\n' > "$folder/report.txt")
sha256sum "$folder/report.txt"
```

核對雜湊後，逐行將以下請求交給 `arch-core --request` 的標準輸入。G 換成第一筆回傳的 grant_id。每個新操作使用不同 id。

```jsonl
{"v":1,"id":"g09","method":"tool.grant","params":{"project_id":"P","session_id":"S","capability":"workspace.file.read","version":"1.0.0","relative_path":"report.txt","sha256":"f985bd7ee0cfc88161c3d0c418562e5e458b090e40ef4b644256c3084817c3f4","ttl_seconds":300}}
{"v":1,"id":"i09","method":"tool.invoke","params":{"project_id":"P","session_id":"S","capability":"workspace.file.read","version":"1.0.0","grant_id":"G","args":{"max_bytes":4096}}}
{"v":1,"id":"h09","method":"tool.history","params":{"project_id":"P","session_id":"S"}}
{"v":1,"id":"r09","method":"tool.revoke","params":{"project_id":"P","session_id":"S","grant_id":"G"}}
```

授權只保存規則。實際開檔與驗證在 i09 執行。成功時 bytes 為 14，text 含結尾換行，output_sha256 與授權一致。稽核以同一 operation_id 關聯派送和完成，包含路徑雜湊、版本、對話、Agent、授權及資源限制。工具呼叫端不能改路徑、指定程式或增加權限。變更檔案後須重新核對內容並以新的授權和請求執行。

## 隔離邊界

| 控制 | [Linux 實作](../../crates/adapters/src/sandbox/linux.rs) |
| --- | --- |
| 啟動 | Core 以同一執行檔的固定模式啟動單執行緒子程序，清空環境、關閉額外描述符並設定父程序退出時終止。工作目錄固定為 Arch 資料目錄。控制資料經管線送入 |
| 路徑 | 最多 1024 bytes，每段最多 255 bytes。拒絕絕對路徑、空段、點段、控制字元、反斜線和冒號。可信啟動程式用 openat2 的 BENEATH、NO_SYMLINKS、NO_MAGICLINKS、NO_XDEV 限制解析 |
| 檔案 | O_PATH 固定目標，限定同一 UID、單一硬連結的普通檔。透過 /proc/self/fd 取得唯讀描述符，再核對裝置與 inode。拒絕目錄、FIFO、裝置與連結。檔案發生變化時另以內容雜湊核對 |
| 執行 | 讀取內容前套用 no_new_privs 與 seccomp。只允許讀取 fd 0、寫入 fd 1 與退出。網路、開新檔、衍生程序及執行其他程式一律禁止。每次以實際系統呼叫檢查拒絕結果，失敗即停止 |
| 用量 | 1 秒 CPU、96 MiB 虛擬位址空間、16 個描述符上限，禁止 core dump。父程序監督 1200 毫秒及授權剩餘期限。位址空間上限不代表 RSS 或常態記憶體用量 |
| 輸出 | 1 至 32768 bytes 的讀取上限。只接受無 NUL 的完整 UTF-8 文字，超限不回傳片段。Core 重算大小與雜湊。逾時或取消時要求終止並等待回收 |

可信範圍包含 Owner 的 OS 帳號、Core、Worker 固定啟動程式、資料庫及本機檔案系統。路徑解析和描述符準備發生在套用 seccomp 之前，過程不解讀檔案內容。需要支援 openat2、close_range、seccomp filter 的 Linux 與 /proc。無法建立隔離時不在 Core 直接讀檔。尚未提供任意命令、第三方執行檔、寫入、網路放行或多程序隔離。Windows、macOS 和其他架構尚待各自實作與驗收。

## 交易、停止與重送

1. [派送](../../crates/adapters/src/postgres/tools.rs)沿用授權範圍、請求雜湊與交易鎖。模型及工具共用單一執行名額。新請求忙碌時回 busy。取得名額後以一筆交易寫入 tool_pending 及 tool.dispatched，提交並釋放資料庫連線鎖才啟動 Worker。
2. 同 id、同內容正在執行時回 in_progress，改變內容回 id_conflict。暫停公司、調整限制、封存該專案或撤銷該授權會在交易中標記取消，通知 Worker 終止。立即恢復公司也不會讓舊請求重新生效。
3. 完成時重查授權、期限、路徑、內容雜湊及取消狀態。同一交易內移除派送紀錄、保存收據、寫入 tool.completed、tool.failed 或 tool.interrupted。若結算交易失敗，保留派送紀錄阻擋繼續派工。修復資料庫後重啟 Core，未完成操作一律記為 worker_interrupted，無自動重讀。
4. 同 id 重送成功操作時，重新驗權並核對已保存的結果，回傳原本的版本。要讀取目前的檔案請使用新 id。每份授權最多保存一份成功文字，用於回放。**撤權不會抹除檔案結果及其備份。** 原始路徑存在 tool_grant，文字存在 tool_file_result。事件及收據不保存兩者原文。請勿授權敏感檔案。

常見錯誤包括 tool_denied（權限、路徑或檔案不符）、sandbox_unavailable（平台或隔離條件不足）、integrity_error（內容或版本不符）、invalid_text、output_limit、worker_timeout、worker_interrupted 和 worker_failed。拒絕、失敗與中斷都有固定結果，條件改變後需使用新 id。

## 資料與驗收

[啟動 SQL](../../crates/adapters/src/tools.sql)在同一筆交易擴充 Stage 08 的 tool_grant 欄位和限制，並加入 tool_pending、tool_file_result。使用含既有授權及快照的 Stage 08 測試庫重複套用兩次，原有授權資訊與內容一致。升級前應暫停、備份資料庫及工作區。工作區實體檔案不包含在 pg_dump 內。回復時依[回復程序](../v0.1.0/CANDIDATE.md)還原相容備份，核對後續撤權，避免直接降版。

Linux x86_64 使用真實 Core、受管 PostgreSQL、臨時檔案和檔案租約驗證。涵蓋相同內容的跨專案連結、替換檔案、越界路徑、非文字內容、32 KiB 邊界、無法套用資源限制、授權過期、暫停後立即恢復、撤權、強制中斷、重送及程序回收。未使用外部服務或付費 API，沒有驗證所有檔案系統與發行版。
