# Stage 36　多檔案專案建置

> [Stage 37](WEB.md) 延伸本頁流程，加入 Node.js、TypeScript、本機試修及 Web 預覽。

Owner 可將工作區草稿與已審查的員工分支放進同一批，先在本機執行跨檔案測試。全部通過後，Arch 才建立一個新的 Owner 提交，並保留每個員工分支的來源。也可以單獨測試目前版本。建置、比對、執行預覽與還原不呼叫模型。

本階段支援以 Python 函式接收並回傳 JSON 的專案。技術棧標籤依已提交檔名與副檔名辨識 Python、Node.js、TypeScript、JavaScript、Rust、Go 和 Web。標籤僅供辨識。執行環境只有 python-json-v1，沒有任意 shell、線上套件安裝、常駐伺服器或部署。

## 快速試用

使用非 root 的 Linux x86_64 帳號、受管 PostgreSQL、Git、系統 Python 3 及 libseccomp。恢復公司派送，保留至少一個執行名額。使用合成資料。

1. 新增專案，可先儲存一份 README.md 作為還原點。若希望把測試列為驗收條件，在「任務規劃」建立「建立購物車報價與滿千免運試算」。等五個節點完成核對，進入待驗收。
2. 從「開發工作區」進入「建置與預覽」→「多檔案專案」。按「載入報價範例草稿」，核對新增的四個檔案。若已有任一同名檔案或草稿，此按鈕會隱藏。可點選路徑返回編輯器，修改後再次進入。
3. 在「連結工程計畫」選取計畫，或保留「獨立建置」。展開待提交項目，檢查原文及整合內容。按「測試並提交整批變更」即授權提交列出的所有變更，包括沒有列入測試的文字檔。失敗時保留草稿與 Owner 版本。
4. 空購物車、一般運費及滿千免運三項都通過後，按「執行 run」。範例單價 120、數量 2，小計為 240，運費為 60，合計 300。將單價改為 580，數量維持 2，合計 1,160，運費為零。這是隔離程序實際執行的回傳值。
5. 若有連結計畫，請至「任務規劃」確認建置結果再驗收。可連結具備工程與獨立 QA 派任的產品、定價或研究計畫。只連結經過明確選取的計畫。驗收不會部署或推送到遠端。

![多檔案專案顯示 Python 模組、三項測試與報價試算](images/project.png)

## 換成自己的程式

參考[範例清單](../../examples/quote/arch.json)、[入口](../../examples/quote/src/main.py)、[小計](../../examples/quote/src/pricing.py)與[運費依賴](../../examples/quote/vendor/shipping.py)。在工作區以相對路徑新增檔案，目錄由 Git 路徑建立，可跨多層。專案根目錄的 arch.json 為必要清單。只需一個函式時，可用以下最小範例。

```json
{
  "runtime": "python-json-v1",
  "entry": "main",
  "modules": ["src/main.py"],
  "dependencies": [],
  "tests": [
    {"name": "兩倍", "input": {"n": 3}, "expected": 6}
  ]
}
```

將下列程式放入 src/main.py，建置通過後即可自行調整預覽輸入。

```python
def run(data):
    return data["n"] * 2
```

