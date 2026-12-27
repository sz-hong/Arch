# Arch repo 協作指引

適用於此 repo 的開發協作者。產品內 Agent 的授權由 Arch Core 管理。

- 開發前由使用者確認[版本目標與優先順序](docs/roadmap.md#開發前確認版本目標)。先查該專案既有決策，只詢問缺少或已變更的部分。確認當版優先項目、驗收標準與下一版目標後才開始派工及實作。不得把建議、預設值或沉默當作同意。
- 先讀 [v0.1.0 範圍](docs/v0.1.0/README.md)與相關主題。維護繁中說明，程式識別碼與協議名稱使用一致英文。Arch 仍是暫名。
- 區分已確認方向、實作提案、驗收結果。避免把尚未落地的功能寫成可用命令。開發方法由任務決定，不強制 SDD 或 TDD。
- 涉及 API、狀態、資料表或授權時，核對 [API](docs/v0.1.0/API.md)、[Runtime](docs/v0.1.0/RUNTIME.md)、[資料庫](docs/v0.1.0/DATABASE.md)及[安全設計](SECURITY.md)。
- 保留工作區既有變更。以模擬器和合成資料驗證。文件變更執行 python3 docs/v0.1.0/check.py 與 git diff --check。說明實際執行及尚未驗證項目。
- Arch 開發者及 Agent 每個可獨立驗收的 feature、fix、重構、測試、文件、建置等工作各用一個分支與一份 PR。同階段有多項工作也要逐項送審，禁止累積至階段末或直接合併。依 [PR 流程](CONTRIBUTING.md#pr-流程)與[範本](.github/pull_request_template.md)記錄測試、限制和依賴。由主管審查、總經理驗收，作者不得代批。原定功能全部完成並驗收後才推送 v1.0。詳見 [v1.0 發布清單](docs/V1.md)。
