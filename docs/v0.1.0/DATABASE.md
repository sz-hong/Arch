# 單機資料與交易

[手冊首頁](README.md) · [可在空白 SQLite 執行的草案](schema.sql) · [狀態機](RUNTIME.md)

## 已確認的儲存架構

採用混合儲存。單機版以單一 SQLite 保存需要共同提交的狀態、預算及事件。大型成果由檔案系統保存，資料庫記錄版本與雜湊。Git 管理原始碼。Rust 儲存介面將交易、成果讀寫及版本存取分開，快取及衍生索引可重建。完整搬遷流程見[公司資料可攜性](PORTABILITY.md)。

## 首版設計提案

資料庫由 Core 持有。首版使用 OS 帳號作為本機 Owner 身分，安裝時在一筆交易內建立 company、總經理 agent、零成本 mock profile 與本期 budget。真實端點須另行設定。每個連線啟用外鍵檢查，寫入透過單一寫入者序列化。資料庫放在平台的應用程式資料目錄，排除原始碼工作區及同步目錄。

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

## 經費交易

金額使用非負整數，1 美元等於 1,000,000 微美元。單機提案以 UTC 月為 period，依受理時間歸屬。每筆預留取模型計費上界並向上取整，使用溢位檢查。正式支援多層預算後，所有適用額度在同一交易核對。

1. 受理時用 BEGIN IMMEDIATE，先查 request_id，再執行下列條件更新。成功後同交易新增 run、usage 與 queued 事件。插入衝突時整筆回滾。額度不足時只記拒絕事件。
2. 結算只允許 held 或 pending 轉入 settled 或 released 一次。扣回原預留並加入實際費用或釋放未送出的預留，同交易提交狀態與事件。舊月份保留至所有請求已對帳。
3. 未知費用保持 pending，budget.held 不變。若供應商實際費用超過預估，照實入帳、告警並暫停新增付費工作，保留費率差異供查核。

```sql
UPDATE budget SET held = held + :reserve
WHERE period = :period AND :reserve >= 0
  AND :reserve <= limit_usd_micro - spent - held;
```

受影響列數須為 1。核對每期 held 等於所有 held、pending 的 reserved 加總，spent 等於 settled 的 actual 加總。啟動時不符則暫停付費派工並顯示對帳需求。

## 升級與保留

首次建立才執行 schema.sql。後續依 user_version 套用編號遷移，先以 SQLite 備份 API 建立一致快照，再於交易內升級及檢查外鍵。失敗時回滾，保留舊檔，遇到較新格式拒絕寫入。以空庫及含未結算工作、繁中內容的舊版副本演練還原。備份沿用原資料權限。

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
