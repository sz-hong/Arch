# 備份與還原

[文件索引](README.md) · [備份工具](../scripts/arch_backup.py)

**升級 Arch 前務必備份。** 新版可能升級資料庫格式，舊版 Core 無法開啟升級後的資料。要退回舊版，只能還原升級前的備份。

## 停止服務

1. 在 Studio 暫停公司，確認沒有待對帳或進行中的外部操作。
2. 在「設定 → 工作區設定」按「結束 Arch」，等視窗自動關閉。

## 手動備份

Core 停止後，複製整個 Arch 資料目錄。Linux 預設在 `~/.local/share/Arch`。目錄中的 `postgres/`、`studio/`、`database.key` 與 `managed-v1` 必須一起保留，只備份資料庫不足以還原。

「專案資料夾」連接的資料夾與 `Arch-workspaces/` 內的工作區不包含在備份中，請自行保存。還原後找不到的工作區會標示「找不到檔案」，可以直接刪除。

副本未加密，內含完整對話與資料庫密碼，請妥善保管。

## 加密備份（Linux）

工具會檢查資料庫與 Git，再以 [age](https://github.com/FiloSottile/age) 加密成單一檔案。需要 Python 3.11 以上、age 1.x、Git 與 PostgreSQL 16 的 `pg_controldata`，並使用一般帳號執行。

先產生金鑰。私鑰遺失就無法還原，請與備份分開存放。

```sh
age-keygen -o recovery.key
```

設定 `RECIPIENT`（畫面顯示的公鑰）與 `IDENTITY`（私鑰路徑），從版本庫根目錄匯出：

```sh
python3 -B scripts/arch_backup.py preview
python3 -B scripts/arch_backup.py export "$HOME/company.arch" --recipient "$RECIPIENT"
```

把輸出的 `sha256` 存為 `SHA256`，再驗證檔案：

```sh
python3 -B scripts/arch_backup.py verify "$HOME/company.arch" --identity "$IDENTITY" --sha256 "$SHA256"
```

## 還原

目的目錄必須尚未存在，上層目錄只能由你存取。

```sh
mkdir -m 700 "$HOME/arch-rehearsal"
python3 -B scripts/arch_backup.py restore "$HOME/company.arch" "$HOME/arch-rehearsal/Arch" --identity "$IDENTITY" --sha256 "$SHA256"
```

把 `XDG_DATA_HOME` 設為 `$HOME/arch-rehearsal` 後啟動 Core。還原的公司會維持暫停。確認專案、費用與 Git 紀錄無誤後再恢復，並避免兩份副本同時工作。

API 金鑰不包含在備份內，還原後需要重新輸入。

## 限制

已驗證同一台 Linux 主機上的異目錄還原。跨主機、跨平台與跨 PostgreSQL 主版本的還原尚未驗證。
