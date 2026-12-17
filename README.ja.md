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

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases/latest"><b>HUSBB をダウンロード</b></a></p>

![HUSBB：CH1 と CH2、時間カーソル、統計付きの測定表（デモモード）](docs/screenshot-scope.png)

HUSBB は **Hantek DSO2D15** オシロスコープ用のネイティブ Windows アプリです（Rust、wgpu 上の egui）。USB 経由で同じアクイジションから 2 チャンネルを読み取り、オシロスコープと同じように描画したうえで、オシロスコープ単体ではできないことを行います：スペクトル解析、演算チャンネル、測定の統計とトレンド、パーシスタンス、さかのぼれるレコード履歴、連続記録 - Hantek の PC ソフトウェアは不要です。DSO2D15 専用に作られ、DSO2D15 でのみテストしています。

## なぜ作ったか

ファームウェア **3.0.1（2025-04-18）** では、Hantek 純正の DSO2D15 用 PC ソフトウェアに何も表示されません。このソフトは `PRIVate:WAVeform:DATA:ALL?` を送りますが、このファームウェアはもうそれに応答しないためです。ドキュメントにある `:WAVeform:DATA:ALL?` は応答しますが、2 チャンネルとも ON のときは片方のチャンネルを 2 回送ってきます。

DSO2D15 のファームウェアをリバースエンジニアリングした結果、`:WAVeform:DATA:DISP?` が見つかりました。ON になっている全チャンネルを、同じアクイジションのそれぞれのバッファから返します。まさにオシロスコープが今描画しているレコードです。HUSBB はこれを使うので、チャンネルの切り替えは不要で、サンプルの欠落もなく（チャンネルごとに画面上の 3850 点すべて）、CH1 と CH2 の時間関係も正確です。2 チャンネルが PC に届けば、あとはすべて PC 側で計算します。詳細は [docs/PROTOCOL.md](docs/PROTOCOL.md)（英語）を参照してください。

## 機能

**オシロスコープ**
- 2 チャンネルをオシロスコープと同じ色（CH1 黄、CH2 緑）でリアルタイム表示。毎秒約 1.5 レコード - これは DSO2D15 自身の USB 上の上限です。
- **Live link スイッチ。** OFF にすると HUSBB は何も送らず、約 5 秒後に DSO2D15 がキーのロックを解除します。ON にすると HUSBB が再び制御します。
- オシロスコープが USB で提供する設定すべて（変更ごとに読み戻して確認）：実行 / 停止、シングル、オートセットアップ；チャンネル ON/OFF、V/div、ポジション、**カップリング（DC/AC/GND）、プローブ（1x-1000x）、20 MHz 帯域制限、反転**；time/div、**水平ポジション、YT / XY / ロール**；オシロスコープ自身の**アクイジション方式（ノーマル、アベレージ、ピーク検出、高分解能）とメモリ長**。
- **8 種類のトリガー：** エッジ、パルス幅、スロープ、タイムアウト、ウィンドウ、インターバル、ラント、ビデオ。ホールドオフ、ノイズ除去、強制トリガー、信号から計算する 50% レベルボタン付き。
- **画面上でオシロスコープと同じ操作：** チャンネルマーカーをドラッグして波形を移動、**T** マーカーで
  トリガレベル、**▼** でトリガ位置を設定。波形はポインタに追従し、離すと設定がオシロスコープに
  送られます。ダブルクリックで中央に戻ります。**右クリックメニュー**からポインタ下の波形の測定を
  追加し、カーソル、ホールド、コピー、エクスポートを使えます。
- **オシロスコープ自身の画面**を画像として取得（`:DISPlay:DATA?`）。

