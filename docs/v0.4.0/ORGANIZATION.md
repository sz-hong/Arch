# Stage 18 組織、派任與監察紀錄

[組織設計](../organization.md) · [獨立監察](../oversight.md) · [建置與驗收](../../CONTRIBUTING.md) · [資料安全](../../SECURITY.md)

**升級前先備份公司資料。** Stage 18 首次開啟 v1 資料庫會在啟動交易內升級到 schema v2，保留原總經理、對話、事件和收據。舊版 Core 會拒絕 v2。若需回到舊版，須停用新版並在獨立環境還原升級前的備份。請勿直接調低版本號。參閱[資料可攜性](../v0.1.0/PORTABILITY.md)。

## 在 Studio 建立團隊

![營運部門與員工派任](images/organization.png)

1. 連接桌面版 Core，以 Owner 建立專案。從左側「組織與員工」開啟公司組織樹。瀏覽器離線示範停用此功能。
2. 選擇「建立部門」，指定上級、模板、主管姓名和既有專案。可選工程、技術研發、市場研究、行銷、產品、品質保證或人資。同一上級下每種模板可建立一個部門。子部門有獨立的知識範圍。
3. 在部門內「新增員工」。例如技術研發部的主管負責該部門，新員工以研發工程師入職。Core 以模板 v1 的職務與工作重點建立系統訊息。使用者輸入的姓名不會成為系統指令。
4. 點「直接對話」聯絡該員工，或由「新增派任」把他加入另一個專案。每項派任有自己的對話、模型和工具授權。同一人在同一專案最多一項有效派任。Owner 仍可從側欄建立總經理對話。
5. 「結束派任」只撤該案。「調職」撤掉所有原派任，在目標部門依專員模板建立一項新派任。原 Agent ID 保留，原對話只供 Owner 查閱。封存員工須填交接紀錄並再次確認。封存不可逆，新人取得全新身分。主管離任後不自動升任接班人。

## 總經理如何分配

本階段由本機 Owner 發起結構化指令，Core 使用固定規則 gm.rules.v1 建立部門、配置職務及選模型。這些操作不消耗 LLM Token。模型文字無法呼叫人事命令。依任務目標自主拆解、人員排程與跨部門會議留待後續。

| 模型來源 | 行為 |
| --- | --- |
| owner | Owner 在派任時指定已啟用的設定 |
| project_lead | 省略設定時，採用同部門主管在同一專案的有效模型 |
| fallback | 無符合條件的主管或其設定已停用時，新派任使用免費 Mock |

決定只在派任時執行，模型 ID 固定在該次派任。指定失效的設定會拒絕派任。已派任的模型停用後，需結束並重新派任。遠端模型仍須逐次確認外送內容與預留費用。共用公司預算及單一執行名額。Mock 回覆只模擬串流，可在輸入快照檢查角色指令。

## 授權和撤權

- 員工可使用對話私有記憶與「部門內共用」記憶。共用必須同專案且同部門。主管、上級部門、其他專案及總經理無法憑組織階層讀取員工私有記憶。總經理原本的專案、公司記憶不會自動開放給新人。
- 部門共享的知識留在發布時的部門和專案。原作者調職後不會帶走。原對話結束後，Owner 如需撤銷仍可用原始專案、對話與來源 ID 呼叫 memory.revoke。員工對話不能變更公司的向量模型。
- 每項派任起始沒有工具授權。在「工具管理中心」核對姓名與專案後，可授權工具、綁定固定版本 Skill、設定 MCP。即使採用主管模型也不繼承權限。MCP 仍限既有費用試算契約。
- [資料庫](../../crates/adapters/src/organization.sql)以 assignment 的 session_id 作為不可重用的派任版本。live_session 檢查身分、所屬部門與專案狀態。估價、受理和派送核對模型。調職、撤派、封存與撤銷工具、Skill、MCP 在同一交易提交。失敗時保留原授權。封存專案只結束該專案的派任。
- 有排隊中、執行中、取消中、待對帳或處理工具中的工作時，相關人事變更回傳 busy。先處理工作再送出新指令。撤權不抹除磁碟歷史，重新讀取有附件的快照會再次驗權。其他視窗不會即時清除已呈現的文字，重新連線可同步。

