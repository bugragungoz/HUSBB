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
11. [Figures for reports](#11-figures-for-reports)
12. [Frequency response (Bode)](#12-frequency-response-bode)
13. [Pass/fail tests: limits and masks](#13-passfail-tests-limits-and-masks)
14. [Remote control](#14-remote-control)
15. [Troubleshooting](#15-troubleshooting)
16. [Keys and mouse](#16-keys-and-mouse)

## 1. Before you start

You need:

- A Hantek **DSO2D15** and a USB A-to-B cable to its **rear** USB port.
- Windows 10 or 11 (64-bit). HUSBB also builds on Linux.
- A **VISA** library that speaks USBTMC, as Hantek's own software needs: **Keysight IO Libraries
  Suite** (its installer is on Hantek's CD under `Driver/IOLibSuite_*.exe`) or **R&S VISA**. With
  the VISA installed, the scope appears in Device Manager under *USB Test and Measurement Devices*.

On a laptop whose ports are all USB 3, put a **USB 2.0 hub** between the PC and the scope: without
it the DSO2D15 may drop off the bus after a few minutes ([details](#15-troubleshooting)).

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

HUSBB runs once: started again, or by a double click on one of its files, it brings the window that is
there to the front.

## 3. The window

![The HUSBB window: toolbar, scope screen, side panel and measurement table (demo mode)](screenshot-scope.png)

**Toolbar** (top):

- The **logo** opens the app menu: **Open...** (Ctrl+O: a session, recording, setup, figure or CSV),
  **Open recent**, **Save session...** and **Save setup...**; what the window shows (the side panel,
  the table, full screen); **Find a command** (Ctrl+K), **Keys and mouse** (F1) and, under **Help and
  about**, the manuals in English and Turkish and the tips.
- **Run / Stop** (Space), **Single** (S) and **Auto** (auto setup on the scope; Ctrl+Z puts every
  setting back).
- The views: **Time**, **Time + FFT**, **FFT**, **XY**, **Graphs**, **Bode** (F steps through them)
  and **Figure** (section 11).
- **Hold** (H): freezes the screen while the scope keeps running; the arrow keys and the strip
  under the screen step through the last records. **Resume** (or Esc) goes back to live records.
- **Live link**: on, HUSBB reads the scope all the time and the scope's own keys are locked; off, it
  sends nothing and the keys work again. **Export**: E or a click saves the current view to the export
  folder, the arrow next to it opens the Export menu (section 9). The gear opens **Settings**
  (Ctrl+,). The Figure view has an Export of its own.
- The toolbar is also the **title bar**: drag a free part of it to move the window, double-click it to
  fill the screen or to get the size back; at its right end are minimize, fill and close.

**Scope screen** (middle): the traces in the scope's colours (CH1 yellow, CH2 green, math pink), the
markers of the channels (1, 2, M), the trigger level (T) and the trigger point (▼), and along the
top the state (Triggered, Not triggered, Stopped, Held, Demo). The line under it has the scales, the
sample rate, the record length and the trigger.

**Side panel** (right), five tabs:

| Tab | What is in it |
|---|---|
| **Scope** | channels, horizontal, the scope's own acquisition settings, trigger |
| **Analysis** | PC acquisition (average, envelope), display, math, spectrum, serial decode, references |
| **Measure** | cursors, markers, mask test, limits, the measurements to show |
| **Generator** | output, waveform, modulation, burst, arbitrary waveforms and the wave editor |
| **Record** | history, sessions, waveform recording, measurement log |

Each tab opens with what is used all the time. **More** at the end of a section unfolds what is
seldom set, and names what is not as usual in there (such as *Inverted*); an **ⓘ** beside a title
explains the section when you point at it.

**Measurement table** (bottom), three tabs: **Measurements**, **Trend** and **Decode**. Drag its top
edge to make it taller.

**Status bar**: the source (scope or demo), records per second (point at it for the length of the
history), how long ago the record changed once that is more than 10 seconds, `remote :port` while
remote control is on, how long a recording or a log has run (click it for the Record tab), and at
the right the version, with the newer one beside it when there is one (click it for Settings > About),
and a button to github.com/bugragungoz.

**Settings** (gear icon, Ctrl+,) has a page for each part:

- **Appearance**: 33 themes in three groups - **HUSBB** (its own seven: Bugra, Bugra light, Lab,
  Hantek with the DSO2D15's own screen, Graphite, Midnight, Paper), **With a design** (corners, frame
  and typeface of their own) and **Well-known** (from code editors); point at one to read about it, and
  Ctrl+K finds them by name ([list](THEMES.md)) - the interface size (90-150 %, also Ctrl + / Ctrl - / Ctrl 0), the
  **title bar** (HUSBB's own or the system's), whether the window fills the screen at the start, the
  **overview strip** over a zoomed screen (section 4) and names for the channels.
- **Images and figures**: what every new figure starts with (ink, theme, style, size, print width,
  axis labels, PNG resolution, text in SVG files, font, units, grid, curves, where the legend, the
  cursor read-out and the measurement table go) and the **signature** on exported
  images, with a preview of the record on the screen. A figure can hand its own settings over in one
  click (section 11).
- **Export and files**: the export folder, what E saves, the start of file names and the **CSV
  format**, with a preview.
- **Acquisition**: the length of the history, the **record rate** (section 5) and demo mode.
- **Remote control** (section 14) and **About HUSBB** (version, links, keys).

**Updates**: HUSBB asks github.com at the start whether there is a newer version (only the question is
sent; **Settings > About HUSBB** switches it off). When there is one, that page shows what is new;
**Download the update** fetches it and compares its SHA-256 with the one GitHub gives, and **Close and
update** closes HUSBB, puts the new version in place and starts it. An installed copy is updated by the
installer, so Windows asks first; of the portable exe the old one stays beside the new one. Settings
stay. While a recording runs, the update waits.

On a small laptop screen (the window goes down to 960 x 600) the toolbars fold words into icons;
hover over an icon for its name. The measurement table leaves out the columns that do not fit.

## 4. Working on the scope screen

**Move things by dragging**, as with the knobs of the scope:

- Drag a channel's marker (**1**, **2** or **M**) up or down to move its trace.
- Drag **T** on the right edge for the trigger level.
- Drag **▼** at the top for the trigger position.

The trace follows the pointer with a guide line and the value; the setting goes to the scope when
you let go. A double-click on a marker centres it (T: the middle of the signal). **Ctrl+Z** undoes
the change, as does the **Undo** link of the message at the bottom of the screen.

**Mark a part**: drag over the background to mark a part of the record. A flat drag marks a time, a
box a range of levels too. The screen is held while you choose what to do with it: **Send to figure**
opens exactly this part in the figure editor, **Zoom in** shows it alone, **Measure** puts the time
cursors at its ends and measures between them, **CSV** saves its samples. Esc lets go, and the live
records go on. While the screen is zoomed, hold Shift to mark.

![A part of the record marked by dragging, with what can be done with it (demo mode)](screenshot-area.png)

**Zoom and pan the record**: the mouse wheel zooms in at the pointer, dragging the background pans
the zoomed record, Esc or a double-click on the axes shows the whole record again. The zoom is on
the PC only: the scope's time/div does not change.

While the screen shows a part of the record, a **strip** along the top has all of it in small, with
that part framed, the trigger point and the time cursors. Drag the frame to move along the record
and its ends to show more or less; a press beside the frame goes there, the wheel zooms and a
double-click shows everything. A zoomed spectrum has the same strip.

**Right-click** for the screen menu: **Measure** the trace under the pointer (frequency, period,
peak-peak, rise time and more - hover over an entry to see where it would be measured before you
add it), cursors, what the measurements are taken over, hold, copy screen, send to figure, export
and auto setup; whole record while zoomed, clear markers while there are any.

**Cursors** (Measure tab or the screen menu): **Time** cursors A and B snap to real samples and read
every trace at both, with Δt and 1/Δt; **Voltage** cursors are two levels on one trace. Drag the
dashed lines.

**Markers**: double-click a trace to mark a sample (its time and value stay on the screen);
right-click a marker to remove it.

**Hold and history**: H holds the screen; ← and → step through the last records and **Resume** (or
Esc) returns. Use this to catch a glitch the scope has already drawn over.

The **strip** under a held screen shows all records at once, each as a column from its lowest to its
highest value with a lane for each channel, so that a dropout or a spike stands out among thousands.
Point at it for the time and the values, click or drag to go there. A right-click finds the record
with the highest or lowest value or the largest or smallest peak-peak. A long recording has all of it
there, the part in memory a little lighter.

## 5. Setting up the scope

All of these are in the **Scope** tab. Every value is read back from the scope after a change, so
the panel always shows what the scope really does.

- **Channel 1 / Channel 2**: on/off at the scope, show/hide in HUSBB only (the eye), a **name** for
  the trace (Vin, Vout... shown at its marker, in the table, graphs and report), **Scale** (V/div),
  **Position**, **Coupling** (DC, AC, GND) and **Probe** (1x-1000x); under **More** its name,
  what it **Measures**, the **20 MHz limit** and **Invert**.
  Click the value of a scale to pick from the list, or use − and +.
- **Current**: with **Measures** (under **More**) on *Current* a channel shows amperes everywhere - on the screen, in
  the measurements, figures and files. **Shunt** is the resistor the voltage is taken across; for a
  current probe enter its volts per ampere (100 mV/A is 100 mΩ). Mind the ground clips: both probes
  share the scope's ground, so the shunt goes where one end of it may be grounded. **Measure
  power** puts the power in the table (section 6), and *CH1 x CH2* in Math is then the power over
  time in watts. The scope itself, its trigger level included, goes on working in volts.
- **Horizontal**: **Time/div**, **Position** (0 puts the trigger point back in the middle), **Mode**
  (YT, XY, Roll), the sample rate and record length, and while the screen is zoomed the PC zoom with **Reset**.
- **Acquisition (scope)**: the scope's own acquisition **Type** - normal, average, peak detect (keeps
  narrow pulses at slow time/div), high resolution - and the **Memory** depth.
- **Trigger**: eight types - edge, pulse width, slope, timeout, window, interval, runt and video -
  with source, slope, mode (Auto, Normal, Single), **Level** (the **50%** button sets it to the
  middle of the signal); under **More** holdoff, noise reject and **Force trigger**.

**Auto** in the toolbar runs the scope's auto setup; it changes every setting, and **Ctrl+Z** puts
them all back.

HUSBB only sends commands from a fixed list: the firmware's factory, EEPROM and calibration
commands are refused in code.

**Record rate** (Settings > Acquisition): every query takes the DSO2D15 about 0.2 s, and a record
is a header and one packet per channel. With **With every record** HUSBB also reads back one of the
scope's settings per record, so a change made with the scope's own keys shows up within seconds.
**Every 4th record** gives a quarter to a third more records a second; the volts, offsets and
sample rate come with every record either way, and changes made in HUSBB are read back at once.

## 6. Measurements

### Adding and removing

- The **Measure** tab lists 40 measurements per trace and two between the channels, each with a
  tick per source (CH1, CH2, MATH): the usual ones first, the rest under **More**.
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

**Over** in the Measure tab (or **Measure over** in the screen menu) chooses what is measured; a
button above the table names it while it is not the whole record:

- **Whole record** - every sample;
- **Screen** - what the screen shows when zoomed in;
- **Between the cursors** - between time cursors A and B (they come on with it).

Outside the measured part the screen is dimmed. **Statistics**, below **Over**, switches between
**Per record** (one value per record: the mean over its cycles) and **Per cycle** (every period,
width, duty cycle, rise and fall of every record counts, so min, max and σ show the jitter from
cycle to cycle).

### How measurements are taken

- **Top and base** are the flat levels of a pulse (the most common value of its upper and lower
  half); for a sine or triangle they are the max and min.
- **Edges** are crossings of 50 % between base and top, with 10 % hysteresis against noise.
  Period and frequency use rising edges (falling ones when there is only one rising edge).
- **Rise and fall times** are 10 % to 90 % of base to top, averaged over the edges in the record.
- **THD** is the 2nd to the 50th harmonic together in percent of the fundamental, taken over the
  whole periods in the record (*Harmonics* in section 7); the screen marks them.
- **Power** needs a voltage on one channel and a current on the other (*Measures* in the Scope tab).
  Over whole periods, **real power** P is the mean of voltage times current, **apparent power** S
  the product of the two RMS values and **reactive power** Q the root of S² - P², negative where the
  current leads. **Power factor** is P / S with the harmonics in it, **cos φ** that of the
  fundamentals alone: they differ where the current is distorted. A negative P means that one of
  the two is connected the other way round (**Invert** turns it), or that power flows back.
- Times shorter than about two samples are at the resolution limit: use a faster time/div.

### Trend and log

The **Trend** tab charts one measurement over time (the selected row, or the first). The
**Measurement log** (Record tab) writes a CSV row with the time and every measurement of the table
for each new record - good for long runs. **Stop after** ends it after a minute to a day by itself;
the file follows the CSV format of Settings, and **Open** (Ctrl+O) turns it into a figure of the
values over time.

## 7. Analysis on the PC

All in the **Analysis** tab; none of it changes the scope.

- **Averaging and envelope**: **Normal** (each record as sent), **Average** (2-256 records: less noise,
  finer than 8 bits on a stable, triggered signal), **Envelope** (min and max of every sample since
  the last change: catches jitter and glitches).
- **Display**: **Persistence** (off, short, medium, long, infinite), drawing (**Linear**, **Sin(x)/x**,
  **Step**); under **More** which channel the axis labels follow, sample points, the voltage
  histogram, and the measurements as a box on the screen.
- **Math**: CH1+CH2, CH1−CH2, CH2−CH1, CH1×CH2, CH1÷CH2, invert, absolute value, derivative,
  integral, zero-phase low-pass filter, AC part, or a **formula** of `ch1`, `ch2` and `t` with its
  own unit - `ch1 * ch2` in W, `(ch1 - ch2) / 1.6k` in A through a resistor between them,
  `db(ch2 / ch1)` in dB; **Examples** has more, and numbers take `p n u m k M G`. Drag the **M**
  marker to move the math trace; **Auto** fits its scale again.
- **Spectrum (FFT)**: **Show** the spectrum or the **harmonics** as bars (below); window
  (rectangular, Hann, Hamming, Blackman-Harris, flat top), peaks of a chosen trace, linear or log
  frequency; under **More** the traces, averaging or peak hold, a **spectrogram**, the top of the dB
  scale and the length of the **peak list**. The list has the fundamental, its
  THD (that of the harmonics below) and for sine waves THD+N, SNR, SINAD and ENOB, which take about
  7 periods on the screen. **Span** is what the view shows by itself: *Harmonics* follows the signal of that trace and shows it up to its tenth
  harmonic; *Whole* shows everything up to half the sample rate. The list names the harmonics (H1,
  H3...), and a peak outside the span is grey there, with an arrow at the edge of the view. On the
  spectrum the wheel zooms frequency, dragging moves along it and Shift+wheel moves the dB scale. A
  double-click ends the zoom; the next one switches between the harmonics and the whole span.
  Right-click for its menu (span, window, averaging...). A level is read at the top of its peak and
  is right to a few hundredths of a dB. *Δf* above the spectrum is how close two frequencies may
  lie and still be told apart, one over the length of the record: a slower time/div tells closer
  ones apart.
- **Serial decode**: **UART** (with baud rate detection), **I2C**, **SPI**, **CAN**, **LIN** and
  **1-Wire** on the two channels. The bytes appear in a lane under the traces and in the
  **Decode** tab of the table, with the text as ASCII and **Save CSV**. Point at an item of the list
  to see it on the screen; click it to hold the record and zoom to it. Decoding needs a few samples
  per bit: the note above the list says when the time/div is too slow. For 1-Wire, trigger on the
  reset pulse (a low of about 480 µs).
- **Reference waveforms**: store a trace as reference 1 or 2, load a CSV (time in s, value), show
  or hide, save as CSV. References keep their own time and voltage scale.

### Harmonics

**Spectrum | Harmonics**, at the top of the **FFT** and the **Time + FFT** view, shows how much of
each multiple of its fundamental a signal is made of, the way a power analyser does: a bar for each
harmonic, with its value over it.

![Harmonics of a square wave (CH2) and of what an RC low-pass leaves of it (CH1), up to the 25th; the 5th is kept, so the traces have the sum of H1 to H5 over them (demo mode)](screenshot-harmonics.png)

- **What the bars say**: percent of the fundamental, the RMS value, or decibels under the
  fundamental (**Height**), up to the 10th, 25th or 50th harmonic (**Up to**), for CH1, CH2 and MATH
  side by side. Beside them stand the **THD** of each - the 2nd to the 50th together -, the
  fundamental f₀, its RMS value H1, the mean DC, and a table of the strongest harmonics.
- **Looking closer**: the wheel makes the small harmonics larger and a double-click shows the whole
  scale again. Point at a bar or a line of the table to read its frequency, share, RMS value and
  phase.
- **How the harmonics make the wave**: click a bar to keep it. In Time + FFT the trace then has the
  sum of all harmonics up to that one drawn over it, and that harmonic alone, dashed. Click it again
  to let go.
- **How it is taken**: over a whole number of periods, so that no harmonic runs into the next and a
  square wave shows its 33.3 %, 20.0 %, 14.3 % at any time base. A period and a half on the screen
  will do, more make it more exact, and the bars go as far as the sample rate reaches. HUSBB finds
  the period in the record. For a signal it cannot find one in, or to hold it to the mains, set
  **Fundamental** (50 Hz, 60 Hz or any other in the Analysis tab or the right-click menu); **Find**
  goes back to looking for it.
- **Several records**: **Combine** averages 4, 16 or 64 of them, or holds the highest.
- **Limits** (the Analysis tab, the right-click menu or the search) puts a line across each bar at the
  most a standard allows. What is over it is red, in the table with a mark, and the line above the
  bars says which harmonics these are. *EN 50160* is for the voltage of the low-voltage mains, up to
  the 25th harmonic, with a THD of 8 % at most. *IEC 61000-3-2* (class A) is for the current a device
  draws from the mains, in amperes up to the 40th; it needs a channel set to a current probe or a
  shunt. *Within, 4 in the noise* means that four of the limits are lower than what the noise of the
  record can hide.
- **The power of each harmonic** (**Height**: W) needs a voltage on one channel and a current on the
  other (the channel's More, *Measures*). A bar upwards is power the load takes, one downwards power
  that flows back, as the harmonics of a rectifier do into the mains. The real power P, the power
  factor, S, Q and cos φ stand beside the bars, with a table of what each harmonic carries and how
  far its current is behind its voltage (φ). P is the sum of them all and of the *P of the DC*, which
  the mean values carry. Where everything is negative the current probe is the wrong way round. A
  bar that is only just there is of a harmonic lost in the noise.
- **Taking it along**: **Copy the table** (right-click) for a spreadsheet, **Export** (E, or
  *Harmonics as CSV* in its menu) for a file with order, frequency, RMS, percent and phase up to the
  50th, **Send to figure** for a report (section 11).

Let the signal take most of the height of the screen (V/div): small harmonics need all of the scope's
8 bits. Its converter also adds some distortion of its own; the harmonics of a clean sine show how
much.

The limits show at a glance where a signal stands; they are no test of conformity, which the
standards describe with 10-minute means over a week, or a set-up of its own. Those of EN 50160 are of
the edition of 2010: its amendment of 2019 and the edition of 2022 have other values for the 15th and
the 21st harmonic (0.5 % here), so look these two up. IEC 61000-3-2 has other limits for lighting,
portable tools, PCs and television sets (classes B to D). Never connect the scope to the mains
without a differential probe or a transformer.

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

**History** (Record tab): the last 100-5000 records stay in memory (**Keep**). H
holds the screen and the arrow keys step through them; **Clear** empties the history.

**Sessions**: **Save session...** writes the whole history - every record with its settings - to
one compressed `.husbb` file. **Open session...** (or dropping the file on the window) shows it in
place of the live scope, on any PC and without the scope: step through it, measure, decode and
export; the statistics and the trend cover the whole session. **Close session** goes back to the
live scope and the settings from before.

**Setups** (app menu): **Save setup...** writes the analysis settings and the scope's channels,
timebase, trigger, acquisition and generator to one text file; **Open setup...** brings a bench
back to that state. A recalled setup never turns the generator output on.

**Recording** (Record tab): **Start recording** writes every record as it arrives, raw and with its
settings, straight to the disk for minutes or days, whatever the history keeps. **One file** is one
compressed `.husbb` file: open it like a session, on any PC and without the scope, go to any place in
it on the strip under the screen (section 4), measure, make figures, or write it out with **As CSV...**. A long one opens in parts of up to
5000 records; the arrow keys and the strip lead from part to part. The file is safe up to the last
few seconds even if the program or the computer stops. **CSV files** writes one CSV per record into a
new folder instead, for other programs. **Stop after** ends it by itself, **Open the last** shows
it, and **Always record when the scope is connected** (off at first) starts one with every
connection, so that the raw data are there when you need them later.

**CSV format** (Settings > Export and files): a comma, semicolon or tab between columns, a decimal
point or a decimal comma (for Turkish and European Excel), scientific or plain numbers, 4 to 12
significant digits, time in s, ms or µs, and `#` lines with the scope's settings above the columns.
Every CSV HUSBB writes follows it - exports, recordings, the log, graphs, Bode sweeps, spectra -
and HUSBB reads all of these forms back (Open, references, figures); columns named in ms, µs or mV
are read in seconds and volts.

**Export**: choose an **export folder** in Settings, then **E** or the Export button saves the
current view in one click (PNG, CSV, WAV - as set in Settings; with the CSV, the FFT views save
their spectrum or their harmonics), named
`HUSBB_DSO2D15_<date>_<time>` (the start can be changed in Settings); the message that confirms
it has a **Show in folder** link, as every message about a saved file has. The arrow next to Export
opens the Export menu:

- **Image**: **Send to figure** (section 11), the screen as PNG, the **report as PDF** (the screen,
  the settings and the measurements on one page) and **Copy screen**; under **More images** the
  screen inverted for printing and **the DSO2D15's own screen** (the scope's LCD as an image);
- **Data**: CSV and TXT (Excel); under **More formats** WAV, JSON, NumPy, and the spectrum or the
  harmonics of the FFT view's traces as CSV (in the FFT views these two stand in the menu itself);
- **Open export folder** and **Export settings...**.

Every exported image carries the title band on top and the signature at the bottom, in the style of
the theme (section 11).

**Details in the file**: PNG, SVG and PDF files say inside who made
them - bugra and github.com/bugragungoz, the title, what was measured, the date and HUSBB's repository - where Windows
(Properties > Details), photo programs and PDF readers show it. A copied image is only a picture and carries none of it.

## 10. Graphs

The **Graphs** view is a workspace for looking at records closely: one, two or four graphs, each a
waveform, spectrum, XY, histogram, measurement trend or distribution with its own sources.

- Tools: **V** inspect, **Z** zoom box, **M** markers A and B, **N** note. The wheel zooms x
  (Shift: y, Ctrl: both), dragging pans, **A** fits every graph, Backspace undoes a zoom.
- Markers A and B show a table between them: the values at A and B, B − A, min, max, mean, RMS,
  peak-peak, σ, Δt and 1/Δt.
- **C** stores the traces as a snapshot to compare later records against (dashed).
- **Export** (or right-click a graph) saves the selected graph or all of them: **PNG** (up to 4K),
  **SVG**, **PDF** or **CSV**, dark or light, with title, date and the statistics. The images are
  drawn like the figures of section 11, with the unit once in each axis title, and print with the
  width and the label size set in **Settings > Images and figures**. The size **1920 wide, as high
  as needed** gives several graphs on one image the height they take at that label size. The dialog
  says how large the image and its labels will be on paper, and warns when they are too small.
- **To figure** (or **Send to figure** in a graph's menu) opens the selected graph in the Figure
  view as it shows: its zoom, the markers as cursors, the notes as arrows, the statistics as the
  table.
- The graph's menu also has log axes, clearing and **Copy as an image**.

## 11. Figures for reports

The **Figure** view turns a record into a graphic for a report, and exports it.

**Making a figure**

- **Send to figure** (right-click on the screen, or the Export menu), or **From screen** in the
  Figure view, takes what the screen shows: the traces and references, the zoom, the cursors and
  markers, the measurements of the table with their mean, min and max so far, and the scope's
  settings.
- **Open** takes a CSV or TXT file - an export, a recording, a measurement log, another program's
  data - or a saved figure (`.husbbfig`). HUSBB's own file of harmonics opens as bars
  in percent of the fundamental, with the THD in the table. In a file with columns of several units (a measurement
  log) the first quantity is shown on its own axis; the others wait, hidden, in the list of traces.
- **To figure** in the Bode view (or Send to figure while it shows) makes a frequency response:
  the gain on the left axis and the phase on a right axis over decades of frequency, a cursor on
  each -3 dB point, and the peak, the -3 dB points and the margins in the table. **Send to figure**
  in the FFT view brings the spectrum over the frequencies it shows, with its peaks as labelled dots
  (the harmonics by their names, H1, H3...) and its distortion figures (THD, SNR, SINAD, ENOB, SFDR)
  in the table; while it shows the harmonics, it makes a bar chart of them (*Harmonics in a figure*
  below).
- **Send to figure** in the XY view draws CH2 against CH1 - a Lissajous figure, a characteristic -
  with one volt as long across as it is up. **To figure** in the Graphs view takes the selected
  graph (section 10).

**What a data file becomes**: the names of the columns name the axes and the traces - `Time (ms)`
and `Vout (V)` give a time axis and a trace in volts. A first column that runs to and fro (a
hysteresis loop, a diode measured up and down) makes a curve through its points in their order. A
column with a value only here and there, such as 24 points measured by hand beside a computed curve,
is drawn as points without a line.

**New data in a finished figure**: when a measurement is made once more, the figure need not be.
**Update** (**U**, or the button in the Traces section) puts the record now on the screen in the place of the
old one; **Update the figure** in the Export menu and in the right-click menus of the views does the
same. A figure of the spectrum, the harmonics, the XY view, a sweep or a graph gets its data from
there, one of a file reads that file again, and *Update* in the Traces section takes any other file.
The title, the notes, the cursors, the names, the colours, the size and the zoom stay. The
measurements, the line of settings, the points HUSBB found (a -3 dB point, a peak) and the fitted
curves follow the new data. What these do not have is taken out, and the message says so. One Ctrl+Z,
or **Undo** in the message, brings all of it back.

**Measured against simulated**: **Add traces** (at the end of the Traces section in the
inspector, or in the **File** menu) lays the traces of another file over the figure; **Add the screen's
traces** (under **From screen**) adds the record now on the screen, for a before and after. For an
LTspice simulation, choose *File > Export data as text* in its waveform window and add that file:
a transient gives its voltages and currents, an AC analysis its gain in dB and its phase (on a Bode
figure's two axes), and a `.step` simulation one trace per step. Each added trace takes a colour
of its own and, in the Scope style, the scale and position of the measured trace it looks most
like; a simulation is drawn dashed. If none of it is in sight - a simulation saved from 10 ms on,
say - it moves in time to where it matches the measurement best. **Shift** in the trace's settings
moves it by hand (drag, or type 1.5m), the arrow puts it back and **Line up** finds the best place
again.

**Fitting a curve**: **Fit a curve** reads the values of a circuit out of its measurement. It is in
a trace's settings, in the menu of a right-click on the trace, and under the curve button above the
page (**C**).

| Curve | What it gives |
|---|---|
| Exponential | the time constant τ of one charge or discharge with its first and final value, and from them the corner frequency 1/(2πτ) and the rise or fall time; over a voltage, the growth of a diode's current |
| Sine | amplitude, frequency, phase and offset |
| Damped sine | a ringing: its frequency, its time constant, the damping ratio ζ and Q |
| Line, parabola | slope and offset; on a characteristic, the resistance |
| Low-pass, high-pass (first order) | corner frequency and gain |
| Low-pass (second order), band-pass | f_0, Q and gain, and the bandwidth |
| Slope per decade | how steeply a gain falls or rises, in dB per decade |

The filters and the slope are for a frequency axis (a Bode plot); a filter fitted to the gain draws
the phase that goes with it as well. A curve goes to what the figure shows, and an exponential to one
charge or discharge: the one you right-clicked. Two **time cursors** (X) mark another part;
**Fit again** takes it. Each value stands with its standard error - 160.2 **±** 0.3 µs - which is how
far the scatter of the points leaves it open; how exact the scope itself is comes on top of that.
**R²** says how much of what the trace does the curve accounts for, 1 being all of it.

**On the figure** says where a reader finds the values: **Note** writes them with the equation beside
the curve, where they hide none of the traces (drag the note to where it reads best), **Table** adds
them to the figure's table, and **±** gives them with their standard errors. They follow when the
curve is fitted again.

![An exponential fitted to the discharge of an RC low-pass, its values in the table (demo mode)](figure-fit.png)

**The theory over the measurement**: **Theory** (in the same menus, and under **Add traces**) draws a
formula: RC charge and discharge, an RC low-pass with a square wave in, RL and RLC steps, sines and
rectified sines; over frequency RC and RLC filters and an op-amp stage, gain and phase together;
resistors and diodes on a characteristic. Put your circuit's values into the first line, and the
curve follows as you type:

```
R = 1.6k; C = 100n; V = 3.3
V*(1 - exp(-t/(R*C)))
```

**A formula of my own** starts empty. Numbers take `p n u m k M G`, with a unit or without (`1.6k`,
`100nF`, `2pi`); there are `+ - * / ^`, `sin cos tan atan exp ln log10 sqrt abs min max`, `pi`,
`step(t)` (0 before 0 and 1 from there on), `sq(f*t)` for a square wave and `db(x)` for a ratio in
decibels. The line under the formula names what it can use of the figure: the axis as `t`, `f`, `v`, `i`
or `x`, and the traces as `ch1` and `ch2`, or `y1`, `y2` in a figure made from a file - so
`(ch2 - ch1)/1.6k` is the current through a resistor between the two. **From, to** limits a curve to a
part. A saved figure keeps the formula and works the curve out again.

**Harmonics in a figure**: **Send to figure** in the harmonics view, or **Harmonics** in the list of
**From screen**, makes a bar chart: the bars of the channels side by side, their orders under them,
the values over them where there is room (**Values over the bars** in the trace's settings), and the
THD, the fundamental, its RMS value and the mean in the table. The strongest harmonics are rows of
the table too, hidden until you turn them on in the **Table** section. Cursors and dots keep to the
bars (n_A = 3).

The curve button (**C**) then lists what a wave should be made of: a square wave by its duty cycle, a
triangle by the share it rises, a sawtooth, a rectified sine, a square wave behind an RC low-pass, or a
formula of your own in `n`, the order. A dash marks where each bar should end; the duty cycle `D`, the
frequency `f1` and the level of the first harmonic come from the measured wave it suits best. With
**Curve: Bars** the theory stands beside the measurement as bars of its own, and with a line it is an
envelope.

With **Limits** on in the harmonics view the figure has them too: a dash across each bar and a row of
the table that says what is over. The curve button adds the dashes later. They follow a new record,
and are formulas like the others: `en50160(n)` in percent, `iec61000a(n)` in amperes.

**From screen > Phasors** (or *Phasor diagram* in the search) draws the fundamentals of CH1, CH2 and
MATH as arrows: as long as the RMS value, turned by the phase from the voltage, or from CH1 where both
are voltages. An arrow that points down is behind it. A current is drawn at a round scale that its name
tells (*1 A as 50 mV*), and the table has the impedance at that frequency: |Z|, its angle, the
resistance R, the reactance X and the L or C that makes it in series with R. With `ch1-ch2` as MATH, the
three voltages of an RC or RL circuit close their triangle. The traces must repeat with the same
frequency.

With the height of the bars in **W** the figure shows what each harmonic carries of the power, with P,
S, the power factor, cos φ and both THDs in the table.

![Harmonics of a square wave before and behind an RC low-pass, with the theory for both (demo mode)](figure-harmonics.png)

**On the page** (the tools above it; keys in brackets)

- **Select** (V) picks and moves things; **Zoom** (Z) draws a box. The wheel zooms at the pointer,
  the right or middle button pans, **F** shows the whole record again.
- **Text** (T), **Arrow** (A), **Line** (L), **Box** (R), **Ellipse** (O) and **Highlight**
  (H) are placed on the waveform, so they stay with it when zooming. A text stands on a box of its
  own (**Text on a box**), with a thin grey edge or one in the text's colour (**Coloured edge**).
  The head of an arrow catches on a trace, a peak or a trough when it comes near (Ctrl: not). A
  highlight can shade its span, **colour the traces** in it, or both. Every one has its exact time
  and level in the panel, to be typed.
- **Curves** (C): a fit to a trace, or a theory (above).
- **Cursor X** (a time) and **Cursor Y** (a level). **Value at the axis** puts its value in a tag
  where it meets the axis, with a name if you like (τ = 160 µs). The read-out names them as a textbook does: t_A,
  t_B, Δt and 1/Δt, V_A, V_B and ΔV, over frequency f_A, f_B and Δf; with each time comes the value
  of every trace there (*Fit* is a fitted curve). In the Hantek look it has the scope's AX, BX and
  1/|dX|.
- **Tracking dot** (D): follows a trace and shows its value - **Peak** and **Trough** move it to the
  highest or lowest point nearby. Give it a **name** (Vmax, H3, -3 dB) and its label carries it. The
  label looks for the place where it hides none of the traces; drag it to put it elsewhere, and
  **Place the label automatically** lets it choose again. On an XY curve it reads as a point,
  (0.50 V, 1.17 V). **Lines to the axes** draws dashed lines down to its time and across to its
  level, with both values at the axes, as in a textbook.
- **Measuring arrow** (M): drag from one point of a trace to another. Across, the arrow tells the
  time between them (Δt); up or down, the difference of the levels (ΔV). Its ends catch on a peak, a
  trough, the trace itself, or where a trace comes to the height of the other end - so from edge to
  edge is one drag (hold Ctrl and nothing catches). A **click** on an edge measures the period from
  there. Type a **name** - T, t_r, V_{pp} - and it reads T = 1.000 ms; **Frequency too** adds 1/T.
  An end on a trace stays on it, so the value follows new data (U). Drag the arrow or its text to
  move it away from the trace, thin lines lead back to the points; drag an end to measure
  something else.
- **Magnified detail** (I): drag a box over an edge, a ringing, a glitch, and that part is drawn
  larger in a window over the plot, where it hides the least, with numbers of its own. The frame and
  the window move and change size each by itself; **As high as the traces** fits the frame to them.

![A measured period and peak-peak value, and an edge magnified in a window (demo mode)](figure-detail.png)

- **In line**: a text, a box or a window that is dragged catches where its edges or its middle are
  in line with another one or with the middle of the plot, and a thin line shows it. Lines and
  arrows catch when they are level or upright. Ctrl lets them go anywhere.
- Ctrl+Z and Ctrl+Y undo and redo every change; Delete removes the selection, Ctrl+D duplicates it,
  the arrow keys move it (Shift: further).

**The inspector** (right)

The sections that are closed open with a click on their title.

- **Figure**: the title and subtitle; the style - **Scope** (eight divisions, each trace on its own
  scale and position, as on the scope) or **Plot** (plain axes in the traces' units); the **ink**
  (see *Black and white* below) and the theme (like the app, or any other); and the size.
- **Page and text**: the pixels, the width in print and the size of the labels (see *For print*
  below); the font (**Sans**, or
  **Serif** with the widths of Times New Roman, for reports set in Times); the grid; the source in the title
  band; and the signature. **Save as default** makes new figures start with these settings, **Use default**
  gives those of new figures to this one: so the figures of a report look alike.
- **Traces**: a line for each - the eye shows or hides it, its name can be changed, and the arrow
  opens the rest: colour, line, points, width, curve, **Filled to zero** (a light tint under the
  trace), volts per division and position in the Scope style, or its **axis**, Left or Right, in the
  Plot style.
- **Table**: a line for each row. Type over a name or a value, drag a row by its colour mark to another
  place, and leave a measurement out with the eye. **Add a row** takes one of your own: a component's
  value, what was to be expected, how far off the measurement is. **Measure** (here and beside each
  trace) measures on any trace, a simulation's or a file's too: tick peak-peak, RMS, frequency, rise
  time and so on. The values are of the whole trace and follow its data.
- **Legend and read-outs**: where the legend, the cursor read-out and the table go (the best place, a
  corner, beside or below the plot - or drag them), the table's mean, min and max and the line with
  the scope's settings. The best place is a corner that hides none of the traces and notes; without
  one, the legend is a line under the plot and the read-out a flat strip there.
- **Axes** (Plot style): their names, units and limits; a logarithmic frequency or vertical axis; a
  right axis for traces in other units, on the grid lines of the left one; and on an XY curve
  **Equal scales**, which keeps a circle round and the grid square through zooming and typed limits.

**Several figures on one page**: *Page of panels...* in the **File** menu puts figures side by side or
one below the other as (a), (b), ... of one figure, with one title band and one signature. *Add to
the page of panels* puts the open figure on it; make the next one and add that too, or take saved
figures and data files with *From files...*. The page follows the colours and the font of its first
panel; tables and the scope's settings can be left out, and the labels print at the size set as far
as the width allows. A panel can be opened in the editor and put back. **Save page...** keeps the page
with all its figures as one `.husbbpage` file and **Open page...** (or *Open* in the HUSBB menu)
brings it back; *Page before* returns to the page that the opened one took the place of. A page
that was not saved is gone when HUSBB closes.

**Caption**: *Copy caption* in the Export menu puts words for under the figure on the clipboard: its
title, the traces with their scales and the values of the table.

**Units**: *In the title* (Axes section) names the unit once - "Time (ms)" over 0.5, 1.0, 1.5 - the
way journals and the SI ask for it; *On the labels* puts it at every number, as on a scope.

**Sub- and superscripts**: in every text of a figure `_` lowers and `^` raises what follows, and
braces take more than one sign: `V_out`, `f_c`, `R_1C_1`, `10^-6`, `V_{CE(sat)}`, `e^{-t/τ}`, one
inside the other too: `e^{-t/τ_1}`. For a plain `_` or `^` write `\_` or `\^`. The **Ω** at the end of
a text field opens a palette of symbols (µ, Ω, °, τ, φ, ω, ±, ≈, √, ∥, →...) with examples.

**Lines and points**: a trace takes a solid, dashed, dotted or dash-dot line, or none, and circles,
squares, triangles, diamonds, crosses, plus signs or dashes, filled or open, in any size. *Auto* draws a
solid line, with a dot on each sample where they are few and far apart. A shape marks every sample
of a short table and stands at even places along the line of a long record.

**Black and white**: **B** or **Ink** in the inspector turns
a figure into black ink on white paper - for a journal, a thesis, a printer without colour - and
back. The traces are then told by their lines: solid, dashed, dash-dot, dotted, and the same again
in grey. A noisy or dense trace, where no pattern would show, is solid in black or a grey; traces
with few samples get marks of their own; filled ones, such as the histograms of two channels, have a
grey tint or a hatching; and on the scope's screen traces in bands of their own are all black, told
by their numbers. The PNG is then a greyscale image and the PDF has no colour in it. The colours are
not lost: one more click brings them back.

**Curves** between the samples: **As sampled** draws straight lines. **Sin(x)/x** draws the
band-limited curve through the samples, as the scope does on a fast record, so a sine with few
samples per period looks round. **Smoothed** averages over a chosen number of samples: the 8-bit
steps and the noise go, and edges get rounder as it widens. **Bars** draws one from zero to each
sample, for amounts such as harmonics or counts; the bars of several traces stand side by side.
Values, cursors and dots always read the samples themselves.

**For print**: choose the **Size** for where the figure goes - **Page width** (16 cm, the text width
of an A4 page), **Medium** (12 cm), **Column** (8.5 cm, for a paper in two columns) or **Slide** -
or set another width with **Printed** (under *Page and text*). **Labels** is the size of the axis labels on paper, in
points: 7 pt to start with across a page and 6 pt on a smaller figure, a good match for text of 11
or 12 pt; 8 pt reads from further away. A size you choose stays when you change the page. A note's
text is in points as well. The exported PNG, SVG and PDF carry the width; leave a figure at the
size it comes in at, and its labels are the size you chose. (Scaled to half its width, 7 pt becomes
3.5 pt.)

When the labels are large for the page, the figure gives way step by step so that nothing overlaps:
the table drops its mean, min and max, then moves under the plot in groups or shrinks; the legend
goes under the plot, or into the line of settings, which then names CH1 and CH2; that line shrinks a
little, takes a second row or is left out; axis labels thin out; a long title wraps. The inspector
says what gave way - a larger page or smaller labels give it room.

**Saving**: **Export** writes PNG (1x, 2x or 4x), SVG or PDF. Both SVG and PDF are vectors, sharp in
print: PDF, with real text and its fonts embedded, is the one for LaTeX (`\includegraphics`), SVG
the one for Word. The text of an SVG is drawn as shapes, so it looks the same on every computer;
**Text in SVG files** in Settings keeps it as text, to edit in Inkscape or Illustrator. **Copy**
(Ctrl+C) puts the image on the clipboard; **E** saves a PNG to the export folder in one key; **Save**
(Ctrl+S) keeps the figure as a `.husbbfig` file to change later.

**Title band and signature**: every exported image - figures, the screen, graphs, Bode plots and
the scope's own screen - gets a band on top (*HUSBB HantekUSBBridge* and the source) and one at the
bottom (*bugra* on the left, *github.com/bugragungoz* on the right), each in the style of the theme.
The title band is always there; the signature can be switched off in **Settings > Images and figures**,
or for one figure in its inspector.

![The Figure view: a record with a note, an arrow, two time cursors and a tracking dot (demo mode)](screenshot-figure.png)

## 12. Frequency response (Bode)

The **Bode** view sweeps the built-in generator and measures the gain and phase of a circuit.

1. Wire the generator output to the circuit's input and to the input channel; the circuit's output
   to the other channel (the panel shows which). For a circuit with a DC bias use AC coupling.
2. Set **Start** and **Stop**, the **Points** per decade (5-50) and the **Amplitude**; **Auto range**
   sets V/div at every frequency so the sine fills the screen, **Average** takes several records per
   frequency.
3. **Start sweep**. The time/div and V/div follow the frequency.

The result shows the gain (dB) and phase (°) graphs with the −3 dB bandwidth, peak, and the gain and
phase margins, drawn as arrows on the plots; **Save image** (PNG, SVG or PDF) and **Save CSV** keep
them, and **To figure** opens the plot in the Figure view (section 11).

## 13. Pass/fail tests: limits and masks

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

## 14. Remote control

Scripts (Python, MATLAB, LabVIEW, a test sequencer) can drive HUSBB with SCPI-style commands over
TCP while HUSBB holds the scope: read measurements and waveforms, change settings, save files.
Switch it on in **Settings > Remote control**, copy the example there (Python, MATLAB or PyVISA) into
a file and run it: it prints the frequency and the peak-peak value of CH1. HUSBB listens on this
computer only. See
[REMOTE.md](REMOTE.md) for the commands and [examples/remote.py](../examples/remote.py) for a
script.

## 15. Troubleshooting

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

## 16. Keys and mouse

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
