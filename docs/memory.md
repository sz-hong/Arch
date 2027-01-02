# 記憶

[文件索引](README.md) · [BGE-M3 安裝工具](../scripts/bge_m3.py)

公司知識保存在 PostgreSQL，可用文字搜尋，也能沿著證據關係查找。向量檢索是選配，不啟用時其他功能照常運作。

## 發布與可見範圍

每則記憶最多 1,024 bytes，來源可以是已完成的工作或 Owner 輸入的文字。

| 範圍 | 誰能讀 |
| --- | --- |
| 對話 | 只有原對話（預設） |
| 部門 | 同專案、同部門的員工 |
| 專案 | 該專案的對話 |
| 公司 | 所有專案，須逐則確認已去識別 |

主管職務不會擴大可見範圍。更新內容時發布新版本並指向舊版。撤銷後會立即停止檢索，但原始紀錄與備份仍保留該內容。

外部 Agent 可以在工作中建議記住一項發現。你按下「加入部門記憶」前，它不會成為記憶。同專案的其他外部 Agent 若有 `history_search`，仍可查到這項建議與退回理由。

## 檢索

1. 先依授權過濾，再搜尋。
2. 合併文字與向量（若啟用）的結果。
3. 沿「支持」、「矛盾」與「相關」關係最多走兩步，回傳最多 32 個節點。

每筆結果都附上來源與版本。記憶不能授予工具權限。目前可以搜尋與閱讀記憶，但還不能附加到 Arch 送往外部模型的工作。外部 Agent 可用 `memory_search` 讀取所屬員工看得到的記憶。

## 啟用本機向量

使用 [BGE-M3](https://huggingface.co/BAAI/bge-m3) 在 CPU 上計算，內容不離開本機。需要 Linux x86_64、Python 3.11 以上、libseccomp2，以及 PostgreSQL 16 的 pgvector。

```sh
python3 -m venv "$HOME/.venvs/arch-bge"
. "$HOME/.venvs/arch-bge/bin/activate"
python -m pip install numpy 'onnxruntime>=1.20,<2' 'tokenizers>=0.21,<0.24'
models="$HOME/.local/share/arch-models/4de13258"
python -B scripts/bge_m3.py fetch int8 "$models/int8"
```

只有 `fetch` 會下載檔案。完成後在啟動 Core 的終端機執行畫面輸出的三行 `export`，再停止並重新啟動 Core。之後可用 `verify` 離線核對檔案：

```sh
python -B scripts/bge_m3.py verify int8 "$models/int8"
```

| 精度 | 下載大小 | 記憶體尖峰 | 十題繁中改寫，前三筆命中 |
| --- | --- | --- | --- |
| INT8（建議） | 585 MB | 1,128 MiB | 9／10 |
| FP16 | 1.15 GB | 3,126 MiB | 9／10 |

這是小規模的單機測試，不代表大型知識庫的準確度。

Worker 在需要時啟動，閒置 60 秒後釋放記憶體，可用 `ARCH_EMBED_IDLE_SECONDS` 調整。更換模型後，在「知識與記憶」選擇新模型並補建索引。舊索引會保留，可切換回去。
