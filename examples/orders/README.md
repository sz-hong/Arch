# 門市訂單服務

這份專案含本機 HTTP API、網頁、菜單及 PostgreSQL 遷移。沒有附帶登入碼、資料庫內容或 Arch 連線設定。請先審查原始碼並在本機使用合成資料。

需要 Rust 1.93 以上及 PostgreSQL 16。建立專用空資料庫，使用僅能管理該庫的角色。請勿連至 Arch 受管資料庫或其他應用的資料庫。服務只綁定 127.0.0.1，資料庫連線使用 NoTls，建議使用本機 Unix socket。首次建置可能下載 Cargo.lock 指定的依賴。

```sh
cargo build --locked
export SHOP_DATABASE_URL="host=/var/run/postgresql user=mori dbname=mori"
export SHOP_CUSTOMER_KEY="$(openssl rand -hex 24)"
export SHOP_GUEST_KEY="$(openssl rand -hex 24)"
export SHOP_MANAGER_KEY="$(openssl rand -hex 24)"
cargo run --locked
```

請依主機調整連線設定。SHOP_CUSTOMER_KEY 對應顧客 A，選填的 SHOP_GUEST_KEY 對應顧客 B，SHOP_MANAGER_KEY 對應門市管理員。若省略顧客 B 的登入碼，僅保留顧客 A 和管理員。各登入碼須不同，各為 32 到 128 個非空白可列印 ASCII 字元，請透過本機秘密管理工具保管。使用相應登入碼進入顧客或管理員畫面，登入後的憑證有效 15 分鐘。重啟服務可更換登入碼。預設開啟 http://127.0.0.1:3080/ ，可用 SHOP_PORT 調整。修改 shop.json 後需重新建置。啟動時自動套用資料庫遷移，升級前請備份。

| 方法 | 路徑 | 內容 |
| --- | --- | --- |
| POST | /api/login | code。回傳 token 和 account |
| GET | /api/menu | 取得菜單 |
| GET | /api/orders | 最近 50 筆訂單，顧客限本人 |
| POST | /api/orders | nonce 及 cart 品項與數量對照表。同一顧客同一請求重送沿用既有訂單 |
| POST | /api/status | 管理員提供 id、revision、state。只接受 pending → preparing → ready → completed 或 pending → cancelled |
| POST | /api/logout | 空 JSON 物件 |

每個登入碼代表一個固定帳號。請勿讓不同顧客共用同一個登入碼。不同帳號可以使用相同的 nonce，各自建立和查詢自己的訂單。只有管理員可以變更訂單狀態。

登入以外的請求使用 Authorization Bearer 憑證。POST 須帶同源 Origin 和 application/json。請勿公開連接埠。本機驗證範例不提供金流、自助註冊、外部通知或正式部署。
