<p align="center">
  <img src="assets/vrc-icon.png" alt="VRC Logo" width="110" height="110" />
</p>

<h1 align="center">VRC — VALORANT Rank Companion</h1>

<p align="center">
  <a href="README.md">繁體中文</a> | <a href="README.en.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/Ten1613/VALORANT-Rank-Companion/releases">
    <img src="https://img.shields.io/github/downloads/Ten1613/VALORANT-Rank-Companion/total?style=flat-square&label=%E4%B8%8B%E8%BC%89%E6%AC%A1%E6%95%B8&color=2dd48f" alt="下載次數" />
  </a>
</p>

<p align="center">
  輕量、原生的 VALORANT 桌面戰績與多帳號管理工具。
</p>

---

## 畫面預覽

![對戰總覽](assets/preview-overview.jpg)

---

## 主要功能

- **即時戰局查詢**：自動偵測大廳、選角與對戰狀態，顯示玩家段位、RR、歷史最高段位、勝率、K/D 與爆頭率。
- **武器造型顯示**：對戰列表直接顯示追蹤武器的實槍圖片，點擊玩家可查看完整武器造型。
- **懸浮窗模式**：可切換置頂小視窗與滑鼠穿透，不影響遊戲操作。
- **多帳號管理**：支援本機加密儲存帳號密碼、快速切換登入、複製分享帳密，以及自動偵測剪貼簿帳密帶入。
- **自動更新**：啟動時自動檢查最新版本，有更新時一鍵下載重啟。

---

## 快捷鍵

| 快捷鍵 | 說明 |
| :--- | :--- |
| `Alt + V` | 顯示 / 隱藏視窗 |
| `F5` | 手動重新整理 |

---

## 下載與使用

1. 前往 [Releases](https://github.com/Ten1613/VALORANT-Rank-Companion/releases) 下載最新的 `VRC.exe`。
2. 直接執行即可使用。

### 自行建置（Windows）

需先安裝 [Rust](https://rustup.rs/)：

```powershell
cargo build --release
```

執行檔會產生在 `target\release\VRC.exe`。

---

## 授權與致謝

- 本專案基於 [zayKenyon/VALORANT-rank-yoinker](https://github.com/zayKenyon/VALORANT-rank-yoinker) 修改並以 Rust 重寫桌面端。
- 依 **ISC License** 授權釋出，詳見 [LICENSE](LICENSE)。

---

## 免責聲明

本專案與 Riot Games 無任何關聯，亦未獲得 Riot Games 之背書或認可。Riot Games 及所有相關資產皆為 Riot Games, Inc. 之商標或註冊商標。

儘管我們已盡力遵守 Riot 的 API 使用規範，使用本軟體仍需自行承擔相關風險。
