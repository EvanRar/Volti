<div align="center">
  <img src="assets/volti-icon-256.png" alt="Volti Icon" width="92" />
  <h1>Volti · 伏微</h1>
  <p>
    <strong>Windows 11 原生輕量無線周邊電量監控工具</strong><br />
    純 Rust + Direct2D 打造 · 支援滑鼠 / 鍵盤 / 耳機 / 手把 / 喇叭等裝置 · 相容 2.4GHz / 藍牙 / 星閃 / Xbox 等協定 · 全螢幕切出回收僅 <b>0.10 MB</b>（常駐 WS <b>0.15–0.37 MB</b> / 提交 <b>4.84 MB</b>）、<b>0%</b> 閒置 CPU、<b>657.0 KB</b> 單檔即用
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><img alt="Release v0.2.9" src="https://img.shields.io/badge/release-v0.2.9-8CA3BE?style=flat-square" /></a>
    <a href="LICENSE"><img alt="License GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0-007EC6?style=flat-square" /></a>
    <img alt="Platform Windows 10/11 x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-007EC6?style=flat-square" />
    <img alt="Binary 657.0 KB" src="https://img.shields.io/badge/size-657.0%20KB-44CC11?style=flat-square" />
    <img alt="Idle CPU 0%" src="https://img.shields.io/badge/idle%20CPU-0%25-44CC11?style=flat-square" />
    <img alt="Idle RAM 0.10 MB trimmed" src="https://img.shields.io/badge/idle%20RAM-0.10%20MB-6366F1?style=flat-square" />
  </p>
  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README_EN.md">English</a> ·
    <b>繁體中文</b> ·
    <a href="README_JA.md">日本語</a>
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><b>GitHub Releases 下載</b></a> ·
    <a href="https://gitee.com/Evanr5/Volti/releases"><b>國內鏡像下載（Gitee Releases）</b></a> ·
    <a href="https://evanrar.github.io/Volti/">線上產品官網</a> ·
    <a href="docs/SUPPORTED_DEVICES.md">支援裝置清單</a> ·
    <a href="CHANGELOG.md">更新日誌</a>
  </p>
</div>

<br />

<p align="center">
  <img src="assets/showcase-hero-zh.png" alt="Volti 伏微 主視覺預覽" width="100%" />
</p>

---

## 核心特色

- **原生融合 Win11 視覺**：面板與三層右鍵選單採用 Direct2D + DirectWrite + DWM Transient Acrylic 渲染，隨系統深淺色與桌布通透融合，無 Chromium / Electron / WebView2 / .NET 執行時期依賴。
- **即開即看的四種電量載體**：
  - **系統匣圖示**：預設以透明背景向量 `V•` 標誌常駐（懸停檢視全部裝置電量），亦可切換環形圖示、漸層剪影與極簡數字（`100% / 125% / 150%` 縮放），或開啟多裝置獨立圖示。
  - **工作列內嵌條 & 桌面懸浮視窗**：支援 5 套工作列樣式與 4 套單層 Fluent 桌面卡片（極簡條 / 明細卡 / 焦點卡 / 四宮格）加原生亞克力右鍵選單，`SetWinEventHook` 偵測全螢幕無閃爍避讓。
  - **雙模式主面板**：頂部一鍵切換「簡約」與「專業」視圖，支援無邊框原位輸入法重新命名、7 類向量圖示自訂與隱藏裝置。
- **自適應輪詢 + 智慧勿擾**：依據電量區間與充電狀態動態調整取樣頻率；`CfgMgr32` 零開啟監聽 USB 熱插拔並於螢幕關閉時自動掛起。
- **廣泛無線生態 + 免重新編譯擴充**：內建 2.4GHz、星閃 NearLink、Logitech HID++、Xbox One GIP / Xbox 360 XInput、藍牙 BLE 與 Apple AirPods 廣播解析，並提供 `--probe` 與 `devices.ini` 規則擴充。

---

## 多主題外觀 · 系統匣與工作列微組件

<p align="center">
  <img src="assets/showcase-themes-zh.png" alt="Volti 多主題與組件展示" width="100%" />
</p>

<p align="center">
  <img src="assets/showcase-bento-zh.png" alt="Volti 互動細節展示" width="100%" />
</p>

---

## 實測效能與體積（v0.2.9）

| 指標 | 實測數據 | 說明 |
| --- | --- | --- |
| **獨立執行檔** | **657.00 KB**（`672,768 B`） | 靜態連結 `libvcruntime`（僅系統 UCRT），清除 `Command`/浮點格式化與路徑前綴，零 `VCRUNTIME140.dll` 依賴 |
| **便攜壓縮包 / 安裝程式** | **350.97 KB** / **~2.25 MB** | 含便攜 ZIP 與免 UAC 權限之 Per-User Inno Setup 安裝程式 |
| **全螢幕切出回收工作集** | **0.06–0.13 MB**（自檢 `0.34 MB`） | 連續 3 輪全螢幕進出穩定於 `0.10 MB`，隱藏/關閉即清 DWM Acrylic 並銷毀右鍵選單 `HWND` |
| **靜默常駐工作集 / 私有提交** | **0.15–0.37 MB WS / 4.84 MB Commit** | 主執行緒無 MTA COM、桌面懸浮組件支援 `WS_EX_NOACTIVATE`、更新檢查隔離於短命子進程 |
| **閒置及切窗 CPU 佔用** | **0.00 ms / 3s** | `200 ms` 防抖與 `DWMWA_CLOAK` 原子顯窗消除閃爍，高頻前景切換亦維持 `0.00 ms` |
| **單幀繪製耗時** | **~3.0 ms**（`3,038 µs`） | Direct2D 軟體渲染，不常駐 D3D11/DXGI 驅動負擔 |

---

## 下載與安裝

前往 [**GitHub Releases**](https://github.com/EvanRar/Volti/releases/latest) 或 [**國內鏡像下載（Gitee Releases）**](https://gitee.com/Evanr5/Volti/releases) 下載（內建 Gitee / GitHub 雙源自動更新切換與 SHA-256 校驗）：

- **安裝程式（推薦）**：`Volti-Setup-v0.2.9-x64.exe`（免管理員權限，提供簡體中文 / English 選擇對話框，升級自動保留 `%APPDATA%\Volti\config.ini`）
- **綠色便攜版**：`Volti-v0.2.9-x64-portable.zip` 或單獨下載 `volti.exe`（可搭配 `SHA256SUMS.txt` 進行 SHA-256 雜湊校驗）

> **使用小貼士與開發致謝**：懸停工作列元件可預覽原生毛玻璃狀態卡片（顯示裝置圖示、充電/休眠/預估續航與電量）；本專案由 **Google Gemini（Gemini 4 Neon 等）** 與 **OpenAI GPT（GPT-6.2 Astra 等）** 協同編寫。詳細支援裝置與建置方式請見 [README.md](README.md) 與 [docs/SUPPORTED_DEVICES.md](docs/SUPPORTED_DEVICES.md)。
