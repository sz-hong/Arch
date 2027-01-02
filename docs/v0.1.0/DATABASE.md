# 資料庫

[文件索引](../README.md) · [執行與模型](../runtime.md) · [本機協議](API.md)

Core 管理自己的 PostgreSQL 16 叢集，保存狀態、預算、事件與記憶。目前為 schema v33。程式碼由 Git 保存，API 金鑰由系統憑證庫保存。

## 連線與角色

叢集位於 Arch 資料目錄的 `postgres/`，與主機上其他 PostgreSQL 分開。Unix 使用私有 socket，Windows 限本機連線，驗證採用 SCRAM。

- 管理連線只在啟動時建立資料表與執行升級，完成後關閉。
- 日常交易使用權限較低的 `arch_app` 角色。預算、用量與事件只能透過指定的函式變更。

## 核心資料

```mermaid
erDiagram
    COMPANY ||--|| RESOURCE_LIMITS : configures
    COMPANY ||--o{ PROJECT : owns
    PROJECT ||--o{ SESSION : contains
    AGENT ||--o{ SESSION : handles
    SESSION ||--o{ RUN : records
    PROFILE ||--o{ RUN : selects
    BUDGET ||--o{ RUN : funds
    RUN ||--o| USAGE : accounts
    RUN o|--o{ EVENT : traces
```

- ID 是不透明字串，時間採 UTC。
- `profile` 建立後不修改端點、模型與費率，只能停用。
- `run` 保存送出的輸入、輸出進度與終態。每段對話同時只有一個未結束的 Run。
- `receipt` 保存寫入命令的結果，讓相同請求可以安全重送。
- `event` 只能追加。它能防止一般程式改寫，但無法防範能控制資料庫的管理員。

## 表結構來源

第一版的資料表在 [schema.sql](schema.sql)，其餘由 [Core 的遷移程式](../../crates/adapters/src/postgres.rs)依序套用。檔案位於 `crates/adapters/src/`。

| 領域 | 檔案 |
| --- | --- |
| 初始資料與執行 | `bootstrap.sql`、`runtime.sql`、`context.sql`、`agent.sql` |
| 工具 | `tools.sql`、`skills.sql`、`mcp.sql`、`official.sql` |
| 組織與任務 | `organization.sql`、`planning.sql`、`collaboration.sql`、`workflow.sql`、`operations.sql`、`management.sql` |
| 監察 | `oversight.sql`、`intervention.sql` |
| 員工成長 | `performance.sql`、`experiment.sql`、`autonomy.sql`、`learning.sql`、`research.sql`、`training.sql` |
| 模型治理 | `routing.sql`、`governance.sql` |
| 記憶 | `memory.sql`、`memory_vector.sql` |
| 開發與交付 | `workspace.sql`、`local.sql`、`agents.sql`、`build.sql`、`bundle.sql`、`development.sql`、`delivery.sql`、`acceptance.sql`、`order_checks.sql` |
| 部署 | `deployment.sql`、`roadmap.sql`、`cloud.sql`、`infra.sql`、`release.sql` |

訂單系統與通用後端使用同一叢集中的獨立資料庫，不與 Arch 的資料混用。

## 預算交易

金額為非負整數，單位是微美元。每期預算以 UTC 月份區分。

1. 受理時鎖定請求 ID，確認沒有既有收據，再以條件更新預留金額。
2. 在同一交易新增 Run、用量、收據與事件。任何一步失敗就全部撤回。
3. 用量只能結算或釋放一次。費用不明時保留為待對帳。
4. 實際費用超出預留時照實入帳，並阻擋新的付費工作，直到 Owner 重新確認上限。

```sql
UPDATE budget SET held = held + :reserve
WHERE period = :period AND :reserve >= 0
  AND :reserve <= limit_usd_micro - spent - held;
```

更新筆數為 1 才算預留成功。Core 啟動時會核對帳本，數字不符就停止付費工作。

## 事件順序

事件序號在交易內由鎖定的計數列分配，避免讀取端漏掉較晚提交的事件。序號可能不連續。客戶端以最後收到的序號續讀。

## 升級

Core 啟動時在交易內逐版升級，失敗會撤回。遇到比自己更新的格式時拒絕開啟。沒有降版工具，請在升級前[備份整個資料目錄](../backup.md)。

[check.py](check.py) 的 `--postgres` 選項會在臨時叢集檢查交易、並行預留與還原。