**ファンクションジェネレーター（DSO2D15 の "D"）**
- 出力 ON/OFF；サイン、方形、ランプ、指数、ノイズ、DC と 4 つの任意波形スロット；周波数、振幅、オフセット、デューティ；**AM / FM 変調**と**バースト**。
- **波形エディター：** プリセット形状（sinc、ガウス、減衰サイン、心電、階段……）、**数式**（`sin(2*pi*3*x) * exp(-2*x)`）、**フリーハンド描画**、CSV / TXT / WAV / `.arb` ファイルや取り込んだ波形からのインポート、`.arb`（オシロスコープ自身の形式）や CSV へのエクスポート、**ARB1-ARB4 への書き込み** - Hantek の WaveEditor と同じプロトコルで、同ソフトとファームウェアの解析から得たものです。

**PC での解析**
- CH1、CH2、演算チャンネルの**スペクトル（FFT）**：矩形、Hann、Hamming、Blackman-Harris、フラットトップの窓関数、dBV 目盛り、リニアまたは対数の周波数軸、平均またはピークホールド、ピーク一覧、**THD、THD+N、SFDR、SNR、SINAD、ENOB**、dBc 単位の高調波レベル、そして**スペクトログラム**。右クリックで**高調波にズーム**、窓関数と平均化の切り替え。
- 内蔵ジェネレーターによる**周波数応答（ボード線図）**：対数正弦波スイープ、周波数ごとにタイムベースと V/div を自動設定、2 チャンネルから利得と位相を測定、**-3 dB 帯域幅、位相余裕とゲイン余裕**、CSV と PNG でエクスポート。
- **マスクテスト（合否判定）**：波形の周囲に許容帯を作成し、新しいレコードごとに判定、帯から外れたサンプルを表示、合否カウント、不合格時の停止とホールド、マスクの CSV 保存と読み込み。
- **測定値のリミット**：表の任意の測定に下限と上限を設定。値は緑または赤で表示され、不合格は測定ごと・レコードごとに集計されます。不合格のレコードではビープ音（Windows）、オシロスコープの停止とホールド、CSV・PNG での保存、不合格ログへの書き込みを選べます（無人での長時間試験向け）。PDF レポートには PASS / FAIL が入ります。
- **演算チャンネル：** CH1 + CH2、CH1 - CH2、CH2 - CH1、CH1 × CH2、CH1 / CH2、反転、絶対値、微分、積分、位相ずれのないローパスフィルター、AC 成分。さらに CH1、CH2、時間の**数式**を独自の単位で（W の `ch1 * ch2`、シャント電流なら A の `ch2 / 0.1`、dB の `20 * log10(abs(ch2 / ch1))`。三角関数、指数関数、丸め、min/max）。
- **シリアルデコード：UART**（ボーレート自動検出）、**I2C**、**SPI**、**CAN**（標準・拡張フレーム、スタッフビット除去、CRC と ACK の検査、ビットレート自動検出）、**LIN**（同期バイトからビットレートを測定、ID パリティ、クラシック／エンハンスト・チェックサム）。波形の下と一覧に表示し、一覧は CSV で保存可能。
- CH1 → CH2 の位相を表示する **XY モード**；**アベレージ**（2-256 レコード）と**エンベロープ**、**パーシスタンス**、**電圧ヒストグラム**、**ズームとパン**、**sin(x)/x**、2 本の**リファレンス波形**。

**測定**
- 波形ごとに 39 項目 - 周波数、周期、±デューティ、±パルス幅、立ち上がり・立ち下がり時間、ピークピーク、最大、最小、トップ、ベース、ミドル、振幅、平均、RMS、AC RMS、1 周期の平均と RMS、オーバーシュート、プリシュート、dBV / dBu の RMS、50 Ω での dBm 電力 - と CH1 → CH2 の**遅延と位相**。
- 新規：**±スルーレート**、上側（90 %）と下側（10 %）レベル、**面積と 1 周期の面積**、**クレストファクター**、**最大値・最小値の時刻**、**バースト幅**、**±パルス数とエッジ数**。
- **統計**付きの表（値、平均、最小、最大、σ、回数）と各行のミニトレンド；任意の測定の**トレンド**グラフ；実サンプルにスナップする**時間・電圧カーソル**；マーカー。**表のコピー**（1 行でも可）：書式付きの値または単位付きの数値として表計算ソフトへ。行を右クリックするとトレンド、リミット、削除。
- **波形の名前**（Vin、Vout など）を画面のマーカー横、表、グラフ、レポートに表示。ファイルとコマンドでは CH1、CH2、MATH のまま。

