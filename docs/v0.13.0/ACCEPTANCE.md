# Stage 45　從產品計畫追到發布快照

[Stage 44 審核](AUDIT.md)重現兩種誤判。原先沒有任何程式碼也能驗收軟體計畫，變更部署設定後也能沿用舊報告。現在 Owner 在啟動前核對交付類型，結案後可從任務規劃回查當時版本、驗收摘要與最近的關聯發布。

![已驗收網站與本機發布紀錄](images/acceptance.png)

## 驗收步驟

1. 在「任務規劃」輸入目標，核對分工預覽。未指定類型時，product.v1 預設為軟體，其餘模板預設為規劃與研究。明選網站或軟體會使用產品團隊。類型及網頁標題一同鎖入預覽摘要。選錯時取消並重建。
2. 純研究可核對節點成果並結案。軟體與網站另需不同且有效的工程和 QA 派任、已確認的部署設定及本案 Git HEAD。這項派任檢查不能證明兩人曾獨立實作或推理。
3. 軟體在開發工作區選取計畫並執行測試。目標含登入、Todo 時須分別通過相應測試，其餘軟體須有多檔建置的 project 報告。所有已連結測試均須成功且有效。變更部署設定後即使程式未改也要重測。本機通過僅說明受測項目及測試當下選定的環境。
4. 靜態網站須指定前端平台與網頁標題。提交 public/index.html，例如 `<title>Orbit</title><body>活動首頁</body>`。static-html-v1 檢查標題字串與非空正文標記，沿用發布檔名及內容限制，納入 public/ 下全部 1 至 16 個檔案，合計至多 128 KiB。文字比對可能被註解等內容誤導，仍須人工檢視頁面與行為。
5. Owner 重新整理後確認驗收。驗收只寫入憑證。若要發布網站，在「開發工作區 → 發布中心」選擇關聯計畫並檢查檔案。預設本機演練，外部送審和部署沿用[發布中心](RELEASE.md)的獨立核准。獨立送審不附產品驗收憑證。
6. 核對任務規劃及監察事件。歷史憑證不因改版而覆寫，最近關聯紀錄也不代表現行流量所指版本。模擬 healthy 不代表真實站點可用。

## 協議與一致性

- plan.preview 和 plan.create.request 接受 deliverable（report、software、site）及僅限 site 的 site_title（1–120 UTF-8 bytes）。plan.get.delivery 傳回 required、blocker、head、deployment、checks 等。報告與已結案的舊計畫為 null。
- checks.current 代表版本與測試狀態，environment_current 另比對部署決策的 Git OID。變更發生在測試途中時也拒絕寫入舊結果。升級前的報告缺少當時的部署證據，產品驗收需重測。
- plan.decide 的 accept 動作帶回 delivery.approval。網站必填，軟體相容既有 revision 用戶端。Core 在交易內重新計算，缺必要證據回 build_required，摘要不符回 delivery_stale。驗收前的 revision 與證據存入 delivery_acceptance，決策本身再推進 revision。
- release.status.accepted 列出同案、同 HEAD 與部署修訂的最近 64 筆網站。release.plan 可帶 plan_id，files 須保持憑證中的順序和全集。送審、核准及部署重查，禁止以員工分支替換。健康檢查與回滾仍使用已存快照。oversight.get 的 delivery 只投影識別碼與摘要。
- [整合測試](../../scripts/check_acceptance.py)使用拋棄式資料、實際 Git、隔離測試、受管 PostgreSQL 與本機發布模擬，涵蓋 QA 停權、重新啟動及窄螢幕。外部服務與原生桌面安裝另驗。

## 訂單管理的本機驗收

在開發前確認版本目標，為此案例選擇 Cloudflare Pages、Render Web Service 和 Render Postgres。在「任務規劃」明選「訂單管理」，核對產品團隊分工。從「開發工作區」的[門市訂單](ORDERS.md)提交有效的 shop.json。待節點核對完畢，回到計畫執行「執行訂單驗收測試」。可查每項結果，通過後仍需 Owner 核對摘要並驗收。

Core 以菜單首項建立兩位顧客及一位管理員的合成案例，檢查下單與計價、重送、兩位顧客各自的清單、兩種未授權狀態變更、管理員接單、過期版本及登出。測試只用固定的內建服務和獨立連線的 PostgreSQL 暫存表。無模型支出，不會啟動門市、寫入顧客資料或部署雲端。驗收只涵蓋這九項服務行為，瀏覽器、代理、遠端 Git PR 和實際部署仍需分別核對。

協議使用 `deliverable="orders"`。在計畫為 review 時，Owner 呼叫 `orders.check`，帶 project_id、plan_id、revision 和 head，不接受自訂 SQL、命令或測試結果。相同請求 ID 可重取收據。報告包含 tests、passed、local、report_id、菜單摘要、測試套件版本、Git 及部署版本。每次新測試會遞增計畫 revision，保留 build.checked 供監察。plan.decide 使用更新後的 revision 和 plan.get 的 delivery.approval。

僅採用有效派任與目前版本的報告。更換部署、返工、Git 變更、服務邏輯或測試實作更新後須再驗證。結案後可查歷史結果及 same_version，無法用一般軟體建置代替訂單驗收。資料庫 v31 升級前應[停機備份](BACKUP.md)，降版須還原相符的整套備份。
