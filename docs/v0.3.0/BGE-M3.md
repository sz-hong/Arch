# Stage 16 本機 BGE-M3 與繁中檢索驗收

[記憶操作](MEMORY.md) · [安全邊界](../../SECURITY.md) · [測試程式](../../scripts/measure_bge_m3.py) · [實測 JSON](bge-m3-linux.json)

建議記憶體有限的 CPU 主機先試 **INT8**。本次兩種精度在十題改寫中各有九題於前三筆命中。INT8 的 Worker 尖峰常駐記憶體約少 64%。預設仍停用向量，未設定時保留文字與圖譜功能。

## 安裝固定版本

使用 Linux x86_64 一般帳號、Python 3.11 以上、libseccomp2、PostgreSQL 16 及相符的 pgvector。模型取自 [Xenova/bge-m3 的固定版本](https://huggingface.co/Xenova/bge-m3/tree/4de13258303883538bd53b696b452bf8099f0858)，是 [BAAI/bge-m3](https://huggingface.co/BAAI/bge-m3) 的第三方單檔 ONNX 匯出。請自行確認來源、授權與使用環境。兩種精度均使用 CPUExecutionProvider。

從 repo 根目錄以專用虛擬環境執行。只有安裝依賴和明確指定 `fetch` 時才需要網路。安裝目錄應由 Owner 私有且位於 repo 外。INT8 約需 585 MB，FP16 約需 1.15 GB，另留資料庫和執行空間。

```sh
python3 -m venv "$HOME/.venvs/arch-bge"
. "$HOME/.venvs/arch-bge/bin/activate"
python -m pip install numpy 'onnxruntime>=1.20,<2' 'tokenizers>=0.21,<0.24'
models="$HOME/.local/share/arch-models/4de13258"
python -B scripts/bge_m3.py fetch int8 "$models/int8"
```

[安裝工具](../../scripts/bge_m3.py)固定版本、長度與各檔 SHA-256，串流下載到同一父目錄的暫存資料夾，驗證通過才改名。已有目的目錄會拒絕覆寫。已安裝時用下列命令離線核對。

```sh
python -B scripts/bge_m3.py verify int8 "$models/int8"
```

檢查輸出的三行 `export`，在要啟動 Core 的 shell 執行。使用 `target/debug/arch-core --serve` 啟動，既有 Core 必須先正常停止才能讀取新設定。不要將環境設定送進對話。Core 只在本機載入權重，啟動 Worker 時會再次核對模型、分詞器和前處理指紋。

| 版本 | Arch 組合指紋 |
| --- | --- |
| INT8 | `618a1b659bb020ec1b3606a6a6ba7cd87ac8b60eb79ff966cf32f6731dab1828` |
| FP16 | `e25149de261fc22db9ad96bf3ae1654e2cf62eee41f1cee9442bcd7a66035e62` |

## 查進度、補建與切換

[Stage 17](STUDIO.md) 另提供 Studio 操作和預設模型間的即時切換。以下兩個方法使用原生 Owner IPC，均要求有效的專案與對話。替換 P、S，將每行分別送入一次 `target/debug/arch-core --request`。第二行示範 INT8，請使用第一行回傳的當前 `model_hash`。

```jsonl
{"v":1,"id":"coverage","method":"memory.index_status","params":{"project_id":"P","session_id":"S"}}
{"v":1,"id":"fill-1","method":"memory.reindex","params":{"project_id":"P","session_id":"S","model_hash":"618a1b659bb020ec1b3606a6a6ba7cd87ac8b60eb79ff966cf32f6731dab1828"}}
```

- `memory.index_status` 只查資料庫，不喚起 Worker。`total`、`indexed`、`missing` 依目前對話可見的有效來源計算，排除舊版、撤權、封存與其他私有資料。`current` 表示全部已有相符指紋的向量，模型檔是否還能載入須以實際搜尋確認。
- `pending` 有缺少的向量，`busy` 表示暫停或資源門檻阻擋。`unconfigured` 表示設定不完整或平台不支援，`vector_unavailable` 表示向量表無法啟用。
- `memory.reindex` 只補缺少的向量。指紋不同回覆 `model_mismatch`，資源不足或信箱已滿回覆 `busy`。成功會寫入收據與 `memory.reindex_requested` 事件。已齊全回覆 `queued=false`。回覆 `queued=true` 表示已排入背景處理，須再次查進度確認完成。
- 相同請求 ID 重送只會取得原收據。中斷或 Worker 失敗後，重新查進度，必要時以新 ID 補建。後續發布及語意查詢也會觸發補建。查詢等待超過 1.2 秒時先回傳文字與圖譜結果，`semantic=warming`，可稍後重查。
- 首次登錄另一個版本時須安裝到另一個目錄，核對指紋，帶新設定重啟 Core。逐一對需要的對話補建。新索引建立期間，搜尋只會使用新指紋下的向量。切回原設定重啟即可重用原索引。舊向量仍占用磁碟並受原權限保護，尚無自動清除。

## 驗收與觀察

下列命令需要已建置的 debug Core。測試另建臨時 HOME 與 PostgreSQL 叢集，使用合成文字。測量本身不連線到模型服務。省略 `--fp16` 可只測 INT8，會略過跨模型與回切測試。

```sh
python -m pip install 'psycopg[binary]>=3,<4'
python -B scripts/bge_m3.py fetch fp16 "$models/fp16"
cargo build --locked -p arch-core
python -B scripts/measure_bge_m3.py --int8 "$models/int8" --fp16 "$models/fp16"
```

本次環境為 Linux x86_64，AMD EPYC 9V74，容器配額兩顆 CPU、8 GiB RAM。使用 PostgreSQL 16.2、pgvector 0.6.2、ONNX Runtime 1.32.0、tokenizers 0.22.2、NumPy 2.5.5。記憶體暫存目錄存放已核對的權重。冷啟動從新程序建立算到 Worker 握手完成，包含雜湊與載入，未測冷磁碟讀取。RSS 使用 Linux /proc 程序統計，不包含 PostgreSQL、暫存檔及其他程序。數字為單次實測，未做多主機壓力測試。

| 指標 | INT8 | FP16 |
| --- | ---: | ---: |
| Worker 冷啟動 | 2.12 秒 | 3.27 秒 |
| Core 補建 20 筆，含啟動與輪詢 | 2.57 秒 | 6.12 秒 |
| Worker 尖峰 RSS | 1128.3 MiB | 3126.1 MiB |
| 閒置退出後 Core RSS | 13.6 MiB | 13.7 MiB |
| 改寫題混合搜尋中位耗時 | 66.0 ms | 134.6 ms |
| 改寫題含兩跳圖譜中位耗時 | 94.8 ms | 170.9 ms |
| 單筆參考與混批向量最低餘弦相似度 | 0.984552 | 1.000000 |

每筆參考向量以相同匯出檔獨立執行無填充單句推理，取首個 Token 後正規化。僅核對分詞、遮罩、池化、批次和資料庫寫回，尚未與原始 PyTorch 模型比對。兩種精度同一段落的最低餘弦相似度為 0.980425。不同精度仍須分開建索引。

### 繁中召回

十個主題各有一筆結論與一筆由作者明確連結的佐證，涵蓋工程、市場、財務與權限。用十個直接關鍵字和十句改寫分別查詢相同資料。每次選前三個起點，完整證據要求結果同時出現正確結論與佐證。圖譜沿支持關係補查，不改變起始排名。

| 題組與方法 | 首筆命中 INT8／FP16 | 前三命中 INT8／FP16 | 完整證據 INT8／FP16 |
| --- | ---: | ---: | ---: |
| 關鍵字，純文字 | 10／10 | 10／10 | 0／0 |
| 關鍵字，混合 | 10／10 | 10／10 | 4／5 |
| 關鍵字，混合加圖譜 | 10／10 | 10／10 | 10／10 |
| 改寫，純文字 | 0／0 | 0／0 | 0／0 |
| 改寫，混合 | 7／7 | 9／9 | 6／6 |
| 改寫，混合加圖譜 | 7／7 | 9／9 | 9／9 |

每個數值的分母都是十題。改寫刻意少用原詞。「客人為什麼不願意繼續付錢？」在兩種精度的前三筆皆未命中訂閱流失分析，圖譜也未能補回。樣本小且關係由人工建立，不能據此推算實際公司資料的召回率或自動建圖能力。

測試另放入其他專案的私有內容、已取代與已撤銷的記憶。未觀察到這些來源出現在結果或新建向量中。切換至 FP16 後需補建全部 20 筆，舊指紋的補建請求遭拒，切回 INT8 可立即沿用原索引。
