# Stage 39　全端訂單服務

> Stage 40 起，請先[確認部署環境](../v0.13.0/DEPLOYMENT.md)。使用非 Mock 的工程派送或程式編輯，外送預覽會包含服務目標。

這個階段用門市點餐驗證從瀏覽器到 PostgreSQL 的完整流程。Owner 可以調整店名、取餐說明和商品，切換身分驗收，最後匯出可獨立執行的程式。前端採用固定的 HTML、CSS、JavaScript，後端使用 Rust。服務不呼叫模型。Stage 38 的 React 工作台仍獨立運作，目前無法連接自訂 React 專案或執行員工寫的後端程式及 SQL。

## 在 Studio 試用

1. 在已恢復運作的公司選取專案，開啟「開發工作區」→「建置與預覽」→「全端訂單」。請只使用合成資料。
2. 若專案沒有 `shop.json`，可查看[範例菜單](../../examples/orders/shop.json)並選「儲存範例並啟動」。這會在 Owner 分支新增一次提交，再建立訂單資料庫。若啟動失敗，提交仍保留。也可以選「編輯菜單」，儲存後回來啟動。
3. 切換「顧客 A」，加入燕麥拿鐵和靜岡抹茶各一杯，核對 NT$ 250 並送出。以「顧客 B」查看「我的訂單」，應看不到 A 的訂單。切換身分會清空購物袋。
4. 切換「門市管理員」查看最近 50 筆與其中的狀態統計。可以開始製作、標記待取餐、完成訂單。只有待接單可取消，須再次確認。其他頁面有更新時請按「重新整理」。
5. 按「匯出全端 ZIP」下載目前服務的原始碼。按「停止服務」後再啟動，訂單仍在，需重新登入。改價只影響新訂單。

![顧客在預覽中購買兩杯飲料](images/orders.png)

![門市人員查看並處理不同顧客的訂單](images/order-admin.png)

## 菜單與交易

`shop.json` 的 name、pickup 和每個品項的 name、label 都須為非空文字，最多 96 UTF-8 位元組，不可含控制字元。menu 需有 1 至 24 項。id 為不重複的 1 至 48 個英數字、底線或連字號，price 為 1 至 100000 的整數新台幣，color 限 oat、tea 或 cocoa。未定義欄位會被拒絕。

- [HTTP API](../../examples/orders/README.md)以登入碼換取記憶體中的 Bearer 憑證。顧客僅可建立和讀取自己的訂單。管理員可查看門市訂單、改變狀態，不能代客下單。
- 下單提交 cart 和 nonce。cart 只含品項 id 與 1 至 20 的整數數量，後端依啟動時的菜單計價。nonce 為 12 至 48 個英數字、底線或連字號。同一顧客使用相同 nonce 重送有效的相同購物袋時沿用原單，不同購物袋回傳 409。重新載入網頁會清除暫存的 nonce，連線中斷後請先檢查「我的訂單」。
- 訂單狀態只可從 pending 依序前進到 preparing、ready、completed，或從 pending 到 cancelled。寫入時鎖定該列並核對 revision，過期或跳級回傳 409。每次變更與歷程一起提交。

## Owner 本機協議

| 方法 | 參數 | 回傳與限制 |
| --- | --- | --- |
| orders.start | project_id、head | 目前 Owner 提交。相同版本重用執行中的服務 |
| orders.status | project_id | running。執行中另有 head、session_id、url、remaining 秒數與訂單 schema |
| orders.ticket | project_id、session_id、account | customer 為 A、guest 為 B、manager 為管理員。回傳一次性 code，60 秒有效 |
| orders.stop | project_id、session_id | running 為 false。舊 session_id 不會停止新服務 |

每個專案一次一個訂單服務，與通用後端合計每個 Core 最多三個，每次最多 10 分鐘。僅綁定 127.0.0.1，預覽使用隨機路徑。服務會檢查公司暫停、專案停用、交付鎖定及 Owner 版本。變更版本會使原預覽失效。離開畫面不會立即停止服務。Core 重啟會清除所有預覽和登入狀態。監察事件 build.orders_started、build.orders_ticket、build.orders_stopped 記錄專案、版本、服務識別碼及原因或試用身分，不含網址、登入碼、憑證或商品內容。

## 資料庫、備份與匯出

Arch 主庫從 schema v1 至 v22 升級到 v23。每個首次啟動服務的專案，在同一受管 PostgreSQL 叢集另建 database 和同名登入角色。名稱為 arch_orders_ 加上專案識別碼 SHA-256 的前 32 個十六進位字元。管理連線負責建庫、輪替密碼、遷移與授權。服務角色只能讀寫該庫的指定資料，更新欄位限狀態與版本。

[識別表](../../examples/orders/src/schema.sql)的 scope 要與專案一致。[遷移](../../examples/orders/src/migration.sql)在交易鎖內依序建立訂單與品項快照（v1）、版本和歷程（v2），既有 v1 訂單以當前狀態補一筆歷程。未知版本或範圍不符時中止。建庫在遷移交易之外，失敗後可能留下空庫，重新啟動時會再檢查。停止服務、封存專案、還原程式版本都不會刪除或回退訂單。

**升級前停妥 Core，[備份整個 Arch 資料目錄](../v0.1.0/PORTABILITY.md)，妥善保護備份。** 單獨備份 postgres 主庫會漏掉訂單及角色。回退須還原相同時間的備份。

ZIP 包含已儲存的菜單、固定前後端、Cargo 清單與鎖定檔、遷移和[獨立執行說明](../../examples/orders/README.md)。不含訂單、帳密、草稿或其他專案檔案。獨立版使用自備的專用資料庫與兩組登入碼，只提供一位顧客和一位管理員。請在本機試用，尚未提供正式會員管理、金流、外網部署或訂單資料搬移。自動化測試見[貢獻指南](../../CONTRIBUTING.md)。
