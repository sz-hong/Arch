# Stage 21 開發工作區與結對開發

> Stage 40 起，請先[確認部署環境](../v0.13.0/DEPLOYMENT.md)。使用非 Mock 的工程派送或程式編輯，外送預覽會包含服務目標。

[混合工作環境設計](../workspaces.md) · [組織與派任](../v0.4.0/ORGANIZATION.md) · [測試步驟](../../CONTRIBUTING.md) · [安全邊界](../../SECURITY.md)

**升級前先停妥 Core 並備份公司資料。** 最新版見 [Stage 22](BUILD.md)。Stage 21 啟動交易會把 schema v1 至 v4 升至 v5。舊版 Core 會拒絕 v5。回退時請還原升級前的備份，不要直接調低版本號。

## 試做一次登入訊息修改

需要 Linux、支援鎖定 worktree 的 `/usr/bin/git`、連上本機 Core 的 Studio，以及至少一位本專案的在職員工。離線示範停用這項功能。初次操作可使用免費 Mock。

1. 選擇專案，從側欄開啟「開發工作區」。按「匯入副本」選取一份 UTF-8 文字檔，也可直接輸入 `src/login.ts`，按「建立草稿」並寫入 `const message = "登入失敗"`。
2. 按「儲存版本」或 Ctrl/Cmd + S。選取「登入失敗」四個字，確認下方顯示 12 bytes。右側選員工，Mock 輸入「請輸入有效的電子郵件」。Mock 只回顯指定替換文字。改用遠端模型時請填修改要求。
3. 按「預覽派送」核對員工、模型、來源、訊息、輸出上限及預留金額，再按「核准並派送」。工作完成且用量已結算後，按「建立分支」。提案不會改變目前的 Owner 版本。
4. 檢查「差異」，切換查看基準、Owner 及 Agent 全文。「差異」比較派送基準與員工提案，「整合結果」才包含 Owner 後來儲存的修改。若同檔仍有草稿，先返回編輯並儲存或捨棄，再按「查看差異」。
5. 按「檢查整合結果」。若修改重疊，在編輯框選擇保留內容，移除所有 Git 衝突標記。核對全文後按「整合至 Owner」及「確認整合」。也可退回提案。退回不會抹除歷史或退還已產生的模型費用。

![深色審查畫面顯示提案替換了登入錯誤訊息](images/diff.png)

![淺色編輯畫面保留 Owner 新增的 valid 欄位和已整合的員工修改](images/editor.png)

## 版本與草稿

- 左欄可唯讀查閱最近 40 筆版本各自修改的檔案。未儲存的檔案草稿按專案、路徑保留在目前視窗記憶體，切換檔案或關閉面板仍可找回。重新載入或關閉程式會遺失。派送輸入和手動解衝突的文字只在當次畫面保留。
- 若另一視窗先儲存，舊版本的寫入會被拒絕。重新整理並展開最新內容核對，手動把必要修改帶回草稿。按「保留草稿並以新版為基準」只更新比較基準。整合送出前若版本改變，需重新審查。
- 每個專案最多 128 個一般文字檔，單檔 32 KiB，UTF-8、LF，控制字元只允許 Tab、LF。Studio 匯入時將 CRLF 和 CR 轉為 LF。路徑相對於專案，最多 240 bytes、12 段。各段使用英數、中文等字母或數字及空格、底線、點、連字號，禁止首尾空白、點或連字號開頭、隱藏檔及上層路徑。
- 第一版只匯入單檔副本。沒有掛載外部 repo、回寫原檔、刪檔、推送、終端機、編譯、執行、除錯或應用預覽。Git 分隔版本，不能替代程序沙箱。後續 [Stage 22](BUILD.md)已支援兩個 Python 範例的受控編譯與預覽。

## 本機 Owner 協議

沿用[本機 IPC](../v0.1.0/API.md)的收據與重送語意。下表方法共用 `workspace.` 前綴。除 start 的參數放在 request 內，其他方法均需 project_id。head 和 oid 為完整 Git 物件識別碼。

| 方法 | 其他欄位 | 行為 |
| --- | --- | --- |
| status | 無 | 傳回可用性、目前 head、相對目錄、分支、檔案、版本及最多 64 筆提案，未結案優先 |
| read | head、path | 限同專案已登錄版本，傳回 content 與 sha256 |
| save | head、path、content | 首次 head 為空字串，後續必須等於當前 Owner 版本 |
| quote | session_id、head、path、start、end、instruction | 選取非空 UTF-8 位元組區間 [start, end)，要求 1 至 4096 bytes。回傳實際訊息、來源、模型、預留微美元、輸出上限與 approval |
| start | request 為完整 quote 參數，另傳 approval | 重算報價及批准摘要，通過後沿用 Run、預算與排隊機制。task_id 等於 run_id，每案最多 32 筆未結案 |
| stage | task_id | 僅允許在職、已完成且已結算的提案。只替換基準檔案的指定區間，建立 agent 分支 |
| review | task_id | 取得 original、owner、agent、diff、merged、conflict、版本識別碼與 review_hash |
| integrate | task_id、review_hash、content | 重算審查摘要、核對派任與衝突標記，以 Owner 確認的全文建立雙親提交 |
| reject | task_id | 退回未整合的工作，對執行中的 Run 申請取消 |

遠端模型取得角色指示、修改要求及選取片段，輸出上限取模型設定與 2048 tokens 的較小值。工作不附帶檔名、其他檔案或對話歷史，不開放工具。模型回覆視為文字。工作輸入和輸出仍會保存在本機 Run，且可透過工作識別碼查閱。一般對話列表、標題和後續上下文排除這些工作。敏感字串檢查可能誤判或漏判，請自行核對預覽，勿使用真實金鑰。

## 儲存與復原

[資料表](../../crates/adapters/src/workspace.sql)以 ws_repo 對應專案目錄、ws_version 登錄版本、ws_edit 固定派送基準與選區、ws_rejected 保存退回紀錄。最新 save 或 integrate 為有效 Owner 版本。寫入事件包括 workspace.saved、started、staged、integrated 和 rejected，監察紀錄可追蹤工作與提交識別碼。

Git 儲存於 Arch 資料目錄下的 `studio/<專案目錄 UUID>/repo.git`。每次發布建立新的 `owner/<UUID>` 或 `agent/<UUID>` 分支與同層 UUID 工作目錄。Core 讀取已登錄的 Git 提交，不採用工作目錄裡的手動修改。請勿直接操作這些目錄。Git 與 PostgreSQL 沒有共同交易，若資料庫交易失敗，磁碟可能留下未登錄分支。每版保留完整工作目錄，尚無自動回收，請留意容量。

備份時停妥 Core，一起保存 PostgreSQL 和完整 studio 目錄。只有資料庫無法還原程式碼。worktree 含路徑參照，請保留原本位置，跨機遷移尚未驗證。

## 已驗證範圍

Linux 合成案例涵蓋兩名員工共用基準、分支隔離、雙親提交、衝突拒絕與手動解決、舊版審查失效、退回、撤權、跨案拒絕、重啟與版本查閱。Chromium 測試橋接實際連至 Core，驗證匯入、選區、草稿、整合、歷史及窄版。外送使用本機 HTTPS 模擬服務。尚未驗證原生 WebView、第三方模型或五角色打包交付。
