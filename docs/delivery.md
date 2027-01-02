# 專案交付

[文件索引](README.md) · [組織與任務](organization.md)

每個專案都有獨立的 Git 版本庫。流程從確認目標開始，到 Owner 驗收與發布為止。

```mermaid
flowchart LR
    A[版本目標與部署環境] --> B[開發]
    B --> C[隔離測試]
    C --> D[Owner 驗收]
    D --> E[送審與發布]
    C -->|未通過| B
```

除編輯與審查外，建置、測試與預覽目前只支援 Linux x86_64。

## 1. 確認目標與環境

開始寫程式前，要先在「開發工作區」填寫當版優先項目、驗收條件與下一版目標，並選定各層服務的部署環境。決策記錄在專案 Git 的獨立分支，之後的變更也會留下版本。這一步不會登入平台或產生費用。

![確認部署環境：左側依服務層選擇平台，右側填寫當版優先項目、驗收條件與下一版目標，下方列出部署摘要](images/deployment.png)

「雲端規劃」可比較 Render + Vercel、Cloudflare + Render、Google Cloud 與 AWS 四組方案。各項月費由你填寫，系統不查詢即時價格。也可以召集工程、DevOps 與財務一起審查。

## 2. 開發

你可以直接編輯檔案，或選取一段文字交給員工修改。員工的提案存在獨立分支，核對差異並解決衝突後，才會整合到你的版本。

工作區最多 128 個文字檔，每檔 32 KiB。尚不能掛載外部版本庫或開啟終端機。

## 3. 建置與測試

| 專案類型 | 說明 | 範例 |
| --- | --- | --- |
| Python、JavaScript、TypeScript 函式 | 以 `arch.json` 宣告模組、輸入與預期輸出 | [web](../examples/web/arch.json) |
| React 前端 | 即時預覽、互動案例、匯出 Vite 專案 | [frontend](../examples/frontend/arch.json) |
| 通用後端 | 以 `backend.json` 定義資料表與角色權限，產生本機 CRUD API | 由 Studio 建立 |
| 訂單系統 | 顧客下單與門市管理，使用 PostgreSQL，可匯出獨立專案 | [orders](../examples/orders/README.md) |

Node.js 專案需要 Node.js 24，可用 `ARCH_NODE_BIN` 指定路徑。執行期間不會安裝套件，依賴須事先放入專案。本機服務只綁定 `127.0.0.1`，最長執行 10 分鐘。

自動分工目前只能完成固定的登入與待辦範例。任意產品需求的完整自動開發仍在[路線圖](roadmap.md)上。

## 4. 驗收

軟體需要對目前版本通過的測試報告，網站需要首頁與標題，訂單系統需要通過九項服務檢查。程式或部署設定改變後，舊報告失效，必須重測。

驗收紀錄保存 Git 提交、部署設定與測試摘要。驗收不等於發布。

## 5. 送審與發布

「發布中心」預設在本機演練，不連線到外部。遠端操作每一步都要核准。

| 目標 | 支援範圍 |
| --- | --- |
| GitHub、GitLab | 把選取的檔案送到新分支並建立 PR 或 MR |
| Vercel | 發布靜態網站、檢查與回滾 |
| Render | 建立 PostgreSQL 與映像服務、查詢、更新與回復 |
| Cloudflare Pages | 建立專案、查詢與回復，檔案上傳在平台完成 |
| 其他平台 | 產生設定檔草稿，由你自行部署 |

> [!NOTE]
> 遠端操作只以模擬回應測試過，尚未用真實帳戶驗收。首次使用請選擇測試帳戶，並先確認平台費用。

金鑰依專案、環境與平台分開綁定，存放在系統憑證庫：

```sh
./arch-core --bind-cloud-key PROJECT ENV PROVIDER ACCOUNT_ID
./arch-core --bind-release-key PROJECT ENV PROVIDER TARGET
```

Studio 會顯示填好參數的指令。逾時或中斷後，請先到平台核對結果，Core 不會自動重送。
