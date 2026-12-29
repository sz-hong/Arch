# Arch 開發指南

先讀[v0.1.0 手冊](docs/v0.1.0/README.md)與[驗收矩陣](docs/v0.1.0/ACCEPTANCE.md)。目前已有[工程骨架](docs/v0.1.0/ENGINEERING.md)、背景 Core、本機 IPC 握手與 PostgreSQL 儲存。

## 第一次參與

從[五大架構導覽](docs/guide.md)找到相關模組和限制。想先熟悉介面，可執行[瀏覽器示範](README.md#快速開始)。要修改程式，請先完成[建置與測試](#建置與測試)，再依下方各階段說明重現相關案例。

| 變更位置 | 建議先檢查 |
| --- | --- |
| [Studio](apps/studio/package.json) 與 [Tauri](apps/desktop/src/main.rs) | 分清離線示範與原生 Core，附重現步驟和去識別化畫面。 |
| [Core](apps/core/src/main.rs) 與 [Runtime](crates/runtime/src/lib.rs) | 說明對任務狀態、預算、權限與重啟行為的影響。 |
| [Rust 協議](crates/protocol/src/lib.rs) 與 [TypeScript 協議](packages/protocol/index.ts) | 對照兩端欄位、錯誤與相容性，執行 Rust 和前端測試。 |
| [文件](docs/README.md) | 區分提案與已驗證行為，標明平台並檢查相對連結。 |

## 開發前確認

依[版本確認流程](docs/roadmap.md#開發前確認版本目標)核對使用者已同意的當版優先項目、驗收條件和下一版目標。先完成確認，再安排開發。每個工作項目在 PR 內註明所屬版本及決策依據。版本內已確認且範圍未變的工作不必反覆詢問。

## PR 流程

這項規則同時適用於開發 Arch 本身，以及 Arch 員工為專案開發產品。

1. 先界定一個能獨立驗收的工作項目，記錄派任、負責部門、驗收條件和基底分支。從該基底建立專用分支，例如 `codex/fix/deployment-retest`。同一功能所需的測試、文件和資料遷移隨該項目提交。
2. 一個工作項目完成即送一份 PR。兩項可獨立驗收的功能或修復應各自送審。依賴未合併的 PR 時只包含增量，註明前置 PR，合併前核對 base。審查中的同一問題可在原分支修訂，獨立的缺陷另開 fix PR。
3. 標題用單一類型，如 `[feat] 增加計畫驗收`。支援 feat、fix、refactor、test、docs、perf、build、ci、chore、revert、security。依[範本](.github/pull_request_template.md)寫明工作項目、範圍、驗收條件、測試證據、風險與回復。可用 `python3 -B scripts/check_pr.py --test` 檢查範本與規則。
4. 部門主管先看差異、測試、權限與回復，再交總經理核對需求、跨部門影響與驗收條件。兩者各自留下針對最新提交的審查紀錄。作者不可自批，退回或新增提交後重新審查。重大決策、產品驗收與正式發布仍交 Owner。
5. CI、兩層審查及必要的 Owner 決策均通過才可合併。PR review 工作流程檢查格式與交接欄位，無法判斷內容是否混入其他需求。核取方塊只作追蹤，不能替代實際核准。GitHub 分支保護須在各倉庫另行配置。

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

pnpm dev 啟動瀏覽器版 Studio 離線示範，工作區設定內可開啟協議檢查。桌面端另需 [Tauri 2 平台先決條件](https://v2.tauri.app/start/prerequisites/)，Linux 需 WebKitGTK 4.1。建置 Linux Core 另需 pkg-config、libssl-dev 與 libdbus-1-dev。使用 pnpm desktop dev 啟動桌面開發模式，會自動啟動前端。兩者使用同一個 1420 連接埠，請擇一啟動。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
pnpm desktop build --debug --no-bundle
```

最後一項建置嵌入前端資產的桌面執行檔，不產生安裝包。CI 設定見 [.github/workflows/check.yml](.github/workflows/check.yml)。真實 API 整合測試另行執行，禁止在 repo 或測試快照保存憑證。

## 02 本機服務操作

啟動桌面或 --serve 前，安裝 PostgreSQL 16 的伺服器工具。將 initdb、pg_ctl、postgres 所在目錄加入可信任的 PATH 或把 ARCH_PG_BIN 設為該目錄的絕對路徑。桌面套件尚未內附這些工具。使用一般帳號執行，無須另開 PostgreSQL 服務。--serve-probe 僅供 IPC 測試，使用相同單例鎖，請先停止再啟動正式服務。

pnpm desktop dev 會先建置同目錄的 arch-core。Studio 先嘗試握手，服務不存在才啟動。關閉視窗後 Core 仍在背景。修改 Core 後先停止舊服務，再建置並重新連線。瀏覽器版 pnpm dev 保留離線範例。

可在 repo 根目錄另開終端機測試。若已由桌面啟動則跳過前兩行。Windows 使用 target/debug/arch-core.exe 執行相同參數。

```sh
cargo build --locked -p arch-core
./target/debug/arch-core --serve
./target/debug/arch-core --connect
./target/debug/arch-core --stop
```

在第一個終端機執行建置及 --serve，另一個終端機執行 --connect 與 --stop。前景服務也可用 Ctrl+C 停止。Windows 更新執行檔前請先用現有檔案停止服務。IPC 目錄在目前帳號家目錄的 .arch-ipc，禁止分享或提交 session.key。驗證失敗時先檢查帳號、目錄權限及服務版本，不要刪除使用中的鎖檔。

### 原生端驗證

服務啟動後可用 --request 從標準輸入送一個 [v1 命令](docs/v0.1.0/API.md)。以下範例會在目前公司建立測試專案。相同寫入 id 重試會取得原結果。

```sh
echo '{"v":1,"id":"demo-1","method":"project.create","params":{"name":"範例專案"}}' | ./target/debug/arch-core --request
echo '{"v":1,"id":"demo-2","method":"project.list","params":{}}' | ./target/debug/arch-core --request
```

Linux 可用合成資料獨立驗證，需先建置 debug Core，並安裝前述 psycopg 3 與 PostgreSQL 工具。執行 `python3 scripts/check_storage.py` 會隔離 HOME 和 XDG_DATA_HOME、啟停測試 Core，並將 pg_dump 快照以 pg_restore 單一交易還原到同一臨時叢集內另一個空白庫。檢查公司 UUID、待結算金額、封存及收據後清理。這個流程不會操作日常公司的資料。若正式資料目錄不完整，請保留原目錄和私有金鑰，勿以重新初始化取代還原。完整公司匯入仍待實作。

## 03 本機模擬工作流程

先依上節建置 Core。Linux 可直接執行 `python3 -B scripts/check_runtime.py`，使用臨時公司自動驗證完整流程，依賴與儲存測試相同。無須準備模型金鑰。

若要手動觀察，先啟動 --serve，再用以下 Python 範例。請使用測試公司，這會把當月零預算公司的並行上限設為 1 並解除暫停，現有排隊任務也會開始執行。只使用合成文字，輸入、快照及輸出都會留在本機資料庫。

```python
from datetime import datetime, timezone
import json
import subprocess
import uuid

def send(method, **params):
    command = dict(v=1, id=str(uuid.uuid4()), method=method, params=params)
    mode = "--watch" if method == "events.subscribe" else "--request"
    output = subprocess.check_output(["./target/debug/arch-core", mode],
                                     input=json.dumps(command), text=True)
    frames = [json.loads(line) for line in output.splitlines()]
    if "error" in frames[0]:
        raise RuntimeError(frames[0]["error"])
    for event in frames[1:]:
        print(event["seq"], event["event"], event["data"])
    return frames[0]["result"]

send("limits.set", period=datetime.now(timezone.utc).strftime("%Y-%m"),
     limit_usd_micro=0, max_active=1)
send("system.resume", reason="本機模擬測試")
project = send("project.create", name="模擬產品")["project_id"]
session = send("session.create", project_id=project)["session_id"]
run = send("run.start", project_id=project, session_id=session, profile_id="mock",
           prompt="繁中測試 🍵", max_output_tokens=128)["run_id"]
send("events.subscribe", project_id=project, run_id=run, after_seq=0)
print(send("run.read", project_id=project, run_id=run, field="output", offset=0))
```

預期輸出文字為 `Mock · 繁中測試 🍵`。--watch 在收到事件時逐行輸出，範例用 check_output 收集到終態才列印。可另開連線執行 run.cancel，或用最後收到的 seq 替換 after_seq 補讀。重送同一筆寫入時必須沿用原本的 id，範例每次呼叫都代表新操作。

## 04 Studio

[工作台與截圖](docs/v0.1.0/STUDIO.md)使用繁體中文。瀏覽器示範透過記憶體提供合成專案，重新整理即清空。桌面版連接帳號的實際 Core。首次使用請建立專案，再到工作區設定啟用任務派送。這會將公司的執行名額設為 1 並解除暫停。桌面對話會寫入本機 PostgreSQL。請使用合成輸入，不要貼入金鑰。

- 執行 `pnpm test` 驗證協議、事件順序、草稿範圍和組字快捷鍵。
- 執行 `pnpm build` 後，使用裝有 Python Playwright 及 Chromium 的環境執行 `python3 -B scripts/check_studio.py`。可用 CHROMIUM 指定執行檔。測試只在 loopback 的臨時連接埠提供本地建置，涵蓋示範版草稿切換、送出、取消、快照、事件、主題及窄視窗。
- `python3 -B scripts/check_runtime.py` 另驗證 Core 的模擬控制狀態、對話標題與執行讀取。三平台仍需在原生 WebView 測試 IME、重連和視窗生命週期。

## 05 經費與調度

先以非 root 帳號在 Linux 準備與 02 相同的 PostgreSQL 環境，執行 `cargo build --locked -p arch-core` 與 `python3 -B scripts/check_budget.py`。使用臨時資料目錄和合成費率，包含競爭預留、取消、重啟、重送對帳與超額處理。另跑 `python3 -B scripts/check_storage.py` 驗證帳本不一致時的保護，`python3 -B scripts/check_studio.py` 驗證瀏覽器的上限、排隊與對帳介面。

手動測試可在工作區設定啟用任務派送，開啟「經費與資源」，設定月上限 10000 微美元與執行名額 0，儲存後選「計費模擬」傳送短句。查看預留與排隊原因，將名額調回 1 觀察結算。上限與暫停適用所有專案。兩種模式都只使用本機回顯。

## 06 模型端點

1. 保持 Core 執行。桌面 Studio 選「模型設定」，填完整 HTTPS URL、模型 ID、費率版本、上下文容量、最大輸出和每百萬 tokens 的輸入與輸出微美元費率。確認供應商支援 [API 文字子集](docs/v0.1.0/API.md)。只使用可核對的固定費率。
2. 在 arch-core 所在目錄使用設定頁提供的 `./arch-core --bind-key PROFILE_ID` 指令，核對目的地後依隱藏提示輸入金鑰。Windows 可用 PowerShell 的 `.\arch-core.exe`。Linux 需已解鎖的 Secret Service，macOS 使用 Keychain，Windows 使用 Credential Manager。「檢查本機憑證」只檢查儲存狀態，無法判定供應商是否接受金鑰。
3. 到「經費與資源」設定 UTC 當月預算，確認有執行名額與派送權限。從對話輸入框選擇剛建立的模型，使用合成文字。按「確認外送」後可能產生真實費用。若用量不明，先核對供應商帳單，再手動入帳。
4. 先停用不用的設定，再以 `./arch-core --forget-key PROFILE_ID` 移除本機金鑰。調整費率或模型時建立新設定。備份資料庫不會備份系統憑證庫。

Linux 離線測試沿用 02 的 PostgreSQL 環境，另需 dbus-run-session、gnome-keyring-daemon、openssl 和 Python pexpect。使用非 root 帳號執行 `cargo build --locked -p arch-core` 與 `python3 -B scripts/check_gateway.py`。腳本使用臨時 HOME、獨立 D-Bus、測試憑證庫和僅監聽回環的 HTTPS 伺服器，不需 API 帳號。建置 Studio 後，加上 `--studio` 可用 Playwright、Chromium 和測試用 CLI 橋接驗證外送與結算。

## 07 候選版驗收

從乾淨的程式版本執行 `pnpm desktop build --no-bundle`，成功後以 Python 3.11 以上執行 `python3 -B scripts/check_candidate.py`。清單包含當前 Git 提交、Core 協議探測及 Release 主程式與 Studio 靜態檔的 SHA-256。此命令不編譯，請勿沿用其他提交的 target 或 dist。手動觸發 Check 工作流程會在三個平台各自建置並列印清單，沒有自動發布或簽章。

Linux 使用 02 到 06 的測試環境與 Chromium，執行 `python3 -B scripts/check_candidate.py --linux-suite > target/candidate.json`。腳本會重新驗證雜湊，並在儲存、模擬任務、預算、HTTPS、Studio 與量測任一檢查出錯時以非零結束。使用已完成的報告前請先確認命令成功。報告只證明列出的案例，不包含原生桌面操作、外部供應商或 Owner 核准。

可單獨執行 `ARCH_TEST_BUILD=release python3 -B scripts/measure_core.py` 量測三間臨時測試公司的單一總經理流程。一次只啟動一間。須能讀取自己啟動的程序在 /proc 下的 smaps_rollup。數值分列 Core、受管 PostgreSQL 與同時取樣的合計 PSS。每個狀態列出三輪中位數的中位數及所有取樣的最高值。採樣間隔約 100 毫秒加讀取時間，未捕捉的瞬間峰值可能更高。此量測不推估多 Agent、Studio 或 GPU 的使用量。

## 08 工具執行引擎

沿用 02 的 Linux 測試環境與非 root 帳號，執行 `cargo build --locked -p arch-core` 及 `python3 -B scripts/check_native_tools.py`。測試以臨時公司和合成快照驗證本機工具。07 的 Linux 驗收腳本也會在新建置執行此測試。命令範例、權限期限與收據見[工具實作](docs/v0.2.0/TOOLS.md)。

## 09 隔離 Worker

在非 root Linux x86_64 環境沿用 08 的依賴，執行 `cargo build --locked -p arch-core` 和 `python3 -B scripts/check_sandbox.py`。需要 /proc、seccomp、openat2、close_range 和支援 Linux 檔案租約的臨時目錄。測試會刻意終止臨時 Core，檢查 Worker 及待處理紀錄。Linux x86_64 的候選版檢查也會執行這組測試。[設定範例與範圍](docs/v0.2.0/SANDBOX.md)

## 10 Skill 目錄

沿用 08 的非 root Linux 測試環境，執行 `cargo build --locked -p arch-core` 和 `python3 -B scripts/check_skills.py`。Linux x86_64 再執行 `python3 -B scripts/check_sandbox.py` 驗證執行中撤權。參閱[安裝與使用範例](docs/v0.2.0/SKILLS.md)。

## 交付方式

每個變更說明使用情境、影響模組、資料或協議相容性、驗證結果與剩餘風險。可從 Bug 或原型直接開始，無須固定採用 SDD 或 TDD。跨邊界變更同步更新相關文件、範例和檢查。資料遷移另附還原方式。提交前檢查差異，保留他人未完成工作。正式發布由 Owner 核准。

## 11 本機 MCP

在 Linux x86_64 非 root 測試環境執行 `cargo build --locked -p arch-core` 與 `python3 -B scripts/check_mcp.py`。測試使用短暫的本機回環埠和合成資料，涵蓋兩種 Client 通道、stdio Server、介面變更、執行中撤權、稽核與收據。[操作與限制](docs/v0.2.0/MCP.md)列有可重現的 IPC 與 JSON-RPC 範例。

## 12 動態上下文

沿用 Linux 非 root 環境，建置 Core 和 Studio 後執行 `python3 -B scripts/check_context.py`、`python3 -B scripts/check_gateway.py` 及 `python3 -B scripts/check_gateway.py --studio`。前者驗證真實 Core 的 8K 視窗、回查、授權及隔離，後兩者以本機 HTTPS 模擬器比對預覽與送出的訊息。參閱[操作文件](docs/v0.2.0/CONTEXT.md)。

## 13 總經理多步執行

沿用 06 的 Linux 非 root 測試環境，執行 `cargo build --locked -p arch-core` 與 `python3 -B scripts/check_gateway.py --agent`。建置 Studio 後執行 `python3 -B scripts/check_gateway.py --agent --studio` 驗證逐步紀錄。測試以本機 HTTPS 模擬器驗證函式要求、費用、撤權、溢出、取消、崩潰與禁止重送。參閱[原生操作與對帳](docs/v0.2.0/AGENT.md)。

## 14 Studio 工具管理中心

依 06 和 13 準備 Linux 測試環境，建置 Core 與 Studio。以 `cargo test --locked -p arch-desktop` 驗證命令限制，執行 `python3 -B scripts/check_gateway.py --agent --studio` 測試工具中心、授權、Skill、MCP 和多步核准。另以 `python3 -B scripts/check_gateway.py --studio` 和 `python3 -B scripts/check_studio.py` 回歸單輪外送與離線示範。詳見[畫面與操作流程](docs/v0.2.0/STUDIO.md)。

## 15 知識圖譜與記憶

依 02 準備 Linux 非 root 的 PostgreSQL 測試環境，執行 `cargo build --locked -p arch-core` 和 `python3 -B scripts/check_memory.py`。Linux x86_64 另可依[本機向量驗收步驟](docs/v0.3.0/MEMORY.md)安裝同版本 PostgreSQL 的 pgvector、libseccomp2 與 Python 套件，執行 `python3 -B scripts/check_embeddings.py`。測試會自建合成 ONNX，不下載權重或呼叫模型服務。

## 16 BGE-M3 與索引切換

執行 `python3 -B scripts/check_bge_m3.py` 離線檢查安裝、拒絕覆寫與損壞檔案。Stage 15 的兩支測試也會驗證索引範圍、重送與版本檢查。真實權重由開發者選配，依[安裝與驗收說明](docs/v0.3.0/BGE-M3.md)執行 `scripts/measure_bge_m3.py`。CI 只使用合成模型。

## 17 Studio 知識與記憶

在 Linux x86_64 非 root 帳號準備 06 的瀏覽器測試環境及 15 的合成模型環境，另需 Python pexpect。先執行 `cargo build --locked -p arch-core`、`pnpm build` 和 `cargo test --locked -p arch-desktop`。以相同 Python 環境依次執行 `python3 -B scripts/check_memory.py`、`python3 -B scripts/check_embeddings.py` 和 `python3 -B scripts/check_memory_studio.py`。選填 ARCH_MEMORY_SHOTS 目錄可保留測試截圖。參閱[操作與驗收](docs/v0.3.0/STUDIO.md)。

## 18 組織與員工

依 17 準備 Linux 測試環境。建置 Core 和 Studio 後執行 `python3 -B scripts/check_organization.py` 及 `python3 -B scripts/check_organization_studio.py`。後者可指定既有目錄 ARCH_ORG_SHOTS 保存截圖。若有從 Stage 17 原始碼獨立建置的可信任執行檔，執行 `python3 -B scripts/check_organization_upgrade.py /path/to/stage17/arch-core` 測試結構升級及拒絕降版。所有測試使用一次性公司。另執行儲存、工具、Skill、MCP、記憶與模型外送回歸測試。參閱[操作與權限說明](docs/v0.4.0/ORGANIZATION.md)。

## 19 任務規劃與驗收

沿用 Stage 18 的非 root Linux 測試環境，另需 Stage 06 的本機 HTTPS、D-Bus 與暫時金鑰庫。使用一次性公司和合成憑證。先建置並驗證 Core 和 Studio。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_planning.py
python3 -B scripts/check_gateway.py --planning
python3 -B scripts/check_context.py
python3 -B scripts/check_planning_studio.py
```

指定 ARCH_PLAN_SHOTS 為截圖目錄可保存分工與驗收畫面。若有從先前版本原始碼獨立建置的可信任 Core，分別執行以下測試，確認舊公司保留原有資料、可預覽計畫，且舊程式拒絕開啟 v3。

```sh
python3 -B scripts/check_organization_upgrade.py /path/to/stage17/arch-core
python3 -B scripts/check_organization_upgrade.py /path/to/stage18/arch-core --stage18
```

另執行 Stage 18 組織、儲存、執行佇列和預算回歸測試。詳見[任務規劃與限制](docs/v0.5.0/PLANNING.md)。

## 20 協作、會議與監察申訴

依 Stage 19 建置 Core 和 Studio，使用非 root Linux 測試帳號、獨立 PostgreSQL、暫時金鑰庫和合成資料。操作方式見[協作與會議手冊](docs/v0.5.0/COLLABORATION.md)。

```sh
python3 -B scripts/check_collaboration.py
python3 -B scripts/check_gateway.py --collaboration
python3 -B scripts/check_collaboration_studio.py
python3 -B docs/v0.1.0/check_meeting.py
```

可指定 ARCH_COLLAB_SHOTS 為既有目錄，保存邀請畫面和決議截圖。若有從 Stage 19 獨立建置的可信任 Core，使用 `python3 -B scripts/check_organization_upgrade.py /path/to/stage19/arch-core --stage19` 驗證 v3 升至 v4、重用既有計畫成員與拒絕降版。另跑 Stage 17、18 升級測試和任務規劃、組織、上下文、預算、儲存及 Studio 回歸測試。

## 21 開發工作區與結對開發

沿用 Stage 20 的非 root Linux 環境，另需支援鎖定 worktree 的 `/usr/bin/git`。在合成公司測試，無需提供真實專案路徑、金鑰或遠端帳號。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_workspace.py
python3 -B scripts/check_gateway.py --workspace
python3 -B scripts/check_workspace_studio.py
```

設定 ARCH_CODE_SHOTS 為既有目錄可保存編輯與審查畫面。若有可信任的 Stage 20 Core，執行 `python3 -B scripts/check_organization_upgrade.py /path/to/stage20/arch-core --stage20`，驗證保留既有會議、寫入首版程式碼、重啟及拒絕降版。升級與復原限制見[工作區手冊](docs/v0.6.0/WORKSPACE.md)。

## 22 受控建置、測試與預覽

沿用 Stage 21 測試環境及 Studio 建置步驟，另需非 root Linux x86_64、支援 close_range 的系統、/usr/bin/python3（含 ctypes）與 libseccomp.so.2。測試使用合成登入資料、一次性資料庫與本機 HTTPS 模擬服務。請勿提供真實帳號或金鑰。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_product.py
python3 -B scripts/check_product_studio.py
python3 -B scripts/check_gateway.py --product
```

可設定 ARCH_PRODUCT_SHOTS 為既有目錄以保存失敗、登入及 Todo 畫面。若有可信任的 Stage 21 Core，執行 `python3 -B scripts/check_organization_upgrade.py /path/to/stage21/arch-core --stage21`，核對 v5 升至 v6 保留原有提交及計畫，並拒絕降版。另跑工作區、規劃、組織、資源與沙箱回歸測試。操作及契約見[建置手冊](docs/v0.6.0/BUILD.md)。

## Stage 23 獨立監察與決策中心

沿用非 root Linux、本機 PostgreSQL、Chromium、Playwright 及 HTTPS 測試環境。先完成受信任的本機建置。所有測試只使用臨時公司和合成資料。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_oversight.py
python3 -B scripts/check_oversight_studio.py
python3 -B scripts/check_gateway.py --oversight
python3 -B scripts/check_gateway.py --collaboration
python3 -B scripts/check_product.py
```

設定 ARCH_OVERSIGHT_SHOTS 為既有目錄，可儲存複查與凍結畫面。若有可信任的 Stage 22 Core，執行 `python3 -B scripts/check_organization_upgrade.py /path/to/stage22/arch-core --stage22`，核對既有公司升級、首次啟動的新公司及兩者的降版保護。另跑儲存、組織、規劃、協作、工具、預算與排程回歸。詳見[監察手冊](docs/v0.7.0/OVERSIGHT.md)。

## Stage 24 研發部自主改善

沿用 Stage 23 的環境。隔離驗證及本機執行須使用非 root Linux x86_64、/usr/bin/python3 和 libseccomp。測試建立臨時資料庫和合成公司，HTTPS 測試只連接本機測試端點。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_research.py
python3 -B scripts/check_gateway.py --research
python3 -B scripts/check_research_studio.py
```

設定 ARCH_RESEARCH_SHOTS 為既有目錄可保存驗證與採用畫面。若有可信任的 Stage 23 Core，使用 `python3 -B scripts/check_organization_upgrade.py /path/to/stage23/arch-core --stage23`，驗證 v7 升至目前版本後的歷史工作、監察設定、公司資料及降版保護。另跑排程、帳本、組織、監察、沙箱和 Studio 回歸。詳見[研發操作手冊](docs/v0.8.0/RESEARCH.md)。

## Stage 25 成員培養與能力傳承

沿用 Stage 24 的非 root Linux x86_64 環境、受管 PostgreSQL 和 Chromium 測試橋接。只使用合成公司，不需供應商金鑰。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_training.py
python3 -B scripts/check_training_studio.py
```

可將 ARCH_TRAINING_SHOTS 設為既有目錄保存考核與使用畫面。另以可信任的 Stage 24 Core 執行 `python3 -B scripts/check_organization_upgrade.py /path/to/stage24/arch-core --stage24`。確認舊版採用的能力保留、沒有自動發布或授權，升級與全新安裝後皆拒絕舊 Core。另跑研發、監察、組織、產品預覽與隔離測試。詳見[部門培訓手冊](docs/v0.8.0/TRAINING.md)。

## Stage 26 員工能力與履歷

沿用 Stage 25 的非 root Linux x86_64、PostgreSQL、libseccomp 和 Chromium 環境。HTTPS 測試使用暫存金鑰圈與本機合成端點。不要提供正式憑證。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_performance.py
python3 -B scripts/check_gateway.py --performance
python3 -B scripts/check_gateway.py --performance --studio
python3 -B scripts/check_planning.py
python3 -B scripts/check_gateway.py --planning
```

ARCH_PERFORMANCE_SHOTS 指向既有目錄可保存畫面。用可信任的 Stage 25 Core 執行 `python3 -B scripts/check_organization_upgrade.py /path/to/stage25/arch-core --stage25`，核對 v9 升級、歷史派任、舊版摘要缺值、考核保存及降版保護。另跑上下文、記憶、培訓、組織及監察回歸。詳見[操作手冊](docs/v0.9.0/PERFORMANCE.md)。

## Stage 27 研發實驗

沿用 Stage 26 的 Linux 合成 HTTPS、暫存 PostgreSQL、金鑰圈及 Chromium 測試環境。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_gateway.py --experiment
python3 -B scripts/check_gateway.py --experiment --studio
python3 -B scripts/check_performance.py
python3 -B scripts/check_gateway.py --performance --studio
```

ARCH_EXPERIMENT_SHOTS 指向既有目錄可保存實驗及審核畫面。使用可信任的 Stage 26 Core 執行 `python3 -B scripts/check_organization_upgrade.py /path/to/stage26/arch-core --stage26`，核對原始履歷、既有派任及降版保護。另跑監察、組織、上下文、研發、計畫及帳本回歸。詳見[研發實驗手冊](docs/v0.9.0/EXPERIMENTS.md)。

## Stage 28 自主研發

沿用 Stage 27 的 Linux 隔離、PostgreSQL、合成 TLS 與 Chromium 環境。先建置 Core 和 Studio，使用一次性資料目錄。

```sh
python3 -B scripts/check_gateway.py --autonomy
python3 -B scripts/check_gateway.py --autonomy --same-report
python3 -B scripts/check_gateway.py --autonomy --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage27/arch-core --stage27
```

最後一項需使用可信任的舊版 Core。驗證 v11 升級、舊研究保留與降版拒絕。其餘測試涵蓋候選證據、預算、同一模型異名、逐次核准、重測、監察凍結、重啟與窄螢幕。設 ARCH_AUTONOMY_SHOTS 指向既有目錄可保存兩張[操作畫面](docs/v0.10.0/AUTONOMY.md)。

## Stage 29 長期學習

沿用 Stage 28 的 Core、Studio、本機 PostgreSQL、合成 TLS 和 Chromium 測試環境。舊版驗證須準備可信任的 Stage 28 Core。

```sh
python3 -B scripts/check_gateway.py --learning
python3 -B scripts/check_gateway.py --learning --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage28/arch-core --stage28
```

涵蓋配置分組、複核修訂、Skill 版本、再培訓門檻、過期證據、凍結、重啟及部門記憶隔離。設 ARCH_LEARNING_SHOTS 指向既有目錄可保存[操作畫面](docs/v0.10.0/LEARNING.md)。另跑履歷、研發、技能、培訓及監察回歸。

## Stage 30 公司營運中心

沿用 Stage 29 的 Linux Core、Studio、PostgreSQL、合成 TLS 與 Chromium 測試橋接。先建置目前的 Core 和 Studio。升級檢查另需可信任的 Stage 29 Core。

```sh
python3 -B scripts/check_operations.py
python3 -B scripts/check_operations.py --studio
python3 -B scripts/check_gateway.py --planning
python3 -B scripts/check_organization_upgrade.py /path/to/stage29/arch-core --stage29
```

驗證優先順序、跨案雙名額、暫停與恢復、派任隔離、監察凍結、舊報價失效、預留和結算。設 ARCH_OPERATIONS_SHOTS 指向既有目錄，可保存[操作畫面](docs/v0.11.0/OPERATIONS.md)。另跑計畫、資源、預算、監察與儲存回歸。升級測試僅在暫存目錄建立合成公司。

## Stage 31 總經理巡檢與營運決策

沿用 Stage 30 的建置、臨時 PostgreSQL 與 Chromium 測試橋接。升級測試需可信任的 Stage 30 Core。建置驗證測試使用 Linux 隔離環境。

```sh
python3 -B scripts/check_management.py
python3 -B scripts/check_management.py --studio
python3 -B scripts/check_product.py
python3 -B scripts/check_organization_upgrade.py /path/to/stage30/arch-core --stage30
```

涵蓋策略改版、舊建議拒絕、監察攔截、排程、改派、預算風險與目前版本建置失敗。週期測試僅在測試建立的暫存資料庫回推一筆報告時間，驗證到期補巡。設 ARCH_MANAGEMENT_SHOTS 指向既有目錄可保存[操作畫面](docs/v0.11.0/MANAGEMENT.md)。另跑 Stage 30 調度及監察回歸。

## Stage 32　模型路由與多供應商

沿用 Gateway 的 Linux 隔離憑證庫、PostgreSQL、Chromium 與 Playwright 測試環境。只使用合成資料。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_gateway.py --routing
python3 -B scripts/check_gateway.py --routing --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage31/arch-core --stage31
```

最後一項使用可信任的 Stage 31 執行檔。指定 ARCH_ROUTING_SHOTS 目錄可保存畫面。涵蓋版本過期、總經理凍結、專案預算、兩種協議、憑證失敗、重新報價、升級、費用釋放及履歷排序。詳見[手冊](docs/v0.12.0/ROUTING.md)。

## Stage 33　自主派送與成本治理

沿用 Stage 32 的 Linux 測試環境與隔離合成資料，另可設定 ARCH_GOVERNANCE_SHOTS 保存預算與預覽畫面。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_gateway.py --governance --studio
python3 -B scripts/check_gateway.py --routing
python3 -B scripts/check_planning_studio.py
python3 -B scripts/check_organization_upgrade.py /path/to/stage32/arch-core --stage32
```

最後一項使用可信任的 Stage 32 Core，核對既有派任、舊版建立計畫收據、預設關閉及降版保護。測試包含預算與版本拒絕、預留釋放、首輪限制、供應商回報異動、八成警示、監察攔截及重啟。詳見[操作手冊](docs/v0.12.0/GOVERNANCE.md)。

## Stage 34　跨部門交付審查

沿用 Stage 33 的隔離 Linux 環境。設定 ARCH_DELIVERY_SHOTS 可保存衝突與交接畫面。下列升級測試使用可信任的 Stage 33 Core。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_planning.py
python3 -B scripts/check_gateway.py --delivery --studio
python3 -B scripts/check_gateway.py --governance --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage33/arch-core --stage33
```

測試涵蓋預覽授權、五部門交接、指標衝突、引用版本、重試、績效隔離、監察與重啟。詳見[交付手冊](docs/v0.13.0/DELIVERY.md)。

## Stage 35　工程交付

沿用單項建置的 Linux x86_64 測試環境。使用暫存 PostgreSQL、受管 Git、隔離 Python、合成 HTTPS 和 Chromium 測試橋接。設定 ARCH_DEVELOPMENT_SHOTS 指向既有目錄可保存分工及整合畫面。最後一項須提供可信任的 Stage 34 Core。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_development.py --studio
python3 -B scripts/check_gateway.py --development
python3 -B scripts/check_product.py
python3 -B scripts/check_product_studio.py
python3 -B scripts/check_organization_upgrade.py /path/to/stage34/arch-core --stage34
```

核對預算不足時整批撤回、跨專案拒絕、QA 凍結、版本失效、取消、重啟、付費修復只重送未通過的目標、成果預覽及驗收。測試流程與限制見[工程交付手冊](docs/v0.13.0/DEVELOPMENT.md)。

## Stage 36　多檔案專案

沿用 Stage 35 的非 root Linux x86_64 環境。測試使用拋棄式 PostgreSQL、受管 Git、合成訂單、Mock 員工與 Chromium 測試橋接。設定 ARCH_BUNDLE_SHOTS 指向既有目錄可保存建置與還原畫面。升級測試須使用可信任的 Stage 35 Core。

```sh
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/check_bundle.py --studio
python3 -B scripts/check_workspace.py
python3 -B scripts/check_development.py --studio
python3 -B scripts/check_product.py
python3 -B scripts/check_product_studio.py
python3 -B scripts/check_organization_upgrade.py /path/to/stage35/arch-core --stage35
```

涵蓋跨模組匯入、依賴核對、錯誤行號、資源上限、跨專案拒絕、獨立 QA 凍結、兩名員工的分支整合、版本還原與重新驗收。詳見[操作手冊](docs/v0.13.0/PROJECTS.md)。

## Stage 37　多語言建置與本機 Web 預覽

沿用 Stage 36 的測試環境，另備 C 編譯器、libseccomp.so.2 和 .node-version 指定的 Node.js。Core 預設使用 /usr/bin/node。若安裝於其他位置，請在啟動 Core 前設定 ARCH_NODE_BIN，確認它是可信的絕對路徑。請勿從專案的 node_modules 選取執行檔。

```sh
export ARCH_NODE_BIN="$(command -v node)"
cargo build --locked -p arch-core
pnpm build
pnpm test
python3 -B scripts/check_web.py --studio
python3 -B scripts/check_bundle.py --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage36/arch-core --stage36
```

測試使用拋棄式資料庫、合成訂單、真實本機 HTTP 服務與 Chromium 測試橋接。設定 ARCH_WEB_SHOTS 指向既有目錄可保存桌面與手機寬度畫面。升級測試須提供可信的 Stage 36 執行檔。正式資料升級前先停妥 Core，同時備份 PostgreSQL 和 studio。詳見[預覽手冊](docs/v0.13.0/WEB.md)。

## Stage 38　React 工作台與 Vite 匯出

沿用 Stage 37 的非 root Linux x86_64 環境。使用 .node-version 指定的 Node.js 與 repo 鎖定的 pnpm。執行 pnpm build 或 pnpm dev 會先以 Vite 產生 target/arch-frontend/renderer.js。debug Core 預設讀取這個位置。發行目錄需將 arch-frontend 放在 arch-core 旁，或在啟動 Core 前將 ARCH_FRONTEND_RUNTIME 設成封裝檔的可信絕對路徑。程式碼或套件異動後請重新建置。更多細節見[操作手冊](docs/v0.13.0/FRONTEND.md)。

```sh
export ARCH_NODE_BIN="$(command -v node)"
pnpm install --frozen-lockfile
pnpm build
pnpm test
cargo build --locked -p arch-core
python3 -B scripts/check_frontend.py --studio
python3 -B scripts/check_web.py --studio
python3 -B scripts/check_bundle.py --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage37/arch-core --stage37
```

使用拋棄式 PostgreSQL、合成訂單和 Chromium 測試橋接。設定 ARCH_FRONTEND_SHOTS 指向既有目錄可保存兩種工作台畫面。ZIP 測試只使用 repo 內經審查的範例，核對匯出來源後以現有 node_modules 做型別檢查、建置和瀏覽器操作。請勿替換成未審查的外部檔案。升級前停妥 Core，備份 PostgreSQL 和 studio。

## Stage 39　全端訂單與獨立匯出

沿用 Stage 38 的非 root Linux 環境、Playwright、Chromium、psycopg 和本機 PostgreSQL。修改 examples/orders 後請一併重建 Studio 和 Core。測試對下載的 ZIP 逐檔比對後才會在暫存目錄建置，僅使用 repo 內可信範例。第一次建置可能下載鎖定版本的 Rust 依賴。

```sh
pnpm build
cargo build --locked -p arch-core
cargo test --locked --manifest-path examples/orders/Cargo.toml --target-dir target
python3 -B scripts/check_orders.py --studio
python3 -B scripts/check_web.py --studio
python3 -B scripts/check_frontend.py --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage38/arch-core --stage38
```

省略 --studio 時只跑 Core、API 與 PostgreSQL 案例。設定 ARCH_ORDERS_SHOTS 指向既有目錄可留下顧客與後台截圖。升級測試請提供可信的 Stage 38 執行檔。實際升級與備份範圍見[訂單手冊](docs/v0.13.0/ORDERS.md)。

## Stage 40　部署環境與通用後端

沿用 Stage 39 非 root Linux 環境。每個真實 Core 專案建立時需要 /usr/bin/git。既有專案請先確認[部署目標](docs/v0.13.0/DEPLOYMENT.md)，再操作[通用後端](docs/v0.13.0/BACKEND.md)。升級測試使用可信的 Stage 39 執行檔。先完成建置再啟動測試。

```sh
pnpm build
pnpm test
cargo build --locked -p arch-core
cargo test --workspace --locked
python3 -B scripts/check_deployment.py --studio
python3 -B scripts/check_backend.py --studio
python3 -B scripts/check_workspace.py
python3 -B scripts/check_gateway.py --workspace
python3 -B scripts/check_gateway.py --development
python3 -B scripts/check_organization_upgrade.py /path/to/stage39/arch-core --stage39
python3 -B scripts/check_orders.py --studio
python3 -B scripts/check_web.py --studio
```

測試使用臨時 Git、PostgreSQL、合成資料和本機模型模擬器。設定 ARCH_BACKEND_SHOTS 指向既有目錄可保留部署目標、遷移和表單截圖。測試中的供應商名稱只作為設定資料，不會操作相應雲端帳戶。gateway 測試需要獨立 D-Bus、測試用 keyring 及本機 TLS 環境。

## Stage 41　發布中心

沿用 Stage 40 非 root Linux 建置與測試環境。使用可信的上一版 Core 和臨時資料目錄測試升級。請先完成建置再啟動驗證。

```sh
pnpm build
pnpm test
cargo build --locked -p arch-core
cargo test --workspace --locked
python3 -B scripts/check_release.py --studio
python3 -B scripts/check_deployment.py --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage40/arch-core --stage40
```

[發布中心](docs/v0.13.0/RELEASE.md)的 Rust 測試模擬 GitHub、GitLab、Vercel 回應。整合測試使用臨時 Git、PostgreSQL、Mock 員工與不可用的測試鑰匙圈，不需要任何供應商權杖。Studio 測試只預覽遠端請求，實際發布流程選本機演練。ARCH_RELEASE_SHOTS 可指定截圖目錄。

## Stage 42　雲端規劃

沿用 Stage 41 測試環境並先完成 pnpm build 和 cargo build --locked -p arch-core。以合成資料測試，不使用真實金鑰。

```sh
python3 -B scripts/check_cloud.py --studio
python3 -B scripts/check_organization.py
python3 -B scripts/check_collaboration.py
python3 -B scripts/check_oversight.py
python3 -B scripts/check_release.py --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage41/arch-core --stage41
```

設定 ARCH_CLOUD_SHOTS 可保留雲端規劃與驗收截圖。選用的 ARCH_RENDER_SCHEMA 指向本機 [Render JSON Schema](https://render.com/schema/render.yaml.json) 檔案，另需 Python jsonschema 套件，用於檢查實際下載的兩個 Blueprint。日常 CI 不依賴網路取得供應商規格。

## Stage 43　雲端基礎設施

沿用 Stage 42 環境，先建置 Core 與 Studio。臨時專案使用合成資料，透過不可用的 Secret Service 驗證拒絕路徑。無須登入供應商。

```sh
python3 -B scripts/check_infra.py --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage42/arch-core --stage42
```

設定 ARCH_INFRA_SHOTS 可保留 Studio 截圖。選用 ARCH_OPENAPI_DIR 指向存有官方 JSON 規格的目錄，需 Python jsonschema。分別將 [Render](https://api-docs.render.com/v1.0/openapi/render-public-api-1.json)、[Cloudflare](https://raw.githubusercontent.com/cloudflare/api-schemas/main/openapi.json)、[Vercel](https://openapi.vercel.sh/) 存為 render.json、cf.json、vercel.json。測試會對預覽中的建立及映像更新請求內容做本機 JSON Schema 檢查。Render 的 serviceDetails 依 web_service 選取 webServiceDetailsPOST 分支。此檢查無法涵蓋平台的即時業務規則，CI 不自動下載外部檔案。

## Stage 44　官方技術庫

先完成 cargo build --locked -p arch-core 和 pnpm build，再執行以下測試。CI 使用臨時專案及內建資料，不讀外部網址。

```sh
python3 -B scripts/check_official.py --studio
python3 -B scripts/check_organization_upgrade.py /path/to/stage43/arch-core --stage43
python3 -B scripts/check_skills.py
python3 -B scripts/check_mcp.py
python3 -B scripts/check_memory.py
python3 -B scripts/check_oversight.py
python3 -B scripts/check_research.py
python3 -B scripts/check_research_studio.py
```

ARCH_OFFICIAL_SHOTS 可指定畫面截圖目錄。另可用 `python3 -B scripts/check_official.py --public` 逐項比對[目錄](crates/adapters/src/official.json)的 12 個公開 HTTPS 來源，不使用雲端帳戶。更新基準時核對官方網址、原始檔 SHA-256、格式標記與繁中指引。技能索引只保留 name、type、digest，同步調整測試與手冊中的快照數量。禁止將下載指令或未審查的上游內容加入派發流程。

## Stage 45　產品驗收

沿用發布中心測試環境，先建置 Core 與 Studio。執行 `python3 -B scripts/check_acceptance.py --studio` 核對無關測試、換環境、網站驗收、QA 停權、發布及監察回查。`python3 -B scripts/check_organization_upgrade.py /path/to/stage44/arch-core --stage44` 另需可信的舊執行檔。見[驗收說明](docs/v0.13.0/ACCEPTANCE.md)。

## Stage 46　公司加密備份

Linux 非 root 帳號需 Python 3.11 以上、age 1.x、Git、與 Core 相同主版本的 PostgreSQL 工具及既有資料庫測試環境。執行 `python3 -B scripts/check_backup.py`。沿用 Gateway 的隔離 D-Bus、gnome-keyring 和 pexpect 測試環境，執行 `python3 -B scripts/check_gateway.py --backup` 會一併驗證還原副本在同一鑰匙圈內的憑證隔離。請預留至少 300 MiB 測試空間。詳見[離線備份](docs/v0.13.0/BACKUP.md)。

## Stage 47　開發前版本確認

執行 `python3 -B scripts/check_deployment.py --studio` 和 `python3 -B scripts/check_cloud.py --studio` 驗證兩種核准流程。使用可信任的舊版 Core 執行 `python3 -B scripts/check_organization_upgrade.py /path/to/stage46/arch-core --stage46` 驗證歷史資料補確認和降版拒絕。

## Linux 整合試用包

使用乾淨且已提交的工作樹以及 Python 3.11 以上。先執行 `pnpm desktop build --debug --no-bundle`，再執行 `python3 -B scripts/package_linux.py ../Arch-Linux.tar.gz`。打包工具只收錄預先建置的 Core、內嵌 Studio 的桌面程式、啟動器、合成菜單、說明與檔案摘要。須確認二進位檔來自同一提交。請依[試用說明](scripts/linux/README.md)解壓並執行自測。僅供本機驗證，正式發布另依 v1.0 清單。

如需同時產生供 GitHub 預發行使用的單檔版，可在相同建置後執行以下操作。兩個輸出路徑都須尚未使用。

```sh
python3 -B scripts/package_linux.py ../Arch-Linux-x86_64.tar.gz --launcher ../Arch-Linux-x86_64.run
../Arch-Linux-x86_64.run --self-test
(cd .. && sha256sum Arch-Linux-x86_64.run Arch-Linux-x86_64.tar.gz)
```

單檔版需要 GNU coreutils 與 tar。首次執行會驗證內含壓縮包並解壓到使用者家目錄的 `.local/opt/Arch-<封裝雜湊>`，每次啟動均檢查清單及檔案。無參數預設開啟 Studio，另支援 `--self-test`、`--studio` 與 `--stop`。發布時應另提供整個單檔的 SHA-256，供使用者執行前核對。內建校驗無法驗證發布者身分。
