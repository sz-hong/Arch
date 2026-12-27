# Stage 01–44 能力與證據

[審核結論](AUDIT.md) · [指令及結果](audit-stage44.json) · [歷史驗收](../v0.1.0/CANDIDATE.md)

每列列出代表性的程式入口和相關測試。編號對應結果檔的 Linux 測試順序，A–D 為本次跨階段實測。Rust 與 TS 分別為工作區測試和協議測試。「歷史」指先前版本的驗收資料。測試成功只支持其實際場景，無法據此推算全功能完成率。

## 基礎與候選版

| 階段 | 實作範圍 | 程式入口 | 測試 | 適用限制 |
| --- | --- | --- | --- | --- |
| [01](../v0.1.0/ENGINEERING.md) | 桌面骨架與本機握手 | [main.rs](../../apps/core/src/main.rs) | Rust、1–2 | Linux CLI 可測。三種原生 WebView、安裝和退出待驗 |
| [02](../v0.1.0/DATABASE.md) | 受管 PostgreSQL、範圍、收據、復原 | [cluster.rs](../../apps/core/src/cluster.rs) | 1、D | 完整資料目錄同版本實測。跨機移轉、匯入介面待做 |
| [03](../v0.1.0/RUNTIME.md) | 串流、去重、取消及事件回放 | [runs.rs](../../crates/adapters/src/postgres/runs.rs) | 2 | 測試含 Mock 與中斷，沒有證明雲端請求恰好一次 |
| [04](../v0.1.0/STUDIO.md) | 專案、對話、草稿及重連 | [main.tsx](../../apps/studio/src/main.tsx) | 7、TS | Chromium 橋接，缺原生輸入法與雙視窗證據 |
| [05](../v0.1.0/RUNTIME.md) | 資源限制、月預算、預留及待對帳 | [budget.rs](../../crates/adapters/src/postgres/budget.rs) | 3–4 | 本機調度及合成費率，未校準多主機與 GPU |
| [06](../v0.1.0/MODEL_GATEWAY.md) | HTTPS 串流、憑證、結算 | [gateway.rs](../../crates/adapters/src/gateway.rs) | 4–5、18 | TLS 替身，只接受相容路徑與格式，未核真實帳單 |
| [07](../v0.1.0/CANDIDATE.md) | 候選版驗收程序 | [check_candidate.py](../../scripts/check_candidate.py) | 歷史 | 舊提交 dafca9d 的 Release 證據。當前提交未跑三平台發行驗收 |

## 工具與知識

| 階段 | 實作範圍 | 程式入口 | 測試 | 適用限制 |
| --- | --- | --- | --- | --- |
| [08](../v0.2.0/TOOLS.md) | 試算、文字快照、授權和操作收據 | [tools.rs](../../crates/adapters/src/postgres/tools.rs) | 8 | 內建受控工具，無任意工具註冊 |
| [09](../v0.2.0/SANDBOX.md) | 隔離 Worker、限額、逾時與回收 | [sandbox.rs](../../crates/adapters/src/sandbox.rs) | 10 | Linux x86_64，單檔讀取有明確契約 |
| [10](../v0.2.0/SKILLS.md) | 文字 Skill 的安裝、版本、綁定與撤權 | [skills.rs](../../crates/adapters/src/postgres/skills.rs) | 9 | 不執行附帶程式，安裝不會授予新權限 |
| [11](../v0.2.0/MCP.md) | Client、Server、介面比對與撤權 | [mcp.rs](../../crates/adapters/src/postgres/mcp.rs) | 11 | stdio 與回環 HTTP 試算，沒有一般遠端 MCP 工具鏈 |
| [12](../v0.2.0/CONTEXT.md) | 歷史折疊、回查、容量與外送範圍 | [context.rs](../../crates/adapters/src/postgres/context.rs) | 12 | 遠端估算，Skill 描述與完整正文分開處理 |
| [13](../v0.2.0/AGENT.md) | 多步工具呼叫、截止條件與帳本 | [agent.rs](../../crates/adapters/src/postgres/agent.rs) | 6 | 受限的 cost.quote，不能直接操作雲端或任意 Shell |
| [14](../v0.2.0/STUDIO.md) | 授權及多步紀錄介面 | [ToolCenter.tsx](../../apps/studio/src/ToolCenter.tsx) | 6–7、Rust | 橋接和命令限制有測試，未覆蓋每項原生操作 |
| [15](../v0.3.0/MEMORY.md) | 來源、版本、圖關聯、撤回和向量 | [memory.rs](../../crates/adapters/src/postgres/memory.rs) | 13、66 | 權限內的有界檢索，未證明全庫推理品質 |
| [16](../v0.3.0/BGE-M3.md) | 獨立 ONNX Worker、指紋、批次與閒置退出 | [embedding.rs](../../crates/adapters/src/postgres/embedding.rs) | 28、66、歷史 | 本次用合成圖，INT8 與 FP16 的真實權重比較沿用歷史紀錄 |
| [17](../v0.3.0/STUDIO.md) | 記憶圖、引用、切換模型與補建 | [MemoryIndex.tsx](../../apps/studio/src/MemoryIndex.tsx) | 67 | 測試以合成模型確認操作，未重測實機常駐記憶體 |

