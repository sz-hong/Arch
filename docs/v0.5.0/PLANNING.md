# Stage 19 從專案目標到多 Agent 驗收

[組織與員工](../v0.4.0/ORGANIZATION.md) · [規劃引擎設計](../v0.1.0/PLANNING.md) · [建置與測試](../../CONTRIBUTING.md) · [資料安全](../../SECURITY.md)

**升級前先停妥 Core 並備份公司資料。** Stage 19 啟動時會在同一交易將 schema v1 或 v2 升至 v3。舊版不能開啟 v3。回退時請停用新版，在獨立環境還原升級前的備份。請勿修改版本號。詳見[資料可攜性設計](../v0.1.0/PORTABILITY.md)。

> [Stage 30](../v0.11.0/OPERATIONS.md)加入負載與同類交付選人、專案調度、同部門改派及選用的第二個跨案執行名額。下文保留 Stage 19 驗收情境。

> [Stage 22](../v0.6.0/BUILD.md)允許 Owner 為待驗收的 product.v1 計畫連結測試。驗收時會重新核對已連結的建置證據。

## 試跑一份訂閱費用試算器計畫

1. 開啟桌面 Studio，選取專案，從側欄開啟「任務規劃」。若已有計畫，按「新增計畫」。瀏覽器離線示範停用此入口。
2. 輸入「設計小型電商訂閱費用試算器，支援月繳與年繳方案」，按「預覽分工」。點選節點查看主管、執行人、模型、交付條件和前置工作。此時尚未聘人、預留預算或呼叫模型。
3. 核對新增人員和目標可分享的範圍，按「確認分工並啟動」。空白公司會新增五個部門，各有一名主管和一名專員。五名專員各負責一個節點。主管是派任紀錄中的管理角色，不額外呼叫模型。
4. 確認公司已恢復派送，執行名額為 1。免費 Mock 會自動入列。若出現「待核准」，按「檢查派送內容」核對訊息、端點來源、模型、輸出上限和預留費用，確認後才會送出。每次遠端回覆都需要 Owner「核對成果」並「確認交付」，直接下游才能使用。
5. 在「待驗收」時點市場研究的「退回重做」，填寫「補充年繳折扣的適用條件」。可勾選改派同部門新員工，該員工使用免費 Mock。這次只有市場研究、定價和 QA 重跑。成本估算及費用試算設計沿用原結果。
6. 展開各次紀錄，核對作者、輸出、用量及當前版本雜湊。按「驗收計畫」再「確認驗收」會保存本次成果清單並結案。**驗收不會發布產品或投放廣告。** 取消或驗收後，新增的部門和員工仍留在公司，後續可重用或透過組織功能調整。

![訂閱定價計畫的分工預覽與實際依賴關係](images/preview.png)

![退回市場研究後，定價工作第二次交付，等待 Owner 驗收](images/review.png)

## 規劃和執行規則

[模板選擇](../../crates/runtime/src/planning.rs)依下表優先順序比對中英文關鍵字，不消耗模型 Token。所有模板都由市場研究和技術研發起步，產品工作需要兩者的成果。QA 直接核對產品和第四項工作的成果。圖形依賴按拓撲順序檢查，拒絕重複節點、重複依賴、缺漏、循環和非 QA 的終點。

| 模板 | 目標範例 | 第四項工作 | 前置工作 |
| --- | --- | --- | --- |
| launch.v1 | 新產品上市推廣 | 行銷實驗設計 | 產品 |
| pricing.v1 | 訂閱費用試算器 | 費用試算設計 | 技術研發 |
| research.v1 | 新演算法可行性研究 | 原型與對照實驗 | 產品 |
| product.v1 | 會員登入功能或其他目標 | 實作與風險清單 | 產品 |

