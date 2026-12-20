# Stage 15 知識圖譜與記憶

[長期設計](../memory.md) · [上下文](../v0.2.0/CONTEXT.md) · [安全邊界](../../SECURITY.md) · [開發指南](../../CONTRIBUTING.md)

這一階段讓 Owner 將驗收過的經驗存入 Core，從關鍵字、來源 ID 或本機向量找到證據，再查看支持與反駁它的資料。Owner 選定來源後，Core 才會將原文放進本機模擬任務。整個檢索流程不呼叫 LLM。

目前由一位本機 Owner 管理總經理的多個專案與對話。[Stage 17](STUDIO.md) 已開放桌面版管理介面。部門與員工派任、自動摘要、信心評分及自動帶入記憶尚未實作。

[Stage 16](BGE-M3.md) 已驗證兩種真實 BGE-M3 匯出，並加入索引進度、補建和切換流程。以下保留 Stage 15 的初始驗收範圍。

## 用一筆經驗驗證流程

依開發指南建置並以一般帳號啟動 `target/debug/arch-core --serve`。在另一個終端機將下列每行 JSON 分別交給一次 `target/debug/arch-core --request` 的標準輸入。以 `project.create` 和 `session.create` 回傳的 ID 代入 P 和 S，再以第一筆發布回傳的 `source_id` 代入 M。每次新寫入需使用新的請求 ID。文字與圖譜查詢不依賴模型設定。

```jsonl
{"v":1,"id":"m1","method":"memory.publish","params":{"project_id":"P","session_id":"S","text":"慢查詢 E102 在資料表 v1 加上複合索引後改善。"}}
{"v":1,"id":"m2","method":"memory.publish","params":{"project_id":"P","session_id":"S","text":"資料表 v2 壓測顯示相同索引降低寫入速度。","links":[{"target_id":"M","relation":"contradicts"}]}}
{"v":1,"id":"m3","method":"memory.search","params":{"project_id":"P","session_id":"S","query":"E102","hops":2,"semantic":false}}
{"v":1,"id":"m4","method":"memory.get","params":{"project_id":"P","session_id":"S","source_id":"M"}}
{"v":1,"id":"m5","method":"run.estimate","params":{"project_id":"P","session_id":"S","profile_id":"mock","prompt":"核對 v1 測試條件","max_output_tokens":128,"context":{"memory_ids":["M"]}}}
{"v":1,"id":"m6","method":"memory.revoke","params":{"project_id":"P","session_id":"S","source_id":"M"}}
```

第三步應得到兩筆 `items`、一條 `contradicts` 關係與 `conflict=true`。第五步只估算輸入，沒有啟動任務。實際試跑時，先確認公司已恢復執行且有可用名額，再於撤銷前以新請求 ID 和同樣參數呼叫 `run.start`。撤銷後再讀原文或重新估算會得到 `memory_denied`。

## 授權、版本與稽核

- `memory.publish` 每次寫入一個非空、最多 1024 UTF-8 位元組的段落。敏感字樣會被拒絕，Owner 仍須檢查內容。選填 `run_id` 只能引用同一對話已完成且未標為 local_only 的工作。Core 不會複製整段對話，也不將完成狀態當成正確性的保證。
- `visibility` 預設為 `session`，只在原對話可見。`project` 允許同專案其他總經理對話讀取。`company` 必須同時傳入 `confirm_company_share=true`，由 Owner 審查並去識別後發布。後兩者都禁止附帶原始工作 ID。任一端專案封存後即停止分享。
- 每次最多連到八個有效來源，限同一專案與相同可見層級。關係可為 `supports`、`contradicts` 或 `related`。修正內容時，以 `supersedes` 指定同一對話與層級的現行來源。新版有新 ID、遞增版本與獨立關係，舊版只能用 `memory.get` 按 ID 查歷史。撤銷新版不會恢復舊版。
- `memory.revoke` 需指定原始專案及對話，封存後仍能撤銷。撤銷阻止後續讀取，不刪除原文、向量或快照。已傳給本機程序的資料無法追回。備份、還原及資料清除需一併保護這些副本。
- `context.memory_ids` 可指定至多四個不重複的現行來源。Core 計入視窗，將 ID、版本與 SHA-256 寫入附件清單。執行及讀取輸入快照會重新驗權。這類工作標為 local_only，排除於後續自動歷史選取。遠端設定會收到 `context_denied`。
- 發布與撤銷沿用交易收據，相同請求 ID 與參數可重送。成功操作留下 `memory.published`、`memory.revoked`、`memory.read` 或 `memory.searched` 事件。收據和事件不含段落原文或查詢文字。Owner 仍可從事件核對相關來源 ID。

## 如何讀取搜尋結果

[資料表](../../crates/adapters/src/memory.sql)以 memory_source 儲存版本、範圍、雜湊與全文欄位，memory_edge 保存有方向的關係。[檢索程式](../../crates/adapters/src/postgres/memory.rs)在文字、向量、每一跳的兩端與輸出前套用 memory_visible。沒有權限讀取的節點不能成為通往其他來源的橋梁。

