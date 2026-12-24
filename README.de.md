> [!WARNING]
> **v0.4.0 wurde noch nicht an einem echten Oszilloskop getestet.** Die vorige Version, [v0.3.0](https://github.com/bugragungoz/HUSBB/releases/tag/v0.3.0), habe ich an meinem eigenen DSO2D15 ein wenig ausprobiert. Die neue hat bisher nur die automatischen Tests bestanden und lief im Demo-Modus; wichtige Werte bitte mit dem Bildschirm des Oszilloskops vergleichen. Falls etwas nicht funktioniert: zurück zu v0.3.0 und ein Issue öffnen.

<p align="center">
  <img src="assets/icon.svg" width="96" alt="HUSBB-Logo: eine grüne Sinuswelle auf einem dunklen Oszilloskop-Bildschirm">
</p>

<h1 align="center">HUSBB</h1>
<p align="center"><b>Hantek DSO2D15 USB Bridge</b> - das DSO2D15 auf dem PC: beide Kanäle live, ausgewertet mit der Rechenleistung des Laptops.</p>

<p align="center">
  <a href="README.md">English</a> |
  <a href="README.tr.md">Türkçe</a> |
  <a href="README.zh-CN.md">简体中文</a> |
  <a href="README.ja.md">日本語</a> |
  <b>Deutsch</b> |
  <a href="README.es.md">Español</a> |
  <a href="README.ru.md">Русский</a>
</p>

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases"><b>Herunterladen</b></a> · <a href="docs/MANUAL.md">Handbuch (englisch)</a> · <a href="docs/FEATURES.md">Alle Funktionen (englisch)</a> · <a href="CHANGELOG.md">Änderungen (englisch)</a></p>

![HUSBB: CH1 und CH2, Zeitcursor, Messtabelle mit Statistik (Demo-Modus)](docs/screenshot-scope.png)

HUSBB ist eine Windows-App für das Oszilloskop **Hantek DSO2D15**. Sie zeigt beide Kanäle live über USB, wertet sie
auf dem PC aus und macht daraus Abbildungen für Berichte, ohne die Software von Hantek. Sie ist nur für das DSO2D15
geschrieben.

## Funktionen

- **Live-Bildschirm:** beide Kanäle aus derselben Erfassung, etwa 1,5 Datensätze pro Sekunde (die USB-Grenze des Oszilloskops); Kanäle, Zeitbasis und Trigger vom PC aus.
- **Abbildungen für Berichte:** Texte, Pfeile, Cursor, vergrößerte Ausschnitte, angepasste Kurven und Theorie; PNG, SVG und PDF.
- **Messungen:** 40 pro Kanal mit Statistik, Trends, Grenzwerten und Gut/Schlecht-Masken.
- **Spektrum und Oberwellen:** FFT, THD und Oberwellen als Balken wie bei einem Leistungsanalysator.
- **Aufzeichnung:** stundenlang in eine Datei, auch ohne Oszilloskop wieder zu öffnen; CSV-Import und -Export.
- **Bode-Diagramm:** Verstärkung und Phase, mit dem eingebauten Generator durchfahren.
- **Generator:** alle Signalformen und ein Editor für eigene.
- **Dekodierung:** UART, I2C, SPI, CAN, LIN und 1-Wire.

| Abbildungseditor | Oberwellen |
|---|---|
| ![Abbildungseditor](docs/screenshot-figure.png) | ![Oberwellen](docs/figure-harmonics.png) |

## Installation

1. **Eine** der Dateien von [Releases](https://github.com/bugragungoz/HUSBB/releases) herunterladen: `HUSBB-0.4.0-x64.msi` (Installation) oder `HUSBB-0.4.0.exe` (portabel, ohne Installation).
2. Falls keine VISA vorhanden ist, eine installieren: Keysight IO Libraries oder R&S VISA. Fehlt sie, zeigt HUSBB einen Link.
3. Den **hinteren** USB-Anschluss des Oszilloskops mit einem PC (Windows 10 oder 11, 64 Bit) verbinden und HUSBB starten.
4. HUSBB ist nicht signiert. Falls SmartScreen fragt: **Weitere Informationen** > **Trotzdem ausführen**.

Bricht die Verbindung immer wieder ab, hilft ein einfacher USB-2.0-Hub dazwischen; an meinem Laptop war das die Lösung.
Mehr dazu [im Handbuch](docs/MANUAL.md#15-troubleshooting).

## Entwicklung

Mit [Rust](https://rustup.rs) (stable):

```bash
cargo run --release -- --demo   # simuliertes Oszilloskop, ohne Hardware
cargo test                      # Tests
```

Installationspaket, Kommandozeilenoptionen und Aufbau des Codes: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). Das USB-Protokoll: [docs/PROTOCOL.md](docs/PROTOCOL.md). Steuerung per Skript: [docs/REMOTE.md](docs/REMOTE.md). (Alle auf Englisch.)

## Wie es entstanden ist

Entstanden mit Claude Opus 5.5 und 5.6. Das Protokoll wurde aus der Firmware-Update-Datei des Oszilloskops und der
PC-Software von Hantek ermittelt; an der Firmware des Oszilloskops wurde nichts verändert. Dank an [phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) und den [EEVblog](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/)-Thread
für frühere Arbeiten; [alle Danksagungen](docs/DEVELOPMENT.md#credits). Keine Verbindung zu Hantek.

## Lizenz

[MIT](LICENSE)
