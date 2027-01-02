# Arch Studio 安裝測試版

> 這些安裝檔尚未發布。目前可下載的版本請看 [GitHub Releases](https://github.com/sz-hong/Arch/releases)。

這批安裝檔隨附 PostgreSQL 16 與 Git，不接管主機上的其他資料庫。安裝檔未經商業簽署或 Apple 公證，請確認來源與同名 .sha256 校驗檔。請保留系統安全設定。

## 安裝

- Windows 11 x64 需 WebView2 Runtime。使用 Setup.exe 或 MSI 擇一安裝，啟動桌面或開始功能表的 Arch Studio。請使用一般帳號開啟應用程式。
- macOS 13 以上請按晶片選 arm64 或 x86_64。開啟 DMG，將 Arch Studio.app 拖入 Applications，退出磁碟映像後再開啟。

## 更新與移除

1. 保存工作，在「設定 → 工作區設定」按「結束 Arch」，等視窗自動關閉。只關閉視窗不會停止背景服務。
2. 完整[備份](backup.md)公司資料。既有資料可能升級至 v32，回退需還原升級前的備份。
3. Windows 使用相同類型的新版安裝程式升級，或在「已安裝的應用程式」移除。macOS 以 Finder 替換或移除應用程式。

移除程式不刪除公司資料、資料庫或系統金鑰圈的內容。不再使用的金鑰請先在 Studio 移除。v0.1.0-alpha.2 以前的版本沒有「結束 Arch」，更新前請重新啟動電腦。

## 首次使用

首次開啟後，依「首次設定」畫面完成模型、API 金鑰、預算與專案，再送出第一個任務。模型端點須使用 HTTPS，並相容 OpenAI Chat Completions 或 Responses。

## Linux x86_64

使用 Ubuntu 24.04 或相容系統。請先以 `sha256sum -c 檔名.sha256` 核對安裝檔。選擇一種安裝方式即可。

- Debian 套件：在檔案管理員以「軟體安裝」開啟 `arch-studio_0.1.0~alpha3_amd64.deb`，系統會一併安裝 GTK、WebKitGTK 4.1 等依賴。也可在下載目錄執行 `sudo apt install ./arch-studio_0.1.0~alpha3_amd64.deb`。從應用程式選單啟動。升級前先在 Studio 按「結束 Arch」，再安裝新版。使用 `sudo apt remove arch-studio` 移除。
- AppImage 適合已有上述桌面元件的系統。在檔案的「內容」允許執行後雙擊開啟。沒有 FUSE 時可加 `--appimage-extract-and-run`。程式會將持續運作的背景服務和工具放入 XDG_DATA_HOME 下的 arch-studio/versions，預設位置為 ~/.local/share/arch-studio/versions。移除或改用新版前先在 Studio 按「結束 Arch」，再移除原始 AppImage 和不再使用的版本目錄。公司資料位於獨立位置，請勿刪除。
