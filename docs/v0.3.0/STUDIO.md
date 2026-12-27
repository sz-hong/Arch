# Stage 17 Studio 知識與記憶

[記憶與權限](MEMORY.md) · [BGE-M3 安裝](BGE-M3.md) · [安全邊界](../../SECURITY.md) · [開發指南](../../CONTRIBUTING.md)

在桌面版 Studio 選擇未封存的專案與總經理對話，從左側開啟「知識與記憶」。上方顯示目前專案與對話。瀏覽器版離線示範不連接 Core，因此停用這個入口。以下為建置後的 Studio 透過 Chromium 測試橋接操作本機 Core 的畫面，資料和模型均為合成測試用。

## 查詢及管理知識

![知識庫與直接證據圖譜](images/studio-memory.png)

1. 未搜尋時，清單依發布時間由新到舊排列，每頁 20 筆。可篩選對話私有、專案共用或全公司。輸入文字或來源 ID 按 Enter 搜尋，最多顯示 16 筆起點。取消勾選「語意搜尋」即可只查文字。模型尚未就緒或不可用時，清單會說明降級狀態。
2. 選擇記憶後檢查原文、版本與發布時間。展開「來源與完整性」可查來源 ID、雜湊及選填的任務 ID。點擊「查看舊版」可沿版本鏈回查，舊版不能引用。
3. 按「新增記憶」寫下一筆已審查的經驗，預設限原對話。只有對話私有記憶能連結同一對話已完成且未限制於本機的任務。全公司共用每次發布都須再次確認去識別。
4. 按「新增關聯」發表一筆支持、反駁或關聯目前來源的新記憶。新記憶沿用相同範圍。圖譜顯示一跳，最多八條直接關係。沿箭頭判讀方向，選取另一節點可繼續追查。反駁關係會觸發「證據衝突」，未標示衝突不能證明所有資料一致。
5. 編輯會發布新版並取代舊版，既有關係留在原版本。撤銷需二次確認，既有向量和輸入快照不會從磁碟抹除，後續讀取仍受撤權檢查。只有發布時的原對話可編輯及撤銷。其他專案看到的公司共用記憶可以引用，不能在該專案直接加邊。

### 引用到下一次本機任務

使用 Mock 或計費模擬時，可逐筆按「引用到對話」，至多四筆。關閉視窗後，輸入框上方列出來源 ID 的前八碼，可個別移除。送出後可在執行檢視的「輸入快照」核對原文。引用不會自動延續到後續任務。切換對話或模型會清除待送引用，選擇遠端模型後無法新增引用。

Studio 會在關閉管理中心後重新讀取已開啟的快照。其他客戶端撤權時，已顯示的文字沒有即時推送清除機制。重新整理清單或再次開啟快照可取得最新狀態。Core 在估算、執行與回查時均會核對授權。

## 管理模型與索引

![索引進度、記憶體用量與模型切換](images/studio-index.png)

「模型與索引」每 2.5 秒讀取一次狀態。索引進度只計算目前對話可見的現行記憶。Worker 的運算狀態、常駐記憶體及本次尖峰則屬全公司共用程序。程序停止或無法量測時，記憶體欄顯示「—」。讀取狀態不會載入模型。

- 依 [Stage 16](BGE-M3.md) 核對本機模型，啟動 Core 前設定 ARCH_EMBED_PYTHON、ARCH_BGE_M3_DIR、ARCH_BGE_M3_SHA256。可選填 ARCH_BGE_M3_ALT_DIR 和 ARCH_BGE_M3_ALT_SHA256，加入第二個已核對、指紋不同的模型。兩者共用同一個 Python 環境。首次設定或更改這些路徑需要重啟 Core。
- 模型清單只列出 Core 提供的選項。可停用語意搜尋，或選擇模型及 1 至 600 秒的閒置退出時間。勾選「確認變更全公司設定」再套用。此變更影響所有專案，僅在本次 Core 執行期間有效。重啟後回到環境設定。
- 套用設定會讓舊 Worker 退出，丟棄舊設定下排隊的工作。若查詢收到降級結果可稍後重查。需要補建時，在已恢復派工並有資源的情況下按「補建缺少的向量」，觀察進度直到索引齊全。切回原模型可沿用符合指紋的向量。

## 本機 IPC 增量

下例每行各為一個請求。P 和 S 代入真實專案與對話 ID。最後一行會停用全公司的語意搜尋，僅供需要此操作時使用。

```jsonl
{"v":1,"id":"list-17","method":"memory.list","params":{"project_id":"P","session_id":"S","visibility":"project"}}
{"v":1,"id":"index-17","method":"memory.index_status","params":{"project_id":"P","session_id":"S"}}
{"v":1,"id":"off-17","method":"memory.configure","params":{"project_id":"P","session_id":"S","model_hash":"off","idle_seconds":60,"confirm_company":true}}
```

| 方法 | 契約 |
| --- | --- |
| memory.list | 回傳 items 和 next_cursor。以 cursor 續頁時須沿用範圍，失效或不可見的游標不回傳資料。成功寫入 memory.listed 事件，只記錄範圍和來源 ID。 |
| memory.search、memory.list | 可選 visibility，取 session、project 或 company。文字與向量排名前套用篩選。來源中的 can_manage、can_link 供介面決定是否顯示操作，Core 仍獨立驗權。 |
| memory.index_status | 已設定且向量表可用時回傳 worker，包含 profiles、idle_seconds、state、rss_kib 和 peak_kib。停用時覆蓋狀態為 disabled。 |
| memory.configure | 指定已登錄的 model_hash 或 off、idle_seconds、confirm_company=true。交易提交收據與 memory.configured 事件後才套用。重送相同請求 ID 僅取得原收據。 |

## 驗收範圍

[Studio 測試](../../scripts/check_memory_studio.py)使用真實 Core、PostgreSQL、pgvector 和兩個合成 ONNX 設定。涵蓋三種可見範圍、關係方向與衝突、舊版、跨專案唯讀、本機引用、切換遠端模型清除引用、撤權後快照重查、索引補建、模型切換，以及 720 與 390 像素寬度檢查。[Worker 測試](../../scripts/check_embeddings.py)另涵蓋運算中停用與原指紋重新啟用。Tauri 命令限制由 Rust 測試獨立驗證。原生桌面視窗、跨平台封裝及真實大模型運算中切換尚待驗收。
