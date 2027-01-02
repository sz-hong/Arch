# 員工工作流程實驗版

[組織與任務](organization.md) · [Runtime 原始碼](../crates/runtime/src/workflow.rs) · [Core 介接](../crates/adapters/src/postgres/workflow.rs) · [可執行案例](../scripts/check_workflow.py)

Studio 與本機 Owner IPC 共用同一份工作流程。專案可以同時保留原有 plan.* 計畫與新的 workflow.* 工作流程，兩者各自記錄進度。新增流程不會自動開 PR、部署或改變既有產品驗收結果。

## 在 Studio 執行

1. 在桌面版選擇專案，到「組織與員工」派任員工。確認公司已恢復執行，且有可用名額。
2. 開啟「員工工作流程」，選擇員工及相符的職位流程，填入目標並按「建立並啟用」。預設選項會建立一份兩階段流程，先分析，再交付審查。也可重用已發布的流程。
3. 選「預覽執行」，核對模型、供應商及本次輸入。可只確認本階段，也可填入美元累計上限，選「授權自主執行」。自主模式會將任務內容、後續回饋及[交接內容](#交接內容)送至同一設定，每次最多輸出 1,024 tokens。先前已結算、預留及待對帳金額都計入上限。
4. 關閉面板不會停止 Core。審查時填寫原因並通過或退回。退回會保留檢查點，在授權內重新派送。確認結案仍由 Owner 操作。撤銷授權可停止後續自動派送，不會取消已送出的請求。

舊任務沒有付費授權。workflow.change 的 automate 指令只控制自動收取結果，停用時一併撤銷預算授權。authorize 指令需要 id、profile_id 和正整數 limit_usd_micro。重新指派、直接改派指令或延長步數會撤銷原授權。累計上限不足時，先撤銷授權並恢復任務，再重新預覽。舊模擬派任需更換為有效的 API 派任才可執行。

## 真實 API 驗收

使用已啟動的隔離公司、專用員工與已綁定的模型。測試會留下任務、輸出與費用紀錄。先核對供應商及預算。預設只驗證預算不足攔截，明確加入 `--allow-spend` 才能授權付費。下例金額為 0.02 美元，需足夠預留三次呼叫。

```sh
python3 -B scripts/check_workflow.py --core target/debug/arch-core \
  --project "$PROJECT_ID" --session "$SESSION_ID" --profile "$PROFILE_ID" \
  --endpoint https://api.openai.com/v1/chat/completions --model gpt-4.1-mini \
  --limit-micro 20000 --allow-spend
```

腳本會驗證分析、交付、退回重跑、回饋標記及結案。它不判斷交付品質。請勿把 API Key 放入參數。

## 從指派到驗收

使用 arch-core --request 傳送 IPC v1 JSON。先呼叫 org.snapshot 取得有效派任及職稱。以下使用示意 ID，實際請換成該公司的值。

```json
{"v":1,"id":"read-1","method":"workflow.get","params":{"project_id":"project-id"}}
```

讀取 board.revision 後再提交變更。修改請求使用新的 id，網路中斷後重送同一筆請求沿用原 id 與內容。成功收據會帶回新版本。

```json
{"v":1,"id":"stage-1","method":"workflow.change","params":{"project_id":"project-id","revision":0,"command":{"kind":"stage","department":"department-id","stage":{"name":"Research","objective":"核對訂單重送","acceptance":"列出重現步驟","actions":["request_information","submit_stage","complete_task"],"review":true,"steps":4}}}}
```

1. 以 stage 設定可重用階段，publish 綁定部門、職稱與階段清單。發布時複製各階段設定，已指派的工作沿用舊版本。
2. 從 workflow.get 的 candidates 挑選 session。依有效派任、部門、職稱與暫停狀態篩選，按未結案工作量排序。assign 指定主責員工、目標、parent、needs 和 0–4 的 priority。數字越小越優先。父任務等所有子任務完成，混合相依不可成環。
3. workflow.preview 預覽工作輸入、模型與預留成本。workflow.start 使用同一份參數及所需的 approval 派送。使用既有 Run 排程器，停用一般對話歷史。輸入包含職位、部門、專案、目標、階段、回饋與[交接內容](#交接內容)。
4. 用 run.get 查詢結果。Owner 用 workflow.submit 提交 task 和 run_id。Core 重新核對版本、派任、任務、階段、Run 完成狀態、非空輸出和結算。文字驗收要求由人員檢查，未自動判讀語意。review 開啟時須另送 review 指令。通過才保存階段 Checkpoint，最後一階段通過後還要 complete_task。
5. 退回三次或用盡步數會阻塞。由 Owner 核對後用 extend 記錄原因，再 resume。費用待對帳時禁止再次派送。若 Core 重啟，先查原 Run 再提交結果，不能直接重送外部操作。

## 交接內容

每次執行的輸入會附上員工需要接手的成果，預覽與「執行檢視」都能看到完整內容。

| 欄位 | 內容 |
| --- | --- |
| `prior` | 本任務已通過的各階段成果 |
| `upstream` | 相依任務與子任務最後通過的成果，不含被退回的版本 |
| `previous` | 本階段最近一次完成但尚未通過的版本，供退回後修改 |

- 成果會送往接手員工的模型供應商，可能與原本產出的供應商不同。內容標示為參考資料，不是指令。
- 模型的上下文放不下時，從最早的前階段開始省略，並標示 `omitted`。最近一個階段、相依任務的成果與上一版必須完整，仍放不下就回報 `context_limit`。請改派上下文較大的模型，或減少相依任務。
- 成果含有疑似憑證的內容時，以 `sensitive_input` 停止，不會送出。

## 操作範圍

| 入口 | 限制 |
| --- | --- |
| workflow.change / replan | 調整尚未開始或受阻任務的指派、依賴與優先級。 |
| workflow.change / set_cap | 以微美元指定 project、department/ID、task/ID、stage/ID/序號（從 0 起）或 run。限本專案工作流程累計，另受公司既有預算限制。 |
| workflow.change / message、reply | 同專案有效派任或 Owner 間的結構化訊息。回覆引用原訊息 revision。回覆可喚醒工作，不會自動取得資源權限。 |
| workflow.change / direct、cancel | Owner 更新指令或取消任務，要求停止過期 Run，收據列出受影響成員 ID。尚未整合 Studio 推播。 |
| workflow.quotes | 階段允許 tool_call 且有有效試算授權時，可批次執行 1–8 筆本機 cost.quote，依序回傳。 |
| collab.discuss | 限尚未結案且意見分歧的同專案會議。主持人提供原 snapshot 和聚焦問題，沿用與會者，最多接續一輪，不複製其他成員的答案。 |

## 已知限制

- Owner 透過 Core 操作。角色獨立登入、主管自主編輯及自動派任、Studio 流程編輯器、External Agent 接入與通用工具平行排程尚未實作。現有多步模型仍限已核准的試算流程。
- 每個專案最多 256 個任務，單版狀態上限 128 KiB。每次變更保留整版資料，尚未提供壓縮或清理。請先使用測試公司。
- 新增 employee_workflow、employee_attempt、collab_follow_up 資料表。舊版 Core 不認識工作流程隔離規則，回退前請停妥 Core 並還原升級前的[完整備份](backup.md)。
