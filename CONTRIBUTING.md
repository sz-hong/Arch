# Arch 開發指南

先讀[v0.1.0 手冊](docs/v0.1.0/README.md)與[驗收矩陣](docs/v0.1.0/ACCEPTANCE.md)。目前 repo 只有設計文件、資料庫草案與文件檢查，尚無可啟動的 App。

## 現在可執行的檢查

從 repo 根目錄使用 Python 3 執行。預設檢查文件與協議。修改交易、SQL 或備份時加跑 --postgres。此項需要非 root 的 Unix 環境、psycopg 3 及同版本 PostgreSQL 工具（initdb、pg_ctl、pg_dump、pg_restore）在 PATH 中。檢查會在私有暫存目錄啟動僅使用 Unix socket 的測試叢集，結束時停止並清理。此測試不涵蓋桌面安裝或遠端部署。

```sh
python3 docs/v0.1.0/check_gateway.py
python3 docs/v0.1.0/check_scheduler.py
python3 docs/v0.1.0/check_operations.py
python3 docs/v0.1.0/check_meeting.py
python3 docs/v0.1.0/check_style.py
python3 docs/v0.1.0/check_performance.py
python3 docs/v0.1.0/check_verification.py
python3 docs/v0.1.0/check_tools.py
python3 docs/v0.1.0/check_context.py
python3 docs/v0.1.0/check_planning.py
python3 docs/v0.1.0/check_harness.py
python3 docs/v0.1.0/check.py
python3 docs/v0.1.0/check.py --postgres
python3 -B docs/v0.1.0/check_tools.py --postgres
python3 -B docs/v0.1.0/check_context.py --postgres
git diff --check
```

另可在隔離的 Python 環境安裝 onnx、onnxruntime 與 numpy，再執行 `python3 docs/v0.1.0/check_embedding_worker.py`。此實驗只在子程序載入 CPU 推理引擎，使用合成模型，無須下載 BGE-M3。批次上限 3 筆及閒置 0.5 秒僅供驗證。

## 建議的開發環境

- Rust stable、Cargo、Node.js LTS、pnpm 與 Git。建立骨架時提交工具鏈版本、Cargo.lock 和前端鎖檔，CI 與本機一致。
- 依 [Tauri 2 平台先決條件](https://v2.tauri.app/start/prerequisites/)設定 Windows 的 C++ Build Tools 與 WebView2、macOS 的 Xcode Command Line Tools、Linux 的 WebKitGTK 及發行版建置套件。
- 首版先使用 mock、暫存資料目錄及合成資料。真實 API 整合測試與一般 CI 分離，禁止在 repo 或測試快照保存憑證。

## 建議目錄與依賴

| 未來路徑 | 用途 |
| --- | --- |
| apps/studio | React + TypeScript，含畫面、狀態與桌面橋接 |
| apps/desktop | Tauri 原生入口、權限設定、憑證輸入與 Core 啟動 |
| apps/core | Rust 背景程序，組合 IPC、排程與本機 Runtime |
| crates/domain | 身分、狀態、成本、政策與領域錯誤 |
| crates/runtime | 執行迴圈、模型和儲存介面 |
| crates/adapters | PostgreSQL、憑證、模型、資源與模擬器實作 |
| packages/protocol | 由共用契約產生的 TypeScript 型別、相容性測試資料 |
| tests、benchmarks | 端到端案例、故障模擬、平台基準 |

先完成 [01–03](docs/v0.1.0/ROADMAP.md) 的握手、mock 與資料流。建議建立 Cargo workspace 和 pnpm workspace。待骨架存在後，CI 應執行 cargo fmt --all -- --check、cargo clippy --workspace --all-targets -- -D warnings、cargo test --workspace、前端型別與元件測試，再於三平台執行桌面建置與啟動檢查。這些是未來工作，不是目前可用的 repo 指令。

## 交付方式

每個變更說明使用情境、影響模組、資料或協議相容性、驗證結果與剩餘風險。可從 Bug 或原型直接開始，無須固定採用 SDD 或 TDD。跨邊界變更同步更新相關文件、範例和檢查。資料遷移另附還原方式。提交前檢查差異，保留他人未完成工作。正式發布由 Owner 核准。
