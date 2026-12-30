# Arch Studio · Linux x86_64 整合測試版

這是供 Owner 本機試用的除錯建置。未簽署，仍在整合測試中。請以一般使用者執行。建議先用全新的 Linux 使用者帳號，避免沿用現有公司或 IPC。若已有 Arch，先停妥舊 Core、備份原資料及保留對應舊程式。開啟 Studio 會將舊庫升級到 v31，回退需還原完整備份。

需要 x86_64 Linux、glibc 2.39 以上、OpenSSL 3、D-Bus、Python 3.10 以上、/usr/bin/git、PostgreSQL 16 的本機執行工具。桌面另需 GTK 3、WebKitGTK 4.1、可用的圖形桌面及系統金鑰圈。建置環境為 Debian，未在所有發行版驗證。PostgreSQL 預設從 /usr/lib/postgresql/16/bin 尋找。如安裝在其他位置，請設定 ARCH_PG_BIN 為包含 postgres、initdb、pg_ctl 的絕對目錄。

解壓後進入 Arch-Linux 目錄。在終端執行以下命令。

```sh
sha256sum -c SHA256SUMS
python3 arch.py --self-test
python3 arch.py --studio
```

> [!IMPORTANT]
> 移除 Mock 之後的版本，`--self-test` 會因為沒有可用模型而失敗，待自測改用本機合成端點後恢復。已發布的 v0.1.0-alpha.1 不受影響。

自測使用獨立的暫存 HOME、Git 和 PostgreSQL。在 v0.1.0-alpha.1 中，過程使用內建 Mock，建立訂單管理計畫，等待五個節點通過，提交範例菜單並核對九項服務測試。這些設定只屬於測試公司，測試結束會移除，無付費 API 或對外部署。

開啟 Studio 後建立專案、在開發工作區確認版本目標和部署環境。測試訂單案例請選 Cloudflare Pages、Render Web Service、Render Postgres。啟用派送並設定資源限制。任務規劃選擇「訂單管理」，建立計畫。從開發工作區的門市訂單提交菜單，回到計畫執行訂單測試。由 Owner 核對結果。真實模型需另外綁定相容 API 及預算。向量模型、Node.js、外部金鑰等選用依賴未包含在此包內。

關閉視窗後服務可繼續運作。請在已保存工作且沒有進行中的工作時，用以下命令停止目前帳號的 Core。

```sh
python3 arch.py --stop
```

隨附 BUILD.txt 記錄來源提交。請勿分享公司資料目錄、資料庫金鑰、IPC 憑證及登入碼。