1. `query` 最多 256 UTF-8 位元組。文字路徑比對 ID、子字串、相鄰漢字對與英數詞。語意路徑使用同模型指紋的 1024 維向量，在可見來源內依餘弦距離精確排序，暫用距離小於 0.6 的門檻。未啟用近似索引。
2. 各取最多 16 筆候選。同一來源的排名分數按 `1 / (60 + 名次)` 相加，精確 ID 優先。`limit` 控制起始節點數，預設 8，範圍 1 至 16。
3. 廣度優先沿雙向展開，保留原始關係方向並去重。`hops` 預設 2，允許 0 至 2。每節點最多八條關係，最多回傳 32 個節點。SQL 單句上限 500 毫秒，檢索交易內的查詢流程上限 1.2 秒。
4. `items` 提供來源 ID、原文、雜湊、版本、時間、`depth` 與 `reasons`（lexical、semantic、graph）。`edges` 保留證據方向。`conflict` 僅表示回傳的關係中有明確反駁。`partial` 表示候選或遍歷達上限。空陣列表示本次沒有找到可見證據。

| semantic | 本次查詢狀態 |
| --- | --- |
| disabled / unconfigured | 指定 semantic=false，或平台及設定不支援 |
| busy / warming | 暫停、資源不足、佇列已滿，或等候 Worker 超過 1.2 秒 |
| worker_unavailable / vector_unavailable | 程序、模型驗證或向量資料庫異常 |
| indexing / ready | 已納入語意查詢，前者仍有可見段落待建向量 |

## 選用本機向量

僅支援 Linux x86_64。先安裝同版本 PostgreSQL 的 pgvector、libseccomp2，以及可信任的 Python 3.11 以上環境，內含 numpy、onnxruntime CPU 和 tokenizers。啟動 Core 前設定以下環境變數。Core 不下載模型，也不向雲端要求 Embedding。

| 變數 | 值 |
| --- | --- |
| ARCH_EMBED_PYTHON | Python 執行檔絕對路徑，可使用虛擬環境 |
| ARCH_BGE_M3_DIR | 可信任的本機目錄絕對路徑，含單檔 model.onnx 及 tokenizer.json |
| ARCH_BGE_M3_SHA256 | 經核驗的模型與分詞器組合指紋，64 位十六進位 |
| ARCH_EMBED_IDLE_SECONDS | 閒置退出秒數，預設 60，限制在 1 至 600 |

先獨立核對檔案來源，再用以下程式計算設定值。指紋只涵蓋這兩個檔案和處理版本，不能驗證供應者身分。

```python
import hashlib, os
from pathlib import Path

def digest(name):
    with (Path(os.environ["ARCH_BGE_M3_DIR"]) / name).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

recipe = "arch-bge-m3-cls-l2-v1:" + digest("model.onnx") + ":" + digest("tokenizer.json")
print(hashlib.sha256(recipe.encode()).hexdigest())
```

[Core](../../crates/adapters/src/postgres/embedding.rs)在發布後或語意查詢時按需啟動一個[獨立程序](../../crates/adapters/src/postgres/embedding.py)。公司需已恢復執行，且 max_active 大於零並通過主機負載檢查。排隊上限八筆工作。每批最多八個同來源對話、同可見層級的段落，查詢另算。啟動最多 90 秒，每個計算工作最多 30 秒。程序異常後至少等待五秒再重啟。

分詞器須有 `<pad>`，模型輸入為 int64 的 input_ids、attention_mask，可含 token_type_ids。輸出 last_hidden_state 形狀為 [批次, 長度, 1024]。取首個 Token 後做 L2 正規化。單段含特殊 Token 超過 1024 時整批失敗，不靜默截斷。Core 驗證批次、數量、維度和向量長度，重新驗權後才寫入 [memory_embedding](../../crates/adapters/src/memory_vector.sql)。每筆來源與模型指紋唯一。缺少的向量可在下一次可見範圍內發布或查詢時補建。

## 驗收範圍

在 Linux 非 root 帳號依開發指南準備 PostgreSQL 16、psycopg 3 與 debug Core。第一支測試不需要 pgvector。第二支需上述向量環境，另裝 onnx 用來建立合成模型。

```sh
cargo build --locked -p arch-core
python3 -B scripts/check_memory.py
python3 -B scripts/check_embeddings.py
```

[記憶測試](../../scripts/check_memory.py)涵蓋繁中查詢、版本、關係衝突、跨專案隔離、撤權、排隊與快照回查、重啟及封存。[向量測試](../../scripts/check_embeddings.py)使用合成查表模型驗證 ONNX Runtime、pgvector、閒置退出、重啟、同維度舊模型隔離、分詞器指紋異常和資料表維度不相容。真實 BGE-M3 的向量一致性、繁中召回率、門檻校準、冷啟動時間和尖峰記憶體均待量測。