## 組織與交付

| 階段 | 實作範圍 | 程式入口 | 測試 | 適用限制 |
| --- | --- | --- | --- | --- |
| [18](../v0.4.0/ORGANIZATION.md) | 部門模板、派任、調職、直聊與稽核 | [organization.rs](../../crates/adapters/src/postgres/organization.rs) | 14–15 | 以本機 Owner 發起為主，不含完整遞迴組織自治 |
| [19](../v0.5.0/PLANNING.md) | 五節點依賴、返工與驗收 | [planning.rs](../../crates/adapters/src/postgres/planning.rs) | 16–17、21、A | 四種固定模板，計畫結案可以沒有產品 |
| [20](../v0.5.0/COLLABORATION.md) | 跨部門會議、外案摘要、裁決與追蹤 | [collaboration.rs](../../crates/adapters/src/postgres/collaboration.rs) | 22–24 | 外案分享內容由 Owner 提供，決議不自動建立新權限 |
| [21](../v0.6.0/WORKSPACE.md) | 受管 Git、員工提案、差異與整合 | [workspace.rs](../../crates/adapters/src/postgres/workspace.rs) | 25–27 | 限受管裸庫和受控文字編輯，無任意現有版本庫接管 |
| [22](../v0.6.0/BUILD.md) | 登入與 Todo 測試、預覽、計畫連結 | [product.rs](../../crates/adapters/src/postgres/product.rs) | 41–43、B | 固定 Python 契約，測試時的部署版本未納入 current |
| [23](../v0.7.0/OVERSIGHT.md) | 獨立監察、事件、凍結總經理、複查 | [oversight.rs](../../crates/adapters/src/postgres/oversight.rs) | 44–46 | Core 執行規則，信任本機帳號與 DBA，未驗全量事件涵蓋率 |

## 能力、實驗與營運

| 階段 | 實作範圍 | 程式入口 | 測試 | 適用限制 |
| --- | --- | --- | --- | --- |
| [24](../v0.8.0/RESEARCH.md) | 重複工作、合成實驗、成本比較及停用 | [research.rs](../../crates/adapters/src/postgres/research.rs) | 47–49 | 少量固定格式，Skill 建議需另走安裝流程 |
| [25](../v0.8.0/TRAINING.md) | 成員隔離重現、部門發布、逐人撤權 | [training.rs](../../crates/adapters/src/postgres/research/training.rs) | 50–51 | 限專案及既有本機能力，不能推廣所有外部資產 |
| [26](../v0.9.0/PERFORMANCE.md) | 依模型配置、成本及退回原因評估 AI 工作 | [performance.rs](../../crates/adapters/src/postgres/performance.rs) | 52–54 | 合成業績資料，未量測真實團隊生產力 |
| [27](../v0.9.0/EXPERIMENTS.md) | 隔離分支、對照、監測與逐版回滾 | [experiment.rs](../../crates/adapters/src/postgres/experiment.rs) | 55–56 | 可部署工作指引，沒有外部套件自動回滾 |
| [28](../v0.10.0/AUTONOMY.md) | 自主選題、QA 保留題及模型比較 | [autonomy.rs](../../crates/adapters/src/postgres/research/autonomy.rs) | 57–59 | Skill 是無工具草稿，外送要授權，採用仍有獨立流程 |
| [29](../v0.10.0/LEARNING.md) | 退化警示、再培訓、收據複核、分享 | [learning.rs](../../crates/adapters/src/postgres/learning.rs) | 60–61 | 需有評核樣本，沒有自動改模型權重 |
| [30](../v0.11.0/OPERATIONS.md) | 跨案名額、負載、成本預估與改派 | [operations.rs](../../crates/adapters/src/postgres/operations.rs) | 62–63 | 最多兩案並行，非分散式排程 |
| [31](../v0.11.0/MANAGEMENT.md) | 公司目標、週期巡檢、總經理調整與裁決 | [management.rs](../../crates/adapters/src/postgres/management.rs) | 64–65 | 規則建議，可授權改派，不能自行增額 |

