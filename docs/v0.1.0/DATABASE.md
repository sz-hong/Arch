# 單機資料與交易

> Stage 49 plan_hold(session_id) 為唯讀 SQL 函式，從 assignment 沿 department.parent_id 回溯，以專案內有效的主管派任與 suspended_agent 判定計畫暫停原因。使用呼叫端權限，每次啟動更新函式，不複製組織狀態。

> plan_lineage 檢視表沿 parent_id 展開每個部門及其祖先（含自身），只列部門 ID。凍結檢查、派工與調離共用這份關係。

> governance_cost 按原始派任與 plan_lineage 向上彙總同案的計畫與工程費用。department_remaining 讀取該案主管鏈的最低餘額。既有帳本不變，不重複寫入 usage。

> [訂單管理驗收](../v0.13.0/ACCEPTANCE.md#訂單管理的本機驗收)。主庫 v31 增加 orders 計畫及報告類型，建立不可登入、只有暫存表權限的 arch_order_test 角色。舊計畫保留原類型。

> [Stage 47 開發前確認版本](../v0.13.0/DEPLOYMENT.md#版本目標)。主庫 v30 加入 ws_deployment.roadmap。舊資料保留 NULL。受管 Git 保存歷次目標，應用程式無更新或刪除權限。

> [Stage 46 公司備份](../v0.13.0/BACKUP.md)。schema 維持 v29。實體快照包含受管 PostgreSQL 中的所有資料庫與專案 Git。還原只允許新的 Arch 目錄。

> [Stage 45 產品驗收](../v0.13.0/ACCEPTANCE.md)。主庫 v29 增加 work_plan 的交付類型與標題、product_check 的部署版本，以及僅供應用程式新增和查詢的 delivery_acceptance。舊結案保留為 legacy。

> [Stage 44 官方技術庫](../v0.13.0/OFFICIAL.md)。主庫 v28 新增 official_log 和 official_grant。升級前請停止 Core，備份完整叢集、database.key 和 studio。

> [Stage 43 雲端基礎設施](../v0.13.0/INFRA.md)。主庫 v27 新增唯增的 infra_log。按專案、資源及模式隔離，保留部署決策與核准摘要。升級前先停妥 Core，備份整個 PostgreSQL 叢集、database.key 和 studio。

> [Stage 42 雲端規劃](../v0.13.0/CLOUD.md)。主庫 v26 新增 ws_deployment.assessment、cloud_review 和 cloud_observation。驗收綁定部署版本與程式提交，費用依專案、環境、UTC 月份、服務及供應商合計。

> [Stage 41 發布中心](../v0.13.0/RELEASE.md)。主庫 v25 新增 ws_deployment.budget、release_target 與唯增的 release_log。快照內容在 Git，憑證在系統鑰匙圈。升級前備份整個叢集、database.key 和 studio。

> [Stage 40 部署環境](../v0.13.0/DEPLOYMENT.md)與[通用後端](../v0.13.0/BACKEND.md)。主庫升級至 v24，新增 ws_deployment 和 ws_version.deployment_oid。升級前請停妥 Core，備份整個 PostgreSQL 叢集、database.key 和 studio。

> [Stage 39](../v0.13.0/ORDERS.md) 主庫 schema v1 至 v22 升至 v23。訂單另建專案專用 database 和角色，獨立遷移至訂單 schema v2。升級前停妥 Core，備份整個 PostgreSQL 叢集、database.key 和 studio。

> [Stage 38](../v0.13.0/FRONTEND.md) 啟動交易將 schema v1 至 v21 升至 v22。升級前先停止 Core 並備份 PostgreSQL 及 studio。沿用 product_check 報告記錄 react-vite-v1，草稿試用與 PNG 不寫入資料庫。

> [Stage 37](../v0.13.0/WEB.md) 啟動交易將 schema v1 至 v20 升至 v21。升級前請停妥 Core 並備份 PostgreSQL 與 studio。沿用 product_check 報告的 suite，僅記錄預覽啟停事件，預覽網址、原始碼快取及請求紀錄只存在記憶體。

> [Stage 36](../v0.13.0/PROJECTS.md) 啟動交易將 schema v1 至 v19 升至 v20。先停妥 Core 並備份 PostgreSQL 與 studio。[多檔案版本關係](../../crates/adapters/src/bundle.sql)保留同一提交的多個員工來源，product_check 增加 project 類別。

> [Stage 35](../v0.13.0/DEVELOPMENT.md) 啟動交易將 schema v1 至 v18 升至 v19。停妥 Core 並備份 PostgreSQL 與 studio 後再升級。[工程資料表](../../crates/adapters/src/development.sql)保存批次、嘗試、候選及 QA 結果。

> [Stage 34](../v0.13.0/DELIVERY.md) 啟動交易將 schema v1 至 v17 升至 v18，請先停妥 Core 並備份。[交付資料表](../../crates/adapters/src/delivery.sql)保留計畫授權、審查與交接關係。

> [Stage 33](../v0.12.0/GOVERNANCE.md) 啟動交易將 schema v1 至 v16 升至 v17，請先停妥 Core 並備份。[遷移](../../crates/adapters/src/governance.sql)追加專案部門政策、預覽授權與自主派送證據。

> [Stage 32](../v0.12.0/ROUTING.md) 啟動交易將 schema v1 至 v15 升至 v16，請先停妥 Core 並備份。[遷移](../../crates/adapters/src/routing.sql)擴充模型協議，追加派任模型政策和單次路由證據。

> [Stage 31](../v0.11.0/MANAGEMENT.md) 啟動交易將 schema v1 至 v14 升至 v15，請先停止 Core 並備份。[營運決策](../../crates/adapters/src/management.sql)記錄目標與策略版本、巡檢報告、監察判定及裁決。

> [Stage 30](../v0.11.0/OPERATIONS.md) 啟動交易將 schema v1 至 v13 升至 v14。請先停妥 Core 並備份。[調度遷移](../../crates/adapters/src/operations.sql)追加政策與改派歷史，保留既有執行名額。

> [Stage 29](../v0.10.0/LEARNING.md) 啟動交易將 schema v1 至 v12 升至 v13。請先停妥 Core 並備份。[學習紀錄](../../crates/adapters/src/learning.sql)追加決策證據和 Skill 收據複核，驗證版與歷史判定分開保留。

> [Stage 28](../v0.10.0/AUTONOMY.md) 啟動交易將 schema v1 至 v11 升至 v12。請先停妥 Core 並備份。[比較紀錄](../../crates/adapters/src/autonomy.sql)將分支對應到不可變的研究驗證版、QA 派任及候選模型設定。

> [Stage 27](../v0.9.0/EXPERIMENTS.md) 啟動交易將 schema v1 至 v10 升至 v11。請先停妥 Core 並備份。[研發實驗資料表](../../crates/adapters/src/experiment.sql)保存不可變候選與追加式決策，引用原工作、試次及帳本，履歷排除試次。

> [Stage 26](../v0.9.0/PERFORMANCE.md) 啟動交易將 schema v1 至 v9 升至 v10。請先停妥 Core 並備份。[履歷資料表與檢視](../../crates/adapters/src/performance.sql)從原始工作和帳本重建統計，保存複核與研發收件。

> [Stage 25](../v0.8.0/TRAINING.md) 啟動時將 schema v1 至 v8 升至 v9。請先停止 Core 並備份。[培訓資料表](../../crates/adapters/src/training.sql)保留發布與個人裁決、考核及使用收據，失效時追加撤銷紀錄。

> [Stage 24](../v0.8.0/RESEARCH.md) 啟動交易將 schema v1 至 v7 升至 v8。請先備份。[研發資料表](../../crates/adapters/src/research.sql)保存事件進度、樣本、研究、驗證及使用證據。

> [Stage 23](../v0.7.0/OVERSIGHT.md) schema v1 至 v6 在啟動交易中升至 v7。升級前請停妥 Core 並備份。[處置表](../../crates/adapters/src/intervention.sql)和[監察檢視](../../crates/adapters/src/oversight.sql)保存複查歷史、凍結與排程狀態。

> [Stage 22](../v0.6.0/BUILD.md) [建置報告](../../crates/adapters/src/build.sql)連結 Git 提交、計畫與返工次數。升級前先備份，啟動交易將 schema v1 至 v5 升至 v6。

> [Stage 21](../v0.6.0/WORKSPACE.md) 啟動交易將 schema v1 至 v4 升至 v5。[工作區表](../../crates/adapters/src/workspace.sql)保存專案目錄、Git 版本、選區與退回紀錄。升級前請備份，後續備份須包含 Git 資料。

> [Stage 20](../v0.5.0/COLLABORATION.md) 啟動交易將 schema v1 至 v3 升至 v4。新增[協作與監察案件表](../../crates/adapters/src/collaboration.sql)。升級前請備份。

> [Stage 19](../v0.5.0/PLANNING.md) 啟動交易將 schema v1 或 v2 升至 v3。新增 [work_plan、work_node 與 work_attempt](../../crates/adapters/src/planning.sql)。請先備份，舊版無法直接開啟。

> [Stage 18](../v0.4.0/ORGANIZATION.md) 啟動交易將 schema v1 升至 v2。新增 [department、employee、assignment 與 live_session](../../crates/adapters/src/organization.sql)，保留公司內唯一總經理，另設獨立監察身分。升級前請備份，舊版無法開啟 v2。

> [Stage 17](../v0.3.0/STUDIO.md) 以原有記憶表查詢清單與分頁，設定事件寫入既有稽核表。

[手冊首頁](README.md) · [可在空白 PostgreSQL 執行的草案](schema.sql) · [狀態機](RUNTIME.md)

> v0.2 開發進度請見 [Stage 08 原生工具契約與驗收](../v0.2.0/TOOLS.md)、[Stage 12 上下文與回查](../v0.2.0/CONTEXT.md)及 [Stage 13 多步執行](../v0.2.0/AGENT.md)。此頁保留首版基線與後續設計。

> [Stage 15](../v0.3.0/MEMORY.md) 記憶來源與證據關係沿用 PostgreSQL。向量表由選配的 pgvector 提供。[Stage 16](../v0.3.0/BGE-M3.md) 沿用來源與模型指紋的聯合主鍵，換版時保留舊索引。

## 已確認的儲存架構

採用混合儲存。各部署以 PostgreSQL 保存需要共同提交的狀態、預算及事件。大型成果由檔案系統保存，資料庫記錄版本與雜湊。Git 管理原始碼。Rust 儲存介面將交易、成果讀寫及版本存取分開，快取及衍生索引可重建。完整搬遷流程見[公司資料可攜性](PORTABILITY.md)。

## 02 已實作範圍

Core 取得帳號鎖後，在平台本機應用資料目錄的 Arch 子目錄管理專用叢集 postgres。Linux 預設在 ~/.local/share/Arch。database.key 及 managed-v1 標記須隨本機資料保護，禁止提交。連線使用 SCRAM，Unix 只開私有目錄下的 socket，Windows 設定為 IPv4 loopback 動態埠。乾淨停止使用 pg_ctl fast，Core 意外退出後再次啟動會嘗試接回同一叢集。PG_VERSION 或管理標記缺失時拒絕啟動。

首版 Rust Adapter 使用 tokio-postgres。[schema.sql](schema.sql) 是 v1 唯一表結構來源。Core 將 DDL 與[初始資料及授權](../../crates/adapters/src/bootstrap.sql)放入同一筆交易。新公司預設暫停，只有一名總經理、免費 mock 與計費模擬 mock-metered 設定，並行上限與 UTC 當月預算皆為零。重啟時只補缺少的當月預算，遇未知 schema 版本拒絕啟動。尚未提供 v1 以後的升級腳本。

管理連線在初始化後關閉。一般交易使用 arch_app 單連線依序處理，只能透過 append_event 追加事件，不能指定序號或改寫計數器。寫入依 id 取得交易鎖，檢查經型別解析的命令及參數雜湊，連同收據與事件提交。專案範圍由 Core 查詢條件及複合外鍵維持。此階段只有一位 Owner，尚未實作部門或員工 ACL。

## 03 模擬任務交易

沿用 v1 資料表。Core 先檢查 schema 版本，再以管理連線套用[執行角色授權及函式](../../crates/adapters/src/runtime.sql)，新舊公司共用。一般連線不能直接修改 budget、event 或事件計數器。mock_period 只補建當月零額度資料，既有額度不重設。append_run_event 由資料庫配置事件序號。

受理時一併提交 Run、usage、收據及 queued 事件。每次輸出在同一交易保存正文、byte 範圍檢查點和 delta 事件。run.get 單次查詢取得狀態、長度、最後序號和用量。命令與訂閱依 project_id、run_id 核對權限，歷史另外核對 session_id。

## PostgreSQL 交易設計提案

[三種部署](../platform.md#已確認的部署模式)均以 PostgreSQL 作為唯一核心交易資料庫。按需加入的向量索引、分析庫與快取不持有獨立帳本，也不能接替主庫授權或派工。[GraphRAG](../memory.md) 採 PostgreSQL 關係表與 pgvector，Embedding 僅在 Core 主機計算。記憶階段再提供擴充安裝與版本檢查，首版 schema.sql 無須安裝 pgvector。

- 將 Core 的受理、取消、結算、事件回放定為交易介面。受理以唯一鍵去重，在同一交易條件更新預算、寫入 run、預留、收據與事件。公司共用額度列仍會競爭。按固定順序取得各層預算鎖，外部 API 呼叫放在交易外。
- 回放游標須防止漏讀晚提交的事件。PostgreSQL sequence 的取號順序不保證提交順序。原型先以交易內鎖定的計數列分配事件序號，量測全域排序造成的等待。測試先取號者延後提交或回滾時，重連仍能取得所有已提交事件。
- 一般執行角色不具 DDL、停用觸發器、直接指定事件序號或任意修改計數器的權限。正式部署需另配置最小權限角色與受控追加函式。草案僅驗證資料結構與交易行為。

### 比較方法

同一硬體、資料量與耐久性要求下，用合成工作分別測試 1、8、32 個並行請求。分開測不同專案寫入、同一筆額度搶占、事件追加與回放同時發生。記錄每秒完成交易、端到端 p95/p99 延遲、鎖等待、失敗率及 Core 與資料庫合計記憶體。使用相同批次大小，排除模型網路耗時。

先驗證不超支、不重複受理、事件不遺漏與故障後可還原。再依延遲及常駐資源成本調校連線池與批次大小。check.py --postgres 使用臨時叢集驗證交易及還原，效能另測。

## 首版設計提案

資料庫由 Core 持有。首版使用 OS 帳號作為本機 Owner 身分，安裝時在一筆交易內建立 company、總經理 agent、零成本 mock profile 與本期 budget。真實端點須另行設定。外鍵由 PostgreSQL 強制執行。受管本機資料目錄放在平台的應用程式資料目錄，排除原始碼工作區及同步目錄。

```mermaid
erDiagram
    COMPANY ||--|| RESOURCE_LIMITS : configures
    COMPANY ||--|| AGENT : employs
    COMPANY ||--o{ PROJECT : owns
    PROJECT ||--o{ SESSION : contains
    AGENT ||--o{ SESSION : handles
    SESSION ||--o{ RUN : records
    PROFILE ||--o{ RUN : selects
    BUDGET ||--o{ RUN : funds
    RUN ||--o| USAGE : accounts
    RUN o|--o{ EVENT : traces
```

## 欄位與一致性

- ID 為不透明字串，時間使用 RFC 3339 UTC。首版一次 run 保存一輪輸入和輸出。session 以建立時間及 ID 排序讀取歷史。後續多步執行時再將模型與工具呼叫拆成獨立表。
- profile 為版本快照。修改設定會新增 ID 並停用舊版。limits_json 記錄模型容量、輸出限制、費率、來源版本及可驗證計價範圍。secret_ref 指向系統憑證庫。
- receipt 保存成功寫入的命令雜湊與最小回應。resource_limits 保存首版手動上限，生效能力由目前節點回報。
- request_id 用於重送比對。request_hash 取正規化命令名稱及參數的 SHA-256，排除傳輸時間。相同 ID 不得產生第二次呼叫。複合外鍵拒絕錯置的專案與對話，每段對話最多一個未結束工作。
- checkpoint_json 保存最後持久化的輸出長度、歷史來源 ID、未決請求與恢復狀態。input_snapshot 保存受保護的可見輸入。JSON 結構與大小在 Core 驗證。
- event 為只追加紀錄。run_id 可空以涵蓋服務暫停、設定異動與拒絕事件。payload_json 僅含必要欄位及引用，避免將完整輸入複製到稽核表。觸發器防止一般更新或刪除，無法防禦能改寫整個資料庫的本機管理者。

## Actor 信箱與持久化

首版提案沿用 run、event、receipt。以 session.agent_id 找出該 Agent 的 queued 工作，依 run.queued 的 event.seq 排序。啟動與重新喚醒都以現行狀態為準，不重播歷史事件來觸發模型請求。記憶體信箱可隨程序消失。未來加入跨部門訊息時，再為需要逐一確認收件的訊息設計持久化投遞紀錄。

## 06 遠端設定與入帳

沿用 v1 表結構。runtime.sql 授予應用角色建立設定及更新 disabled_at 的權限，預設使用新的隨機 UUID。secret_ref 僅為本機憑證索引。複製設定不會搬移金鑰。費率、端點及模型不可在原設定覆寫。

遠端派送以原始快照和預留為準。settle_provider 在單筆交易內結算 held 並以供應商的 token 數取代模擬計數。run.provider、終態、用量與預算一起提交。沒有可靠用量時保留 pending，Owner 可依帳單核對。超額會阻擋後續計費工作。舊版 Core 無法處理遠端工作，回復舊版前須先核對未結費用並還原升級前的公司備份。

## 05 經費交易

沿用 v1 的 budget、usage 與 resource_limits。啟動時以 runtime.sql 補入 mock-metered、對帳和待處理項目的部分索引及限定 search_path 的函式。應用角色透過 set_ceiling、reserve_cost 和 settle_cost 變更月額度與用量，不能直接更新 usage。待對帳工作與原 UTC 月份綁定，跨月不移轉預留。回復舊版程式前應還原升級前的公司備份，舊版不支援計費模擬。

[預算實作](../../crates/adapters/src/postgres/budget.rs)僅處理公司層。超出原預留的對帳會一併寫入 usage.overrun，阻擋新的計費模擬及尚未派送的計費工作。Owner 核對後成功提交 limits.set 才解除。啟動時偵測到的帳本差異須修復資料並重啟確認，調高上限無法解除。

金額使用非負整數，1 美元等於 1,000,000 微美元。單機提案以 UTC 月為 period，依受理時間歸屬。每筆預留取模型計費上界並向上取整，使用溢位檢查。正式支援多層預算後，所有適用額度在同一交易核對。

1. 受理時用 BEGIN（READ COMMITTED），依 request_id 取得交易級 advisory lock 後查收據，再執行下列條件更新。成功後同交易新增 run、usage 與 queued 事件。插入衝突時整筆回滾。額度不足時只記拒絕事件。
2. 結算只允許 held 或 pending 轉入 settled 或 released 一次。扣回原預留並加入實際費用或釋放未送出的預留，同交易提交狀態與事件。舊月份保留至所有請求已對帳。
3. 未知費用保持 pending，budget.held 不變。若供應商實際費用超過預估，照實入帳、告警並暫停新增付費工作，保留費率差異供查核。

```sql
UPDATE budget SET held = held + :reserve
WHERE period = :period AND :reserve >= 0
  AND :reserve <= limit_usd_micro - spent - held;
```

上例使用具名參數示意，驅動程式綁定實際型別。受影響列數須為 1。核對每期 held 等於所有 held、pending 的 reserved 加總，spent 等於 settled 的 actual 加總。啟動時不符則暫停付費派工並顯示對帳需求。

## 升級與保留

首次建立才執行 schema.sql。後續依 schema_migration 套用編號遷移，先依[備份流程](PORTABILITY.md)建立一致快照，再於交易內升級及檢查外鍵。失敗時回滾，保留原庫，遇到較新格式拒絕寫入。以空庫及含未結算工作、繁中內容的舊版副本演練還原。備份沿用原資料權限。

專案封存後拒絕新工作，仍可依權限檢視。原文、索引、快取與備份保留期需由 Owner 決定。後續增加 department、assignment、task、artifact_version、decision、approval 與 memory 時，沿用 project_id 和 run_id，分離經審查的公司知識與專案原文。

## 多 Agent 目標資料模型

以下是後續關聯設計，首版 schema.sql 只建立前述單機子集。各實體使用獨立 ID，版本化資料以 (id, version) 唯一，跨專案引用必須經過核准的分享記錄。

| 關聯 | 關鍵欄位與約束 |
| --- | --- |
| department → role → agent | department(parent_id, template_version, authority)，role(department_id, profile_version)，agent(role_id, manager_id, lifecycle)。遷移時移除單一 gm 限制，改用公司內唯一主管職。檢查管理鏈無環，監察不在營運子樹 |
| project ↔ agent | assignment(project_id, agent_id, project_role, grant_version, valid_from, valid_until)。一次 run 綁定一筆派任，撤權後舊版本失效 |
| task → task_edge | task(project_id, parent_id, assignee, priority, criteria, state, revision)，task_edge(project_id, prerequisite, dependent)。同專案複合外鍵、唯一邊、同交易檢查迴圈，父子關係另存 |
| task → run → step | step(run_id, ordinal, type, operation_id, state, input_ref, result_ref)。唯一 (run_id, ordinal) 及 operation_id。模型呼叫、工具副作用、等待子任務分開追蹤，費用下沉至呼叫 |
| worker → lease | lease(task_id, worker_id, epoch, expires_at)。每項工作唯一現行 epoch，過期結果只供對帳。依 state、priority、ready_at 建立排程索引 |
| artifact → artifact_version | version(hash, uri, author, project_id, source_run)，依賴表記錄上游版本。驗收綁定確切 hash，依賴變動時標記複驗 |
| decision → approval | decision(actor, rationale, evidence_refs, supersedes)，approval(decision_id, action_hash, policy_version, expires_at, verdict)。監察案件另以 case_id 限制可見性 |
| channel → message | channel(scope, visibility)，membership(channel_id, subject_id, validity)，message(sender, thread_id, artifact_refs, purpose)。會議沿用頻道，另存輪數與費用上限 |
| memory → source / edge | memory(scope, scope_id, classification, validity, strength)，source(memory_id, version_ref)，edge(from_id, relation, to_id)。檢索前依範圍過濾，沿來源失效關係更新衍生資料 |
| capability → binding | capability(kind, version, hash, required_grants)，binding(scope, subject_id, capability_version)。Skill、MCP 與工具配置和實際 grant 分開，依版本保存評估結果 |
