# 貢獻指南

感謝你對 Arch 有興趣。參與前請先閱讀[行為準則](CODE_OF_CONDUCT.md)。安全漏洞請依[安全政策](SECURITY.md)私下回報。

- **回報問題**：使用 [Issue 範本](https://github.com/sz-hong/Arch/issues/new/choose)，附上版本、平台與重現步驟。請移除金鑰與真實資料。
- **提出功能**：先開 Issue 說明使用情境，確認方向後再實作。
- **修改程式**：依下方流程送出 PR。

> [!NOTE]
> 專案的授權條款尚未決定。送出較大的貢獻前，請先在 Issue 與維護者確認。

## 開發環境

| 工具 | 版本 |
| --- | --- |
| Rust | 1.93.0，由 `rust-toolchain.toml` 固定 |
| Node.js | 24，見 `.node-version` |
| pnpm | 10.28.2 |
| PostgreSQL | 16，需要伺服器工具 |
| Python | 3.11 以上，用於測試與打包 |

桌面版另需 [Tauri 的平台依賴](https://v2.tauri.app/start/prerequisites/)。Ubuntu 可安裝：

```sh
sudo apt-get install pkg-config libssl-dev libdbus-1-dev libwebkit2gtk-4.1-dev librsvg2-dev
```

程式的分層與資料流見[架構](docs/architecture.md)。

## 啟動

```sh
pnpm install --frozen-lockfile
pnpm desktop dev
```

桌面版會自動建置並啟動 Core。Studio 只能在桌面版使用，瀏覽器開啟 `pnpm dev` 只會顯示提示。

關閉視窗後 Core 仍在背景執行。修改 Core 前要先停止舊程序。也可以單獨操作 Core：

```sh
cargo build --locked -p arch-core
```

```sh
./target/debug/arch-core --serve
```

在另一個終端機確認連線或停止：

```sh
./target/debug/arch-core --connect
./target/debug/arch-core --stop
```

`--request` 從標準輸入讀取一筆[本機協議](docs/v0.1.0/API.md)命令，方便重現問題。請以獨立的 `HOME` 與 `XDG_DATA_HOME` 測試，不要使用日常的公司資料。

## 檢查

送出前執行：

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
pnpm test
pnpm build
python3 scripts/check_dependencies.py
python3 docs/v0.1.0/check.py
git diff --check
```

整合測試在暫存目錄啟動自己的 PostgreSQL，結束後清理。需要以非 root 的 Linux 帳號執行、安裝 psycopg 3、`gnome-keyring`、`dbus-daemon` 與 `openssl`，並先建置 `arch-core`。模型由 `scripts/synthetic.py` 提供，是只在本機回應的 HTTPS 端點，不會呼叫付費 API。挑選與修改有關的項目，例如：

```sh
python3 -B scripts/check_storage.py
python3 -B scripts/check_planning.py
```

完整清單與所需套件見 [check.yml](.github/workflows/check.yml)。修改資料庫或備份時，另外執行 `python3 docs/v0.1.0/check.py --postgres`。

測試只能使用合成資料，不得提交金鑰或真實對話。

## 修改時注意

- API、狀態、資料表或授權有變動時，同步更新[協議](docs/v0.1.0/API.md)、[執行說明](docs/runtime.md)、[資料庫](docs/v0.1.0/DATABASE.md)或[安全政策](SECURITY.md)。
- 資料庫變更以新的遷移步驟加入，並說明如何還原。
- 文件使用繁體中文，程式識別碼使用英文。只把已實作的功能寫成可用。
- 打包流程見 [native-desktop.yml](.github/workflows/native-desktop.yml) 與 [installers.yml](.github/workflows/installers.yml)。

## PR 流程

1. 確認工作屬於已核定的[版本目標](docs/roadmap.md#開發前確認版本目標)。
2. 每個可獨立驗收的功能、修復或文件工作各用一個分支和一份 PR。相關的測試與文件一起提交。
3. 標題使用單一類型，例如 `[feat] 增加計畫驗收`。可用類型為 feat、fix、refactor、test、docs、perf、build、ci、chore、revert 與 security。
4. 依[範本](.github/pull_request_template.md)填寫變更、驗收條件、測試證據、未驗證項目與回復方式。依賴其他 PR 時請註明。
5. 部門主管審查後，由總經理依需求驗收。作者不能核准自己的 PR。有新提交時要重新審查。
6. CI 與審查都通過後才能合併。重大決策、產品驗收與正式發布由 Owner 決定。

本機可先檢查 PR 規則：

```sh
python3 -B scripts/check_pr.py --test
```