## 模型決策與工程

| 階段 | 實作範圍 | 程式入口 | 測試 | 適用限制 |
| --- | --- | --- | --- | --- |
| [32](../v0.12.0/ROUTING.md) | 模型候選、排序、故障冷卻與選擇紀錄 | [routing.rs](../../crates/adapters/src/postgres/routing.rs) | 18 | 只涵蓋遠端計畫，未通用到所有 Run |
| [33](../v0.12.0/GOVERNANCE.md) | 部門額度、期限、低風險首輪自主派送 | [governance.rs](../../crates/adapters/src/postgres/governance.rs) | 19 | 預設關閉，限市場與研發公開目標 |
| [34](../v0.13.0/DELIVERY.md) | 交付格式、來源、衝突檢查與交接 | [delivery.rs](../../crates/adapters/src/postgres/delivery.rs) | 20 | 選用的本機規則，未查核外部事實 |
| [35](../v0.13.0/DEVELOPMENT.md) | 分工、整批預留、修復和整合 | [development.rs](../../crates/adapters/src/postgres/development.rs) | 39–40、A | product.v1 只支援登入與 Todo |
| [36](../v0.13.0/PROJECTS.md) | 跨檔提案、整版測試與還原 | [bundle.rs](../../crates/adapters/src/postgres/bundle.rs) | 38 | 僅測宣告的模組，不能推論整個產品通過 |
| [37](../v0.13.0/WEB.md) | Python、JS、TS 隔離函式與回環預覽 | [web.rs](../../crates/adapters/src/postgres/bundle/web.rs) | 29 | 同步 JSON、本機依賴，未提供任意框架的長駐服務 |
| [38](../v0.13.0/FRONTEND.md) | TSX、視覺預覽、重播與 Vite 匯出 | [frontend.rs](../../crates/adapters/src/postgres/bundle/frontend.rs) | 30 | 受控元件，匯出後的獨立建置環境另驗 |
| [39](../v0.13.0/ORDERS.md) | 訂單、權限、獨立資料庫及 ZIP | [local_app.rs](../../crates/adapters/src/postgres/local_app.rs) | 31、D | 本機固定範本、合成帳號，沒有正式付款 |

## 部署與外部技術

| 階段 | 實作範圍 | 程式入口 | 測試 | 適用限制 |
| --- | --- | --- | --- | --- |
| [40](../v0.13.0/DEPLOYMENT.md) | 每案 Git、部署決策及通用後端 | [deployment.rs](../../crates/adapters/src/postgres/deployment.rs) | 32–33、B | 另見[模型與遷移](BACKEND.md)，限本機受控 PostgreSQL CRUD |
| [41](../v0.13.0/RELEASE.md) | 遠端送審、預算、靜態發布與回滾 | [release.rs](../../crates/adapters/src/postgres/release.rs) | 34、C | 模擬供應商，僅 Vercel 靜態檔路徑有正式發布實作 |
| [42](../v0.13.0/CLOUD.md) | 比較報價、跨部門會審、設定包與依賴 | [cloud.rs](../../crates/adapters/src/postgres/cloud.rs) | 35 | 費用與服務驗收靠填報，多平台設定未逐一實際部署 |
| [43](../v0.13.0/INFRA.md) | 資源預覽、核准、狀態與費用查詢 | [infra.rs](../../crates/adapters/src/postgres/infra.rs) | 36 | Render、Cloudflare Pages、Vercel 部分操作，無真實帳戶驗收 |
| [44](../v0.13.0/OFFICIAL.md) | 官方索引、檢查、知識與文字派發 | [official.rs](../../crates/adapters/src/postgres/official.rs) | 37 | 離線基準 56 候選、9 份指引，本次未更新上游或執行套件 |
