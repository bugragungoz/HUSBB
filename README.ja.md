> [!WARNING]
> **v0.4.0 はまだ実際のオシロスコープでテストしていません。** 前のバージョン [v0.3.0](https://github.com/bugragungoz/HUSBB/releases/tag/v0.3.0) は、手元の DSO2D15 で少し試しました。新しいバージョンは自動テストに合格し、デモモードで動かしただけなので、重要な値はオシロスコープ本体の画面と比べてください。うまく動かない場合は v0.3.0 に戻し、issue を作成してください。

<p align="center">
  <img src="assets/icon.svg" width="96" alt="HUSBB ロゴ：暗いオシロスコープ画面上の緑のサイン波">
</p>

<h1 align="center">HUSBB</h1>
<p align="center"><b>Hantek DSO2D15 USB Bridge</b> - DSO2D15 を PC で：2 チャンネルをリアルタイム表示し、ノート PC の処理能力で解析。</p>

<p align="center">
  <a href="README.md">English</a> |
  <a href="README.tr.md">Türkçe</a> |
  <a href="README.zh-CN.md">简体中文</a> |
  <b>日本語</b> |
  <a href="README.de.md">Deutsch</a> |
  <a href="README.es.md">Español</a> |
  <a href="README.ru.md">Русский</a>
</p>

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases"><b>ダウンロード</b></a> · <a href="docs/MANUAL.md">マニュアル（英語）</a> · <a href="docs/FEATURES.md">全機能（英語）</a> · <a href="CHANGELOG.md">変更履歴（英語）</a></p>

![HUSBB：CH1 と CH2、時間カーソル、統計付きの測定表（デモモード）](docs/screenshot-scope.png)

HUSBB は **Hantek DSO2D15** オシロスコープ用の Windows アプリです。USB 経由で 2 チャンネルをリアルタイム表示し、PC で解析して、レポート用の図にします。Hantek のソフトウェアは不要です。DSO2D15 専用です。

## 機能

- **ライブ画面：** 同じアクイジションの 2 チャンネルを毎秒約 1.5 レコードで表示（オシロスコープの USB の上限）。チャンネル、時間軸、トリガーは PC から設定。
- **レポート用の図：** 文字、矢印、カーソル、拡大図、曲線フィット、理論曲線。PNG、SVG、PDF で保存。
- **測定：** チャンネルごとに 40 項目。統計、トレンド、リミット、合否マスク付き。
- **スペクトルと高調波：** FFT、THD、電力アナライザーのような高調波の棒グラフ。
- **記録：** 何時間分でも 1 つのファイルに保存し、オシロスコープなしで開けます。CSV の読み込みと書き出し。
- **ボード線図：** 内蔵ジェネレーターで掃引したゲインと位相。
- **ジェネレーター：** すべての波形と、自作波形のエディター。
- **デコード：** UART、I2C、SPI、CAN、LIN、1-Wire。

| 図のエディター | 高調波 |
|---|---|
| ![図のエディター](docs/screenshot-figure.png) | ![高調波](docs/figure-harmonics.png) |

## インストール

1. [Releases](https://github.com/bugragungoz/HUSBB/releases) から**どちらか一つ**をダウンロードします：`HUSBB-0.4.0-x64.msi`（インストーラー）または `HUSBB-0.4.0.exe`（インストール不要）。
2. VISA がなければインストールします：Keysight IO Libraries または R&S VISA。ない場合は HUSBB がリンクを表示します。
3. オシロスコープの**背面** USB ポートを 64 ビットの Windows 10 / 11 の PC につなぎ、HUSBB を起動します。
4. HUSBB は署名されていません。SmartScreen が表示されたら **詳細情報** > **実行** を選びます。

接続が何度も切れる場合は、間に普通の USB 2.0 ハブを入れてください。私のノート PC ではこれで解決しました。詳しくは[マニュアル](docs/MANUAL.md#15-troubleshooting)へ。

## 開発

[Rust](https://rustup.rs)（stable）が必要です：

```bash
cargo run --release -- --demo   # シミュレーション、実機不要
cargo test                      # テスト
```

インストーラー、コマンドラインオプション、コードの構成：[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)。USB プロトコル：[docs/PROTOCOL.md](docs/PROTOCOL.md)。スクリプトからの制御：[docs/REMOTE.md](docs/REMOTE.md)。（いずれも英語）

## 作り方

Claude Opus 5.5 と 5.6 で開発しました。プロトコルは、オシロスコープのファームウェア更新ファイルと Hantek の PC ソフトウェアを解析して調べたもので、本体のファームウェアは変更していません。先行する [phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) と [EEVblog](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/) のスレッドに感謝します（[クレジット一覧](docs/DEVELOPMENT.md#credits)）。Hantek とは関係ありません。

## ライセンス

[MIT](LICENSE)
