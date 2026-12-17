# HUSBB user manual

HUSBB shows the Hantek DSO2D15 on the PC and analyses its records there: measurements with
statistics, spectrum, math, serial decoding, the generator, frequency response, pass/fail tests,
recording and reports. This manual walks through the window and the common tasks. Every key and
mouse action is also listed in the program under **F1**, and **Ctrl+K** finds any command by name.

[Türkçe kılavuz](MANUAL.tr.md)

**Contents**

1. [Before you start](#1-before-you-start)
2. [First start](#2-first-start)
3. [The window](#3-the-window)
4. [Working on the scope screen](#4-working-on-the-scope-screen)
5. [Setting up the scope](#5-setting-up-the-scope)
6. [Measurements](#6-measurements)
7. [Analysis on the PC](#7-analysis-on-the-pc)
8. [The generator](#8-the-generator)
9. [Records, files and reports](#9-records-files-and-reports)
10. [Graphs](#10-graphs)
11. [Frequency response (Bode)](#11-frequency-response-bode)
12. [Pass/fail tests: limits and masks](#12-passfail-tests-limits-and-masks)
13. [Remote control](#13-remote-control)
14. [Troubleshooting](#14-troubleshooting)

## 1. Before you start

You need:

- A Hantek **DSO2D15** and a USB A-to-B cable to its **rear** USB port.
- Windows 10 or 11 (64-bit). HUSBB also builds on Linux.
- A **VISA** library that speaks USBTMC, as Hantek's own software needs: **Keysight IO Libraries
  Suite** (its installer is on Hantek's CD under `Driver/IOLibSuite_*.exe`) or **R&S VISA**. With
  the VISA installed, the scope appears in Device Manager under *USB Test and Measurement Devices*.

On a laptop whose ports are all USB 3, put a **USB 2.0 hub** between the PC and the scope: without
it the DSO2D15 may drop off the bus after a few minutes ([details](#14-troubleshooting)).

No scope at hand? Start HUSBB in **demo mode** (on the start screen, or in Settings): a simulated
DSO2D15 with a working generator, good for learning the program.

## 2. First start

Start HUSBB and plug in the scope. Until the scope answers, the screen shows how far the connection
got - VISA library, USB, session - and what to try at each step: the VISA download link when no
VISA is found, the USB hints while it waits for the scope. Once connected, the scope's model and
serial number appear in the status bar and the traces come in, about 1.5 records per second (the
DSO2D15's own limit over USB).

While HUSBB is connected, the scope's front-panel keys are locked. The **Live link** switch at the
top right lets go of the scope: off, HUSBB sends nothing and the keys unlock about 5 seconds later;
on, HUSBB takes over again.

On the first run a short card shows what the mouse can do on the screen; close it once and it stays
closed.

## 3. The window

![The HUSBB window: toolbar, scope screen, side panel and measurement table (demo mode)](screenshot-scope.png)

**Toolbar** (top):

- **Run / Stop** (Space), **Single** (S) and **Auto** (auto setup on the scope; Ctrl+Z puts every
  setting back).
- The views: **Time**, **Time + FFT**, **FFT**, **XY**, **Graphs**, **Bode** (F steps through them).
- **Hold** (H): freezes the screen while the scope keeps running; the arrow keys and the slider
  under the screen step through the last records. **Resume** (or Esc) goes back to live records.
- **Live link**, **Export** (E saves the current view to the export folder in one click; the arrow
  next to it opens Save as, copy, report, setups and sessions), the side panel and table buttons,
  **Find a command** (Ctrl+K), **Keys and mouse** (F1) and **Settings**.

**Scope screen** (middle): the traces in the scope's colours (CH1 yellow, CH2 green, math pink), the
markers of the channels (1, 2, M), the trigger level (T) and the trigger point (▼), and along the
top the state (Running, Triggered, Held, Demo), the sample rate and the record length.

**Side panel** (right), five tabs:

| Tab | What is in it |
|---|---|
| **Scope** | channels, horizontal, the scope's own acquisition settings, trigger |
| **Analysis** | PC acquisition (average, envelope), display, math, spectrum, serial decode, references |
| **Measure** | cursors, markers, mask test, limits, the measurements to show |
| **Generator** | output, waveform, modulation, burst, arbitrary waveforms and the wave editor |
| **Record** | history, sessions, waveform recording, measurement log |

**Measurement table** (bottom), three tabs: **Measurements**, **Trend** and **Decode**. Drag its top
edge to make it taller.

**Status bar**: the source (scope or demo), records per second, how long ago the record changed,
the history length, and `remote :port` while remote control is on.

**Settings** (gear icon): theme (**Bugra**, **Bugra light** - a white screen that prints well - and
**Lab**), interface size (90-150 %, also Ctrl + / Ctrl - / Ctrl 0), the export folder and what
one-click export saves, the history length, demo mode and remote control.

On a small laptop screen the toolbar folds words into icons; hover over an icon for its name.

## 4. Working on the scope screen

**Move things by dragging**, as with the knobs of the scope:

- Drag a channel's marker (**1**, **2** or **M**) up or down to move its trace.
- Drag **T** on the right edge for the trigger level.
- Drag **▼** at the top for the trigger position.

The trace follows the pointer with a guide line and the value; the setting goes to the scope when
you let go. A double-click on a marker centres it (T: the middle of the signal). **Ctrl+Z** undoes
the change, as does the **Undo** link of the message at the bottom of the screen.

**Zoom and pan the record**: the mouse wheel zooms in at the pointer, dragging the background pans
the zoomed record, Esc or a double-click on the axes shows the whole record again. The zoom is on
the PC only: the scope's time/div does not change.

**Right-click** for the screen menu: **Measure** the trace under the pointer (frequency, period,
peak-peak, rise time and more - hover over an entry to see where it would be measured before you
add it), cursors, what the measurements are taken over, whole record, clear markers, hold, copy
screen, export and auto setup.

**Cursors** (Measure tab or the screen menu): **Time** cursors A and B snap to real samples and read
every trace at both, with Δt and 1/Δt; **Voltage** cursors are two levels on one trace. Drag the
dashed lines.

**Markers**: double-click a trace to mark a sample (its time and value stay on the screen);
right-click a marker to remove it.

**Hold and history**: H holds the screen; ← and → step through the last records, the slider under
the screen jumps anywhere in them, and **Back to live** (or Esc) returns. Use this to catch a glitch
the scope has already drawn over.

## 5. Setting up the scope

All of these are in the **Scope** tab. Every value is read back from the scope after a change, so
the panel always shows what the scope really does.

- **Channel 1 / Channel 2**: on/off at the scope, show/hide in HUSBB only (the eye), a **name** for
  the trace (Vin, Vout... shown at its marker, in the table, graphs and report), **Scale** (V/div),
  **Position**, **Coupling** (DC, AC, GND), **Probe** (1x-1000x), **20 MHz limit** and **Invert**.
  Click the value of a scale to pick from the list, or use − and +.
- **Horizontal**: **Time/div**, **Position** (0 puts the trigger point back in the middle), **Mode**
  (YT, XY, Roll), the sample rate and record length, and the PC zoom with **Reset**.
- **Acquisition (scope)**: the scope's own acquisition **Type** - normal, average, peak detect (keeps
  narrow pulses at slow time/div), high resolution - and the **Memory** depth.
- **Trigger**: eight types - edge, pulse width, slope, timeout, window, interval, runt and video -
  with source, slope, mode (Auto, Normal, Single), **Level** (the **50%** button sets it to the
  middle of the signal), holdoff, noise reject and **Force trigger**.

**Auto** in the toolbar runs the scope's auto setup; it changes every setting, and **Ctrl+Z** puts
them all back.

HUSBB only sends commands from a fixed list: the firmware's factory, EEPROM and calibration
commands are refused in code.

## 6. Measurements

### Adding and removing

- The **Measure** tab lists 39 measurements per trace and two between the channels, each with a
  tick per source (CH1, CH2, MATH).
- **+ Add** above the table opens the same list.
- Right-click the scope screen: **Measure** adds one for the trace under the pointer.
- Ctrl+K: type "meas rise ch2" and press Enter.

Remove a row with its × (shown when the pointer is over it), from its right-click menu or with
**Delete** when it is selected; Ctrl+Z brings it back. **Drag a row** to put it elsewhere in the
table: a line shows where it goes. Not sure what a measurement means? Point at its name in the
Measure tab (or in the screen's menu) for a one-line definition.

### The table

Each row shows the value of the record on the screen and the statistics since the last reset:
**mean, min, max, σ and count**, with a sparkline of the last values. **Reset statistics** starts
them again (they also start again when a setting changes). Double-click a row for its **trend**.

**See where a value comes from**: point at a row and the screen marks what the value is taken from
- the levels (top, base, 10 %, 50 %, 90 %, max, min, mean, RMS), the edges and the spans (one
period, a pulse width, a rise time, the delay between the channels) - and a line at the top left
says how it is measured. Click the row to keep the marks while you work; click it again or press
Esc to remove them.

![Rise time of CH1 selected: the 10 % and 90 % levels and the edge it is taken on (demo mode)](screenshot-marks.png)

**Copy** puts the table on the clipboard, tab-separated, to paste into a spreadsheet; the
right-click menu of a row copies one value or row, or the table as plain numbers in base units
(Hz, s, V) with a unit column.

### Part of the record and per-cycle statistics

The button above the table (it reads **Whole record** at first) chooses what is measured:

- **Whole record** - every sample;
- **Screen** - what the screen shows when zoomed in;
- **Between the cursors** - between time cursors A and B (they come on with it).

Outside the measured part the screen is dimmed. The same button switches **Statistics** between
**Per record** (one value per record: the mean over its cycles) and **Per cycle** (every period,
width, duty cycle, rise and fall of every record counts, so min, max and σ show the jitter from
cycle to cycle).

### How measurements are taken

- **Top and base** are the flat levels of a pulse (the most common value of its upper and lower
  half); for a sine or triangle they are the max and min.
- **Edges** are crossings of 50 % between base and top, with 10 % hysteresis against noise.
  Period and frequency use rising edges (falling ones when there is only one rising edge).
- **Rise and fall times** are 10 % to 90 % of base to top, averaged over the edges in the record.
- Times shorter than about two samples are at the resolution limit: use a faster time/div.

### Trend and log

The **Trend** tab charts one measurement over time (the selected row, or the first). The
**Measurement log** (Record tab) writes a CSV row with the time and every measurement of the table
for each new record - good for long runs.

## 7. Analysis on the PC

All in the **Analysis** tab; none of it changes the scope.

- **Acquisition (PC)**: **Normal** (each record as sent), **Average** (2-256 records: less noise,
  finer than 8 bits on a stable, triggered signal), **Envelope** (min and max of every sample since
  the last change: catches jitter and glitches).
- **Display**: **Persistence** (off, short, medium, long, infinite), drawing (**Linear**, **Sin(x)/x**,
  **Step**), which channel the axis labels follow, sample points, the voltage histogram, and the
  measurements as a box on the screen.
- **Math**: CH1+CH2, CH1−CH2, CH2−CH1, CH1×CH2, CH1÷CH2, invert, absolute value, derivative,
  integral, zero-phase low-pass filter, AC part, or a **formula** of `ch1`, `ch2` and `t` with its
  own unit - `ch1 * ch2` in W, `ch2 / 0.1` in A over a 0.1 Ω shunt, `20 * log10(abs(ch2 / ch1))` in
  dB. Drag the **M** marker to move the math trace; **Auto** fits its scale again.
- **Spectrum (FFT)**: window (rectangular, Hann, Hamming, Blackman-Harris, flat top), traces,
  peaks of a chosen trace, averaging or peak hold, linear or log frequency, a **spectrogram** and a
  **peak list** with THD and THD+N, and for sine waves SNR, SINAD and ENOB. On the spectrum the wheel zooms frequency, Shift+wheel moves the dB scale, a
  double-click resets; right-click for its menu (zoom to the harmonics, window, averaging...).
- **Serial decode**: **UART** (with baud rate detection), **I2C**, **SPI**, **CAN**, **LIN** and
  **1-Wire** on the two channels. The bytes appear in a lane under the traces and in the
  **Decode** tab of the table, with the text as ASCII and **Save CSV**. Point at an item of the list
  to see it on the screen; click it to hold the record and zoom to it. Decoding needs a few samples
  per bit: the note above the list says when the time/div is too slow. For 1-Wire, trigger on the
  reset pulse (a low of about 480 µs).
- **Reference waveforms**: store a trace as reference 1 or 2, load a CSV (time in s, value), show
  or hide, save as CSV. References keep their own time and voltage scale.

## 8. The generator

The **Generator** tab drives the DSO2D15's built-in generator.

- **Output**: on/off. Check what is connected before turning it on.
- **Waveform**: sine, square, ramp, exponential, noise, DC and the four arbitrary slots ARB1-ARB4,
  with frequency, amplitude (peak-to-peak), offset, duty cycle or symmetry.
- **Modulation** (AM, FM) and **Burst** (N cycles or infinite, triggered externally or by hand).
- **Arbitrary waveform**: **Open the wave editor** to make a waveform from shapes, a **formula**
  (`sin`, `sq`, `tri`, `saw`, `exp`... over one period), an imported file (CSV/TXT, the scope's
  `.arb`, WAV) or **the record on the screen**; invert, reverse, fit to ±1, smooth, undo; save as
  `.arb` or `.csv`. **Load into ARBn on the DSO2D15** sends it to a slot (the scope keeps it after
  power off) and selects it.

## 9. Records, files and reports

**History** (Record tab): the last 100-5000 records stay in memory (**Keep**). **Browse** holds the
screen so the arrow keys step through them; **Clear** empties the history.

**Sessions**: **Save session...** writes the whole history - every record with its settings - to
one compressed `.husbb` file. **Open session...** (or dropping the file on the window) shows it in
place of the live scope, on any PC and without the scope: step through it, measure, decode and
export; the statistics and the trend cover the whole session. **Close session** goes back to the
live scope and the settings from before.

**Setups** (Export menu): **Save setup...** writes the analysis settings and the scope's channels,
timebase, trigger, acquisition and generator to one text file; **Open setup...** brings a bench
back to that state. A recalled setup never turns the generator output on.

**Waveform recording** (Record tab): **Start recording** writes one CSV per record (time, CH1,
CH2 in volts) into a new folder until you stop. Its **Choose** button sets the folder, the same
export folder as in Settings; the measurement log has one too.

**Export**: choose an **export folder** in Settings, then **E** or the Export button saves the
current view in one click (PNG, CSV, WAV, spectrum CSV - as set in Settings), named
`HUSBB_DSO2D15_<date>_<time>`; the message that confirms it has a **Show in folder** link, as
every message about a saved file has. The arrow next to Export offers:

- Screen as PNG, data as CSV, WAV, TXT (Excel), JSON or NumPy, spectrum as CSV;
- **Report as PDF**: the screen, the settings and the measurements on one page;
- **Copy screen** (also inverted, for printing) to paste into a document;
- **The DSO2D15's own screen**: the scope's LCD as an image;
- setups, sessions, **Open recent** and **Open export folder**.

## 10. Graphs

The **Graphs** view is a workspace for looking at records closely: one, two or four graphs, each a
waveform, spectrum, XY, histogram, measurement trend or distribution with its own sources.

- Tools: **V** inspect, **Z** zoom box, **M** markers A and B, **N** note. The wheel zooms x
  (Shift: y, Ctrl: both), dragging pans, **A** fits every graph, Backspace undoes a zoom.
- Markers A and B show a table between them: the values at A and B, B − A, min, max, mean, RMS,
  peak-peak, σ, Δt and 1/Δt.
- **C** stores the traces as a snapshot to compare later records against (dashed).
- Right-click a graph for log axes, clearing, copying and export: **PNG** (up to 4K), **SVG**,
  **PDF** or **CSV**, dark or light, with title, date and the statistics.

## 11. Frequency response (Bode)

The **Bode** view sweeps the built-in generator and measures the gain and phase of a circuit.

1. Wire the generator output to the circuit's input and to the input channel; the circuit's output
   to the other channel (the panel shows which). For a circuit with a DC bias use AC coupling.
2. Set **Start** and **Stop**, the **Points** per decade (5-50) and the **Amplitude**; **Auto range**
   sets V/div at every frequency so the sine fills the screen, **Average** takes several records per
   frequency.
3. **Start sweep**. The time/div and V/div follow the frequency.

The result shows the gain (dB) and phase (°) graphs with the −3 dB bandwidth, peak, and the gain and
phase margins; **Save PNG** and **Save CSV** keep them.

## 12. Pass/fail tests: limits and masks

**Limits** (Measure tab, or right-click a row > Set limits...): give a measurement a low and/or high
limit (values like `1.5k`, `20m`, `3.3`; an empty field means no limit). A record fails when a
measurement with a limit is outside it or cannot be made. **When a record fails** HUSBB can beep,
stop the scope and hold the record, save the record (CSV), save the screen (PNG) and log the failing
values (CSV); files go to the export folder. The table shows each limit and how many records failed
it, and a tag on the screen counts the failures.

**Mask test** (Measure tab): **Make from CH1** (or CH2, MATH) builds a band around the trace on the
screen, widened by **Tolerance X** (lets edges move in time) and **Tolerance Y** (lets the level
move), both in divisions. Records that leave the band fail; their samples outside the band are
shown in red. **On failure: stop and hold** keeps the failing record. Masks save and load as files.

## 13. Remote control

Scripts (Python, MATLAB, LabVIEW, a test sequencer) can drive HUSBB with SCPI-style commands over
TCP while HUSBB holds the scope: read measurements and waveforms, change settings, save files.
Switch it on in **Settings > Remote control**; it listens on this computer only. See
[REMOTE.md](REMOTE.md) for the commands and [examples/remote.py](../examples/remote.py) for a
script.

## 14. Troubleshooting

**"No VISA library"** - install Keysight IO Libraries Suite or R&S VISA (the start screen links to
it); HUSBB finds it a few seconds after the installation, no restart needed.

**The scope is not found** - use the rear USB port; check Device Manager for the scope under
*USB Test and Measurement Devices*; close other programs that talk to the scope, such as Hantek's
own software.

**The DSO2D15 keeps disconnecting** - on laptops with only USB 3 ports the scope dropped off the bus
after 30 s to 5 min (Windows logs Kernel-PnP event 1010). A plain USB 2.0 hub between the PC and
the scope fixed it.

**The scope's keys do not respond** - HUSBB holds the scope while the live link is on. Switch
**Live link** off; the keys unlock about 5 seconds later.

**Only about 1.5 records per second** - this is how fast the DSO2D15 sends its records over USB.
Use **Hold** and the history to look at a record closely, and **Average** or **Envelope** to see
more of a signal over time.

**A measurement shows "--"** - there is not enough of the signal in the record: two edges are
needed for a period, a pulse for a width. Change time/div, or point at the row to see what HUSBB
found on the screen.

**Decoding shows nothing** - check the protocol settings and the line it decodes; set a faster
time/div (the note above the list says when there are too few samples per bit); for 1-Wire,
trigger on the reset pulse.

**Windows SmartScreen asks before starting** - HUSBB is not code-signed: *More info* > *Run anyway*.

**The window is black or the program closes at start** - the graphics driver. HUSBB uses
Direct3D 12 and falls back to Vulkan; set the environment variable `WGPU_BACKEND=vulkan` to force
Vulkan.
