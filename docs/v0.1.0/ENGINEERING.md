# v0.1.0 工程骨架與模組依賴

[開發指令](../../CONTRIBUTING.md) · [架構](ARCHITECTURE.md) · [協議](API.md) · [驗收](ACCEPTANCE.md)

## 可執行範圍

01-B 已提供獨立 Core 與受驗證的本機握手。Tauri 使用無參數的 core_hello，從同目錄啟動或重用 arch-core。Studio 顯示最後一次握手時間及版本，可手動重連。瀏覽器版保留離線測試資料。02 已接入[受管 PostgreSQL](DATABASE.md)，Core 握手讀取公司的暫停狀態，能力清單暫留空。原生 CLI 可操作專案與對話。03 已提供總經理單一執行名額、模擬串流、取消、重啟恢復與事件回放。04 已接入[Studio 工作台](STUDIO.md)，透過命令白名單讀寫專案、對話及模擬任務，並以 Tauri Channel 接收事件。05 加入公司月預算、模擬費率、對帳與主機負載調度。06 已接入 Chat Completions 相容 HTTPS 端點與系統憑證庫，使用本機替身驗證。

每個帳號的 .arch-ipc 目錄使用 core.lock 排他鎖。只有持鎖者能更新 session.key、清理殘留 socket 與建立監聽。關閉時先釋放監聽與金鑰，再釋放鎖。鎖檔保留以維持相同檔案身分。程序異常結束後由作業系統釋放鎖，下次啟動輪替金鑰。多個桌面程序同時啟動時，失去鎖競爭的 Core 退出，桌面重試連接既有服務。

## 編譯依賴

箭頭從使用者指向直接依賴。虛線表示共用測試資料。

```mermaid
flowchart LR
  Studio[apps/studio] --> TS[packages/protocol]
  Desktop[apps/desktop] --> Protocol[crates/protocol]
  Core[apps/core] --> Protocol
  Desktop --> IPC[crates/ipc]
  Core --> IPC
  IPC --> Protocol
  Core --> Runtime[crates/runtime]
  Core --> Adapters[crates/adapters]
  Adapters --> Runtime
  Runtime --> Domain[crates/domain]
  Core -.-> TS
```

| 套件 | 現有責任 | 下一批程式放置位置 |
| --- | --- | --- |
| arch-domain | 純 Rust 服務狀態與整數估價，不依賴外部套件 | 身分、金額、狀態轉移與不可違反的條件 |
| arch-runtime | 定義 ServiceControl、RunStore、主機負載策略、Tokio 排程與模擬串流 | 擴充模型、時間及資源介面 |
| arch-adapters | PostgreSQL 初始化、收據、專案、對話與經費交易，主機取樣、HTTPS 串流與系統憑證庫，Offline 供探測使用 | 按 postgres、mock、gateway、vault、resources 分模組實作介面。由 Core 選擇實作 |
| arch-protocol | 版本、幀讀寫、system.hello 輸入及結果 | 新命令的資料結構與錯誤映射。保持獨立於 Tauri、資料庫與業務狀態 |
| arch-ipc | 單例鎖、對端身分、連線驗證、握手與單次訂閱 | 支援多工連線 |
| arch-core | 持鎖啟停本機服務與資料庫，將命令轉為應用操作 | 組合排程器與事件回放 |
| arch-desktop | Tauri 2 啟動或連接 Core、命令白名單與事件橋接 | 原生憑證輸入 |
| @arch/protocol | 共用 JSON 範例與 TypeScript 執行期解碼 | 擴充命令時加入契約產生流程，現階段以雙端測試驗證手寫解碼 |
| @arch/studio | React 專案與對話、草稿、執行檢視、經費、負載、模型設定與外送確認 | 多模型能力展示 |

Cargo 預設成員排除桌面端，無 WebView 的環境也能跑 Core 測試。完整建置使用 --workspace。scripts/check_dependencies.py 核對本機 Cargo 路徑依賴，新增 crate 時要同步登錄。前端只依賴公開協議與受限桌面命令。首版採單一 Core 程序，各部門共用同一套執行引擎。

## 如何驗證邊界

- [hello.json](../../packages/protocol/hello.json) 與 [reply.json](../../packages/protocol/reply.json) 由 Rust 整合測試和 TypeScript 測試共用。更新契約時一起修改。應用程式版本與協議版本分開管理。
- --probe 讀取內建請求並印出一行 JSON。--stdio-once 只接受一個四位元組大端序長度前綴的 JSON 幀，最大 1 MiB，回覆一幀即退出。無法解析的輸入終止程序。兩者只供開發驗證，禁止作為未驗證的業務通道。
- 正式 IPC 依 [API](API.md) 驗證作業系統對端與短效憑證，再協商版本。驗證失敗或無共同版本時不受理業務命令。連開兩個視窗只允許一個 Core 初始化。關閉 Studio 不取消背景工作。
- 首筆 run.start 由 Core 核對派任，Runtime 呼叫一次 Storage 交易介面，整合去重、預留、Run、收據與事件。提交後才能通知排程器。Gateway 呼叫在交易外，結果不明不自動重送。實作依 [Runtime](RUNTIME.md) 和[資料庫](DATABASE.md)逐項驗收。

## 接續順序

1. 補齊 A01 三平台實機雙視窗測試。以錯誤版本及重連檢查畫面與程序數。
2. A02、A09 已有 Linux 專案、對話與資料庫還原檢查。Studio 草稿隔離已有瀏覽器測試，待補三平台實機測試、公司封裝及跨機還原。
3. A03、A04 已有 Linux 模擬檢查。04 已接入 Studio。05 已有 A06 與部分 A07 的 Linux 模擬檢查。後續補齊 A05–A07 原生桌面驗收。06 已完成 A08 的本機替身部分，真實供應商驗收需另有授權額度。A10 另驗證三平台視窗、輸入法及記憶體。
