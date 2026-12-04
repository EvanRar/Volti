<div align="center">
  <img src="assets/volti-icon-256.png" alt="Volti Icon" width="92" />
  <h1>Volti</h1>
  <p>
    <strong>Windows 11 向け超軽量ネイティブ周辺機器バッテリーモニター</strong><br />
    Pure Rust + Direct2D 製 · マウス / キーボード / ヘッドセット / ゲームパッド対応 · 2.4GHz / Bluetooth / NearLink / Xbox · 待機時 <b>0% CPU</b>・<b>~0.14 MB RAM</b>・<b>669 KB</b> 単一実行ファイル
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><img alt="Release v0.2.3" src="https://img.shields.io/badge/release-v0.2.3-8CA3BE?style=flat-square" /></a>
    <a href="LICENSE"><img alt="License GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0-007EC6?style=flat-square" /></a>
    <img alt="Platform Windows 10/11 x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-007EC6?style=flat-square" />
    <img alt="Binary 669 KB" src="https://img.shields.io/badge/size-669%20KB-44CC11?style=flat-square" />
    <img alt="Idle CPU 0%" src="https://img.shields.io/badge/idle%20CPU-0%25-44CC11?style=flat-square" />
    <img alt="Idle RAM ~0.14 MB" src="https://img.shields.io/badge/idle%20RAM-~0.14%20MB-6366F1?style=flat-square" />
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

## 実測ベンチマーク（v0.2.3）

| 項目 | 実測値 | 備考 |
| --- | --- | --- |
| **単体実行ファイル** | **669.00 KB** (`685,056 B`) | `libvcruntime` 静的リンク（追加の VC++ 再頒布可能パッケージ不要） |
| **ZIP / インストーラー** | **351.28 KB** / **2.25 MB** | ユーザー単位の Inno Setup インストーラー（UAC 不要） |
| **起動時間（初回 / 2回目以降）** | **85 ms / 30 ms** | ホストウィンドウ生成完了まで |
| **常駐メモリ（Private WS）** | **0.05–0.14 MB** | WinRT と DirectWrite の遅延初期化により最小限を維持 |
| **パネル閉鎖後メモリ** | **0.56 MB**（Private WS） | 非表示直後に描画バッファを解放しワーキングセットをトリム |
| **待機時 CPU 使用率** | **0.0000%** (`0.0 ms`) | 10 秒間のアイドル計測でバックグラウンド起床ゼロ |

---

## ダウンロード & ソースビルド

[**GitHub Releases**](https://github.com/EvanRar/Volti/releases/latest) または [**Gitee Releases ミラー**](https://gitee.com/Evanr5/Volti/releases) から **`Volti-Setup-v0.2.3-x64.exe`** あるいはポータブル版 **`Volti-v0.2.3-x64-portable.zip`** を取得できます（全成果物に `SHA256SUMS.txt` が付属し、Gitee / GitHub 自動フォールバック更新に対応）。

```powershell
cargo check --workspace
cargo test --workspace
.\scripts\package-release.ps1
```

詳細は [README_EN.md](README_EN.md) および [docs/SUPPORTED_DEVICES.md](docs/SUPPORTED_DEVICES.md) をご覧ください。
