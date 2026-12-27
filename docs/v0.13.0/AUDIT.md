# Arch 技術審核　Stage 01–44

**審核基線**　Git `ff5955b75c22aded67b8f1b158657486fee2d721`，主庫 schema v28。涵蓋 44 個階段的功能邊界、程式入口與驗收證據。版本目錄代表開發進度，正式發布仍待驗收。以下建議尚未變更產品行為。

**結論**　Arch 已能在 Linux 上管理多專案 AI 團隊，讓 Owner 指揮規劃、執行受限的工程工作並審閱決策。現有證據不足以宣稱任意產品能從需求自主交付到正式環境。最值得先解決的是如何證明「這份需求、這次測試、這份發布內容及這個環境」屬於同一筆交付。

[逐階段清單](AUDIT-STAGES.md) · [測試結果](audit-stage44.json) · [重現程式](../../scripts/audit_stage44.py) · [歷史路線圖](../v0.1.0/ROADMAP.md)

## Owner 可以據此做哪些判斷

| 看到的結果 | 實際可判斷的事 | 還需要的證據 |
| --- | --- | --- |
| 計畫 accepted | Owner 接受節點成果，已關聯的檢查符合當下規則 | 產品是否存在、需求覆蓋率、實際使用結果 |
| 工程 integrated | 指定範例的批次整合成功 | 任意需求的功能測試、前後端整合和部署 |
| 報告 current | 指定測試集、返工次數、Git 版本和後續失敗狀態符合檢查 | 目標環境的相容性與執行結果 |
| 本機發布 healthy | 模擬快照及靜態入口符合規則 | 真實網址、實際流量、服務依賴與回復測試 |
| Skill 已派發 | 核准的文字版本有範圍及時效，或指引已寫入部門記憶 | 哪次任務實際採用、品質與成本是否改善 |
| 研發及 QA 通過 | 對應規則或測試集通過，有責任歸屬 | 若要求獨立推理、人工覆核或真實效果，需另外舉證 |

## 四項跨階段實測

測試只使用拋棄式公司、合成資料、Mock 工作、受管 Git、本機 PostgreSQL 及本機發布演練。每個案例獨立啟動 Core。完整輸出存於測試結果檔。

| 案例 | 實際步驟與觀察 | 影響 |
| --- | --- | --- |
| A　計畫驗收 | 要求圖片庫與標籤篩選。五節點完成，工程提案回覆 `unsupported_goal`。沒有程式提交、零份測試，Owner 執行驗收後仍為 `accepted` | 純研究可以這樣結案。若目的是軟體交付，計畫狀態不足以驗收產品 |
| B　更換目標 | 在 staging 以 login.py 通過隔離測試，保留 Git HEAD，將目標改成 production。部署決策已改版，原報告仍為 `current=true`，可驗收計畫 | 可沿用不依賴環境的單元測試。要另行驗證正式環境，這次沒有部署至正式站 |
| C　獨立發布 | 全新專案先確認部署，僅提交 public/index.html。零份計畫與測試報告，Owner 逐步核准本機演練，最後為 `healthy` | 獨立靜態發布可用。此結果不能回推任何產品已通過 QA，也沒有測到外部服務 |
| D　搬移資料 | 停妥服務後複製合成公司的資料至另一空目錄，僅漏掉根目錄 managed-v1。Core 回覆 `incomplete Arch cluster`。還原原始標記後，讀回同一收據、Git 檔案、記憶及訂單 ID 與金額 | 已修正目前版本的[冷備份指引](../v0.1.0/PORTABILITY.md)。此次限同機同版本，未驗證跨平台、跨 PostgreSQL 主版本或雲端資料 |

## 優先事項與根據

優先序按資料損失、錯誤驗收與對原始使用情境的影響排列。下列為產品與工程風險，沒有將設計上可獨立使用的功能判為權限錯誤。

### 優先處理　恢復能力與產品驗收

1. **保護整間公司的資料。** [啟動程序](../../apps/core/src/cluster.rs)同時依賴受管標記、資料庫金鑰和完整叢集。訂單與通用後端有各自的資料庫，Git 在資料目錄內。[儲存測試](../../scripts/check_storage.py)已驗證主庫快照與損壞檔案處理。完整公司封裝、清單驗證、匯入與主機交接仍是[提案](../v0.1.0/PORTABILITY.md)。目前可先採用已測的冷備份，建立定期還原演練。
2. **分開顯示計畫、產品及發布結果。** [計畫的 Accept 分支](../../crates/adapters/src/postgres/planning.rs)核對節點摘要及現有的 linked checks，空集合可以通過。[測試關聯](../../crates/adapters/src/postgres/product.rs)沒有對應的部署修訂欄位。[發布預覽](../../crates/adapters/src/postgres/release.rs)會檢查 Git、目標、快照及費用，部署時另有[雲端門檻](../../crates/adapters/src/postgres/cloud.rs)，沒有要求綁定已驗收計畫。三條路徑各有用途，產品交付要再串起來。
3. **釐清支援平台。** [建立專案](../../crates/adapters/src/postgres.rs)在提交前必須開啟受管 Git。[Repo::open](../../crates/adapters/src/postgres/git.rs)要求 Linux 且存在 /usr/bin/git，其他系統會回覆 `git_unavailable`。即使桌面程式編譯成功，也無法據此判定可建案。隔離執行另限 [Linux x86_64](../../crates/adapters/src/sandbox.rs)。先明列可用平台，再用各平台實機測試建立、開啟、提交、隔離與還原，保留每案強制 Git。

