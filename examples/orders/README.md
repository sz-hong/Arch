# 門市訂單服務

這份專案含本機 HTTP API、網頁、菜單及 PostgreSQL 遷移。沒有附帶登入碼、資料庫內容或 Arch 連線設定。請先審查原始碼並在本機使用合成資料。

需要 Rust 1.93 以上及 PostgreSQL 16。建立專用空資料庫，使用僅能管理該庫的角色。請勿連至 Arch 受管資料庫或其他應用的資料庫。本機模式只綁定 127.0.0.1，資料庫連線使用 NoTls，建議使用本機 Unix socket。首次建置可能下載 Cargo.lock 指定的依賴。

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

## Render API 驗收環境

先將匯出內容放在專用 Git repo 根目錄，審查並記錄部署的提交。使用 [Render Blueprint](https://render.com/docs/blueprint-spec) 選取 render.yaml。範本指定 Oregon 的單一 Free Web Service 和 PostgreSQL 16，停用自動部署與資料庫外部存取。申請前核對名稱、可用額度、到期日、資料備份與預估費用。免費資料庫會到期，僅供合成驗收資料。新服務必須分別設定三組獨立登入碼和第四組 SHOP_PROXY_KEY。每組均可用 openssl rand -hex 24 獨立產生。只在服務的秘密設定輸入，勿提交到 Git。

SHOP_MODE=render 時使用平台的 PORT、RENDER_EXTERNAL_HOSTNAME 和同區私網資料庫連線。僅接受單一 dpg- 開頭的內部短主機名稱，資料庫連線未使用 TLS。Unix socket 僅供本機測試，仍綁定回環位址。一般本機模式完全不需要 Render 設定。

GET /healthz 會查詢資料庫，成功回傳 200，斷線會回傳 503。Render 只提供 API，透過 HTTPS 反向代理存取，代理須覆寫 X-Shop-Proxy 為 SHOP_PROXY_KEY，POST 的 Origin 為 API 的 HTTPS 來源。服務限單一實例，重新部署後需重新登入。部署前備份資料庫，回復時先核對資料庫版本相容性，再切回經驗證的提交。

## Cloudflare Pages 前端

1. 使用同一專用 Git repo 與已核對的提交，在 [Pages](https://developers.cloudflare.com/pages/functions/routing/) 專案設定根目錄為 repo 根，無框架、建置命令為 true、輸出目錄為 public。functions 位於輸出目錄之外，由 Pages Git 整合建置。請勿把整個 repo 當作公開目錄。
2. 在對應環境的 [Variables and Secrets](https://developers.cloudflare.com/pages/functions/bindings/#secrets) 設定 SHOP_SITE_HOST 為唯一允許的 Pages 完整主機名稱，SHOP_API_HOST 為 Render 提供的 xxx.onrender.com，兩者均不含協議與路徑。將相同的 SHOP_PROXY_KEY 設為加密 Secret。勿在預覽分支共用正式秘密。登入碼及 DB 連線只存 Render。
3. 設定後重新部署。確認 HTTPS 首頁和 API 來自同一來源，從顧客 A 下單、顧客 B 查看自己的清單、管理員接單，核對狀態與兩邊的 Git 提交。Render 冷啟動逾時可待健康檢查成功再重試。若部署有問題，回復前後端至相同的已驗證版本並核對資料庫。撤銷存取時同時輪替兩邊的代理金鑰。
