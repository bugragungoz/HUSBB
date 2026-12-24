> [!WARNING]
> **v0.4.0 has not been tested on a real oscilloscope yet.** I tried the previous version, [v0.3.0](https://github.com/bugragungoz/HUSBB/releases/tag/v0.3.0), a little on my own DSO2D15. The new one has only passed its automated tests and been used in demo mode, so check values that matter against the scope's own screen. If something does not work, go back to v0.3.0 and open an issue.

<p align="center">
  <img src="assets/icon.svg" width="96" alt="HUSBB logo: a green sine wave on a dark scope screen">
</p>

<h1 align="center">HUSBB</h1>
<p align="center"><b>Hantek DSO2D15 USB Bridge</b> - the DSO2D15 on your PC: both channels live, analysed with the laptop's power.</p>

<p align="center">
  <b>English</b> |
  <a href="README.tr.md">Türkçe</a> |
  <a href="README.zh-CN.md">简体中文</a> |
  <a href="README.ja.md">日本語</a> |
  <a href="README.de.md">Deutsch</a> |
  <a href="README.es.md">Español</a> |
  <a href="README.ru.md">Русский</a>
</p>

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases"><b>Download</b></a> · <a href="docs/MANUAL.md">User manual</a> · <a href="docs/FEATURES.md">All features</a> · <a href="CHANGELOG.md">Changes</a></p>

![HUSBB: CH1 and CH2, time cursors, measurement table with statistics (demo mode)](docs/screenshot-scope.png)

HUSBB is a Windows app for the **Hantek DSO2D15** oscilloscope. It shows both channels live over USB, analyses
them on the PC and turns them into figures for reports, without Hantek's own software. It is written for the
DSO2D15 only.

## Features

- **Live screen:** both channels from the same acquisition, about 1.5 records a second (the scope's USB limit); channels, timebase and trigger set from the PC.
- **Figures for reports:** texts, arrows, cursors, magnified details, fitted curves and theory; PNG, SVG and PDF.
- **Measurements:** 40 per channel with statistics, trends, limits and pass/fail masks.
- **Spectrum and harmonics:** FFT, THD, and harmonics as bars like on a power analyser.
- **Recording:** hours of records in one file, opened again without the scope; CSV import and export.
- **Bode plot:** gain and phase, swept with the built-in generator.
- **Generator:** all its waveforms, and an editor for your own.
- **Decoding:** UART, I2C, SPI, CAN, LIN and 1-Wire.

| Figure editor | Harmonics |
|---|---|
| ![Figure editor](docs/screenshot-figure.png) | ![Harmonics](docs/figure-harmonics.png) |

## Installation

1. Download **one** of these from [Releases](https://github.com/bugragungoz/HUSBB/releases): `HUSBB-0.4.0-x64.msi` (installer) or `HUSBB-0.4.0.exe` (portable, nothing to install).
2. Install a VISA if there is none: Keysight IO Libraries or R&S VISA. HUSBB shows a link when it is missing.
3. Connect the scope's **rear** USB port to a PC with 64-bit Windows 10 or 11 and start HUSBB.
4. HUSBB is not code-signed. If SmartScreen asks: **More info** > **Run anyway**.

If the scope keeps disconnecting, put a plain USB 2.0 hub in between; that fixed it on my laptop. More in the
[troubleshooting section](docs/MANUAL.md#15-troubleshooting).

## Development

With [Rust](https://rustup.rs) (stable):

```bash
cargo run --release -- --demo   # simulated scope, no hardware needed
cargo test                      # tests
```

Installer, command-line options and code layout: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). The USB protocol: [docs/PROTOCOL.md](docs/PROTOCOL.md). Control from scripts: [docs/REMOTE.md](docs/REMOTE.md).

## How it was made

Built with Claude Opus 5.5 and 5.6. The protocol was recovered by analysing the scope's firmware update file and
Hantek's PC software; nothing was written to the scope's firmware. Thanks to [phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) and the [EEVblog](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/) thread for earlier
work; [all credits](docs/DEVELOPMENT.md#credits). Not affiliated with Hantek.

## License

[MIT](LICENSE)
