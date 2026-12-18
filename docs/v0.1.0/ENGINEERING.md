# v0.1.0 工程骨架與模組依賴

[開發指令](../../CONTRIBUTING.md) · [架構](ARCHITECTURE.md) · [協議](API.md) · [驗收](ACCEPTANCE.md)

## 可執行範圍

目前能建置桌面外殼、檢視離線握手資料、啟動一次性 Core 探針。探針固定回報 paused=true 與空能力清單，不讀取公司資料、不開網路、不呼叫模型。Studio 顯示的初始回應來自測試檔。Tauri 只提供 protocol_version，回傳桌面端編譯時的協議版本。正式背景服務與桌面連線留在 A01。

## 編譯依賴

箭頭從使用者指向直接依賴。虛線表示共用測試資料。

```mermaid
flowchart LR
  Studio[apps/studio] --> TS[packages/protocol]
  Desktop[apps/desktop] --> Protocol[crates/protocol]
  Core[apps/core] --> Protocol
  Core --> Runtime[crates/runtime]
  Core --> Adapters[crates/adapters]
  Adapters --> Runtime
  Runtime --> Domain[crates/domain]
  Core -.-> TS
```

| 套件 | 現有責任 | 下一批程式放置位置 |
| --- | --- | --- |
| arch-domain | 純 Rust 服務狀態，不依賴外部套件 | 身分、金額、狀態轉移與不可違反的條件 |
| arch-runtime | 定義 ServiceControl，讀取暫停狀態 | Tokio 排程、取消與恢復。由此定義儲存、模型、時間及資源介面 |
| arch-adapters | Offline 提供固定狀態 | 按 postgres、mock、gateway、vault、resources 分模組實作介面。由 Core 選擇實作 |
| arch-protocol | 版本、幀讀寫、system.hello 輸入及結果 | 新命令的資料結構與錯誤映射。保持獨立於 Tauri、資料庫與業務狀態 |
| arch-core | 組合 Runtime、Adapter 與協議 | 程序生命週期、排他鎖、IPC 驗證、將命令轉為應用操作 |
| arch-desktop | Tauri 2 入口與受限命令 | 啟動或連接 Core、原生憑證輸入與事件橋接。避免直接連資料庫 |
| @arch/protocol | 共用 JSON 範例與 TypeScript 執行期解碼 | 擴充命令時加入契約產生流程，現階段以雙端測試驗證手寫解碼 |
| @arch/studio | React 協議檢查畫面 | 依功能拆分專案、對話與呼叫檢視。集中桌面呼叫與事件訂閱 |

Cargo 預設成員排除桌面端，無 WebView 的環境也能跑 Core 測試。完整建置使用 --workspace。scripts/check_dependencies.py 核對本機 Cargo 路徑依賴，新增 crate 時要同步登錄。前端只依賴公開協議與受限桌面命令。首版採單一 Core 程序，各部門共用同一套執行引擎。

## 如何驗證邊界

- [hello.json](../../packages/protocol/hello.json) 與 [reply.json](../../packages/protocol/reply.json) 由 Rust 整合測試和 TypeScript 測試共用。更新契約時一起修改。應用程式版本與協議版本分開管理。
- --probe 讀取內建請求並印出一行 JSON。--stdio-once 只接受一個四位元組大端序長度前綴的 JSON 幀，最大 1 MiB，回覆一幀即退出。無法解析的輸入終止程序。兩者只供開發驗證，禁止作為未驗證的業務通道。
- 正式 IPC 依 [API](API.md) 驗證作業系統對端與短效憑證，再協商版本。驗證失敗或無共同版本時不受理業務命令。連開兩個視窗只允許一個 Core 初始化。關閉 Studio 不取消背景工作。
- 首筆 run.start 由 Core 核對派任，Runtime 呼叫一次 Storage 交易介面，整合去重、預留、Run、收據與事件。提交後才能通知排程器。Gateway 呼叫在交易外，結果不明不自動重送。實作依 [Runtime](RUNTIME.md) 和[資料庫](DATABASE.md)逐項驗收。

## 接續順序

1. 完成 A01。Core 加入單例鎖與受驗證的本機傳輸，桌面橋接先只開放握手。用雙視窗、錯誤版本及重連驗證。
2. A02、A09 建立 PostgreSQL 生命週期與首版遷移。先核對 schema.sql，再建立正式遷移來源，避免維護兩份獨立 DDL。
3. A03–A07 串起 mock、取消、恢復、對帳與專案隔離。A08 才串真實模型。A10 另驗證三平台視窗、輸入法及記憶體。
