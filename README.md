<div align="center">
  <img src="apps/desktop/mark.svg" alt="Arch 標誌" width="84" height="84">
  <h1>Arch</h1>
  <p><strong>在桌面上組建 AI 團隊，從一份需求追蹤到每次提交、測試與驗收。</strong></p>
  <p>
    <a href="#快速開始">快速開始</a> ·
    <a href="docs/guide.md">五大架構</a> ·
    <a href="examples/orders/README.md">訂單範例</a> ·
    <a href="docs/README.md">文件</a> ·
    <a href="https://github.com/sz-hong/Arch/releases">下載</a> ·
    <a href="CONTRIBUTING.md">參與開發</a>
  </p>
</div>

Arch 是一個以公司分工為核心的多 Agent 桌面應用。你是 **Owner**，可以向總經理提出目標、調整分工、直接詢問員工，並決定預算、發布與驗收。Arch Studio 把團隊的任務紀錄和專案的 Git 版本放在一起，方便你查明誰做了什麼、測過哪一版。

> **Alpha** · 目前可用本機 Mock 體驗指定流程。真實模型、跨平台安裝與雲端交付仍在驗證中。詳見 [v1.0 發布清單](docs/V1.md)。

![Arch Studio 顯示已驗收的網站、驗收摘要與本機發布紀錄](docs/v0.13.0/images/acceptance.png)

## 一份需求如何交給團隊

> 做一個訂單管理系統。顧客只能看自己的訂單，重送不能重複下單，只有管理員能變更狀態。

1. **定義完成條件。** 在專案中記錄本版目標、下一版範圍和部署環境。把「重送同一筆請求只產生一張訂單」列入驗收。
2. **確認分工。** 在「任務規劃」選擇「訂單管理」，檢查團隊成員、相依任務與資源限制，再啟用派送。
3. **核對結果。** 在開發工作區提交門市菜單，回到計畫執行訂單測試。核對重送、顧客隔離與管理員權限，確認報告對應目前的 Git 提交。
4. **決定是否交付。** 檢查驗收摘要與發布紀錄。產品驗收和正式發布需要分別核准。

[查看範例程式](examples/orders/README.md) · [重現本機驗收](docs/v0.13.0/ACCEPTANCE.md) · [了解部署決策](docs/v0.13.0/DEPLOYMENT.md)

## 快速開始

### 在瀏覽器試看 Studio

準備 Git、Node.js 24.22.3 和 pnpm 10.28.2。這個模式使用離線示範資料，無須 PostgreSQL 或模型金鑰。

```sh
git clone https://github.com/sz-hong/Arch.git
cd Arch
pnpm install --frozen-lockfile
pnpm dev
```

開啟 [localhost 工作區](http://127.0.0.1:1420)。要測試 Core、資料保存或原生工具，請先停止示範伺服器，桌面開發模式會使用同一個連接埠。

### 執行原生桌面版

首次試用建議使用獨立測試帳號。若已有 Arch 資料，先停止 Core 並[備份公司資料](docs/v0.13.0/BACKUP.md)。啟動新版可能升級資料庫。

| 平台 | 目前可用版本 |
| --- | --- |
| Linux x86_64 | [單檔啟動器及手動解壓包](https://github.com/sz-hong/Arch/releases/tag/v0.1.0-alpha.1) |
| Windows 11 x64 | [Windows ZIP](https://github.com/sz-hong/Arch/releases/download/v0.1.0-alpha.2/Arch-Windows-x86_64.zip) |
| macOS Apple 晶片 | [Apple Silicon ZIP](https://github.com/sz-hong/Arch/releases/download/v0.1.0-alpha.2/Arch-macOS-arm64.zip) |
| macOS Intel | [Intel ZIP](https://github.com/sz-hong/Arch/releases/download/v0.1.0-alpha.2/Arch-macOS-x86_64.zip) |

### Windows 與 macOS 快速體驗

[alpha.2 發行頁](https://github.com/sz-hong/Arch/releases/tag/v0.1.0-alpha.2)提供各 ZIP 的 SHA-256 校驗檔。這批 ZIP 需要另外安裝 Git 和 PostgreSQL 16。請先依[桌面啟動指南](docs/NATIVE.md)備份既有資料並安裝依賴。

- Windows 請完整解壓並開啟 `arch-desktop.exe`，保留同一資料夾的 `arch-core.exe`。
- Mac 請依「關於這台 Mac」的晶片資訊選擇版本，解壓後把 `Arch Studio.app` 拖到「應用程式」。

這批預發行程式尚未經商業簽署或 Apple 公證。使用其他版本時請以[該版本的發行說明](https://github.com/sz-hong/Arch/releases)為準。

若使用隨附 Git 與 PostgreSQL 的安裝檔，請改讀[安裝與更新指南](docs/INSTALL.md)。Linux 依 [Linux 指南](scripts/linux/README.md)準備系統依賴。

### 從原始碼啟動

從原始碼啟動需另備 rustup、Rust 1.93.0、[Tauri 平台依賴](https://v2.tauri.app/start/prerequisites/) 及 PostgreSQL 16。讓 Core 能從 PATH 找到 `initdb`、`pg_ctl` 和 `postgres`，或將 `ARCH_PG_BIN` 設為這些工具所在目錄的絕對路徑。在已安裝前端依賴的專案根目錄執行：

```sh
pnpm desktop dev
```

<details>
<summary>Linux 單檔啟動器自測</summary>

在下載目錄執行下列指令。自測會用臨時公司與 Mock 跑五個團隊節點和九項訂單檢查。

```sh
grep '  Arch-Linux-x86_64.run$' SHA256SUMS | sha256sum -c - &&
chmod +x Arch-Linux-x86_64.run &&
./Arch-Linux-x86_64.run --self-test &&
./Arch-Linux-x86_64.run --studio
```

關閉視窗後 Core 可繼續運作。儲存工作後可用 `./Arch-Linux-x86_64.run --stop` 停止服務。

</details>

## 五大架構

| 主題 | 可以追查的問題 |
| --- | --- |
| [Agent Runtime · 執行與記憶](docs/guide.md#runtime) | 這一輪模型看到了哪些歷史、花了多少預算、為何停止？ |
| [Organization · 組織與協作](docs/guide.md#organization) | 誰負責任務？前一個部門交付了什麼？ |
| [Permissions · 權限與監察](docs/guide.md#permissions) | 哪些動作需要核准？誰能凍結工作？ |
| [Capabilities · 工具與擴充](docs/guide.md#capabilities) | Tool、Skill 和 MCP 各能做什麼？Hooks 與外部 Agent 進度如何？ |
| [Project Lifecycle · 專案交付](docs/guide.md#lifecycle) | 哪一份測試報告能證明目前的版本符合需求？ |

## 參與開發

先讀[貢獻指南](CONTRIBUTING.md)和[架構導覽](docs/guide.md)，再依[版本紀錄](docs/CHANGELOG.md)核對變更。回報問題時請附平台、版本、重現步驟與預期結果。涉及漏洞或敏感資料時請依[安全指引](SECURITY.md)處理。

**授權狀態** · 目前版本庫尚未附上開源授權條款。