| 項目 | 合約與上限 |
| --- | --- |
| 模組 | 入口為 modules 中某一個檔案的簡名。簡名不含目錄和 .py，限英文字母開頭，後接英數或底線，最多 64 字元，跨目錄不得重名。僅支援宣告模組間的絕對匯入。 |
| 依賴 | 將純 Python 依賴存入 vendor/，逐個宣告 path 和 sha256。先審查來源，再以 sha256sum 核對該檔 UTF-8 的精確位元組，包含換行。每次建置與預覽都重驗並裝入隔離程序記憶體。無版本解析、安裝腳本、原生擴充或網路下載。 |
| 容量 | 工作區上限 128 個文字檔，每檔 32 KiB。一批至多變更 24 個路徑，新內容合計 128 KiB。主模組和依賴合計最多 24 個，連同清單合計 128 KiB。另受 IPC 及隔離程序輸入上限約束。 |
| 測試 | 1 至 16 個案例，名稱不重複，最多 96 UTF-8 位元組。每個案例傳一份 JSON 給 run。一次建置共用同一個程序和模組狀態，預期答案留在 Core 逐項比對。 |
| 隔離 | 共用[產品測試隔離](../v0.6.0/BUILD.md)，上限 1.2 秒、CPU 1 秒、位址空間 96 MiB、總回覆 16 KiB。預覽接受最多 8 KiB 的 JSON 文字，每次另啟程序。 |
| 診斷 | 檢查缺少模組、清單格式、依賴雜湊和衝突標記。編譯或執行錯誤顯示可取得的模組與行號。測試只涵蓋所列案例，無法證明其他檔案或輸入的正確性與安全性。 |

## 跨檔案修改與還原

透過[工作區](../v0.6.0/WORKSPACE.md)選取程式片段，按原有流程核准員工修改，回覆後建立分支。若要測試兩個互相依賴的改動，先保留兩個分支，至「多檔案專案」分別勾選。例如將 pricing.py 內的 subtotal 更名為 calculate，同時更新 main.py 的匯入及呼叫。只修改其中一處會失敗。

- 同一路徑一次只採用一份草稿或一個員工分支。每個員工分支依原始版本、現有版本與候選做三方合併。展開修改項目可手動處理衝突。批次不接受員工提案直接取代 arch.json 或 vendor/ 依賴。移除檔案由 Owner 操作，重新命名可將舊路徑移除並在同批加入新路徑。
- 專案草稿在本次 Studio 工作階段保留。離開多檔案頁面會清除勾選的分支、臨時衝突編輯及移除設定。若原文或基準已變更，應先重新整理再核對。進行中或失敗待處理的 [Stage 35 工程交付](DEVELOPMENT.md)須先完成或取消。
- 沒有待提交變更時，可從近期歷史選取舊 Owner 版本，按「比較還原內容」。核對會新增、修改與移除的檔案，再按「確認還原整個專案」。還原會以舊樹建立新提交，保留原有歷史與費用，不重新開放已整合的員工分支。待驗收計畫須重新連結並測試，已結案紀錄保留原驗收證據。

![還原前的逐路徑變更清單與確認動作](images/restore.png)

## 本機協議與儲存

- workspace.status 新增 stacks、products.bundle_plans 及 products.project_report。舊版單項報告與工程批次仍使用原有欄位。
- build.project 接受 project_id、head、changes 和可選的 plan。plan 含 plan_id 和 revision。空工作區以空字串表示 head。空 changes 僅重測現有版本。變更包含 path、original、content。新檔 original 為 null，移除須明列 remove 為 true 且 content 為空字串。員工分支另傳 proposal，其 task_id 和 review_hash 來自 workspace.review。
- Core 在執行前後檢查基準、派任和計畫版次。候選未通過只記錄收據與 build.checked 事件。現有版本的重測與成功提交才產生持久報告。結果內的 module 與 tests.index 均從零起算，模組順序為 modules 後接 dependencies。
- build.run 接受 project_id、head、report_id 及 JSON 字串 input。只有目前提交的最新通過報告且模組摘要相符才能預覽。回傳 value 不寫入建置報告。
- workspace.compare 接受 project_id、head、target，限同一專案的 Owner 版本。workspace.restore 送回預覽的 request 和 approval，成功記錄 workspace.restored。
- schema v20 的 [ws_inclusion 與 ws_merged](../../crates/adapters/src/bundle.sql)保留多個來源分支與整合版本的關係。product_check 增加 project 類別。Git 物件在資料庫交易外寫入，以已提交的版本登記決定可見性。升級前請停妥 Core，[備份整個 Arch 資料目錄](../v0.1.0/PORTABILITY.md)，降版須還原同一時間點的完整備份。

[開發與測試](../../CONTRIBUTING.md) · [安全邊界](../../SECURITY.md)