**グラフ** - 記録を PC でじっくり調べるためのワークスペース
- 1、2、4 枚のグラフを並べて表示：**波形、スペクトル、XY、ヒストグラム、測定値のトレンドと分布**。それぞれソースと設定を個別に持ちます。
- **ツール：** ホイールでズーム（x、Shift：y、Ctrl：両方）、**範囲ズーム**、パン、ズームの取り消し、全体表示。線形または**対数軸**。時間軸・周波数軸はグラフ間で**連動**。
- **マーカー A と B** と、その間のライブ表：A と B の値、B - A、最小、最大、平均、RMS、ピーク・ツー・ピーク、σ、Δt と 1/Δt。グラフに貼り付ける**メモ**。全トレースのポインタ読み取り。
- **スナップショット：** 画面のトレースを保持し、後の記録と（破線で）比較。CSV をトレースとして読み込むことも可能。
- 選択したグラフ、または全グラフを 1 枚の図として**エクスポート**：**PNG**（最大 4K）、**SVG**（ベクター）、**PDF**、**CSV**。ダークまたはライト（印刷用）、タイトル・日付・統計表付きで、マーカー・メモ・ズームを含め画面どおりに描画。クリップボードへ**画像としてコピー**。

**記録とエクスポート**
- 直近 100-5000 レコードの**履歴**：画面をホールドして矢印キーでさかのぼれます。
- **すべてのレコード**を CSV に記録、または長時間の測定用に**測定ログ**。
- ワンクリック**エクスポート**（PNG、CSV、WAV、スペクトル CSV）、名前を付けて保存で **TXT（Excel）、JSON、NumPy**、1 ページの **PDF レポート**、**画面のコピー**（印刷用に反転も可）。
- **セットアップファイル**：解析設定と、オシロスコープのチャンネル・タイムベース・トリガー・取り込み・ジェネレーター設定を 1 つのテキストファイルに保存（読み込んだセットアップがジェネレーター出力をオンにすることはありません）。
- **セッション**：履歴全体（各レコードとその設定）を圧縮された 1 つの `.husbb` ファイルに保存し、後でどの PC でもオシロスコープなしで開いて、レコードを順に見たり、測定・デコード・エクスポートしたりできます。測定統計とトレンドはセッション全体を対象にします。`.husbb` または `.ron` ファイルをウィンドウにドロップすると開きます。**最近使ったファイル**（エクスポートメニュー、Ctrl+K）に最近のセッションと設定が並びます。
- **リモート制御**（設定でオンにするまでオフ）：同じ PC 上のスクリプト（Python、MATLAB、LabVIEW）が TCP 経由で SCPI 形式のコマンドを送り、測定値と波形を読み取り、オシロスコープとジェネレーターの設定を変更し、ファイルを保存できます。その間も HUSBB はオシロスコープを表示し続けます。接続できるのはローカルのプログラムだけです。[docs/REMOTE.md](docs/REMOTE.md) と [examples/remote.py](examples/remote.py) を参照。

**安全設計** - HUSBB は固定リストにあるコマンドだけを送ります。ファームウェアにある工場出荷用・EEPROM・校正コマンドはコードで拒否されます。**デモモード**はジェネレーターを含めて DSO2D15 を模擬します。

設定で切り替えられる **3 つのテーマ**：**Bugra**（既定）- 暖かい黒と緑のアクセント 1 色、丸みのある
コントロール。**Bugra light** - 印刷向きの白い画面と暖かい紙色。**Lab** - 濃紺の背景にスレート色の
パネルとチャンネルカード。

