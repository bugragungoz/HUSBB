> [!NOTE]
> **Not tested on the scope yet:** the version on `main` (0.4.0, in development) has passed its automated tests and runs in demo mode, but has not been tried on a real DSO2D15.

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

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases/latest"><b>Download HUSBB</b></a> · <a href="docs/MANUAL.md">User manual</a></p>

![HUSBB: CH1 and CH2, time cursors, measurement table with statistics (demo mode)](docs/screenshot-scope.png)

HUSBB is a native Windows app (Rust, egui on wgpu) for the **Hantek DSO2D15** oscilloscope. It
reads both channels from the same acquisition over USB, draws them like the scope does, and then
does what the scope cannot: spectrum and harmonic analysis, a math channel, measurement statistics
and trends, a browsable record history, continuous recording, and figures ready for a report, with
curves fitted to them - without Hantek's PC software.
It was written for and tested on the DSO2D15 only.

<p align="center">
  <img src="docs/figure-fit.png" width="49%" alt="A figure made with HUSBB: the discharge of an RC low-pass with an exponential fitted to it, its time constant of 120.3 µs in the table">
  <img src="docs/figure-harmonics.png" width="49%" alt="A figure made with HUSBB: the harmonics of a square wave before and behind an RC low-pass as bars, with the theory for each">
</p>
<p align="center"><i>Two figures as HUSBB exports them: a time constant fitted to a discharge, and harmonics beside their theory (demo mode)</i></p>

## Why it exists

On firmware **3.0.1 (2025-04-18)** Hantek's own PC software for the DSO2D15 shows nothing: it asks
for `PRIVate:WAVeform:DATA:ALL?`, which this firmware no longer answers. The documented
`:WAVeform:DATA:ALL?` answers, but with both channels on it sends one channel twice.

Reverse engineering the DSO2D15's firmware turned up `:WAVeform:DATA:DISP?`: every channel that is
on, each from its own buffer of the same acquisition - exactly the record the scope is drawing.
HUSBB uses it, so there is no channel switching, no lost samples (all 3850 on-screen points per
channel) and real timing between CH1 and CH2. Once both channels are on the PC, everything else
is computed there. Details: [docs/PROTOCOL.md](docs/PROTOCOL.md).

## Features

**Scope**
- Both channels live in the scope's own colours (CH1 yellow, CH2 green), about 1.5 new records
  per second - the DSO2D15's own limit on USB (each query takes it about 0.2 s). A faster
  setting reads the scope's settings back every 4th record only: a quarter to a third more
  records a second.
- The screen's scale shows **round values** (0 V, 1 V, 2 V...) in each trace's colour, one scale
  per trace when the traces lie apart.
- **Live link switch.** Off: HUSBB sends nothing and the DSO2D15 unlocks its keys about 5 s later.
  On: HUSBB takes over again.
- Everything the scope offers over USB, read back after every change: run / stop, single, auto
  setup; channel on/off, V/div, position, **coupling (DC/AC/GND), probe (1x-1000x), 20 MHz limit,
  invert**; time/div, **horizontal position, YT / XY / roll**; the scope's own **acquisition type
  (normal, average, peak detect, high resolution) and memory depth**.
- **Eight trigger types:** edge, pulse width, slope, timeout, window, interval, runt and video, with
  holdoff, noise reject and force; a 50 % level button computed from the signal.
- **On the screen, as on the scope:** drag a channel's marker to move its trace, the **T** marker
  for the trigger level and the **▼** for the trigger position - the trace follows the pointer and
  the setting goes to the scope on release; a double-click centres them. A **right-click menu**
  adds a measurement of the trace under the pointer and turns on cursors, hold, copy and export.
- **The scope's own screen** as an image (`:DISPlay:DATA?`).

**Generator (the "D" in DSO2D15)**
- Output on/off, sine, square, ramp, exponential, noise, DC and the four arbitrary slots;
  frequency, amplitude, offset and duty; **AM / FM modulation** and **burst**.
