# Stage 40　通用後端

使用受控的 backend.json 模型定義，Core 會建立 PostgreSQL 資料表、外鍵、角色權限和本機 API。Studio 用 React 依登入角色的結構顯示表單。這條路徑不執行專案提供的 SQL、後端腳本或任意 React 程式。現有 Stage 38 前端工作台保持隔離，Stage 39 仍可獨立匯出訂單範本。

## 建立客戶和工單

1. 先在[部署環境](DEPLOYMENT.md)確認後端與 PostgreSQL 目標。開啟「開發工作區」→「建置與預覽」→「通用後端」。
2. 在「設計資料模型」每行寫一張表。第一項為表名，其餘為欄位。可直接試用下方兩行。
3. 按「產生模型」，檢查關聯與型別修正。先把 editor 對 client 的權限改為讀寫，保留對 ticket 的管理權。
4. 「儲存並預覽遷移」會先在 Owner 分支提交 backend.json。核對預覽中的 SQL 和前後權限後才按「核准並啟動」。取消預覽不會撤銷已儲存的定義。
5. 切換到 editor，先在 client 新增一筆客戶，再到 ticket 填入對應的 client_id。試著新增、更新或刪除工單。切換到 viewer 核對唯讀畫面。按「匯出型別」取得該角色能讀取的 models.ts，不含憑證和業務資料。

```text
client name email?
ticket title client_id priority:int done:bool?
```

![核對客戶與工單外鍵、SQL 和角色](images/backend-plan.png)

![依角色顯示的 React CRUD 表單與資料](images/backend.png)

## 設計規則

- 一次 1 至 8 個模型，每個模型有 1 至 12 個欄位。名稱為 1 至 32 個小寫英數字或底線，首字須為字母。重複、保留名稱與未知欄位會被拒絕。
- 簡寫預設必填文字，? 代表選填。client_id 會參照先前的 client，也可用 company:@client 明確指定。只接受指向前面模型的關聯，不能循環。string、int、bool 會自動正規化並通過驗證後才提供預覽。其他錯誤交回 Owner 修訂。
- backend.json 使用 models 及 grants 兩個陣列。模型有 name、fields，欄位有 name、kind、required，ref 另需 target。支援 text（最多 512 UTF-8 位元組）、integer（32 位元有號整數）、boolean 和 ref（正整數外鍵）。系統另給 id 和 revision。
- 每筆授權有 role、model、access。read 可查詢，write 增加新增與更新，manage 再增加刪除。未列出的角色與模型組合無權存取。最多 64 個組合。必須能讀取關聯目標。這是模型層權限，同一角色能看到該表所有列，不適合多租戶正式資料。
- 已有 backend.json 時可直接編輯，或在專案有員工時「委派模型變更」。外送預覽會包含整份定義、部署目標和修改要求。Mock 使用 Owner 提供的完整 JSON 做替換。核准派送、整合 Git 分支和核准遷移是三個獨立決策。例子是新增選填欄位 `{"name":"hours","kind":"integer","required":false}`。整合後重新進入「通用後端」預覽結構差異。

## API

| Owner 本機協議 | 行為 |
| --- | --- |
| backend.design | project_id、input。最多 2048 位元組的簡寫，回傳 schema 和 repairs |
| backend.plan | project_id、head。讀取目前 Owner 提交，回傳 schema、previous_grants、sql、version、next 和 approval |
| backend.start | project_id、head、approval。重算核准內容，通過交易測試後啟動 |
| backend.status | project_id。回傳 running，執行中另有 session_id、head、url、roles、schema 版本與剩餘秒數 |
| backend.token | project_id、session_id、role。核發只限本次服務的 Bearer 憑證 |
| backend.call | project_id、session_id、token、path，可附 body。Studio 透過同一套 API 邏輯讀寫，path 省略 api/ |
| backend.stop | project_id、session_id。停止指定服務並使憑證失效 |

本機 HTTP 使用服務的隨機 URL 加上下列相對路徑。每次請求帶 Authorization Bearer 憑證。POST 必須帶同源 Origin 和 application/json，最多 8192 位元組。更新是整筆替換，省略的選填欄位會清空。

| 方法 | 路徑 | 用途 |
| --- | --- | --- |
| GET | api/schema | 角色可讀的模型與權限 |
| GET | api/ticket | 依 id 倒序最近 50 筆 |
| GET | api/ticket/1 | 第 1 筆 |
| POST | api/ticket | 新增，例如 `{"title":"校對包裝","client_id":1,"priority":1}` |
| POST | api/ticket/1 | 提交完整欄位與當前 revision，成功後版本加一 |
| POST | api/ticket/1/delete | 刪除，例如 `{"revision":2}` |

缺少或無效憑證回傳 401，權限不足 403，找不到記錄 404，過期版本、外鍵不存在或仍被參照 409，輸入不符 422。新增請求未提供去重機制。連線中斷時請先重新整理。

## 遷移與限制

僅核准後才建庫。每個專案有獨立的 arch_backend_ 資料庫與同名登入角色，後綴為專案識別碼 SHA-256 的前 32 個十六進位字元。與訂單庫分開。arch_manifest 保留專案、版本、模型、核准摘要與時間。只允許新增表、追加選填欄位、更新角色授權。不支援刪表、刪欄、改型或對現有表加必填欄位。

遷移會比對專案、部署決策、程式提交及上一版結構。在交易鎖內建表和授權，切到服務角色以負數測試編號驗證每張表的 CRUD，再回滾測試資料。失敗時結構和版本一起回滾。建庫、輪替密碼和寫入 Arch 主庫事件屬不同交易，啟動中斷後可能已有空庫或已提交的結構，請重新預覽。還原 Git 不會回退資料庫。

僅綁定 127.0.0.1。每個專案最多一個通用後端，和訂單預覽共用三個名額。服務最久 10 分鐘，最多 64 個未過期憑證。切換角色清除前端草稿，先前的憑證在服務停止前仍有效。停用專案、公司暫停、Owner 版本或部署目標變更會使預覽失效。監察記錄啟停與試用角色。僅使用合成資料。尚未提供正式會員身分、任意業務邏輯生成、通用後端獨立打包或雲端發布。
