<div align="center">
  <img src="assets/volti-icon-256.png" alt="Volti Icon" width="92" />
  <h1>Volti</h1>
  <p>
    <strong>Windows 11 向け超軽量ネイティブ周辺機器バッテリーモニター</strong><br />
    Pure Rust + Direct2D 製 · マウス / キーボード / ヘッドセット / ゲームパッド対応 · 2.4GHz / Bluetooth / NearLink / Xbox · 回収後 <b>0.26 MB</b>（常駐 <b>1.02 MB</b>）・<b>~0.01% CPU</b>・<b>696.5 KB</b> 単一実行ファイル
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><img alt="Release v0.2.6" src="https://img.shields.io/badge/release-v0.2.6-8CA3BE?style=flat-square" /></a>
    <a href="LICENSE"><img alt="License GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0-007EC6?style=flat-square" /></a>
    <img alt="Platform Windows 10/11 x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-007EC6?style=flat-square" />
    <img alt="Binary 696.5 KB" src="https://img.shields.io/badge/size-696.5%20KB-44CC11?style=flat-square" />
    <img alt="Idle CPU 0.01%" src="https://img.shields.io/badge/idle%20CPU-~0.01%25-44CC11?style=flat-square" />
    <img alt="Idle RAM 0.26 MB trimmed" src="https://img.shields.io/badge/idle%20RAM-0.26%20MB-6366F1?style=flat-square" />
  </p>
  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README_EN.md">English</a> ·
    <a href="README_TW.md">繁體中文</a> ·
    <b>日本語</b>
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><b>GitHub Releases</b></a> ·
    <a href="https://gitee.com/Evanr5/Volti/releases"><b>ミラーダウンロード（Gitee Releases）</b></a> ·
    <a href="https://evanrar.github.io/Volti/">製品紹介サイト</a> ·
    <a href="docs/SUPPORTED_DEVICES.md">対応デバイス一覧</a> ·
    <a href="CHANGELOG.md">変更履歴</a>
  </p>
</div>

<br />

<p align="center">
  <img src="assets/showcase-hero-en.png" alt="Volti Overview Showcase" width="100%" />
</p>

---

## 主な特徴

- **Windows 11 ネイティブ融合デザイン**：Direct2D + DirectWrite + DWM Transient Acrylic により、Electron や WebView2 なしで OS 標準のすりガラス質感を実現。
- **4 つの表示スタイル**：
  - **トレイアイコン**：透過背景ベクター `V•` を標準採用し、リング / シルエット / 数字スタイルや `100% / 125% / 150%` スケール、複数デバイス個別アイコンに対応。
  - **タスクバーバー & フローティングウィジェット**：8 種類のウィジェットスタイルを搭載し、全画面ゲーム・動画再生時は自動で非表示になります。
  - **デュアルビューフライアウト**：ヘッダーからシンプル表示（Min）と詳細表示（Pro）をワンクリックで切り替え可能。インライン IME リネームや 7 種のアイコン選択にも対応。
- **アダプティブポーリング & スマートおやすみモード**：バッテリー残量や充電状態に応じて取得間隔を動的に調整し、ディスプレイ消灯時は自動で休止します。
- **幅広い無線機器対応 + `devices.ini` カスタマイズ**：2.4GHz ドングル、Logicool HID++、Bluetooth / BLE、AirPods 近接ブロードキャスト、Xbox GIP / XInput に標準対応し、`--probe` と `devices.ini` で再コンパイル不要の拡張が可能です。

---

## マルチテーマ・詳細機能プレビュー

<p align="center">
  <img src="assets/showcase-themes-en.png" alt="Volti Multi-Theme Showcase" width="100%" />
</p>

<p align="center">
  <img src="assets/showcase-bento-en.png" alt="Volti Interactive Details" width="100%" />
</p>

---

## 実測ベンチマーク（v0.2.6）

| 項目 | 実測値 | 備考 |
| --- | --- | --- |
| **単体実行ファイル** | **696.50 KB** (`713,216 B`) | `libvcruntime` 静的リンク（追加の VC++ 再頒布可能パッケージ不要） |
| **ZIP / インストーラー** | **366.52 KB** / **2.26 MB** | ユーザー単位の Inno Setup インストーラー（UAC 不要） |
| **パネル収納後メモリ** | **0.26 MB**（Private WS） | 非表示直後およびホバー再描画 400 ms 後にワーキングセットを自動トリム |
| **タスクバー常駐メモリ** | **1.02 MB**（Private WS） | 総ワーキングセット `5.36 MB`（10 秒間アイドル計測で増加なし） |
| **待機時 CPU 使用率** | **~0.01%** (10 秒 `15.63 ms`) | 90 秒無操作で能動 HID ポーリング停止、フルスクリーンゲーム中は 180 秒以上に抑制 |
| **フレーム描画時間** | **~2.13 ms** (`2,133 µs`) | Direct2D ソフトウェア描画（D3D11/DXGI オーバーヘッドなし） |

---

## ダウンロード & ソースビルド

[**GitHub Releases**](https://github.com/EvanRar/Volti/releases/latest) または [**Gitee Releases ミラー**](https://gitee.com/Evanr5/Volti/releases) から **`Volti-Setup-v0.2.6-x64.exe`** あるいはポータブル版 **`Volti-v0.2.6-x64-portable.zip`** を取得できます（全成果物に `SHA256SUMS.txt` が付属し、Gitee / GitHub 自動フォールバック更新・**Google Gemini (Gemini 4 Neon 等) / OpenAI GPT (GPT-6.2 Astra 等)** 協働開発に対応）。

```powershell
cargo check --workspace
cargo test --workspace
.\scripts\package-release.ps1
```

詳細は [README_EN.md](README_EN.md) および [docs/SUPPORTED_DEVICES.md](docs/SUPPORTED_DEVICES.md) をご覧ください。