- **Wave editor:** shapes (sinc, Gaussian, damped sine, cardiac, staircase, ...), a **formula**
  (`sin(2*pi*3*x) * exp(-2*x)`), **freehand drawing**, import from CSV / TXT / WAV / `.arb` or from a
  captured trace, export as `.arb` (the scope's own format) or CSV, and **load into ARB1-ARB4** -
  the same protocol as Hantek's WaveEditor, recovered from it and from the firmware.

**Analysis on the PC**
- **Spectrum (FFT)** of CH1, CH2 and math: rectangular, Hann, Hamming, Blackman-Harris and flat-top
  windows, dBV scale, linear or log frequency, averaging or peak hold, peak list, **THD, THD+N,
  SFDR, SNR, SINAD and ENOB**, harmonic levels in dBc, and a **spectrogram**. It opens on **the
  signal's first ten harmonics**, names them in the peak list and follows them; double-click for the
  whole span.
- **Harmonics as bars, the way a power analyser shows them**: how much of each multiple of its
  fundamental a signal is made of, up to the 10th, 25th or 50th, in percent, RMS or dB, for CH1, CH2
  and math side by side, with the **THD**. Taken over whole periods, so a square wave has its 33.3 %,
  20.0 %, 14.3 % at any time base. Click a harmonic, and the sum of all up to it is drawn over the
  trace. With a voltage and a current: **the power each harmonic carries**.
- **Frequency response (Bode plot)** with the built-in generator: a logarithmic sine sweep with the
  timebase and V/div set for every frequency, gain and phase from the two channels' tone phasors,
  **-3 dB bandwidth, phase and gain margins** drawn on the plots, saved as PNG, SVG, PDF or CSV.
- **Current and power:** a channel across a shunt or behind a current probe reads in **amperes**
  everywhere, and with a voltage on the other channel HUSBB measures **real, apparent and reactive
  power, power factor and cos φ**.
- **Mask test (pass/fail):** a band around a trace, every new record checked against it, failing
  samples marked, pass/fail counts, stop and hold on failure, masks saved and loaded as CSV.
- **Limits on measurements:** a low and a high limit for any measurement of the table; values turn
  green or red, failures are counted per measurement and per record, and a failing record can
  beep (Windows), stop the scope and hold the record, be saved as CSV and PNG, and be written to a
  failure log - for unattended runs. The PDF report shows PASS / FAIL.
- **Math channel:** CH1 + CH2, CH1 - CH2, CH2 - CH1, CH1 × CH2, CH1 / CH2, invert, absolute value,
  derivative, integral, zero-phase low-pass filter, AC part - and a **formula** of CH1, CH2 and time
  with its own unit (`ch1 * ch2` in W, `ch2 / 0.1` in A for a shunt, `20 * log10(abs(ch2 / ch1))`
  in dB; trigonometric, exponential, rounding and min/max functions).
- **Serial decoding: UART** (with baud rate detection), **I2C**, **SPI**, **CAN** (standard and
  extended frames, stuff bits, CRC and ACK checked, bit rate detection), **LIN** (bit rate from
  the sync byte, identifier parity, classic and enhanced checksum) and **1-Wire** (reset and
  presence, ROM commands and codes with their CRC, searches, overdrive; a DS18B20 thermometer's
  scratchpad reads as °C), under the trace and as a list that saves as CSV. Point at an item in
  the list to see it on the screen; click it to zoom to it on a held record.
- **XY mode** with the CH1 → CH2 phase; **average** (2-256 records) and **envelope**,
  **persistence**, a **voltage histogram**, **sin(x)/x**, two **reference waveforms**.
- **Zoom and pan** with the wheel and the mouse, with a **strip of the whole record** along the top
  that shows which part is on the screen; drag its frame to move along the record.

**Measurements**
- 40 per trace - frequency, period, ±duty, ±width, rise and fall time, **±slew rate**, peak-peak,
  max, min, top, base, upper (90 %), middle, lower (10 %), amplitude, mean, RMS, AC RMS, cycle mean
  and RMS, **area and cycle area**, overshoot, preshoot, **crest factor**, **THD**, **time of max and
  min**, **burst width**, **±pulse and edge counts**, RMS in dBV / dBu, power in dBm at 50 Ω - plus
  CH1 → CH2 **delay and phase**.
- A table with **statistics** (value, mean, min, max, σ, count) and a sparkline per row; a **trend**
  chart of any measurement; **time and voltage cursors** on real samples; markers. **Copy the
  table** (or one row) into a spreadsheet, formatted or as plain numbers with units; right-click a
  row for its trend, limits or removal. Drag the rows into any order; Delete removes the selected
  one. Every measurement has a one-line definition: point at its name in the Measure tab.
- **Measure a part of the record**: over the whole record, what the screen shows (zoom in) or
  between the time cursors, with the rest of the screen dimmed. **Statistics per cycle** count
  every cycle of a record for period, frequency, widths, duty, rise and fall, so min, max and σ
  show the jitter from cycle to cycle. The button above the table switches both.
- **See where a value comes from**: point at a measurement in the table - or in the screen's menu,
  before adding it - and the screen marks the levels, edges and spans it is taken at (the 10 % and
  90 % levels and the edge of a rise time, one period, the delay between the channels) with a line
  on how it is measured. Click the row to keep the marks; Esc takes them away.
- **Names for the traces** (Vin, Vout, ...) at their markers on the screen and in the table, the
  graphs and the report; files and commands keep CH1, CH2 and MATH.

**Graphs** - a workspace for looking at records closely on the PC
- One, two or four graphs side by side: **waveform, spectrum, XY, histogram, measurement trend and
  distribution** of a measurement, each with its own sources and settings.
- **Tools:** wheel zoom (x, Shift: y, Ctrl: both), **box zoom**, pan, undo zoom, fit; linear or
  **log axes**; time or frequency axes **linked** across graphs.
- **Markers A and B** with a live table between them: value at A and B, B - A, min, max, mean, RMS,
  peak-peak, σ, Δt and 1/Δt; **notes** pinned to the graph; a pointer readout on every trace.
- **Snapshots:** keep the traces on screen and compare later records against them (dashed), or
  import a CSV as a trace.
- **Export** the selected graph or all of them as one figure: **PNG** (up to 4K), **SVG** (vector),
  **PDF** or **CSV**, dark or light (for print), with title, date and the statistics table - drawn
  as on screen, markers, notes and zoom included. **Copy as an image** to the clipboard.

**Figures for reports** - the Figure view turns a record into a graphic for a report
- **Send to figure** (screen menu, Export menu) takes what the screen shows - traces, references,
  zoom, cursors, markers, the measurements with their mean, min and max so far, and the scope's
  settings. The spectrum, the **harmonics**, a **Lissajous (XY) curve**, a Bode plot and any graph of
  the Graphs view go there too. Open a CSV or TXT file (an export, a recording, a measurement log,
  another program's data) or a saved figure (`.husbbfig`) the same way.
- **New data in a finished figure** (U): measured once more? The new record takes the place of the
  old one; the title, notes, cursors, names, colours and size stay, and the measurements, fitted
  curves and found points follow.
- **Annotate**: text, arrows, lines, boxes, ellipses and highlighted spans, placed on the waveform
  so they stay with it when zooming; **time and level cursors** with a read-out in textbook form
  (t_A, Δt, 1/Δt, V_A, ΔV); **tracking dots** that follow a trace and show its value (snapped to a
  peak or trough on request).
- **Measuring arrows** (Δt, T, V_pp) that catch on edges, peaks and troughs and keep their value
  current, and **magnified details**: a part of the plot drawn larger in a window of its own.
- **Colours from the theme** by default, every colour, width, line (solid, dashed, dotted,
  dash-dot) and **data point** (circles, squares, triangles...) free to change; per-trace volts per
  division and position, one scale per trace in bands; **curves** as sampled, **sin(x)/x** or
  **smoothed** (no 8-bit steps). The legend and the read-out go where they hide the least data, or
  wherever they are dragged.
- **Set like a paper**: the unit once in the axis title, *Time (ms)*, as journals and the SI ask,
  or at every number as on a scope; **subscripts and superscripts** (V_out, 10^-6) and a palette of
  symbols (Ω, µ, τ, φ, ±...).
- **Black and white in one click** (B): black ink on white paper, each trace told by its line and
  its points, for journals, theses and printers without colour - a greyscale PNG, a PDF without
  colour - and back to colour the same way.
- Zoom with the wheel or a box, pan, undo and redo every change; export **PNG (1x, 2x, 4x), SVG
  or PDF**, or copy the image; E saves a PNG. The PDF is **vector** - lines and real text with the
  fonts embedded - sharp in print and ready for LaTeX or Word.
- **Measured against simulated**: add an LTspice export (a transient, an AC sweep in dB and
  phase, `.step` runs) or another record to a figure. It lines itself up with the measurement,
  takes its scale, and goes on dashed in a colour of its own; *Shift* and *Line up* move it.
- **Fit a curve** to a trace and read the circuit out of it: a time constant with its corner
  frequency and rise time, a sine, a ringing (frequency, ζ, Q), a corner frequency, a second-order
  filter, a slope or a resistance - each value with its standard error, the curve with its R², the
  equation and the values on the figure with a click. Or draw the **theory** over the measurement:
  RC, RL and RLC circuits, filters, an op-amp stage, a diode, or a formula of your own
  (`R = 1.6k; C = 100n; 3.3*(1 - exp(-t/(R*C)))`). Harmonics get a dash where each bar should end: a
  square wave by its duty cycle, a triangle, a rectified sine, what an RC low-pass leaves of a square.
- **The table as you want it**: rename, hide and reorder what was measured, add rows of your own (a
  component's value, what was to be expected), and let a fit put its values there, ± included.
- **One look for a whole report**: *Save as default* makes new figures start like this one, *Use
  default* brings an older one into line.
- **Made for print**: pages in **centimetres** (across the page, medium, a paper's column, or any
  width) with the labels in **points**, carried by the PNG, SVG and PDF files, so a figure comes
  in at its size; a **serif face** with the widths of Times New Roman; log axes and a right axis
  for Bode plots; and a layout that holds at large text (the table gets leaner, moves under the
  plot or shrinks, and the inspector says so).
- **Every exported image is signed**: a title band on top (*HUSBB HantekUSBBridge*) and a
  signature band at the bottom (*bugra* on the left, *github.com/bugragungoz* on the right), in
  the style of the theme - figures, the screen, graphs, Bode plots and the scope's own screen.
  Both switch off in Settings.

![Figure view: a record sent to a figure with a note, an arrow, cursors and tracking dots, ready to export (demo mode)](docs/screenshot-figure.png)

**Recording and export**
- **History** of the last 100-5000 records: hold the screen and step back with the arrow keys.
- **All records at a glance**: the strip under a held screen draws thousands of them in small, so
  that a spike or a dropout stands out; click it to go there, or have the highest, lowest or largest
  found.
- **Record for hours**: every record, raw and with its settings, goes straight into one compressed
  file; open it later without the scope, go to any place in it, measure and make figures. Or one CSV
  per record, or a **log of the measurements**; each can stop by itself after a time.
- **Drag over the screen to mark a part** and send it to the figure editor, zoom in, measure it or
  save it as CSV.
- **Images say who made them**: author, link, title and what was measured stand inside the PNG
  (EXIF, XMP), SVG and PDF files; your own name or none in Settings.
- A measurement log opens as a figure of the values over time.
- **CSV the way the spreadsheet wants it**, for every CSV HUSBB writes: comma, semicolon or tab,
  a decimal point or a decimal comma (Turkish and European Excel), scientific or plain numbers,
  4 to 12 digits, time in s, ms or µs, and the scope's settings as `#` lines on top. HUSBB reads
  all of these forms back.
- One-click **export** (PNG, CSV, WAV, the spectrum or the harmonics as CSV), and Save as **TXT
  (Excel), JSON, NumPy**, a one-page **PDF report**, or **copy the screen** (also inverted, for
  printing).
- **Setup files:** the analysis settings and the scope's channels, timebase, trigger, acquisition
  and generator in one text file, to bring a bench back to a known state (a recalled setup never
  switches the generator output on).
- **Sessions:** save the whole history - every record with its settings - as one compressed
  `.husbb` file, and open it later, on any PC and without the scope, to step through it, measure,
  decode and export; the measurement statistics and the trend then cover the whole session. Drop a
  `.husbb` or `.ron` file on the window to open it; **Open** (Ctrl+O) takes any HUSBB file, and
  **Open recent** (the app menu on the logo, Ctrl+K) lists the last sessions, setups, figures and
  data files.
- **Remote control** (off until switched on in Settings): scripts on the same computer - Python,
  MATLAB, LabVIEW - send SCPI-style commands over TCP to read measurements and waveforms, change the
  scope and generator settings and save files while HUSBB shows the scope. Only local programs can
  connect; see [docs/REMOTE.md](docs/REMOTE.md) and [examples/remote.py](examples/remote.py).

**Safe by design** - HUSBB only sends commands from a fixed list; the firmware's factory, EEPROM and
calibration commands are refused in code. **Demo mode** simulates a DSO2D15, generator included.

**Seven themes**, switched in Settings: **Bugra** (default) - warm black, one green accent, rounded
controls; **Bugra light** - warm paper with a white screen that prints well; **Lab** - slate panes on
deep blue with channel cards; **Hantek** - the DSO2D15's own screen, colour for colour, graticule,
boxes and labels included; **Graphite** - neutral greys and blue; **Midnight** - deep navy and teal;
**Paper** - cool white for print. Figures and exported images follow the theme, or one of their
own.

**Quick to work with** - the **app menu** on the logo holds the files (open, recent, sessions,
setups), the layout, the manuals and Settings, and the Export menu only exports (Image, Data).
**Settings** (Ctrl+,) has a page each for the appearance, images and figures, export and files,
acquisition, remote control and About; the button at the top right opens the author's GitHub.
**Ctrl+K** finds any command from a few letters ("meas rise ch2", "export", "xy") and runs it with
Enter; the **interface size** goes from 90 to 150 % in Settings or
with Ctrl + and Ctrl -, and on small laptop screens the toolbars fold into icons. Until the scope
is connected, the screen shows how far the connection got - VISA driver, USB, session - and what to
try at each step; on the first run a short card shows what the mouse can do on the screen.
**Ctrl+Z** undoes a setting dragged on the screen, an auto setup, and a measurement or marker taken
away; the confirmation at the bottom of the screen has an **Undo** button as well.

![Where a value comes from: Rise time of CH1 selected in the table, its 10 % and 90 % levels and the edge it is taken on marked on the screen (demo mode)](docs/screenshot-marks.png)

![Graphs: waveform with markers A and B and a note, spectrum, histogram and frequency trend, each with a snapshot and its statistics (demo mode)](docs/screenshot-graphs.png)

![Time and spectrum: peaks, THD, math and FFT settings (demo mode)](docs/screenshot-fft.png)

![Harmonics as bars: a square wave (CH2) and what an RC low-pass leaves of it (CH1), with the sum of the first five harmonics drawn over both traces (demo mode)](docs/screenshot-harmonics.png)

![Envelope, persistence, histogram and the trend of a measurement (demo mode)](docs/screenshot-analysis.png)

![Generator: an arbitrary waveform loaded into ARB2, shown on CH1, with its spectrum and spectrogram (demo mode)](docs/screenshot-generator.png)

![Frequency response of a resonant low-pass: gain and phase, -3 dB bandwidth and phase margin, swept with the built-in generator (demo mode)](docs/screenshot-bode.png)

## Download

From [Releases](https://github.com/bugragungoz/HUSBB/releases/latest):
- **`HUSBB-<version>-x64.msi`** - installer: HUSBB goes to *Program Files*, with a Start menu and a
  desktop shortcut; remove it in *Settings -> Apps*. Settings are kept across updates.
- **`HUSBB-<version>.exe`** - the same program as one portable file, nothing to install.

What changed in each version: [CHANGELOG.md](CHANGELOG.md).

The one thing Windows needs to talk to the scope is a VISA, exactly as for Hantek's own software -
Hantek's CD even includes the Keysight IO Libraries installer (`Driver/IOLibSuite_*.exe`); HUSBB
shows a link if it is missing. HUSBB is not code-signed, so Windows SmartScreen may ask once:
*More info* -> *Run anyway*.

## Requirements

- Windows 10 or 11, 64-bit, and a Hantek DSO2D15 (tested on firmware 3.0.1(250418.00)).
- A VISA that handles USBTMC, so the scope shows up in Device Manager under *USB Test and
  Measurement Devices*: Keysight IO Libraries or R&S VISA (tested with R&S VISA 7.2 and the IVI
  `ausbtmc` driver). HUSBB loads `visa64.dll` at run time.
- The scope's **rear** USB-B port.
- Graphics through Direct3D 12, or Vulkan where that fails (OpenGL is not used: some AMD OpenGL
  drivers crash on start). `WGPU_BACKEND=vulkan` forces Vulkan.

### If the DSO2D15 keeps disconnecting

On a laptop whose ports are all USB 3.x the DSO2D15 dropped off the bus after anything from 30 s
to 5 min - with no traffic at all, and on battery power too (Windows logs Kernel-PnP event 1010,
*"surprise removed as it is reported as missing on the bus"*). **A plain USB 2.0 hub between
laptop and scope fixed it.** `tools/idle_watch.ps1` reproduces the test.

## Keys and mouse

| | |
|---|---|
| Space / S | run-stop / single (on the scope) |
| H, ← / → | hold, step through the history |
| E | export (Graphs: the selected graph as PNG) |
| F11 | full screen |
| F | next view (time, time + FFT, FFT, XY, graphs, Bode) |
| Esc | back to live, unselect the measurement, reset zoom |
| Delete | remove the selected measurement |
| F1 | all keys and mouse actions |
| Ctrl+K | find and run any command |
| Ctrl+O / Ctrl+, | open a file (session, setup, figure, CSV) / Settings |
| Ctrl+Z | undo the last change: a setting dragged on the screen, auto setup, a measurement removed or moved, a removed marker |
| Ctrl + / Ctrl - / Ctrl 0 | interface bigger / smaller / 100 % |
| Drag 1, 2, M, T, ▼ | move a trace, the trigger level, the trigger point |
| Wheel, drag | zoom and pan time (spectrum: frequency; Shift+wheel: dB scale) |
| Double-click / right-click | add a marker / remove it or open the screen menu |
| Graphs: V Z M N | inspect, zoom box, markers A/B, note |
| Graphs: A, Backspace, Delete, C | fit all, undo zoom, clear markers and notes, snapshot |
| Graphs: wheel, Shift / Ctrl + wheel | zoom x, y, both; right-click for the graph menu |
| Harmonics: wheel, click a bar | look closer at the small ones; draw the sum up to it over the trace |
| Figure: V Z, T A L R O H, X Y D, M I | select, zoom box; text, arrow, line, box, ellipse, span; cursors, tracking dot; measuring arrow, magnified detail |
| Figure: C, U | fit a curve or draw a theory; put new data into the figure |
| Figure: F, B, E, Ctrl+S | whole record, black and white and back, save a PNG, save the figure |

## Build and run

With [Rust](https://rustup.rs) (stable, MSVC toolchain):

```bash
cargo build --release
```

Installer and portable exe in `dist\` (needs WiX Toolset 5; the two setup commands are at the top of the script):

```powershell
tools\build_msi.ps1
```

```bash
target\release\HUSBB.exe
```

Command-line options, mainly for automation:

```
--demo                       simulated scope, nothing sent over USB
--resource <VISA name>       use this scope instead of the first one found
--view time|split|fft|xy|graphs|bode|figure|editor
                             start in this view (split: time + FFT, editor: the wave editor)
--dock scope|analysis|measure|generator|record
                             start with this side panel tab
--bottom measurements|trend|decode
                             start with this tab under the screen
--cursors track|voltage      start with cursors shown
--screenshot <file.png>      save the window after --after seconds (default 8) and quit
--set theme=bugra|bugra-light|lab|hantek|graphite|midnight|paper
                             start with this theme
--set harmonics=on           the FFT views show the harmonics as bars; --set orders=10|25|50,
                             --set harmlevel=percent|rms|db|watts, --set f0=<Hz>|auto and
                             --set harmlimits=en50160|iec61000 say how
--set shunt1=<ohms>|off      CH1 measures a current through this shunt (shunt2: CH2)
<file>                       open a session (.husbb), a setup (.ron), a figure (.husbbfig, .husbbpage)
                             or data (CSV, TXT, an LTspice export), as "Open with" does
--set setup=<file.ron>       open a setup file (the scope part is sent once it is connected)
--set session=<file.husbb>   open a saved session
--set limit=<row>:<low>:<high>
                             limits for a row of the measurement table (1 = first; a bound may be empty)
--set remote=on|<port>       let scripts on this computer control HUSBB over TCP (docs/REMOTE.md)
--set mathf=<formula>        math channel from a formula, e.g. "ch1 * ch2"
--set mathunit=<unit>        its unit: V, A, W, Ω, V², V/V, dB, °, %
--set bode=run               start a frequency response sweep
--set link=off               start with the live link off (nothing is sent to the scope)
--set name1=<name>           a name for CH1 (name2, namem: CH2, MATH)
--set gate=record|screen|cursors
                             what the measurements are taken over; --set cursors=<t1>,<t2> and
                             --set zoom=<t1>,<t2> place the time cursors and the zoom (seconds)
--set cycles=on              statistics per cycle
--set open=help|settings|commands
                             open a dialog; --set commands=<words> fills in the command search
--help, --version            this list of options, the version
```

`HUSBB_VISA=<path>` selects the VISA library explicitly (on Linux and macOS HUSBB also looks for
NI, R&S and Keysight VISA in their usual places). `HUSBB_PERF=1` writes the frame rate and the
time per frame to the log (`husbb.log`) every 5 seconds.

Hardware checks (with the DSO2D15 connected):

```bash
cargo run --example probe
```

```bash
cargo run --example link
```

Unit tests (signal processing, and packets recorded from a real DSO2D15 in `tests/data`):

```bash
cargo test
```

## Layout

| | |
|---|---|
| `src/visa.rs` | VISA binding, loaded at run time |
| `src/protocol.rs` | `:WAVeform:DATA:DISP?` stream parser |
| `src/scope.rs` | DSO2D15 commands and settings |
| `src/acquire.rs` | acquisition thread, live link, reconnects, demo source |
| `src/demo.rs` | the simulated DSO2D15 |
| `src/props.rs` | scope and generator settings, the command allowlist |
| `src/awg.rs` | arbitrary waveforms: shapes, formula, files, upload format |
| `src/expr.rs` | formulas: parser and evaluator, for the math channel and the generator |
| `src/decode.rs` | UART, I2C, SPI, CAN, LIN and 1-Wire decoders |
| `src/bode.rs` | frequency response sweep, gain and phase, bandwidth and margins |
| `src/mask.rs` | pass/fail mask: band, test, CSV |
| `src/limits.rs` | limits on measurements: bounds, verdicts, failure log |
| `src/setup.rs` | the scope's state as a setup and the commands that restore it |
| `src/session.rs` | session files: the records of the history with their settings, compressed |
| `src/remote.rs` | remote control: SCPI commands, the local TCP server |
| `src/formats.rs` | CSV formats, TXT, JSON, NumPy and PDF output |
| `src/figure.rs`, `fonts.rs`, `pdf.rs` | figures: model, layout, renderer to SVG / PNG, vector PDF with embedded fonts, title and signature bands |
| `src/figure/` | their parts: bars, fitted curves and theories, the cursor read-out, new data in a finished figure |
| `src/graph_page.rs` | the graphs and Bode plots as pages, drawn like the figures |
| `src/fit.rs` | curve fitting: exponential, sine, ringing, line, filters, with standard errors and R² |
| `src/spice.rs` | LTspice text exports: transients, AC sweeps (gain and phase), `.step` runs |
| `src/measure.rs` | measurements, delay and phase, number formatting |
| `src/spectrum.rs` | FFT, windows, peaks, THD / SNR / SINAD / ENOB |
| `src/harmonics.rs` | harmonics over whole periods: the period to a hundredth of a sample, levels, phases, THD |
| `src/dsp.rs` | math channel, low-pass filter, sin(x)/x, statistics |
| `src/record.rs` | recording, measurement log, WAV, reference files |
| `src/chart.rs` | graph model, axes and ticks, statistics, SVG / PNG / CSV export |
| `src/ui/` | window, screens (time, FFT, harmonics, XY), docks, measurement table, trend |
| `src/ui/graph.rs`, `plot.rs` | the graph workspace and its interactive plot |
| `src/ui/timeline.rs` | the strip of all records under a held screen |
| `src/ui/bode.rs`, `mask_test.rs`, `limit_test.rs`, `setup_file.rs`, `session_file.rs`, `remote_ctl.rs` | Bode view, mask test, limits, setup and session files, remote commands |
| `src/ui/figure_view.rs`, `figure_view/`, `brand.rs` | the figure editor, and the bands on every exported image |
| `src/ui/settings.rs`, `app_menu.rs`, `palette.rs` | Settings, the app menu, command search |
| `src/ui/theme.rs`, `icons.rs`, `widgets.rs` | the themes, the icon set and the controls |
| `installer/`, `tools/build_msi.ps1` | Windows Installer package (WiX) |
| `docs/PROTOCOL.md` | what the firmware analysis found |
| `docs/MANUAL.md`, `docs/MANUAL.tr.md` | the user manual, in English and Turkish |
| `docs/REMOTE.md`, `examples/remote.py` | the remote-control commands, and a Python client |

## How it was made

HUSBB was built with **Claude Opus 5.5 and 5.6**. The DSO2D15's protocol was recovered by reverse
engineering the scope's original firmware update and Hantek's PC software - static analysis of the
files only; nothing was written to or flashed onto the scope. HUSBB only sends what the front
panel could do.

## Credits

Earlier protocol work: [phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) and the
[EEVblog DSO2000 thread](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/).
Feature ideas came from other open Hantek projects (no code was taken from them):
[OpenHantek6022](https://github.com/OpenHantek/OpenHantek6022),
[OpenHantek](https://github.com/OpenHantek/openhantek),
[adapt-to-it/hantek-oscilloscope](https://github.com/adapt-to-it/hantek-oscilloscope),
[hantek1008py](https://github.com/mfg92/hantek1008py) and
[hantek-dso2000-quick-fetch](https://github.com/phmarek/hantek-dso2000-quick-fetch).
Fonts: [Geist](https://github.com/vercel/geist-font),
[JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) and
[Liberation Serif](https://github.com/liberationfonts/liberation-fonts), all under the SIL Open Font
License 1.1 (`assets/fonts/OFL-*.txt`). Not affiliated with Hantek; no Hantek software or firmware is
included in this repository.

## License

[MIT](LICENSE)
