---
name: quote-review
description: 檢查單次模型請求的費用試算與預算風險
version: 1.0.0
allowed-tools: cost.quote
---
# 報價複核

1. 先確認輸入與輸出的 token 數量、幣別及每百萬 token 費率。缺少資料時列出待補欄位。
2. 以 cost.quote 計算合計微美元，保留輸入、輸出費率及其來源。
3. 對照專案的可用預算，註明這是估算。實際費用仍須以供應商的用量及帳單核對。
