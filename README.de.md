> [!NOTE]
> **Noch nicht am Oszilloskop getestet:** [0.4.0](https://github.com/bugragungoz/HUSBB/releases/tag/v0.4.0) ist eine Vorabversion. Sie besteht die automatischen Tests und läuft im Demo-Modus, wurde aber noch nicht an einem echten DSO2D15 ausprobiert. Der Download unten ist 0.3.0.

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

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases/latest"><b>HUSBB herunterladen</b></a> · <a href="docs/MANUAL.md">Handbuch (englisch)</a></p>

![HUSBB: CH1 und CH2, Zeitcursor, Messtabelle mit Statistik (Demo-Modus)](docs/screenshot-scope.png)

HUSBB ist eine native Windows-App (Rust, egui auf wgpu) für das Oszilloskop **Hantek DSO2D15**.
Sie liest beide Kanäle aus derselben Erfassung über USB, zeichnet sie wie das Oszilloskop selbst
und kann dann, was das Oszilloskop nicht kann: Spektral- und Oberwellenanalyse, einen Mathe-Kanal,
Statistik und Trends der Messungen, einen durchblätterbaren Verlauf der Datensätze,
Daueraufzeichnung und fertige Abbildungen für Berichte mit angepassten Kurven - ganz ohne
Hantek-PC-Software. Geschrieben für und getestet nur mit dem DSO2D15.

<p align="center">
  <img src="docs/figure-fit.png" width="49%" alt="Mit HUSBB erstellte Abbildung: Entladung eines RC-Tiefpasses mit angepasster Exponentialkurve und Zeitkonstante in der Tabelle">
  <img src="docs/figure-harmonics.png" width="49%" alt="Mit HUSBB erstellte Abbildung: Harmonische eines Rechtecks vor und hinter einem RC-Tiefpass als Balken, mit der Theorie">
</p>

## Warum es das gibt

Mit der Firmware **3.0.1 (2025-04-18)** zeigt die PC-Software von Hantek für das DSO2D15 nichts an:
Sie fragt `PRIVate:WAVeform:DATA:ALL?` ab, worauf diese Firmware nicht mehr antwortet. Das
dokumentierte `:WAVeform:DATA:ALL?` antwortet zwar, schickt aber bei zwei eingeschalteten Kanälen
einen Kanal doppelt.

Das Reverse Engineering der DSO2D15-Firmware brachte `:WAVeform:DATA:DISP?` zutage: jeder
eingeschaltete Kanal, jeweils aus seinem eigenen Puffer derselben Erfassung - genau der Datensatz,
den das Oszilloskop gerade zeichnet. HUSBB nutzt diesen Befehl, deshalb gibt es kein Umschalten
zwischen Kanälen, keine verlorenen Abtastwerte (alle 3850 Bildschirmpunkte pro Kanal) und ein echtes
Zeitverhältnis zwischen CH1 und CH2. Sobald beide Kanäle auf dem PC sind, wird alles Weitere dort
berechnet. Details: [docs/PROTOCOL.md](docs/PROTOCOL.md) (Englisch).

## Funktionen

**Oszilloskop**
- Beide Kanäle live in den Farben des Oszilloskops (CH1 gelb, CH2 grün), etwa 1,5 neue
  Datensätze pro Sekunde - das eigene USB-Limit des DSO2D15.
- **Live-link-Schalter.** Aus: HUSBB sendet nichts, und das DSO2D15 entsperrt seine Tasten nach
  etwa 5 s. Ein: HUSBB übernimmt wieder.
- Alles, was das Oszilloskop über USB anbietet, nach jeder Änderung zurückgelesen: Run / Stop,
  Single, Auto Setup; Kanal ein/aus, V/div, Position, **Kopplung (DC/AC/GND), Tastkopf (1x-1000x),
  20-MHz-Begrenzung, Invertierung**; Time/div, **horizontale Position, YT / XY / Roll**; die eigene
  **Erfassungsart (Normal, Mittelung, Peak Detect, High Resolution) und Speichertiefe**.
- **Acht Triggerarten:** Flanke, Pulsbreite, Steilheit, Timeout, Fenster, Intervall, Runt und
  Video, mit Holdoff, Rauschunterdrückung und Force; eine 50-%-Pegeltaste aus dem Signal.
- **Auf dem Bildschirm wie am Oszilloskop:** die Kanalmarke ziehen verschiebt die Kurve, die
  **T**-Marke setzt den Triggerpegel, das **▼** die Triggerposition - die Kurve folgt dem Zeiger,
  die Einstellung geht beim Loslassen an das Oszilloskop; ein Doppelklick zentriert. Ein
  **Kontextmenü** (Rechtsklick) fügt eine Messung der Kurve unter dem Zeiger hinzu und schaltet
  Cursor, Halten, Kopieren und Export.
- **Der Bildschirm des Oszilloskops** als Bild (`:DISPlay:DATA?`).

**Generator (das "D" im DSO2D15)**
- Ausgang ein/aus; Sinus, Rechteck, Rampe, Exponential, Rauschen, DC und die vier freien Speicher;
  Frequenz, Amplitude, Offset und Tastgrad; **AM-/FM-Modulation** und **Burst**.
- **Kurveneditor:** Formen (Sinc, Gauß, gedämpfter Sinus, EKG, Treppe, ...), eine **Formel**
  (`sin(2*pi*3*x) * exp(-2*x)`), **Freihandzeichnen**, Import aus CSV / TXT / WAV / `.arb` oder aus
  einer erfassten Kurve, Export als `.arb` (das eigene Format des Oszilloskops) oder CSV und
  **Laden nach ARB1-ARB4** - dasselbe Protokoll wie der WaveEditor von Hantek, aus diesem und der
  Firmware ermittelt.

**Auswertung auf dem PC**
- **Spektrum (FFT)** von CH1, CH2 und Mathe-Kanal: Rechteck-, Hann-, Hamming-, Blackman-Harris- und
  Flattop-Fenster, dBV-Skala, lineare oder logarithmische Frequenzachse, Mittelung oder Peak-Hold,
  Peak-Liste, **THD, THD+N, SFDR, SNR, SINAD und ENOB**, Oberwellenpegel in dBc sowie ein
  **Spektrogramm**. Die Ansicht zeigt von selbst **die ersten zehn Harmonischen des Signals**,
  benennt sie in der Peak-Liste und folgt ihnen; ein Doppelklick zeigt den ganzen Bereich.
- **Harmonische als Balken, wie an einem Netzanalysator**: wie viel von jedem Vielfachen der
  Grundfrequenz im Signal steckt, bis zur 10., 25. oder 50., in Prozent, als Effektivwert oder in dB,
  für CH1, CH2 und Mathe nebeneinander, mit dem **THD**. Über ganze Perioden berechnet: ein Rechteck
  hat seine 33,3 %, 20,0 % und 14,3 % bei jeder Zeitbasis. Ein Klick auf eine Harmonische zeichnet die
  Summe aller bis zu ihr über die Kurve.
- **Frequenzgang (Bode-Diagramm)** mit dem eingebauten Generator: logarithmischer Sinus-Sweep,
  Zeitbasis und V/div für jede Frequenz automatisch, Verstärkung und Phase aus beiden Kanälen,
  **-3-dB-Bandbreite, Phasen- und Amplitudenreserve** im Diagramm, Export als PNG, SVG, PDF oder
  CSV.
- **Maskentest (Pass/Fail):** ein Toleranzband um eine Kurve, jede neue Aufnahme wird geprüft,
  fehlerhafte Punkte markiert, Zähler, Stopp und Halten bei Fehler, Masken als CSV speichern und laden.
- **Grenzwerte für Messungen:** ein unterer und ein oberer Grenzwert für jede Messung der Tabelle;
  Werte werden grün oder rot, Fehler je Messung und je Aufnahme gezählt, und eine fehlerhafte
  Aufnahme kann piepen (Windows), das Oszilloskop stoppen und die Aufnahme halten, als CSV und PNG
  gespeichert und in ein Fehlerprotokoll geschrieben werden - für unbeaufsichtigte Läufe. Der
  PDF-Bericht zeigt PASS / FAIL.
- **Mathe-Kanal:** CH1 + CH2, CH1 - CH2, CH2 - CH1, CH1 × CH2, CH1 / CH2, Invertieren, Betrag,
  Ableitung, Integral, phasenfreier Tiefpass, AC-Anteil - und eine **Formel** aus CH1, CH2 und der
  Zeit mit eigener Einheit (`ch1 * ch2` in W, `ch2 / 0.1` in A für einen Shunt,
  `20 * log10(abs(ch2 / ch1))` in dB; Winkel-, Exponential-, Rundungs- und Min/Max-Funktionen).
- **Serielle Dekodierung: UART** (mit Baudraten-Erkennung), **I2C**, **SPI**, **CAN** (Standard- und
  Extended-Frames, Stuff-Bits, CRC und ACK geprüft, Bitraten-Erkennung), **LIN** (Bitrate aus dem
  Sync-Byte, ID-Parität, klassische und erweiterte Prüfsumme) und **1-Wire** (Reset und Presence,
  ROM-Befehle und -Codes mit CRC-Prüfung, Suche, Overdrive; das Scratchpad eines DS18B20 wird als °C
  angezeigt), unter der Kurve und als Liste, die sich als CSV speichern lässt. Zeigen auf einen
  Eintrag der Liste markiert ihn auf dem Bildschirm; ein Klick hält den Datensatz und zoomt darauf.
- **XY-Modus** mit der Phase CH1 → CH2; **Mittelung** (2-256 Datensätze) und **Hüllkurve**,
  **Nachleuchten**, **Spannungshistogramm**, **sin(x)/x**, zwei **Referenzkurven**.
- **Zoomen und Verschieben** mit Mausrad und Maus; ein **Streifen mit der ganzen Aufzeichnung** am
  oberen Rand zeigt, welcher Teil zu sehen ist, und sein Rahmen lässt sich ziehen.

**Messungen**
- 40 pro Kurve - Frequenz, Periode, ±Tastgrad, ±Breite, Anstiegs- und Abfallzeit, Spitze-Spitze,
  Maximum, Minimum, Dach, Basis, Mitte, Amplitude, Mittelwert, RMS, AC-RMS, Mittelwert und RMS einer
  Periode, Überschwingen, Vorschwingen, RMS in dBV / dBu, Leistung in dBm an 50 Ω - dazu CH1 → CH2
  **Verzögerung und Phase**.
- Neu: **±Anstiegsrate (Slew Rate)**, oberer (90 %) und unterer (10 %) Pegel, **Fläche und
  Periodenfläche**, **Crest-Faktor**, **THD**, **Zeitpunkt von Max. und Min.**, **Burst-Breite**,
  **±Puls- und Flankenanzahl**.
- Eine Tabelle mit **Statistik** (Wert, Mittel, Min, Max, σ, Anzahl) und Mini-Kurve pro Zeile; ein
  **Trend**-Diagramm jeder Messung; **Zeit- und Spannungscursor** auf echten Abtastwerten; Marker.
  Die **Tabelle kopieren** (oder eine Zeile) für eine Tabellenkalkulation, formatiert oder als
  reine Zahlen mit Einheit; Rechtsklick auf eine Zeile für Trend, Grenzwerte oder Entfernen.
  Zeilen per Ziehen umsortieren; Entf entfernt die ausgewählte. Jede Messung hat eine kurze
  Definition: mit dem Zeiger auf ihren Namen im Tab Measure zeigen.
- **Einen Teil der Aufzeichnung messen**: die ganze Aufzeichnung, den sichtbaren Ausschnitt
  (Zoom) oder den Bereich zwischen den Zeitcursorn; der Rest des Bildschirms wird abgedunkelt.
  **Statistik pro Periode** zählt bei Periode, Frequenz, Pulsbreiten, Tastgrad, Anstiegs- und
  Abfallzeit jede Periode einer Aufzeichnung, sodass Min, Max und σ den Jitter von Periode zu
  Periode zeigen. Die Schaltfläche über der Tabelle stellt beides um.
- **Sehen, woher ein Wert kommt**: Zeigen Sie auf eine Messung in der Tabelle - oder vor dem
  Hinzufügen im Bildschirmmenü -, und der Bildschirm markiert die Pegel, Flanken und Abschnitte, an
  denen sie genommen wird (10-%- und 90-%-Pegel und die Flanke einer Anstiegszeit, eine Periode, die
  Verzögerung zwischen den Kanälen), mit einer Zeile dazu, wie gemessen wird. Ein Klick auf die
  Zeile hält die Markierungen fest; Esc entfernt sie.
- **Namen für die Kurven** (Vin, Vout, ...) an ihren Markern auf dem Bildschirm, in der Tabelle, den
  Grafiken und dem Bericht; Dateien und Befehle behalten CH1, CH2 und MATH.

**Grafiken** - ein Arbeitsbereich, um Aufzeichnungen am PC genau anzusehen
- Eine, zwei oder vier Grafiken nebeneinander: **Kurvenform, Spektrum, XY, Histogramm, Messtrend
  und Verteilung** einer Messung, jede mit eigenen Quellen und Einstellungen.
- **Werkzeuge:** Zoom mit dem Mausrad (x; Umschalt: y; Strg: beide), **Rechteck-Zoom**, Verschieben,
  Zoom rückgängig, Einpassen; lineare oder **logarithmische Achsen**; Zeit- oder Frequenzachsen
  über die Grafiken hinweg **gekoppelt**.
- **Marker A und B** mit einer Live-Tabelle dazwischen: Wert bei A und B, B - A, Min, Max,
  Mittelwert, RMS, Spitze-Spitze, σ, Δt und 1/Δt; an die Grafik geheftete **Notizen**; Werte unter
  dem Mauszeiger auf jeder Kurve.
- **Schnappschüsse:** Kurven auf dem Bildschirm behalten und spätere Aufzeichnungen damit
  vergleichen (gestrichelt), oder eine CSV als Kurve importieren.
- Die gewählte Grafik oder alle als eine Abbildung **exportieren**: **PNG** (bis 4K), **SVG**
  (Vektor), **PDF** oder **CSV**, dunkel oder hell (für den Druck), mit Titel, Datum und
  Statistiktabelle - wie auf dem Bildschirm, mit Markern, Notizen und Zoom. **Als Bild kopieren**
  in die Zwischenablage.

**Abbildungen für Berichte** - die Ansicht Figure macht aus einer Aufzeichnung eine Grafik für einen Bericht
- **Send to figure** (Bildschirmmenü, Export-Menü) übernimmt, was der Bildschirm zeigt: Kurven,
  Referenzen, Zoom, Cursor, Marker, die Messungen mit ihrem bisherigen Mittelwert, Minimum und
  Maximum und die Einstellungen des Oszilloskops. Auch das Spektrum, eine **Lissajous-Figur (XY)**,
  ein Bode-Diagramm und jede Grafik der Ansicht Graphs lassen sich übernehmen. CSV- und TXT-Dateien
  (Exporte, Aufzeichnungen, Messprotokolle, Daten anderer Programme) und gespeicherte Abbildungen
  (`.husbbfig`) öffnen sich ebenso.
- **Beschriften**: Text, Pfeile, Linien, Rechtecke, Ellipsen und hervorgehobene Bereiche, die beim
  Zoomen an der Kurve bleiben; **Zeit- und Pegelcursor** mit Anzeige; **Folgepunkte**, die einer
  Kurve folgen und ihren Wert zeigen.
- Farben standardmäßig aus dem Theme; jede Farbe, Linienbreite, Strichart (durchgezogen,
  gestrichelt, gepunktet, strichpunktiert) und jeder **Messpunkt** (Kreis, Quadrat, Dreieck...) frei
  wählbar; Volt pro Teilung und Position je Kurve; Kurven wie abgetastet, **sin(x)/x** oder
  **geglättet**. Export als **PNG (1x, 2x, 4x), SVG oder PDF** oder in die Zwischenablage.
- **Kurven anpassen**: Zeitkonstante, Sinus, Ausschwingen (Frequenz, ζ, Q), Eckfrequenz, Filter
  zweiter Ordnung, Steigung oder Widerstand, jeder Wert mit seinem Standardfehler, die Kurve mit R²;
  oder die **Theorie** über die Messung zeichnen, auch als eigene Formel
  (`R = 1.6k; C = 100n; 3.3*(1 - exp(-t/(R*C)))`). Bei Harmonischen zeigt ein Strich, wo jeder Balken
  enden soll.
- **Neue Daten in einer fertigen Abbildung** (U): Titel, Notizen, Cursor, Namen, Farben und Größe
  bleiben; Messwerte und angepasste Kurven folgen der neuen Aufzeichnung.
- **Gesetzt wie in einem Artikel**: die Einheit einmal im Achsentitel, *Time (ms)*, oder an jeder
  Zahl wie am Oszilloskop; **tief- und hochgestellte Zeichen** (V_out, 10^-6) und eine Palette mit
  Symbolen (Ω, µ, τ, φ, ±...).
- **Schwarz-Weiß mit einem Klick** (B): schwarze Tinte auf weißem Papier, jede Kurve an ihrer
  Strichart und ihren Punkten zu erkennen, für Fachzeitschriften, Abschlussarbeiten und Drucker ohne
  Farbe - das PNG in Graustufen, das PDF ohne Farbe.
- **Für den Druck**: Seiten in **Zentimetern** (seitenbreit, mittel, Spalte eines Artikels oder
  beliebig breit) mit der Beschriftung in **Punkt**; PNG-, SVG- und PDF-Dateien tragen diese Breite.
  PDF als **Vektorgrafik**, eine **Serifenschrift** mit den Breiten von Times New Roman und
  Simulationen aus **LTspice** über der Messung.
- **Jedes exportierte Bild ist signiert**: oben ein Titelband (*HUSBB HantekUSBBridge*), unten ein
  Signaturband (links *bugra*, rechts *github.com/bugragungoz*), im Stil des Themes; beide lassen
  sich in den Einstellungen abschalten.

![Ansicht Figure: eine Aufzeichnung als Abbildung mit Notiz, Pfeil, Cursorn und Folgepunkten, bereit zum Export (Demo-Modus)](docs/screenshot-figure.png)

**Aufzeichnung und Export**
- **CSV so, wie die Tabellenkalkulation es will** - für jede CSV, die HUSBB schreibt: Komma,
  Semikolon oder Tab, Dezimalpunkt oder Dezimalkomma (deutsches Excel), wissenschaftliche oder
  normale Zahlen, Zeit in s, ms oder µs, die Einstellungen des Oszilloskops als `#`-Zeilen.
  Aufzeichnungen und Messprotokolle können nach einer Anzahl Aufzeichnungen oder einer Zeit selbst
  enden; ein Messprotokoll öffnet sich als Abbildung der Werte über der Zeit.
- **Verlauf** der letzten 100-5000 Datensätze: Bild anhalten und mit den Pfeiltasten zurückblättern.
- **Jeden Datensatz** als CSV aufzeichnen oder ein **Messprotokoll** für lange Messungen.
- **Export** per Klick (PNG, CSV, WAV, Spektrum-CSV), Speichern unter als **TXT (Excel), JSON,
  NumPy**, einseitiger **PDF-Bericht** oder **Bildschirm kopieren** (auch invertiert für den Druck).
- **Setup-Dateien:** Analyseeinstellungen und die Kanäle, Zeitbasis, Trigger, Erfassung und
  Generator des Oszilloskops in einer Textdatei (ein geladenes Setup schaltet den Generatorausgang
  nie ein).
- **Sitzungen:** den ganzen Verlauf - jede Aufzeichnung mit ihren Einstellungen - als eine
  komprimierte `.husbb`-Datei speichern und später auf jedem PC ohne Oszilloskop öffnen, um sie
  durchzublättern, zu messen, zu dekodieren und zu exportieren; Messstatistik und Trend umfassen
  dann die ganze Sitzung. Eine `.husbb`- oder `.ron`-Datei zum Öffnen einfach auf das Fenster ziehen;
  **Zuletzt geöffnet** (Export-Menü, Strg+K) listet die letzten Sitzungen und Setups.
- **Fernsteuerung** (aus, bis sie in den Einstellungen eingeschaltet wird): Skripte auf demselben
  Rechner - Python, MATLAB, LabVIEW - senden SCPI-artige Befehle über TCP, lesen Messwerte und
  Kurven, ändern Oszilloskop- und Generatoreinstellungen und speichern Dateien, während HUSBB das
  Oszilloskop zeigt. Nur lokale Programme können sich verbinden; siehe [docs/REMOTE.md](docs/REMOTE.md)
  und [examples/remote.py](examples/remote.py).

**Sicher gebaut** - HUSBB sendet nur Befehle aus einer festen Liste; die Werks-, EEPROM- und
Kalibrierbefehle der Firmware werden im Code abgewiesen. Der **Demo-Modus** simuliert ein DSO2D15
samt Generator.

**Sieben Themes**, umschaltbar in den Einstellungen: **Bugra** (Standard) - warmes Schwarz, ein grüner
Akzent, runde Bedienelemente; **Bugra light** - warmes Papierweiß mit weißem Bildschirm, gut zum
Drucken; **Lab** - schiefergraue Flächen auf tiefem Blau mit Kanalkarten; **Hantek** - der Bildschirm
des DSO2D15 selbst, Farbe für Farbe, mit Raster, Kästen und Beschriftungen; **Graphite** - neutrale
Grautöne und Blau; **Midnight** - tiefes Marineblau und Türkis; **Paper** - kühles Weiß für den
Druck. Abbildungen und exportierte Bilder folgen dem Theme oder einem eigenen.

**Schnell bedient** - **Strg+K** findet jeden Befehl über ein paar Buchstaben ("meas rise ch2",
"export", "xy") und führt ihn mit Enter aus; die **Oberflächengröße** reicht in den Einstellungen
oder mit Strg + und Strg - von 90 bis 150 %, und auf kleinen Laptop-Bildschirmen werden die
Werkzeugleisten zu Symbolen. Bis das Oszilloskop verbunden ist, zeigt der Bildschirm, wie weit die
Verbindung gekommen ist - VISA-Treiber, USB, Sitzung - und was bei jedem Schritt zu tun ist; beim
ersten Start erklärt eine kurze Karte, was die Maus auf dem Bildschirm kann.
**Strg+Z** macht eine auf dem Bildschirm gezogene Einstellung, ein Auto-Setup und eine entfernte
Messung oder Markierung rückgängig; die Bestätigung unten im Bildschirm hat dafür auch eine
Schaltfläche **Undo**.

![Woher ein Wert kommt: Anstiegszeit von CH1 in der Tabelle gewählt, ihre 10-%- und 90-%-Pegel und die gemessene Flanke auf dem Bildschirm markiert (Demo-Modus)](docs/screenshot-marks.png)

![Grafiken: Kurvenform mit Markern A und B und einer Notiz, Spektrum, Histogramm und Frequenztrend, jeweils mit Schnappschuss und Statistik (Demo-Modus)](docs/screenshot-graphs.png)

![Zeit und Spektrum: Peaks, THD, Mathe- und FFT-Einstellungen (Demo-Modus)](docs/screenshot-fft.png)

![Harmonische als Balken: ein Rechteck (CH2) und was ein RC-Tiefpass davon übrig lässt (CH1), darüber die Summe der ersten fünf Harmonischen (Demo-Modus)](docs/screenshot-harmonics.png)

![Hüllkurve, Nachleuchten, Histogramm und der Trend einer Messung (Demo-Modus)](docs/screenshot-analysis.png)

![Generator: eine freie Kurvenform in ARB2, auf CH1 angezeigt, mit Spektrum und Spektrogramm (Demo-Modus)](docs/screenshot-generator.png)

![Frequenzgang eines Tiefpasses mit Resonanz: Verstärkung und Phase, -3-dB-Bandbreite und Phasenreserve, mit dem eingebauten Generator gemessen (Demo-Modus)](docs/screenshot-bode.png)

## Download

Unter [Releases](https://github.com/bugragungoz/HUSBB/releases/latest):
- **`HUSBB-<Version>-x64.msi`** - Installer: HUSBB kommt nach *Program Files*, mit Verknüpfung im
  Startmenü und auf dem Desktop; entfernen unter *Einstellungen -> Apps*. Die Einstellungen bleiben
  bei Updates erhalten.
- **`HUSBB-<Version>.exe`** - dasselbe Programm als eine portable Datei, ohne Installation.

Was sich in jeder Version geändert hat: [CHANGELOG.md](CHANGELOG.md) (Englisch).

Damit Windows mit dem Oszilloskop sprechen kann, braucht es nur ein VISA - genau wie die Software
von Hantek; auf der CD von Hantek liegt sogar der Installer der Keysight IO Libraries
(`Driver/IOLibSuite_*.exe`). Fehlt es, zeigt HUSBB einen Link. HUSBB ist nicht signiert, deshalb
fragt Windows SmartScreen eventuell einmal nach: *Weitere Informationen* -> *Trotzdem ausführen*.

## Voraussetzungen

- Windows 10 oder 11, 64 Bit, und ein Hantek DSO2D15 (getestet mit Firmware 3.0.1(250418.00)).
- Ein VISA mit USBTMC-Unterstützung, damit das Oszilloskop im Geräte-Manager unter *USB Test and
  Measurement Devices* erscheint: Keysight IO Libraries oder R&S VISA (getestet mit R&S VISA 7.2
  und dem IVI-Treiber `ausbtmc`). HUSBB lädt `visa64.dll` zur Laufzeit.
- Der **hintere** USB-B-Anschluss des Oszilloskops.
- Grafik über Direct3D 12, wo das scheitert über Vulkan (OpenGL wird nicht benutzt: manche
  AMD-OpenGL-Treiber stürzen beim Start ab). `WGPU_BACKEND=vulkan` erzwingt Vulkan.

### Wenn das DSO2D15 immer wieder die Verbindung verliert

An einem Laptop, dessen Anschlüsse alle USB 3.x sind, fiel das DSO2D15 nach 30 s bis 5 min vom Bus -
ganz ohne Datenverkehr und auch im Akkubetrieb (Windows protokolliert Kernel-PnP-Ereignis 1010,
*"surprise removed as it is reported as missing on the bus"*). **Ein einfacher USB-2.0-Hub zwischen
Laptop und Oszilloskop hat das behoben.** `tools/idle_watch.ps1` reproduziert den Test.

## Tasten und Maus

| | |
|---|---|
| Leertaste / S | Run-Stop / Single (am Oszilloskop) |
| H, ← / → | anhalten, im Verlauf blättern |
| E | exportieren (Grafiken: die gewählte Grafik als PNG) |
| F11 | Vollbild |
| F | nächste Ansicht (Zeit, Zeit + FFT, FFT, XY, Grafiken, Bode) |
| Esc | zurück zu live, Messung abwählen, Zoom zurücksetzen |
| Entf | ausgewählte Messung entfernen |
| F1 | alle Tasten und Mausaktionen |
| Strg+K | Befehl suchen und ausführen |
| Strg+Z | letzte Änderung rückgängig: gezogene Einstellung, Auto-Setup, entfernte oder verschobene Messung, entfernte Markierung |
| Strg + / Strg - / Strg 0 | Oberfläche größer / kleiner / 100 % |
| 1, 2, M, T, ▼ ziehen | Kurve, Triggerpegel, Triggerzeitpunkt verschieben |
| Mausrad, Ziehen | Zeitachse zoomen und verschieben (Spektrum: Frequenz; Umschalt+Mausrad: dB-Skala) |
| Doppelklick / Rechtsklick | Marker setzen / entfernen oder Bildschirmmenü öffnen |
| Grafiken: V Z M N | Ansehen, Rechteck-Zoom, Marker A/B, Notiz |
| Grafiken: A, Rücktaste, Entf, C | alle einpassen, Zoom rückgängig, Marker und Notizen löschen, Schnappschuss |
| Grafiken: Mausrad, Umschalt / Strg + Mausrad | Zoom x, y, beide; Rechtsklick für das Grafikmenü |

## Bauen und starten

Mit [Rust](https://rustup.rs) (stable, MSVC-Toolchain):

```bash
cargo build --release
```

Installer und portable exe in `dist\` (braucht WiX Toolset 5; die zwei Einrichtungsbefehle stehen oben im Skript):

```powershell
tools\build_msi.ps1
```

```bash
target\release\HUSBB.exe
```

Kommandozeilenoptionen, vor allem für Automatisierung:

```
--demo                       simuliertes Oszilloskop, nichts wird über USB gesendet
--resource <VISA-Name>       dieses Oszilloskop statt des ersten gefundenen verwenden
--view time|split|fft|xy|graphs|bode|figure|editor
                             in dieser Ansicht starten
--dock scope|analysis|measure|generator|record
                             mit diesem Tab der Seitenleiste starten
--bottom measurements|trend|decode
                             mit diesem Tab unter dem Bildschirm starten
--cursors track|voltage      mit eingeblendeten Cursorn starten
--screenshot <datei.png>     Fenster nach --after Sekunden (Standard 8) speichern und beenden
--set theme=bugra|bugra-light|lab|hantek|graphite|midnight|paper
                             mit diesem Theme starten
--set harmonics=on           die FFT-Ansichten zeigen die Harmonischen als Balken
--set setup=<datei.ron>      Setup-Datei öffnen (der Oszilloskop-Teil wird nach dem Verbinden gesendet)
--set session=<datei.husbb>  eine gespeicherte Sitzung öffnen
--set limit=<zeile>:<unten>:<oben>
                             Grenzwerte einer Zeile der Messtabelle (1 = erste; eine Grenze darf leer sein)
--set remote=on|<port>       Skripte auf diesem Rechner dürfen HUSBB über TCP steuern (docs/REMOTE.md)
--set mathf=<formel>         Mathe-Kanal aus einer Formel, z. B. "ch1 * ch2"
--set mathunit=<einheit>     ihre Einheit: V, A, W, Ω, V², V/V, dB, °, %
<datei>                      eine Sitzung (.husbb) oder ein Setup (.ron) öffnen, wie „Öffnen mit"
--set bode=run               einen Frequenzgang-Sweep starten
--set link=off               mit ausgeschalteter Live-Verbindung starten (nichts wird gesendet)
--set name1=<Name>           ein Name für CH1 (name2, namem: CH2, MATH)
--set gate=record|screen|cursors
                             worüber gemessen wird; --set cursors=<t1>,<t2> und
                             --set zoom=<t1>,<t2> setzen Zeitcursor und Zoom (Sekunden)
--set cycles=on              Statistik pro Periode
--set open=help|settings|commands
                             einen Dialog öffnen; --set commands=<Wörter> füllt die Befehlssuche
--help, --version            diese Liste der Optionen, die Version
```

`HUSBB_VISA=<Pfad>` wählt die VISA-Bibliothek ausdrücklich (unter Linux und macOS sucht HUSBB
auch NI-, R&S- und Keysight-VISA an den üblichen Orten). `HUSBB_PERF=1` schreibt alle 5 Sekunden
die Bildrate und die Zeit pro Bild ins Protokoll (`husbb.log`).

Hardwaretests (mit angeschlossenem DSO2D15):

```bash
cargo run --example probe
```

```bash
cargo run --example link
```

Unit-Tests (Signalverarbeitung und Pakete, die von einem echten DSO2D15 in `tests/data`
aufgezeichnet wurden):

```bash
cargo test
```

## Aufbau

| | |
|---|---|
| `src/visa.rs` | VISA-Anbindung, zur Laufzeit geladen |
| `src/protocol.rs` | Parser für den `:WAVeform:DATA:DISP?`-Datenstrom |
| `src/scope.rs` | DSO2D15-Befehle und -Einstellungen |
| `src/acquire.rs` | Erfassungs-Thread, Live link, Wiederverbindung, Demo-Quelle |
| `src/demo.rs` | das simulierte DSO2D15 |
| `src/props.rs` | Oszilloskop- und Generatoreinstellungen, die Befehlsliste |
| `src/awg.rs` | freie Kurvenformen: Formen, Formel, Dateien, Ladeformat |
| `src/expr.rs` | Formeln: Parser und Auswertung, für den Mathe-Kanal und den Generator |
| `src/decode.rs` | UART-, I2C-, SPI-, CAN-, LIN- und 1-Wire-Dekoder |
| `src/bode.rs` | Frequenzgang-Sweep, Verstärkung und Phase, Bandbreite und Reserven |
| `src/mask.rs` | Pass/Fail-Maske: Band, Test, CSV |
| `src/limits.rs` | Grenzwerte für Messungen: Grenzen, Urteile, Fehlerprotokoll |
| `src/setup.rs` | Oszilloskop-Zustand als Setup und die Befehle zum Wiederherstellen |
| `src/session.rs` | Sitzungsdateien: die Aufzeichnungen des Verlaufs mit ihren Einstellungen, komprimiert |
| `src/remote.rs` | Fernsteuerung: SCPI-Befehle, der lokale TCP-Server |
| `src/formats.rs` | TXT-, JSON-, NumPy- und PDF-Ausgabe |
| `src/measure.rs` | Messungen, Verzögerung und Phase, Zahlenformat |
| `src/spectrum.rs` | FFT, Fenster, Peaks, THD / SNR / SINAD / ENOB |
| `src/dsp.rs` | Mathe-Kanal, Tiefpass, sin(x)/x, Statistik |
| `src/record.rs` | Aufzeichnung, Messprotokoll, WAV, Referenzdateien |
| `src/chart.rs` | Grafikmodell, Achsen und Teilung, Statistik, SVG- / PNG- / CSV-Export |
| `src/ui/` | Fenster, Bildschirme (Zeit, FFT, XY), Seitenleisten, Messtabelle, Trend |
| `src/ui/graph.rs`, `plot.rs` | der Grafik-Arbeitsbereich und sein interaktiver Plot |
| `src/ui/bode.rs`, `mask_test.rs`, `limit_test.rs`, `setup_file.rs`, `session_file.rs`, `remote_ctl.rs` | Bode-Ansicht, Maskentest, Grenzwerte, Setup- und Sitzungsdateien, Fernsteuerbefehle |
| `src/ui/theme.rs`, `icons.rs`, `widgets.rs` | die Themes, der Icon-Satz und die Bedienelemente |
| `installer/`, `tools/build_msi.ps1` | Windows-Installer-Paket (WiX) |
| `docs/PROTOCOL.md` | Ergebnisse der Firmware-Analyse |
| `docs/MANUAL.md`, `docs/MANUAL.tr.md` | das Handbuch, auf Englisch und Türkisch |
| `docs/REMOTE.md`, `examples/remote.py` | die Fernsteuerbefehle und ein Python-Client |

## Wie es entstanden ist

HUSBB wurde mit **Claude Opus 5.5 und 5.6** gebaut. Das Protokoll des DSO2D15 wurde durch Reverse
Engineering des originalen Firmware-Updates und der Hantek-PC-Software ermittelt - ausschließlich
statische Analyse der Dateien; auf das Oszilloskop wurde nichts geschrieben oder geflasht. HUSBB
sendet nur, was auch die Frontplatte kann.

## Danksagung

Frühere Protokollarbeit: [phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) und der
[EEVblog-Thread zur DSO2000-Serie](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/).
Ideen für Funktionen stammen aus anderen offenen Hantek-Projekten (Code wurde daraus nicht übernommen):
[OpenHantek6022](https://github.com/OpenHantek/OpenHantek6022),
[OpenHantek](https://github.com/OpenHantek/openhantek),
[adapt-to-it/hantek-oscilloscope](https://github.com/adapt-to-it/hantek-oscilloscope),
[hantek1008py](https://github.com/mfg92/hantek1008py) und
[hantek-dso2000-quick-fetch](https://github.com/phmarek/hantek-dso2000-quick-fetch).
Schriften: [Geist](https://github.com/vercel/geist-font),
[JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) und
[Liberation Serif](https://github.com/liberationfonts/liberation-fonts), alle unter der SIL Open Font
License 1.1 (`assets/fonts/OFL-*.txt`). Keine Verbindung zu Hantek; dieses Repository enthält keine Software
oder Firmware von Hantek.

## Lizenz

[MIT](LICENSE)
