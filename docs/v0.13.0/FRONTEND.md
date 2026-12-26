# Stage 38　React 前端工作台與 Vite 專案匯出

Owner 可在 Arch Studio 試用 React 元件、調整 TSX 及 CSS、重播點擊流程、下載 PNG，並將已通過測試的版本匯出為獨立的 Vite 專案。預覽、測試和入口試修都使用本機規則，不呼叫模型。正式驗收仍由 Owner 決定。

![咖啡店點餐網站與三個瀏覽器檢查的截圖](images/frontend.png)

## 先試一次完整流程

1. 依[開發環境](../../CONTRIBUTING.md)建置並啟動 Core 和 Studio。使用非 root 的 Linux x86_64、Node.js 24、libseccomp、受管 PostgreSQL 及 Git。恢復公司派送並保留執行名額。請使用合成資料。
2. 在沒有同名檔案的新專案進入「開發工作區」→「建置與預覽」→「多檔案專案」。按「載入 React 範例草稿」，再按「開啟前端工作台」。這時尚未提交任何檔案。
3. 加入燕麥拿鐵和靜岡抹茶，按「購物袋 · 2」查看合計 250 元。清空後應顯示「還沒有選擇飲品」。工具列可重設畫面、切換手機寬度或擷取 PNG。
4. 切換「即時編輯」，修改 src/App.tsx 的「今日特選」。停筆 350 毫秒後以草稿重新渲染，互動回到初始狀態。切換回「瀏覽器驗收」並執行案例。若改了標題，首個文字檢查應失敗。將標題復原後重試。
5. 返回專案，核對所有變更。可選擇連結待驗收的工程計畫。按「測試並提交整批變更」，全部案例通過才新增一個 Git 提交。建置涵蓋清單內模組，提交還包括同一批中列出的其他變更。
6. 重新進入工作台，執行三個案例。點擊縮圖下載當次 PNG。切換寬度、變更草稿或離開工作台會清除截圖。可從核准版本按「匯出 Vite ZIP」。

![手機寬度與即時編輯](images/frontend-mobile.png)

## 專案格式

詳見[清單](../../examples/frontend/arch.json)、[入口](../../examples/frontend/src/App.tsx)、[飲品卡片](../../examples/frontend/src/Drink.tsx)、[資料](../../examples/frontend/src/menu.ts)與[樣式](../../examples/frontend/src/theme.css)。最小專案只需兩個檔案。

**arch.json**
```json
{
  "runtime": "react-vite-v1",
  "entry": "App",
  "modules": ["src/App.tsx"],
  "npm": {"react": "19.3.1"},
  "dependencies": [],
  "tests": [
    {"name": "累計", "input": ["add", "add"], "expected": "數量 2"}
  ]
}
```

**src/App.tsx**
```tsx
import { useState } from "react"

export default function App() {
  const [count, set] = useState(0)
  return <button data-action="add" onClick={() => set(count + 1)}>數量 {count}</button>
}
```

- entry 是預設匯出的元件所在模組簡名。最多 24 個同層 src/*.tsx 或 src/*.ts 檔案。檔名以英文字母開頭，主檔名最多 64 個英數或底線。匯入使用 `./Drink` 這類相對簡名。以元件狀態切換頁面，沒有 URL 路由。
- npm 只接受 react 19.3.1 和選用的 clsx 2.1.1。由 Arch 的 pnpm 鎖檔和快取提供，執行中不下載、不解析版本範圍、不執行安裝腳本。dependencies 保留空陣列。可選用 style 指向一個同層 CSS 檔案，可使用 @media。禁止外部資源、匯入、跳脫、註解與標記。
- 支援同步函式元件、狀態、文字、常用語意標籤、className 與具名按鈕。每個可點擊按鈕須提供唯一 data-action 和無參數 onClick。動作名稱以英文字母開頭，限 48 個英數、底線或連字號。DOM API、任意事件、網路、持久儲存及非同步副作用不在支援範圍。
- tests 提供 1 至 16 個案例。input 為最多 32 個動作的陣列，expected 是結尾畫面應包含的非空文字。建置和 Studio 各自檢查。Core 比對隔離輸出的文字，Studio 在預覽中依序點擊按鈕，確認最後的可見文字和水平溢出，並以 DOM 和樣式重建 PNG。截圖可供人工檢查，未執行像素比對。瀏覽器檢查不會寫入建置報告或代替計畫驗收。
- 建置遇到執行錯誤時，可對唯一的 `export function App(` 試加 default，沿用[入口試修](WEB.md)的時間限制和重測條件。僅在全部案例通過時提供「套用已驗證修復」。Owner 核對變更再提交。

## 執行和隔離

1. Arch 自身的 Vite 建置將 React、React Reconciler、Sucrase 與 clsx 打包成 [renderer.js](../../apps/studio/frontend/renderer.js)。Core 使用受信任的封裝檔。專案不提供 Vite 設定、外掛或伺服器。
2. [Stage 37 的 Node 隔離程序](WEB.md)在套用 seccomp 後才處理專案輸入。Sucrase 移除型別並轉譯 JSX，React 自訂渲染器產生資料樹。每次預覽以新程序重播動作，避免跨專案共享狀態。每個案例有自己的 React 根，建置時模組在同一程序中載入，請勿依賴模組全域可變資料。每次建置輸出至多 128 KiB，單個畫面最多 32 KiB，樹深上限 24。
3. Core 重查基準版本、公司狀態、專案及員工分支，檢查節點與屬性。Studio 以受限 DOM API 畫入禁用腳本的 iframe。只有畫面資料與通過篩選的 CSS 送往預覽。操作不開啟監聽埠。
4. 工作台的自動重建會丟棄舊版回覆，不保留 React Fast Refresh 的元件狀態。工作台內不執行 tsc，也不保證 ReactDOM 與隔離畫面完全相同。

## 協議與資料

`frontend.preview` 接受 build 及 actions。build 沿用 build.project 的 project_id、head、changes，不可連結 plan。成功回傳 tree、css 及 sha256。請求重新驗證基準與提案，預覽草稿不提交、不寫入收據或驗收證據。正式建置使用 build.project，報告的 suite 為 react-vite-v1，沿用 build.checked 監察事件、重試收據與計畫版本檢查。React 專案不接受 build.run 或 web.start。

升級前停妥 Core 並[備份整個 Arch 資料目錄](../v0.1.0/PORTABILITY.md)。啟動交易將 schema v1 至 v21 升至 v22。沿用 product_check，不新增截圖或專案執行程序資料表。回退須還原升級前的備份。

## 匯出和驗收界線

「匯出 Vite ZIP」只在目前 Owner 版有最新通過的專案報告且沒有候選變更時提供。下載前再核對提交和報告。壓縮檔包含清單、宣告的程式與樣式、固定 HTML、ReactDOM 入口、TypeScript 設定、套件清單與 README。未附 node_modules、轉移相依鎖檔、金鑰、截圖或 Git 歷史。下載由 Studio 端處理，無額外 Core 匯出事件。

**解壓後執行的程式具有一般前端專案的權限。** 請先審查所有程式碼和依賴。核准後可用 Node.js 24 及 npm install --ignore-scripts 安裝，再以 npm run dev 開啟本機 Vite，或 npm run build 產生 dist。安裝可能連網。範例驗證使用現有鎖定依賴離線建置，沒有部署或對外分享。
