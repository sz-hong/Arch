# Arch 開發指南

先讀[v0.1.0 手冊](docs/v0.1.0/README.md)與[驗收矩陣](docs/v0.1.0/ACCEPTANCE.md)。目前已有[工程骨架](docs/v0.1.0/ENGINEERING.md)、背景 Core 與本機 IPC 握手。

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

## 建置與測試

安裝 rustup、Node.js（見 .node-version）、pnpm 10.28.2 與 Python 3。rust-toolchain.toml 固定 Rust 1.93.0、rustfmt 和 Clippy。提交 Cargo.lock 與 pnpm-lock.yaml。以下指令從 repo 根目錄執行。

```sh
cargo test --locked
cargo run --locked -q -p arch-core -- --probe
python3 scripts/check_dependencies.py
pnpm install --frozen-lockfile
pnpm test
pnpm build
```

pnpm dev 啟動瀏覽器版離線檢查頁。桌面端另需 [Tauri 2 平台先決條件](https://v2.tauri.app/start/prerequisites/)，Linux 需 WebKitGTK 4.1。使用 pnpm desktop dev 啟動桌面開發模式，會自動啟動前端。兩者使用同一個 1420 連接埠，請擇一啟動。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
pnpm desktop build --debug --no-bundle
```

最後一項建置嵌入前端資產的桌面執行檔，不產生安裝包。CI 設定見 [.github/workflows/check.yml](.github/workflows/check.yml)。真實 API 整合測試另行執行，禁止在 repo 或測試快照保存憑證。

## 01-B 本機服務操作

pnpm desktop dev 會先建置同目錄的 arch-core。Studio 先嘗試握手，服務不存在才啟動。關閉視窗後 Core 仍在背景。修改 Core 後先停止舊服務，再建置並重新連線。瀏覽器版 pnpm dev 保留離線範例。

可在 repo 根目錄另開終端機測試。若已由桌面啟動則跳過前兩行。Windows 使用 target/debug/arch-core.exe 執行相同參數。

```sh
cargo build --locked -p arch-core
./target/debug/arch-core --serve
./target/debug/arch-core --connect
./target/debug/arch-core --stop
```

在第一個終端機執行建置及 --serve，另一個終端機執行 --connect 與 --stop。前景服務也可用 Ctrl+C 停止。Windows 更新執行檔前請先用現有檔案停止服務。IPC 目錄在目前帳號家目錄的 .arch-ipc，禁止分享或提交 session.key。驗證失敗時先檢查帳號、目錄權限及服務版本，不要刪除使用中的鎖檔。

## 交付方式

每個變更說明使用情境、影響模組、資料或協議相容性、驗證結果與剩餘風險。可從 Bug 或原型直接開始，無須固定採用 SDD 或 TDD。跨邊界變更同步更新相關文件、範例和檢查。資料遷移另附還原方式。提交前檢查差異，保留他人未完成工作。正式發布由 Owner 核准。