- 優先選用同專案、相符頂層部門內模型有效且進行中計畫負荷最低的專員。缺人時，依 Stage 18 的規則增聘，沿用同部門同專案主管的有效模型，否則使用 Mock。已有部門若無同案主管，由總經理直接分派。新派任不繼承工具和記憶權限。
- [Core](../../crates/adapters/src/postgres/planning.rs)在收件交易重新產生分工，核對預覽雜湊後一併建立人員、計畫與派任紀錄。目標或組織版本、選人結果有變時需重新預覽。計畫進行和待驗收期間禁止撤掉相關派任或封存專案。
- 排程器隨工作喚醒及定期檢查，以資料庫中的最新嘗試推進，關閉 Studio 後仍可運作。無依賴的節點可同時就緒，公司仍共用一個 Run 執行名額。暫停派送或名額為零時不會啟動新 Run。重啟保留已排隊的本機工作，已中斷或無法確認的外送沿用既有對帳流程，不自動重送。
- 只有免費 Mock 會自動派送。計費模擬和遠端模型逐次核准。每次核准綁定專案、計畫、節點、嘗試次數、派任、模型、輸入和估價。遠端輸出上限取模型設定與 1024 tokens 的較小值。
- 工作只帶職務、共同目標、當前交付條件、返工理由及直接前置工作的版本與 SHA-256。遠端前置成果經 Owner 核對後才附全文，視為參考資料。Mock 只傳遞版本識別與雜湊。計畫不用既有聊天歷史、記憶、工具、Skill 或 MCP。一般聊天組裝上下文時也排除計畫 Run。Owner 仍可查閱歷史。
- 成果須已結算、非空、不超過 4096 字元並通過敏感字樣檢查。Mock 另比對完整回顯，只能驗證流程，無法證明研究或產品品質。遠端成果在核對、交接及最終驗收時重新檢查雜湊。敏感字樣檢查有漏判可能，送出前仍需人工檢閱。
- 全計畫最多退回兩次。若有已提交的節點或待對帳用量，先等候完成或處理對帳。返工保留所有舊嘗試，重設所選節點及其全部下游。取消會停止新增工作並要求取消未完成的 Run，已送出的費用仍可能入帳。

## 本機 Owner IPC

沿用 [Protocol v1](../v0.1.0/API.md) 已驗證的連線與寫入收據。下表列出操作參數。相同寫入的傳輸重試沿用同一請求 ID。修改決策後應先讀取最新版本，再使用新 ID。

| 操作 | 參數 | 回傳重點 |
| --- | --- | --- |
| plan.preview | project_id、goal（非空，最多 1024 UTF-8 bytes） | template、org_revision、nodes、preview_hash |
| plan.create | request 內含原 project_id、goal，另帶 preview_hash | plan_id、template |
| plan.list | project_id、選填 cursor | 最新到最舊，每頁 20 筆，續頁用 next_cursor |
| plan.get | project_id、plan_id | state、revision、reworks、nodes 及各次 attempts |
| plan.quote | project_id、plan_id、node | messages、origin、model、max_output_tokens、reserved（微美元）、approval |
| plan.decide | project_id、plan_id、revision、action | 新版本及決策結果，驗收時含 manifest |

action 範例，每次只送一個物件。退回理由限 1 至 512 UTF-8 bytes。

```json
{"kind":"authorize","node":"market","approval":"<plan.quote 回傳值>"}
```
```json
{"kind":"verify","node":"market"}
```
```json
{"kind":"rework","node":"market","reason":"補充年繳折扣的適用條件","replace":true}
```
```json
{"kind":"accept"}
```
```json
{"kind":"cancel"}
```

[資料表與權限](../../crates/adapters/src/planning.sql)以 work_plan 保存計畫及版本，work_node 記錄相依、派任及當前證據，work_attempt 只追加各次 Run 的關聯。計畫從 active 進入 review 後才可 accepted，兩種未結案狀態都能取消。節點從 waiting 進入 approval 或 submitted，完成後為 review、verified 或 blocked。監察的 org.audit 可依計畫、步驟與決策查核，不列目標和成果全文。

遇到 plan_stale 時重新讀取或預覽，approval_required 時重新估價及核准。busy、plan_active 要先處理佇列、對帳或計畫。rework_limit 表示已達上限。integrity_error 表示證據不一致，需停止驗收並查核來源。

## 驗證範圍

Linux 上以一次性 PostgreSQL、合成目標、Mock 和本機 HTTPS 模擬服務驗證。Studio 截圖取自建置後的前端，以測試橋接接上實際 Core。未使用第三方付費模型，尚未驗證原生桌面視窗、跨平台行為或真實產品交付品質。跨部門會議和申訴見 [Stage 20](COLLABORATION.md)。自訂任務圖仍屬後續設計。