**すばやい操作** - **Ctrl+K** で数文字からコマンドを検索し（「meas rise ch2」「export」「xy」）、Enter で実行。
**インターフェースの大きさ**は設定または Ctrl + / Ctrl - で 90～150 %。小さなノート PC の画面ではツールバーが
アイコン表示になります。オシロスコープが接続されるまで、画面には接続がどこまで進んだか（VISA ドライバー、USB、
セッション）と各段階で試すことが表示されます。初回起動時には、画面上でマウスでできることを短いカードで紹介します。

![グラフ：マーカー A・B とメモ付きの波形、スペクトル、ヒストグラム、周波数トレンド。それぞれにスナップショットと統計（デモモード）](docs/screenshot-graphs.png)

![時間波形とスペクトル：ピーク、THD、演算と FFT の設定（デモモード）](docs/screenshot-fft.png)

![エンベロープ、パーシスタンス、ヒストグラム、測定のトレンド（デモモード）](docs/screenshot-analysis.png)

![ジェネレーター：ARB2 に書き込んだ任意波形を CH1 で表示、スペクトルとスペクトログラム付き（デモモード）](docs/screenshot-generator.png)

![共振のあるローパスフィルターの周波数応答：利得と位相、-3 dB 帯域幅と位相余裕、内蔵ジェネレーターでスイープ（デモモード）](docs/screenshot-bode.png)

## ダウンロード

