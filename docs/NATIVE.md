# Arch Studio 桌面測試版

請先確認下載包的作業系統及 CPU。Windows 支援 x64，Mac 的「關於這台 Mac」顯示 Apple 晶片請選 arm64，Intel 請選 x86_64。這是開發測試版，Windows 未簽署，macOS 僅本機簽署，沒有 Apple 公證。若系統或組織政策禁止執行，請保留安全設定。

## 開啟前

使用一般使用者帳號。建議使用新的測試帳號。已有 Arch 時請先停止舊版 Core 並完整備份資料。舊庫可能升級到 v31，降級須還原舊版備份。請勿刪除資料庫或將密鑰傳給他人。

### Windows 11 x64

1. 安裝 [Git for Windows](https://git-scm.com/download/win)、[PostgreSQL 16](https://www.postgresql.org/download/windows/) 的伺服器與命令列工具，以及 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)。使用預設位置 `C:\Program Files\Git` 和 `C:\Program Files\PostgreSQL\16`。
2. 在 PowerShell 執行 `Get-FileHash .\Arch-Windows-x86_64.zip -Algorithm SHA256`，與同名 .sha256 比對。
3. 完整解壓，進入 Arch Studio 資料夾，保留兩個 exe 在一起。雙擊 **arch-desktop.exe**。
4. 關閉視窗後如需停止服務，確認工作已儲存，再從該資料夾執行 `.\arch-core.exe --stop`。

### macOS 13 以上

1. 使用 [Homebrew](https://brew.sh/) 執行 `brew install git postgresql@16`。也可使用 Apple 的 Command Line Tools 和安裝於 /Library/PostgreSQL/16 的 PostgreSQL。
2. 在下載目錄執行 `shasum -a 256 -c Arch-macOS-arm64.zip.sha256`。Intel 請替換為對應檔名。
3. 使用 Finder 完整解壓。將 **Arch Studio.app** 拖到「應用程式」並開啟。
4. 確認工作已儲存後，如需停止背景服務，執行 `"/Applications/Arch Studio.app/Contents/MacOS/arch-core" --stop`。

## 首次使用

Arch 會建立獨立的本機資料庫，不需提供既有 PostgreSQL 密碼。若安裝位置不同，可從終端機設定 ARCH_PG_BIN 指向含 initdb、pg_ctl 與 postgres 的絕對目錄，再從該終端機執行桌面主程式。首次開啟後，依「首次設定」畫面完成模型、API 金鑰、預算與專案。無法啟動時，畫面會說明原因。模型端點須使用 HTTPS，並相容 OpenAI Chat Completions 或 Responses。

此版不含 PostgreSQL 或 Git。Linux 專用的沙箱、內嵌向量運算與備份腳本未移植到這兩個平台。原生建置測試只確認 Core、資料庫與專案 Git 可以運作。模型與任務流程、桌面視窗、系統金鑰圈、升級及雲端整合另需驗收。