### 下一步整合　公司與工程

- **總經理的自主範圍。** [組織模板](../../crates/runtime/src/organization.rs)有九類部門。[規劃](../../crates/runtime/src/planning.rs)按關鍵字產生四類、每類五節點的流程。[營運巡檢](../../crates/adapters/src/postgres/management.rs)能依授權調整分工。[自主派送](../../crates/runtime/src/governance.rs)限受託的市場、研發首輪。通用樹狀遞迴委派、專案外任意擴編及多層預算繼承沒有完整實測。應保留 Owner 提案、重大批准及獨立監察。
- **模型與員工。** [Gateway](../../crates/adapters/src/gateway.rs)接受特定 HTTPS Chat Completions、Responses 串流契約。模型名稱可設不代表所有原生 API 可互通。[路由](../../crates/adapters/src/postgres/routing.rs)目前集中在遠端計畫，工程、直聊、會議與實驗各有授權。AI 履歷有配置、費用、重試與歸因，尚無人類員工的平行考績驗收。比較模型前要拆開合成工作、實務工作以及待結算紀錄。
- **商業與研發。** 市場與行銷有角色、計畫、會議、交接和指標核對。Stage 34 的規則可以檢查格式、來源版本和數字衝突，無法確認市場資料真偽。外部採樣、真實轉換與收入回填仍缺端到端證據。應保留預測、採集時間、來源與事後結果，避免用規劃完成率評估市場成效。
- **工程與雲端。** [工程提案](../../crates/adapters/src/postgres/development.rs)限定 product.v1 與[登入、Todo](../../crates/runtime/src/product.rs)。多檔工作台、React、本機訂單和通用 CRUD 各有可用路徑，還未形成任意規格到同一全端產物的流程。Stage 40 要求先確認環境，Stage 41 只發布特定靜態檔案，Stage 42 可生成更多平台的設定，Stage 43 只對部分服務實作請求。AWS、Google Cloud、Expo 等規劃選項不能當作已實測部署。
- **成本。** [模型預留](../../crates/runtime/src/profile.rs)採完整上下文上界，與實際結算分開。雲端報價為每月美分，模型帳本採微美元。Vercel 讀值供比較，支出門檻沿用 Owner 填報。不同單位、期間及來源不可直接加總。建議顯示來源、更新時間、待對帳與每件通過工作的實際成本，不以 Mock 費用推估節省比例。

## 哪些能力應重用

| 容易重複開發的部分 | 已有的責任分工 | 建議的最小變更 |
| --- | --- | --- |
| 再做一套 Skill Sandbox | 09 隔離程序，22、36、37 執行特定契約，10 管理文字版本與派任，44 管理來源 | 先處理可正規化的無工具文字。若需腳本，另定允許的輸入、輸出與限制，不能把現有 Worker 當作通用安裝器 |
| 再做研發評測與權限 | 24 產生改善候選，25 逐人重現，26 與 29 追蹤成效，27、28 比較候選 | 沿用同一候選來源、摘要、評分和費用證據。實驗通過後仍由 Skill 模組授權，保留撤回紀錄 |
| 複製新發布中心 | 40 管目標，41 管快照與送審，42 管依賴、報價，43 管雲端資源 | 以同一個交付版本串接各模組，分開記錄模擬、真實平台狀態及業務驗收 |
| 把各種回滾合成一鍵成功 | 27 是指引、36 是檔案、41 是網站快照、43 是限定資源，資料庫另有復原流程 | 顯示每個可回復對象、前置條件與無法撤回的副作用。逐項確認資料一致性 |
| 再建監察與權限中心 | 18 管派任，23 管暫停與追查，32、33 管路由與額度，34 管交接檢查 | 沿用事件、收據和原有權限邊界。測試停職、過期、改派與重啟後的跨模組效果 |

以 Stage 44 為例，[來源解析與核准](../../crates/adapters/src/postgres/official.rs)只保留索引名稱、格式與供應商宣告的摘要，審查入口排除索引。核准的是 Arch 編寫的九份指引之一。Skill 類另綁定指定工程或 DevOps 派任 24 小時，部門記憶有獨立撤回流程。[上下文選擇](../../crates/adapters/src/postgres/context.rs)需要明確引用綁定，使用的是描述。[工程批次](../../crates/adapters/src/postgres/development.rs)使用獨立 Policy，沒有自動選入這些 Skill。Stage 28 的[候選產生](../../crates/adapters/src/postgres/research/holdout.rs)來自固定題型，沒有由索引輸入候選的路徑。這是資料流缺口，並無證據支持「已安裝並測試 56 項技能」。