[Releases](https://github.com/bugragungoz/HUSBB/releases/latest) から：
- **`HUSBB-<バージョン>-x64.msi`** - インストーラー：HUSBB を *Program Files* にインストールし、スタートメニューとデスクトップにショートカットを作成します。*設定 -> アプリ* からアンインストールできます。設定は更新後も保持されます。
- **`HUSBB-<バージョン>.exe`** - 同じプログラムのポータブル版（ファイル 1 つ、インストール不要）。

各バージョンの変更点：[CHANGELOG.md](CHANGELOG.md)（英語）。

Windows がオシロスコープと通信するために必要なのは VISA だけで、これは Hantek 純正ソフトとまったく同じです - Hantek の CD には Keysight IO Libraries のインストーラー（`Driver/IOLibSuite_*.exe`）まで入っています。無い場合は HUSBB がダウンロード先を表示します。HUSBB はコード署名されていないため、Windows SmartScreen が一度だけ確認を求めることがあります：*詳細情報* -> *実行*。

## 動作環境

- Windows 10 または 11（64 ビット）と Hantek DSO2D15（ファームウェア 3.0.1(250418.00) でテスト済み）。
- USBTMC に対応した VISA。オシロスコープがデバイスマネージャーの *USB Test and Measurement Devices* に表示される必要があります：Keysight IO Libraries または R&S VISA（R&S VISA 7.2 と IVI `ausbtmc` ドライバーでテスト済み）。HUSBB は実行時に `visa64.dll` を読み込みます。
- オシロスコープ**背面**の USB-B ポート。
- 描画は Direct3D 12、使えない場合は Vulkan（OpenGL は使いません。一部の AMD OpenGL ドライバーが起動時にクラッシュするため）。`WGPU_BACKEND=vulkan` で Vulkan を強制。

### DSO2D15 の接続が切れる場合

すべてのポートが USB 3.x のノート PC では、DSO2D15 が 30 秒から 5 分ほどでバスから外れました。通信がまったくないときも、バッテリー駆動のときも同様です（Windows には Kernel-PnP イベント 1010 *"surprise removed as it is reported as missing on the bus"* が記録されます）。**ノート PC とオシロスコープの間に普通の USB 2.0 ハブを入れると解決しました。** `tools/idle_watch.ps1` でこのテストを再現できます。

## キーとマウス

| | |
|---|---|
| Space / S | 実行-停止 / シングル（オシロスコープ側） |
| H、← / → | ホールド、履歴を前後に移動 |
| E | エクスポート（グラフ：選択中のグラフを PNG で） |
| F11 | 全画面 |
| F | 次の表示（時間、時間 + FFT、FFT、XY、グラフ） |
| Esc | ライブに戻る、ズームをリセット |
| F1 | すべてのキーとマウス操作 |
| Ctrl+K | コマンドの検索と実行 |
| Ctrl + / Ctrl - / Ctrl 0 | 表示の拡大 / 縮小 / 100 % |
| 1、2、M、T、▼ をドラッグ | 波形、トリガーレベル、トリガー位置を移動 |
| ホイール、ドラッグ | 時間軸のズームとパン（スペクトル：周波数、Shift+ホイール：dB 目盛り） |
| ダブルクリック / 右クリック | マーカーの追加 / 削除、または画面メニュー |
| グラフ：V Z M N | 調査、範囲ズーム、マーカー A/B、メモ |
| グラフ：A、Backspace、Delete、C | 全体表示、ズーム取り消し、マーカーとメモを消去、スナップショット |
| グラフ：ホイール、Shift / Ctrl + ホイール | x、y、両方をズーム。右クリックでグラフメニュー |

## ビルドと実行

[Rust](https://rustup.rs)（stable、MSVC ツールチェーン）が必要です：

```bash
cargo build --release
```

`dist\` にインストーラーとポータブル exe を作成（WiX Toolset 5 が必要。準備用の 2 つのコマンドはスクリプト冒頭にあります）：

```powershell
tools\build_msi.ps1
```

```bash
target\release\HUSBB.exe
```

コマンドラインオプション（主に自動化用）：

```
--demo                       模擬オシロスコープ、USB には何も送らない
--resource <VISA 名>         最初に見つかったものではなく、このオシロスコープを使う
--view time|split|fft|xy|graphs|bode|editor
                             この表示で起動
--dock scope|analysis|measure|record
--cursors track|voltage      カーソルを表示した状態で起動
--screenshot <file.png>      --after 秒後（既定 8 秒）にウィンドウを保存して終了
--set theme=bugra|bugra-light|lab
                             このテーマで起動
--set setup=<ファイル.ron>   セットアップファイルを開く（オシロスコープ部分は接続後に送信）
--set session=<ファイル.husbb> 保存したセッションを開く
--set limit=<行>:<下限>:<上限>
                             測定表の行のリミット（1 = 先頭行。どちらかの境界は空でも可）
--set remote=on|<ポート>     この PC 上のスクリプトに TCP 経由での HUSBB の制御を許可（docs/REMOTE.md）
--set mathf=<数式>           数式による演算チャンネル（例："ch1 * ch2"）
--set mathunit=<単位>        その単位：V、A、W、Ω、V²、V/V、dB、°、%
<ファイル>                   セッション（.husbb）またはセットアップ（.ron）を開く（「プログラムから開く」と同じ）
--set bode=run               周波数応答スイープを開始
--set link=off               ライブリンクをオフで起動（オシロスコープには何も送信しない）
--set name1=<名前>           CH1 の名前（name2、namem：CH2、MATH）
--set open=help|settings|commands
                             ダイアログを開く。--set commands=<語> でコマンド検索に入力
```

`HUSBB_VISA=<パス>` で VISA ライブラリを明示的に指定できます（Linux と macOS では NI、R&S、Keysight の VISA も通常の場所から探します）。

ハードウェアの確認（DSO2D15 接続時）：

```bash
cargo run --example probe
```

```bash
cargo run --example link
```

ユニットテスト（信号処理と、実機の DSO2D15 から `tests/data` に記録したパケット）：

```bash
cargo test
```

## 構成

| | |
|---|---|
| `src/visa.rs` | 実行時に読み込む VISA バインディング |
| `src/protocol.rs` | `:WAVeform:DATA:DISP?` ストリームのパーサー |
| `src/scope.rs` | DSO2D15 のコマンドと設定 |
| `src/acquire.rs` | アクイジションスレッド、live link、再接続、デモ用ソース |
| `src/demo.rs` | 模擬 DSO2D15 |
| `src/props.rs` | オシロスコープとジェネレーターの設定、コマンドの許可リスト |
| `src/awg.rs` | 任意波形：形状、数式、ファイル、書き込み形式 |
| `src/expr.rs` | 数式：パーサーと評価（演算チャンネルとジェネレーター用） |
| `src/decode.rs` | UART、I2C、SPI、CAN、LIN のデコーダー |
| `src/bode.rs` | 周波数応答スイープ、利得と位相、帯域幅と余裕 |
| `src/mask.rs` | 合否判定マスク：許容帯、判定、CSV |
| `src/limits.rs` | 測定値のリミット：境界、判定、不合格ログ |
| `src/setup.rs` | オシロスコープの状態のセットアップ化と復元コマンド |
| `src/session.rs` | セッションファイル：履歴のレコードとその設定（圧縮） |
| `src/remote.rs` | リモート制御：SCPI コマンド、ローカル TCP サーバー |
| `src/formats.rs` | TXT、JSON、NumPy、PDF 出力 |
| `src/measure.rs` | 測定、遅延と位相、数値の書式 |
| `src/spectrum.rs` | FFT、窓関数、ピーク、THD / SNR / SINAD / ENOB |
| `src/dsp.rs` | 演算チャンネル、ローパスフィルター、sin(x)/x、統計 |
| `src/record.rs` | 記録、測定ログ、WAV、リファレンスファイル |
| `src/chart.rs` | グラフモデル、軸と目盛り、統計、SVG / PNG / CSV 出力 |
| `src/ui/` | ウィンドウ、画面（時間、FFT、XY）、パネル、測定表、トレンド |
| `src/ui/graph.rs`、`plot.rs` | グラフワークスペースと対話型プロット |
| `src/ui/bode.rs`、`mask_test.rs`、`limit_test.rs`、`setup_file.rs`、`session_file.rs`、`remote_ctl.rs` | ボード線図ビュー、マスクテスト、リミット、セットアップファイルとセッションファイル、リモートコマンド |
| `src/ui/theme.rs`、`icons.rs`、`widgets.rs` | テーマ、アイコンセット、コントロール |
| `installer/`、`tools/build_msi.ps1` | Windows インストーラーパッケージ（WiX） |
| `docs/PROTOCOL.md` | ファームウェア解析の結果 |
| `docs/REMOTE.md`、`examples/remote.py` | リモート制御コマンドと Python クライアント |

## 作り方

HUSBB は **Claude Opus 5.5** で作られました。DSO2D15 のプロトコルは、オシロスコープ純正のファームウェアアップデートと Hantek の PC ソフトウェアをリバースエンジニアリングして解明しました。解析はファイルの静的解析のみで、オシロスコープには何も書き込み・書き換えをしていません。HUSBB はフロントパネルでもできる操作だけを送ります。

## クレジット

先行するプロトコル調査：[phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) と [EEVblog の DSO2000 スレッド](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/)。機能のアイデアはほかのオープンな Hantek プロジェクトから得ました（コードは使用していません）：[OpenHantek6022](https://github.com/OpenHantek/OpenHantek6022)、[OpenHantek](https://github.com/OpenHantek/openhantek)、[adapt-to-it/hantek-oscilloscope](https://github.com/adapt-to-it/hantek-oscilloscope)、[hantek1008py](https://github.com/mfg92/hantek1008py)、[hantek-dso2000-quick-fetch](https://github.com/phmarek/hantek-dso2000-quick-fetch)。フォント：[Geist](https://github.com/vercel/geist-font) と [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono)（いずれも SIL Open Font License 1.1、`assets/fonts/OFL-*.txt`）。Hantek とは無関係です。このリポジトリには Hantek のソフトウェアやファームウェアは含まれていません。

## ライセンス

[MIT](LICENSE)