## 直接向 Owner 報告

![獨立監察的調職紀錄](images/oversight.png)

獨立監察與總經理各有唯一身分。兩者都不能透過營運人事命令改派或封存。「獨立監察」由 Owner 直接讀取不可改寫的公司事件，涵蓋總經理、員工及 Core。展開可查派任決策、任務與對話識別碼。略過串流文字片段，不回傳對話原文或憑證。姓名與交接說明會留在事件和收據中，請勿填入機密。此版提供唯讀查核，尚未執行自動調查、改善要求或緊急停權。

## 本機 IPC

| 方法 | 參數與結果 |
| --- | --- |
| org.snapshot | 空物件，回傳 gm、oversight、templates、departments、employees、assignments 與 revision |
| org.change | revision 與 plan，成功回傳決策並追加 org.changed。沿用同一請求 ID 重送相同內容只取原收據 |
| org.audit | 選填 before_seq，依事件序號倒序每頁至多 30 筆，回傳下一頁的 before_seq 或 null |
| session.list | 員工對話增加 employee，包含 name、title、profile_id、ended。總經理對話回傳 null |
| memory.publish、memory.list、memory.search | 員工對話可用 visibility 值 session 或 department |

下列為各自獨立的請求範例。P、D、A、S 代入實際專案、部門、員工、對話 ID。每次變更前讀取最新 revision，範例的 0 僅適用於尚無人事變更或專案封存的公司。

```jsonl
{"v":1,"id":"tree","method":"org.snapshot","params":{}}
{"v":1,"id":"dept","method":"org.change","params":{"revision":0,"plan":{"action":"establish","template":"research","name":"許知行","placement":{"project_id":"P"}}}}
{"v":1,"id":"staff","method":"org.change","params":{"revision":0,"plan":{"action":"hire","department_id":"D","name":"陳映竹","placement":{"project_id":"P"}}}}
{"v":1,"id":"assign","method":"org.change","params":{"revision":0,"plan":{"action":"assign","agent_id":"A","placement":{"project_id":"P","profile_id":"mock"}}}}
{"v":1,"id":"release","method":"org.change","params":{"revision":0,"plan":{"action":"release","session_id":"S"}}}
{"v":1,"id":"move","method":"org.change","params":{"revision":0,"plan":{"action":"transfer","agent_id":"A","department_id":"D","placement":{"project_id":"P"},"confirm_revoke":true}}}
{"v":1,"id":"leave","method":"org.change","params":{"revision":0,"plan":{"action":"archive","agent_id":"A","handover":"無待辦事項","confirm_revoke":true}}}
{"v":1,"id":"review","method":"org.audit","params":{}}
```

establish 可選 parent_id。公司快照限制 64 個部門、6 層、256 位在職員工及 1024 個有效派任。organization_stale 表示版本過期，重新讀取後核對。organization_conflict 表示名稱重複或部門配置不可用。organization_denied 表示目標、模板、模型或確認條件不符。organization_limit 表示員工數到達上限。

## 驗收範圍

[Core 測試](../../scripts/check_organization.py)涵蓋跨專案與跨部門隔離、重送、身分保護、模型核准與停用、忙碌拒絕、調職失敗回滾、重啟後撤權及監察查詢。[升級測試](../../scripts/check_organization_upgrade.py)使用上一階段的 Core 建立合成公司。[Studio 測試](../../scripts/check_organization_studio.py)透過 Chromium 測試橋接連到實際 Core 與 PostgreSQL，包含 720 和 390 像素寬度檢查。截圖採合成資料。原生視窗、跨平台封裝與真實付費模型尚待驗收。
