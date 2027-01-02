# 架構

[文件索引](README.md) · [執行與模型](runtime.md) · [安全政策](../SECURITY.md)

Arch 由一個常駐的 Core 和一個桌面介面 Studio 組成。所有狀態、權限與費用都由 Core 決定，Studio 只負責顯示與送出命令。

```mermaid
flowchart LR
    UI["Studio 介面<br/>React · TypeScript"] -->|白名單命令| Shell["桌面殼層<br/>Tauri · Rust"]
    Shell <-->|本機 IPC| Core["Arch Core<br/>Rust · Tokio"]
    Core --> Store[(PostgreSQL)]
    Core --> Git[(專案 Git)]
    Core --> Vault["系統憑證庫"]
    Core --> Gateway["Model Gateway"]
    Gateway -->|HTTPS| Provider["模型 API"]
    Core --> Worker["隔離 Worker"]
```

## 各部分的責任

| 部分 | 負責 | 不做 |
| --- | --- | --- |
| Studio | 畫面、草稿、使用者輸入 | 不直接讀寫資料庫，不保留也不能讀回供應商金鑰 |
| 桌面殼層 | 視窗、啟動 Core、轉送白名單內的命令 | 不接受網頁指定的 Shell 命令 |
| Core | 身分、派任、排程、預算、狀態、稽核 | 不把授權決定交給模型 |
| Gateway | 模型協議、用量解析、送出前複核 | 不自動重送結果不明的付費請求 |
| Worker | 在受限程序內讀檔、執行測試與預覽 | 不連網，不取得資料庫憑證 |

每個作業系統帳號只會有一個 Core。Studio 啟動時先嘗試連線，沒有服務才會啟動新的 Core。關閉視窗不會停止 Core，任務會繼續執行。要停止時，在「工作區設定」按「結束 Arch」。桌面殼層會等資料庫關閉後才結束。

本機 IPC 在 Linux 與 macOS 使用私有目錄內的 Unix socket，在 Windows 使用限目前帳號的 named pipe。連線雙方會互相驗證。訊息格式見[本機協議](v0.1.0/API.md)。

## 程式結構

| 路徑 | 內容 |
| --- | --- |
| `apps/studio` | React 介面 |
| `apps/desktop` | Tauri 桌面殼層 |
| `apps/core` | Core 執行檔、資料庫叢集啟停、IPC 服務 |
| `crates/domain` | 不依賴外部套件的狀態與金額規則 |
| `crates/runtime` | 排程、命令定義與各功能的規則 |
| `crates/adapters` | PostgreSQL、模型、Git、憑證庫與沙箱的實作 |
| `crates/protocol`、`packages/protocol` | Rust 與 TypeScript 兩端的協議 |
| `crates/ipc` | 單例鎖與本機連線驗證 |
| `examples` | 訂單服務、前端、Skill 等範例專案 |
| `scripts` | 整合測試、打包與備份工具 |

依賴方向是 `adapters → runtime → domain`，由 `core` 組合。[check_dependencies.py](../scripts/check_dependencies.py) 會檢查這個方向。

## 資料存放

| 資料 | 位置 |
| --- | --- |
| 公司、任務、費用、事件、記憶 | Arch 管理的 PostgreSQL 16 叢集 |
| 專案程式碼與部署決策 | 每個專案各自的 Git 裸版本庫 |
| 電腦上既有專案的獨立工作區 | 資料目錄旁的 `Arch-workspaces/`，不納入備份 |
| API 金鑰與權杖 | Windows Credential Manager、macOS Keychain 或 Linux Secret Service |

Linux 的資料目錄預設是 `~/.local/share/Arch`。整個目錄要一起備份，做法見[備份與還原](backup.md)。

員工是資料庫中的身分，沒有工作時不佔用獨立程序。在 Linux 上，單一總經理閒置時 Core 與 PostgreSQL 合計約使用 28 MiB（PSS 中位數）。這是早期候選版的量測，不含 Studio。

## 平台差異

三個平台共用同一套 Core。以下功能目前只支援 Linux x86_64：

- 隔離 Worker，以及依賴它的檔案讀取、程式測試、多語言預覽與能力培訓
- 本機向量檢索（文字與圖譜檢索不受影響）
- 加密備份工具

其他平台缺少隔離能力時，Core 會拒絕執行，不會改成直接在主機上執行。把這些能力帶到 Windows 與 macOS 是 [v1.0 之前的工作](roadmap.md)。
