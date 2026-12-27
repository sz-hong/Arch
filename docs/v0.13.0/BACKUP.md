# Stage 46　公司離線備份與還原

用 [arch_backup.py](../../scripts/arch_backup.py) 匯出加密的公司快照，檢查並還原到新的 Arch 目錄。適用於可信任的自有公司。已測 Linux x86_64、同一台主機、新的 HOME 與資料目錄、相同 Core 和 PostgreSQL 16.2。這是實體冷備份。跨主機、跨平台、跨 PostgreSQL 主版本與自動切換仍需另驗。

## 準備

- 使用擁有公司的非 root Linux 帳號。需 Python 3.11 以上、age 1.x、Git 及對應主版本的 pg_controldata。若 PostgreSQL 工具不在 PATH，將 ARCH_PG_BIN 指向其絕對 bin 路徑。
- 在安全位置用 `age-keygen -o recovery.key` 產生專用身分檔。保留輸出的 age1 公鑰。私鑰限本人讀取並獨立保管，遺失時無法解密。正式備份機僅需公鑰。下列指令中的 RECIPIENT、IDENTITY、SHA256 分別代表公鑰、私鑰檔案路徑、匯出端提供的完整摘要。
- 確認當下使用的 HOME 與 XDG_DATA_HOME 正確。暫停公司、檢查待對帳及外部作業、停止專案服務，關閉 Studio，執行 `arch-core --stop` 並等 Core 結束。若未曾用 Stage 46 的 Core 暫停並正常關閉，請先依[舊版冷備份](../v0.1.0/PORTABILITY.md)保留升級前副本。

## 匯出與驗證

在 Repo 根目錄操作。範例的備份檔放在家目錄，請選擇資料目錄外的新檔案。磁碟須容納完整未壓縮資料與少量封裝開銷。

```bash
python3 -B scripts/arch_backup.py preview
python3 -B scripts/arch_backup.py export "$HOME/company.arch" --recipient "$RECIPIENT"
python3 -B scripts/arch_backup.py verify "$HOME/company.arch" --identity "$IDENTITY" --sha256 "$SHA256"
```

1. preview 取得與 Core 相同的獨占鎖，確認受管 PostgreSQL 乾淨關閉及每個專案的 Git 目錄存在，執行 Git fsck 並計算檔案摘要。核對公司 UUID、事件上界、專案、版本、擴充及容量。預覽和匯出各有自己的快照 ID，期間請保持公司停止。
2. export 以 age 串流加密清單及檔案，重新核對來源檔案內容，成功後才建立指定檔名。請把輸出中的 sha256 經可信管道另存。任何知道公鑰的人都能建立加密檔，切勿使用來路不明的檔案和摘要。
3. verify 比對封裝摘要、解密結果、清單路徑、必要項目及每個檔案的 SHA-256。驗證不寫出明文檔，也不會啟動資料庫。仍須定期做完整還原演練。

## 還原與交接

```bash
mkdir -m 700 "$HOME/arch-rehearsal"
python3 -B scripts/arch_backup.py restore "$HOME/company.arch" "$HOME/arch-rehearsal/Arch" --identity "$IDENTITY" --sha256 "$SHA256"
```

目的目錄必須尚未存在，父目錄需屬於本人且其他人無權存取。還原在同一檔案系統的私有暫存目錄驗證，重新檢查資料庫狀態，最後用 Linux RENAME_NOREPLACE 發布目錄。失敗時不覆蓋原公司。中途斷電可能留下包含明文的 .restore-* 暫存目錄，請保護整個磁碟。

確認使用相容的 Core、PostgreSQL 與擴充套件，在來源端停止的情況下，以隔離帳號和目的目錄的父目錄為 XDG_DATA_HOME 啟動 Core。先確認仍為暫停，再核對組織、派任、事件、費用、收據、記憶、Git、專案資料及未完成的外部操作。重新核准需要的端點及憑證。Owner 決定切換後才恢復派工。不要讓兩個副本同時對外執行。離線工具無法撤銷其他主機的存取權。

## 資料與權限

- arch-cold-v1 納入 postgres/ 整個叢集、studio/、database.key、managed-v1 與 backup-inventory.json。保留公司身分及專案 Git 歷史。略過 postgres.log。不支援自訂表空間、連結或其他特殊檔案。清單上限 64 MiB。
- 系統鑰匙圈、IPC 憑證、外部模型與遠端服務不隨檔搬遷。實體副本含資料庫密碼、完整歷史、可能誤存的密鑰與刪除後殘留資料。工具沒有執行秘密掃描，不可作為對外分享格式。
- restore 驗證完原檔後會更新 managed-v1，為每個副本產生獨立的 OS 鑰匙圈服務名稱。原有公司使用舊名稱。切勿自行重建、清空或換回來源標記。手工複製資料目錄會保留來源憑證範圍。
- [測試](../../scripts/check_backup.py)在拋棄式公司演練正常與故障情境。進階可攜性需求仍見[設計與驗收](../v0.1.0/PORTABILITY.md)。
