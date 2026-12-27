# Stage 37　多語言執行與本機 Web 預覽

> 要開發 React 元件、即時編輯或匯出 Vite 專案，請見 [Stage 38 前端工作台](FRONTEND.md)。

Owner 可以在 Studio 試用已通過測試的專案。表單請求會實際執行該版程式。建置、試修和預覽都在本機完成，不會呼叫模型。這一版適合試算工具、資料轉換和其他無狀態的 JSON 函式。

## 試用訂單網站

沿用[多檔案專案](PROJECTS.md)的非 root Linux x86_64、受管 PostgreSQL、Git 與 libseccomp 環境。建置 Core 需要 C 編譯器及 libseccomp.so.2。JS 與 TS 另需 Node.js 24、可用的 /proc、memfd、close_range 和 seccomp 跨執行緒同步。依[開發說明](../../CONTRIBUTING.md)準備環境。請使用合成資料。

1. 在空白專案選「開發工作區」→「建置與預覽」→「多檔案專案」→「載入 Web 範例草稿」。已有同名檔案時不提供載入按鈕。
2. 核對[專案清單](../../examples/web/arch.json)、[入口](../../examples/web/src/main.ts)及[運費模組](../../examples/web/vendor/delivery.ts)。可使用獨立建置，也可以連結待驗收的工程計畫。按「測試並提交整批變更」會提交所有列出的變更，請先檢查其他草稿。
3. 三個案例通過後，按「開啟 Web 預覽」→「啟動服務」。商品單價 320 元，買 2 件時小計 640 元，加運費 60 元，應付 700 元。改成 4 件後滿千免運，應付 1,280 元。
4. 切換手機寬度，輸入 `logs` 查看最近的執行結果。完成後按「停止服務」或輸入 `stop`。離開畫面仍會在背景提供服務，最長十分鐘。若更新版本，重新建置並啟動預覽。

![Studio 在桌面寬度執行 TypeScript 訂單試算](images/web.png)

## 程式與依賴

| arch.json 的 runtime | 檔案 | 同步入口與匯入 |
| --- | --- | --- |
| python-json-v1 | .py | `def run(data)`，沿用 Stage 36 的模組簡名 |
| node-json-v1 | .js | `exports.run = data => data.n * 2`，以 `require("delivery")` 匯入已宣告的模組 |
| typescript-json-v1 | .ts | 同上，可加可移除的型別註記。Node 移除型別後執行，不執行 tsc 型別檢查 |

每案使用單一 runtime，entry 填檔名去掉副檔名後的簡名。模組和依賴合計最多 24 個，簡名不得重複。依賴放入 vendor/，以 sha256sum 核對實際檔案位元組，將相對路徑和雜湊寫入 dependencies。啟動時重驗清單與原始碼，快取在該預覽的記憶體中，每次呼叫以新程序載入。沒有套件庫下載、npm 或 pip 安裝、生命週期腳本、原生擴充、Node 內建模組、ESM 或非同步入口。

tests 指定 1 至 16 組名稱、輸入及預期 JSON。Core 只將模組及輸入交給程序，再自行比對答案。請使用可精確表示的數字。測試在同一個程序依序執行，網頁每次提交都從新程序開始，請避免依賴前次呼叫的狀態。

可省略 web，此時顯示 JSON 物件輸入框。需要表單時指定 title、description、submit 和 1 至 12 個 fields。欄位提供 key、label、value。key 以英文字母開頭，限英數與底線，最長 48 字元且不可重複。value 使用數字或字串決定輸入型別。可用 highlight 指定要置底強調的回傳欄位。平面數值與字串物件以明細呈現，其他結果顯示 JSON。畫面由 Core 提供固定模板，不載入專案 HTML、CSS 或瀏覽器腳本。

## 建置失敗時

可以先把範例的 `exports.run` 改成 `exports.Run`。執行階段出錯時，Core 最多試修一次。讀取工作區、首次執行及試修合計超過 2.4 秒時會放棄試修，保留原始失敗報告。在記憶體內更正入口中唯一匹配的名稱，再跑全部案例。規則涵蓋 Python 的 Run、main，以及 JS 或 TS 的 exports.Run、exports.main、module.export.run。語法錯誤、逾時或答案錯誤不觸發這項試修。

全部通過才回傳 repair 的 index、from、to、verified。失敗批次仍未提交。由 Owner「套用已驗證修復」產生候選變更，檢查差異後再測試提交。規則不修改預期答案或依賴，也不授權付費修復。

## 服務與終端機

![手機寬度預覽、受控終端機和 HTTP 紀錄](images/terminal.png)

終端機只支援 `start`、`stop`、`status`、`logs`、`clear`、`help`。狀態與紀錄取自 Studio 最近同步的服務資料。clear 只清除終端機顯示。沒有主機 Shell 或部署功能。

| Owner IPC | 參數 | 行為 |
| --- | --- | --- |
| web.start | project_id、head、report_id | 核對當前 Owner 提交、最近通過的專案報告與內容雜湊。同版重試沿用已啟動的服務，不延長時間 |
| web.status | project_id | 未啟動時回傳 running 為 false。執行中提供 session_id、head、report_id、url、runtime、modules、dependencies、remaining 秒數與 logs |
| web.stop | project_id、session_id | 只終止指定專案的當次服務。識別碼失效時回傳 web_stale |

每案一個服務，Core 最多四個，每個最多同時處理四條連線。實際執行共用建置名額，忙碌時回傳 HTTP 429。服務綁定 127.0.0.1 隨機埠，帶隨機路徑的完整網址等同試用權限，請勿分享。只接受該路徑的 GET 首頁、app.js、config，以及同源 POST run。POST 限 application/json、最多 8 KiB 的 JSON 物件。成功回傳 value，執行失敗回傳 422。每次執行前後均重查版本和資格。

每個 Node 子程序的 CPU 時間上限為 1 秒，執行期限 1.2 秒，V8 老生代上限 48 MiB，虛擬位址空間 2 GiB。Core 約每 25 毫秒取樣 RSS，觀察到超過 128 MiB 即終止，短暫峰值可能超過門檻。子程序輸入含程式碼最多 256 KiB，輸出最多 16 KiB。程式不可寫入磁碟或自行連網。隔離環境不可用時拒絕執行。

公司暫停、調整執行限制或封存專案會中斷所有預覽。個別專案版本、報告或資格失效時該預覽停止。Core 重啟後須重新啟動。監察事件 build.web_started、build.web_stopped 記錄服務識別碼、版本、報告、執行環境與原因。異常退出可能沒有停止事件。最近 16 次執行只在記憶體保留狀態碼與耗時。服務網址與試用內容不寫入事件或收據。

## 升級

先停妥 Core，[備份整個 Arch 資料目錄](../v0.1.0/PORTABILITY.md)。啟動時將 schema v1 至 v20 升至 v21，沿用 product_check 報告的 suite 區分執行環境，沒有新增常駐服務資料表。舊 Core 拒絕開啟新版資料，回退請還原升級前的完整備份。