## 驗收與維護風險

- [操作契約](../../crates/runtime/src/lib.rs)由 Rust 類型定義，[桌面規則](../../apps/desktop/src/studio.rs)另外驗證可呼叫範圍，Studio 也保留測試橋接。橋接會直接經由 CLI 呼叫 Core，無法代替原生桌面命令驗收。應保留雙層檢查，再對預期開放與預期禁止的操作各建立契約案例。
- [舊版候選證據](../v0.1.0/CANDIDATE.md)和[向量量測](../v0.3.0/BGE-M3.md)有明確版本與硬體範圍。這次沒有重測三平台 Release、真實 BGE-M3 權重或長時間壓力。Studio 建置仍有壓縮前分塊超過 500 kB 提示，應先量測原生啟動與互動耗時，再判斷拆分優先序。
- 本機稽核可追查事件、授權理由和操作結果。它依賴可信任的 Core、本機帳號及資料庫管理員。尚未逐一證明所有供應商動作均有可還原的完整決策紀錄。本報告為功能與整合審核，不涵蓋第三方認證。

## 建議 Stage 45　讓產品交付可以驗證

先用一個受管 Git 專案，從 Owner 提出目標，到總經理選人、工程修改、QA、Owner 驗收、靜態演練及回復。沿用現有產品測試與發布操作，先選不需付費的本機案例。這是後續提案。

1. 計畫標明交付類型。研究與行銷可憑成果、來源和驗收依據結案。軟體專案分別顯示計畫完成、實作狀態、產品驗收、環境驗證與發布狀態。遇到 unsupported_goal，指出哪項實作要轉人工或工作台。
2. 將必要驗收項、計畫版本、Git HEAD、部署決策、測試集與報告 ID、產物摘要、Owner 決定和發布收據連在一起。建置輸出與原始碼不同時保存對應關係。獨立發布仍應可用，清楚標出未關聯計畫。
3. 程式或驗收項變更時，重查受影響的測試。只改環境時沿用仍有效的單元測試，清除環境就緒與舊核准。靜態演練不得標記為雲端已上線。
4. 通過條件包括成功交付一案，以及無程式、缺測試、錯誤產物、跨案、部署改版、員工撤權、重啟與重送等案例。Owner 能由產品回查證據，監察能獨立看到異常。接著再將官方文字候選接入既有研發流程，計算實際採用後的品質及每件通過成本。

## 本次執行紀錄

| 範圍 | 結果 |
| --- | --- |
| 建置與靜態檢查 | Core debug、Studio production build、工作區依賴方向、Rust 格式與 Clippy 通過。Studio 主 JS 513.08 kB，gzip 166.05 kB |
| 單元與協議 | Rust 98 項、TypeScript 協議 6 項通過 |
| Linux 整合 | [工作流程](../../.github/workflows/check.yml)受管 PostgreSQL 步驟的 67 組 scripts 指令，首輪 64 組通過，以下三組處理後均通過。指令數包含同一腳本的不同模式，未將重跑重複計入 |
| 額外檢查 | 四項跨階段案例、先前保存的 Stage 43 Core 升級到 Stage 44、舊版拒絕新版資料庫、文件連結、JSON 訊框與 PostgreSQL 交易、並行預留及還原測試通過 |
| 未執行 | 付費模型、上游公開來源更新、遠端推送、實際雲端寫入與帳單核對、正式切流、跨機災難復原、原生三平台發行驗收 |

**重測原因。** 第 61 組在員工畫面找不到 Mira。測資有兩個專案，專案依隨機 UUID 排序，Studio 預選第一個未封存專案。原腳本省略選案。本次[測試](../../scripts/check_learning_studio.py)改以測資的 project_id 選案並驗值，再執行原有斷言。第 66、67 組的 Worker 在隔離 Python 環境找不到 ONNX Runtime。改用已安裝套件的虛擬環境重測，保留 Worker 的隔離設定。這些修正沒有改動正式執行程式。

**重現方式。** 依[開發指南](../../CONTRIBUTING.md)準備非 root Linux x86_64、系統 Git、受管 PostgreSQL 16 與 pgvector、Node、Chromium、Python 測試套件和 Rust 工具鏈。先確認同一個 Python 在隔離模式能匯入推理相依套件，再按[結果檔](audit-stage44.json)的 command 欄逐條執行。結果檔按工作流程順序列出，各組以獨立臨時資料執行，沒有觸發遠端 CI。

```sh
python3 -I -c 'import onnxruntime, tokenizers'
cargo build --locked -p arch-core
pnpm build
python3 -B scripts/audit_stage44.py
python3 -B docs/v0.1.0/check.py --postgres
git diff --check
```

升級另依 [check_organization_upgrade.py](../../scripts/check_organization_upgrade.py) 傳入可信的舊版 Core 絕對路徑和 `--stage43`。跨階段腳本描述基線行為，若產品修訂驗收規則，請一併更新案例與預期結果。
