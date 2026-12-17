# Arch repo 協作指引

適用於此 repo 的開發協作者。產品內 Agent 的授權由 Arch Core 管理。

- 先讀 [v0.1.0 範圍](docs/v0.1.0/README.md)與相關主題。維護繁中說明，程式識別碼與協議名稱使用一致英文。Arch 仍是暫名。
- 區分已確認方向、實作提案、驗收結果。避免把尚未落地的功能寫成可用命令。開發方法由任務決定，不強制 SDD 或 TDD。
- 涉及 API、狀態、資料表或授權時，核對 [API](docs/v0.1.0/API.md)、[Runtime](docs/v0.1.0/RUNTIME.md)、[資料庫](docs/v0.1.0/DATABASE.md)及[安全設計](SECURITY.md)。
- 保留工作區既有變更。以模擬器和合成資料驗證。文件變更執行 python3 docs/v0.1.0/check.py 與 git diff --check。說明實際執行及尚未驗證項目。
