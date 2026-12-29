# Arch Studio 安裝測試版

這批安裝檔隨附 PostgreSQL 16 與 Git，不接管主機上的其他資料庫。安裝檔未經商業簽署或 Apple 公證，請確認來源與同名 .sha256 校驗檔。請保留系統安全設定。

## 安裝

- Windows 11 x64 需 WebView2 Runtime。使用 Setup.exe 或 MSI 擇一安裝，啟動桌面或開始功能表的 Arch Studio。請使用一般帳號開啟應用程式。
- macOS 13 以上請按晶片選 arm64 或 x86_64。開啟 DMG，將 Arch Studio.app 拖入 Applications，退出磁碟映像後再開啟。

## 更新與移除

請先保存工作並暫停派送，關閉 Studio，停止該帳號的 Core 並完整備份公司資料。既有資料可能升級至 v31，回退需還原升級前的備份。

Windows 請在 PowerShell 執行 `& "$env:ProgramFiles\Arch Studio\arch-core.exe" --stop`，使用相同類型的新版安裝程式升級，或在「已安裝的應用程式」移除。macOS 執行 `"/Applications/Arch Studio.app/Contents/MacOS/arch-core" --stop`，再以 Finder 替換或移除應用程式。移除程式不刪除公司資料、資料庫或系統金鑰圈的內容。

首次試用請建立測試專案，使用 Mock 完成一次任務。真實模型需要另外設定相容端點、憑證及預算。
