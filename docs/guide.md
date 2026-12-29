# Arch 五大架構導覽

[首頁](../README.md) · [完整文件索引](README.md) · [發布前待辦](V1.md) · [技術決策](decisions.md)

以「顧客重送請求只能產生一張訂單」為例，團隊要先分配責任，再決定每次執行能讀什麼、能做什麼，最後拿出對應版本的測試結果。下圖呈現各部分的關係。五個主題共用同一套 Core。

```mermaid
flowchart TD
    O["Owner · 決定目標與驗收條件"] --> S["Studio · React / Tauri"]
    S -->|本機 IPC| C["Arch Core · Rust"]
    C --> G["組織 · 專案派任與任務相依"]
    G --> R["執行 · 排程、上下文與預算"]
    R --> P{"權限 · 這次操作在授權內嗎？"}
    P -->|否| D["拒絕操作並記錄原因"]
    P -->|是| T["能力 · 呼叫已授權工具"]
    T --> E["交付 · Git 版本與測試證據"]
    E -->|待驗收| O
    C --> DB[("PostgreSQL · 公司資料與事件")]
```

這是工具操作的概念流程。個別模型回合可以直接結束，工程任務也有獨立的執行入口。以下「已驗證」僅指連結文件記載的特定環境與案例。版本目錄保留各階段紀錄，發布範圍以 [v1.0 清單](V1.md)為準。

<a id="runtime"></a>
## 1. Agent Runtime · 執行與記憶

| 機制 | 如何運作 | 驗證邊界 |
| --- | --- | --- |
| [Agent Loop](v0.2.0/AGENT.md) | Owner 核准步數、token 與費用上限。模型可以直接回答，或要求試算後繼續。 | 多步案例限非串流 HTTPS Chat Completions 和內建 `cost.quote`，未開放通用委派。 |
| [Context Window](v0.2.0/CONTEXT.md) | 先保留系統訊息、當前任務和輸出空間，再挑選同專案、同對話的歷史。 | 在「執行檢視」查輸入快照與省略原因。單次排除歷史仍會保留原始紀錄。 |
| [Memory](v0.3.0/MEMORY.md) | 透過關鍵字、來源 ID 或向量找回證據，保留來源及支持或反駁關係。 | 文件中的手動引用案例限本機模擬。引用會占用視窗，回查時仍要核對權限與版本。 |

例如，上次測試發現重送會重複扣庫存。保存這條經驗後，仍要查看本次輸入快照，才能確認模型是否收到相關證據。

[回合控制](../crates/runtime/src/agent.rs) · [上下文組裝](../crates/runtime/src/context.rs) · [記憶檢索](../crates/runtime/src/memory.rs) · [長期記憶設計](memory.md)

<a id="organization"></a>
## 2. Organization · 組織與協作

| 角色 | 決策與交接 |
| --- | --- |
| Owner | 決定版本目標、可接受成本及發布條件，可直接詢問員工。 |
| 總經理 | 整理目標、規劃任務並協調部門。Owner 在啟動前查看人員與相依關係。 |
| 部門主管與專員 | 主管負責管理，專員依專案派任承接節點。五部門範例中，主管角色不額外呼叫模型。 |
| 獨立監察 | 可追查總經理與團隊的決策，處理風險、凍結與申訴。 |

在訂單案例中，可沿著工程與 QA 派任紀錄查到責任人。兩個不同的名字只能證明分工，還要比對提交和測試內容才能判斷工作品質。多層派工、逐層預算收斂與跨案撤權仍待驗證。

[組織與派任](v0.4.0/ORGANIZATION.md) · [任務相依](v0.5.0/PLANNING.md) · [協作與會議](v0.5.0/COLLABORATION.md) · [組織程式碼](../crates/runtime/src/organization.rs)

<a id="permissions"></a>
## 3. Permissions · 權限與監察

查一筆操作時，依序核對下列問題。職稱本身不足以判斷一次工具呼叫是否獲准。

1. **誰在執行？** 核對員工、專案、對話及有效派任。
2. **核准了哪些資料和動作？** 以單檔讀取為例，核對相對路徑、預期摘要、有效時間及工具版本。檔案改變後不能沿用原內容的核准。
3. **當前環境容許嗎？** 檢查暫停、預算、執行名額及平台隔離能力。單檔唯讀 Worker 的驗證環境為 Linux x86_64。
4. **如何追查或中止？** 核對執行紀錄、授權撤銷與監察凍結。重啟後的限制及跨專案隔離仍列在發布清單。

[安全模型](../SECURITY.md) · [隔離 Worker](v0.2.0/SANDBOX.md) · [監察操作](v0.7.0/OVERSIGHT.md) · [監察程式碼](../crates/runtime/src/oversight.rs)

<a id="capabilities"></a>
## 4. Capabilities · 工具與擴充

| 能力 | 文件記載的範圍 | 可從哪裡開始 |
| --- | --- | --- |
| Tools | 已有固定文字快照讀取與費用試算。讀取快照不接受任意主機路徑。 | [工具契約](v0.2.0/TOOLS.md) · [實作](../crates/runtime/src/tools.rs) |
| Skills | 純文字操作指南可依專案及對話綁定版本。安裝不會授予工具權限。 | [版本授權](v0.2.0/SKILLS.md) · [範例](../examples/skills/quote-review/SKILL.md) |
| MCP | 已驗證本機 Client 和 stdio Server 雙向試算。兩邊分別授權，僅限 `cost.quote`。 | [試算流程](v0.2.0/MCP.md) · [實作](../crates/runtime/src/mcp.rs) |
| Hooks | 待設計。尚無通用生命週期 Hook 的公開契約。事件時點、失敗處理與可否攔截操作仍需決定。 | [執行事件與狀態](v0.1.0/RUNTIME.md) |
| External Agents | 選配方向。原生 Runtime 可直接呼叫模型，尚無通用外部 Agent 委派的驗收結果。 | [首版範圍](v0.1.0/README.md) · [整合提案](v0.1.0/INTEGRATIONS.md) |

同一個試算功能有不同入口。Owner 直接呼叫工具可以得到報價；若改由多步模型回合提出試算，模型本身的用量仍須記帳。

<a id="lifecycle"></a>
## 5. Project Lifecycle · 專案交付

| 階段 | 訂單案例的查核重點 | 證據 |
| --- | --- | --- |
| [需求與版本](v0.13.0/DEPLOYMENT.md) | 重送應如何處理？本版使用哪個部署環境？ | Owner 確認的版本、驗收條件與部署決策 |
| [規劃與派任](v0.5.0/PLANNING.md) | 誰負責實作和 QA？哪些節點必須先完成？ | 分工預覽、相依關係及有效派任 |
| [開發與審查](v0.6.0/WORKSPACE.md) | 哪次變更實作了重送保護？ | 專案 Git 提交、差異及逐項 [PR 審查](../CONTRIBUTING.md#pr-流程) |
| [測試與驗收](v0.13.0/ACCEPTANCE.md) | 重送、跨顧客讀取及未授權修改是否符合預期？ | 對應目前 Git HEAD 與部署設定的測試報告 |
| [發布與復原](v0.13.0/RELEASE.md) | 核准發布的是哪一版？失敗時如何復原？ | 發布核准、版本快照與復原紀錄 |

若測試後變更程式碼或部署設定，先重新核對驗收證據。通過本機案例不代表已在 Cloudflare Pages、Render 或其他真實環境完成部署。

[訂單範例](../examples/orders/README.md) · [驗收腳本](../scripts/check_orders.py) · [交付程式碼](../crates/runtime/src/delivery.rs) · [開發與測試指南](../CONTRIBUTING.md)
