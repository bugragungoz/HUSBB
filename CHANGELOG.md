# Changelog

All notable changes to HUSBB. Versions follow [Semantic Versioning](https://semver.org/).

## [0.5.1] - 2026-12-24

**Not yet tried on a real DSO2D15**, like 0.4.0 to 0.5.0. The way to the scope is now tested
against a simulated VISA library that plays packets recorded from the real one and fails as USB does.

### Fixed
- A setting the scope answers badly, or not at all, no longer stops the records: HUSBB asked for the
  same one again and again.
- After the USB cable was unplugged, or the link switched off and on, the numbers of the records
  started again at 1. The history could then show another record than the one chosen, and a running
  Bode sweep waited for ever.
- A record is not shown with the time axis of the one before when reading the new one failed.
- An error message leaves the status bar 10 s after the last trouble.
- Both channels switched off is a record without traces, not an error every few seconds.
- While the scope is unplugged the panel says so (it said that the link was off), and the screen is
  marked *Last record* instead of *Triggered*.
- Settings survive a computer that goes off while they are written: a copy of the last ones is kept.
- A damaged figure file with values far off the screen no longer stops HUSBB.
- Figures, pages and setups are written whole or not at all, as sessions already were.

## [0.5.0] - 2026-12-24

**Not yet tried on a real DSO2D15**, like 0.4.0 to 0.4.2.

### Added
- **33 themes** in place of seven, for the window, for figures and for exported images. Eight have a
  design of their own, with corners, a frame and a typeface: three in tones after Material 3, Peach (a
  terminal), Bronze (a double frame), Synthwave '84 (glowing traces), Ink and Blueprint. Eighteen are
  known from code editors, among them Nord, Dracula, Catppuccin, Tokyo Night, Gruvbox and Solarized.
  [docs/THEMES.md](docs/THEMES.md) has the list and the projects they come from.
- The traces of every theme are told apart by readers who are colour-blind; where a theme's own
  colours are not, they are moved a little.
- The command search finds a theme by its name in the gallery as well (Ctrl+K, *ozalit*).

### Changed
- *Settings > Appearance* shows the themes in three groups, each on smaller cards.
- Images of the other brightness (white paper from a dark window) use the theme's own counterpart
  where there is one: Catppuccin Latte for Mocha, Gruvbox light for Gruvbox.

### Fixed
- Long lines in *Settings > Remote control* wrap.

## [0.4.2] - 2026-12-24

**Not yet tried on a real DSO2D15**, like 0.4.0 and 0.4.1.

### Added
- **Updates from inside HUSBB.** It asks GitHub at the start whether there is a newer version and says
  so beside the version in the status bar. *Settings > About HUSBB* shows what is new, downloads it,
  compares its SHA-256 with GitHub's and puts it in place: by the installer for an installed copy, as a
  new exe beside the old one for the portable one. Nothing is downloaded or installed without a click,
  and the question at the start can be switched off.
- *Look for a new version* in the command search (Ctrl+K).

### Changed
- The title band is on every exported image and every figure, and the details (EXIF, XMP) in every
  file: neither has a switch any more. The signature keeps its one.
- A page of Settings always opens at its top.

### Fixed
- Full screen (F11) from a maximized window left a black strip where the Windows task bar is.

## [0.4.1] - 2026-12-24

**Not yet tried on a real DSO2D15**, like 0.4.0; the new window frame has not been seen on Windows yet.

### Added
- **HUSBB runs once.** Started again, by its icon or by opening a file with it, it brings the window
  that is there to the front and opens the file in it.
- **A title bar of its own.** The toolbar is the title bar, in the colours of the theme: drag it to
  move the window, double-click it to fill the screen or to get the size back. *Settings > Appearance*
  brings the bar of the system back.
- **The window fills the screen when HUSBB starts** (can be switched off beside it).

### Changed
- *Settings > Remote control* says what it is for and what it lets a script do, and has an example for
  Python, MATLAB and PyVISA to copy.
- *Details in the file* is on or off; the names in it are no longer a setting.
- The READMEs show the program at work and leave the development notes to docs/DEVELOPMENT.md.

### Fixed
- The page of the empty Figure view, and other views with fewer panels, showed for one frame in the
  wrong place and then jumped down.
- The page that tells of the connection moved up and down while the scope was looked for.
- Dragging over the text of the empty Figure view marked it.

## [0.4.0] - 2026-12-24

HUSBB 0.4.0 makes figures for reports out of what the scope shows, and the screen the place to work.
New are a figure editor with vector export, theory and fitted curves beside the measurement, a
harmonics view like a power analyser's, frequency response (Bode), pass/fail tests, sessions, setups,
remote control, CAN, LIN and 1-Wire decoding, undo, and four more themes, among them the Hantek's own.
**It has not been tried on a real DSO2D15 yet**, only by its automated tests and in demo mode.

### Added
- **Recording for hours into one file.** *Start recording* in the Record tab writes every record as
  it arrives, raw and with its settings, into one compressed `.husbb` file, whatever the history
  keeps. It opens like a session, without the scope and in parts when it is long, and a damaged or
  cut-off file opens up to the damage. It stops after a time if you like, can start with every
  connection (*Always record*, off at first), and a session or a recording can be written out as CSV.
- **All records at a glance.** The strip under a held screen draws every record of the history, a
  session or a long recording from its lowest to its highest value: a spike or a dropout among
  thousands is seen and one click away, and a right-click finds the highest, the lowest and the
  largest.
- **A part of the screen, marked by dragging.** The screen is held, and the part goes into a figure,
  fills the screen, is measured, or is saved as CSV.
- **Images say who made them.** PNG (EXIF, XMP and text), SVG and PDF files carry the author, the
  link, the title, what was measured, the date and the repository; changed or switched off in
  Settings, Images and figures.
- **More marks for figures**: *Lines to the axes* from a tracking dot, with its time and level at the
  axes; the value of a cursor in a tag at the axis, with a name (τ = 160 µs); a highlight that
  colours the traces in it; exact times and levels to type for texts, arrows, lines, boxes and
  highlights; and arrow heads that catch on a trace, a peak or a trough.
- **Four new themes, among them Hantek.** Hantek is the DSO2D15's own look, colour for colour
  from its screenshots: a black screen with the scope's graticule (a frame with ruler ticks every
  fifth of a division, a line of single dots on every division, a solid centre cross with ticks,
  one division per time/div from the record's centre), the state box (STOP, TD, AUTO, WAIT) and
  the cyan H, D and T labels on top, solid channel boxes below, the read-outs in boxes of their
  own, hollow squares where the cursors cross the traces, the blue trigger-point marker and grey
  menu cards with white value pills. Graphite (neutral greys, a blue accent), Midnight (deep navy,
  a teal accent) and Paper (cool white for print) join Bugra, Bugra light and Lab. The theme
  picker in Settings shows them in a grid.
- **Figure editor: report graphics from the screen.** *Send to figure* (screen menu) or *From
  screen* in the new Figure view turns the record on the screen - traces, references, zoom,
  cursors, markers, measurements with their mean, min and max, and the scope's settings - into a
  figure for a report, and opens CSV/TXT files and saved figures (`.husbbfig`). On the page:
  - a title and a subtitle, and a branded title band (HUSBB HantekUSBBridge) and signature
    (bugra, github.com/bugragungoz), each in the style of the theme and each a switch;
  - text, arrows, lines, boxes, ellipses and highlighted spans, placed on the waveform so they
    stay with it when zooming; time and level cursors with a read-out; tracking dots that follow
    a trace and show its value (snapped to a peak or trough on request);
  - every colour per theme by default and free to change, trace width, line style, points, volts
    per division and position; one scale per trace when the traces lie in bands of their own;
  - the legend and the read-out in the corner that hides the least of the data, or beside the
    plot under the measurement table, or wherever they are dragged.
  Zoom with the wheel or a box, pan with the right or middle button, undo and redo every change,
  and export PNG (1x, 2x, 4x), SVG or PDF, or copy the image; E saves a PNG in one key.
- **Several figures on one page.** *Page of panels* in a figure's Export menu puts up to eight
  figures - the open one, saved ones, data files - on one page as (a), (b), ... with their titles
  below, one title band and one signature. One or two in a row, each laid out anew for the size it
  prints at; PNG, SVG, PDF, the clipboard, and a caption that goes through the panels. The page is saved with
  its figures as one `.husbbpage` file to change it later.
- **Measuring arrows in a figure (M).** Drag from edge to edge or from peak to trough and the arrow
  writes the time or the level between, with a name of your own (T, t_r, V_pp) and the frequency.
  Its ends catch on edges, peaks and troughs and stay on the trace, so the value follows new data; a
  click on an edge measures the period.
- **Magnified details in a figure (I).** A part of the plot drawn larger in a window with numbers of
  its own, two lines leading to it, in every export.
- What is dragged on a figure's page falls in line with the other notes and the plot's middle, lines
  and arrows come out level or upright, and the tools are in the command search.
- HUSBB's own file of harmonics (CSV) opens as a figure of bars, with the THD in the table.
- Figures, pages and data files that were opened or saved are in *Open recent*; the numbers of the
  peaks in the spectrum stay readable where another trace runs behind them.
- **Any trace of a figure measured.** *Measure*, beside a trace and under the table, puts the
  peak-peak, RMS, frequency, rise time and more of any trace - a simulation's, a file's, a
  theory's too - into the table, in rows that follow its data.
- **A caption to copy.** *Copy caption* in a figure's Export menu gives the words for under it in a
  report: the title, the traces with their scales, and the values of the table.
- **Any graph as a figure.** *To figure* in the Graphs view (and *Send to figure* in a graph's
  menu) opens the graph in the figure editor as it shows: its zoom, markers as cursors, notes as
  arrows, its statistics as the table. A histogram comes with filled bars and its mean as a
  dashed line, a trend with mean, min and max under the plot. The XY view goes to a figure too,
  on a page near square with one volt as long across as it is up.
- **XY curves in figures**: one channel against another, a characteristic measured up and down.
  A CSV whose first column runs to and fro (a hysteresis loop, a diode curve) opens as one. Dots
  stay on such a curve and are labelled as a point (0.50 V, 1.17 V); *Equal scales* in the Axes
  section makes a circle round.
- **Filled traces**: *Filled to zero* tints the area under a trace.
- **Figures in black and white**, for journals, theses and printers without colour: one click (B,
  or *Ink* in the inspector; a default for new figures in Settings). Black ink on white paper,
  and each trace told by its line - solid, dashed, dash-dot, dotted, then in grey; noisy or dense
  ones solid in black and greys, few samples with marks of their own, filled ones (the histograms
  of two channels) by a grey tint or a hatching. The PNG is then a greyscale image and the PDF has
  no colour in it. One more click brings the theme's colours back.
- **The whole record over a zoomed screen.** While the time screen or the spectrum shows a part, a
  strip along the top has all of it in small, with that part framed, the trigger point and the time
  cursors: drag the frame to move along the record, its ends to show more or less, press beside it
  to go there; the wheel zooms and a double-click shows everything. Settings, Appearance turns it
  off.
- **A GitHub button** at the top right opens github.com/bugragungoz.
- **Settings in sections.** Appearance, Images and figures, Export and files, Acquisition, Remote
  control and About HUSBB, each on a page of its own with a short description. Images and figures
  sets what every new figure starts with (theme, size, print width and label size, PNG resolution,
  grid, where the legend and the cursor read-out go, the measurement table, the scope's settings)
  and shows a live preview of the record on the screen.
- **CSV the way the spreadsheet wants it.** Comma, semicolon or tab between columns, a decimal
  point or a decimal comma (Turkish and European Excel), scientific or plain numbers, 4 to 12
  significant digits, time in s, ms or µs, and optional `#` lines with the scope's settings above
  the data, with a preview and two presets. HUSBB reads every one of these forms back, and
  columns named in ms, µs, mV or kHz are read in base units.
- **A file-name prefix** for exports (HUSBB_DSO2D15 by default), followed by the date and time.
- **Every exported image carries the title band and the signature**, in the style of the theme:
  the scope screen (Export, E, Save as PNG or PDF, Copy), graphs (PNG, SVG, PDF, Copy), Bode
  plots and the scope's own screen (in the Hantek style). Graphs keep the chosen size. Both are on
  by default and switch off in Settings, Images and figures.
- **An app menu on the logo**: Open (any HUSBB file: session, setup, figure or CSV; Ctrl+O),
  Open recent, Save session, Save setup, Close session and the export folder; the side panel,
  the table, full screen and command search; the keys, the manuals in English and Turkish, the
  tips, Settings (Ctrl+,), About HUSBB and the GitHub link. Command search finds these too, and
  each section of Settings.
- **Curves between the samples in figures**, per trace: *As sampled* (straight lines), *Sin(x)/x*
  (the band-limited curve through the samples, as the scope draws a fast record, for sines with
  few samples per period) or *Smoothed* (a gaussian over a chosen number of samples: no 8-bit
  steps and less noise, for the eye). New figures take the default from Settings, Images and
  figures. Values, cursors and tracking dots always read the samples.
- **A faster record rate.** Settings, Acquisition, *Settings read-back*: with every record (as
  before) or every 4th record, for a quarter to a third more records a second. Each USB query
  takes the DSO2D15 about 0.2 s; the volts, offsets and sample rate come with every record either
  way, and changes made in HUSBB are read back at once.
- **Recordings that stop by themselves.** A waveform recording can stop after 10 to 1000
  records and a measurement log after a minute to a day; both show how long they have run, have
  a button to show their folder, and the status bar's recording line opens the Record tab.
- **The Figure view's keys in the F1 list**, and the README and both manuals describe figures,
  the new settings, the CSV format and the record rate (a new section, *Figures for reports*).
- **A measurement log opens as a figure** (Open, Ctrl+O): elapsed time across, the time of day
  left out, the first quantity on the left axis and the second on a right axis of its own (both
  frequencies against the peak-peak voltage, say), the others a click away in the list of traces.
  Any CSV with columns of several units opens the same way.
- **Bode plots and spectra as figures.** *To figure* in the Bode view (or *Send to figure* while
  it shows) makes a datasheet-style frequency response: the gain on the left axis and the phase on
  a right axis of its own over decades of frequency, each axis in its trace's colour, a cursor on
  each -3 dB point reading the gain and the phase there, and the peak, the -3 dB points and the
  margins in a table. *Send to figure* in the FFT view (or its right-click menu) brings the
  spectrum as on the screen - its frequencies, its 100 dB of scale, the main source's peaks as
  labelled dots and its distortion figures (THD, THD+N, SNR, SINAD, ENOB, SFDR) in the table. The
  Figure view's *From screen* button offers all three.
- **Log axes and a right axis in figures** (Plot style, *Axes*): a logarithmic frequency axis
  with a line for every decade and fainter ones for its 2 to 9, a logarithmic vertical axis, and a
  right axis for the traces in other units (each trace: *Axis* Left or Right). Zoom and pan go by
  decades on a log axis, values between the samples are read in decades too, and the limits of
  every axis can be typed. A CSV with a frequency over two decades or more (a Bode sweep) opens on
  a log axis.
- **Pages in centimetres, labels in points.** A figure knows how wide it prints. The sizes name
  where it goes - across the page at 16 cm (16:9, 3:2, 4:3, 2:1), a medium figure at 12 cm, a
  paper's column at 8.5 cm, a slide - and *Printed* takes any other width. *Labels* sets the axis
  labels in points on paper: 7 pt to start with across a page and 6 pt on a smaller figure, and a
  size chosen by hand stays on another page; under 5 pt HUSBB says they will be hard to read. A
  note's text is set in points too. PNG, SVG and PDF files carry the width, so the figure comes in
  at the size it was made for.
- **Measured and simulated on one figure.** *Add traces* (in the figure's Traces section, under
  Open, or *Add the screen's traces* under From screen) lays the traces of a file or of the
  record on the screen over the figure: a simulation over its measurement, before against after.
  HUSBB reads LTspice's *Export data as text*: transients (V(out) in volts, I(R1) in amperes), AC
  sweeps in its Bode or cartesian form (gain in dB and phase, which go on a Bode figure's two
  axes) and `.step` runs, one trace per step in a colour of its own. An added trace takes a
  colour of its own and, on the scope style, the scale and position of the measured trace it
  looks most like; a simulation goes on dashed. When none of it is in sight (a simulation saved
  from 10 ms on), it moves in time to where it matches the measurement best; *Shift* moves a
  trace by hand and *Line up* finds that place again.
- **Curves fitted to a figure's traces.** *Fit a curve* - in a trace's settings, in the menu of a
  right-click on it, or under the curve button above the page (C) - reads the values of a circuit
  out of its measurement: a time constant (with its corner frequency and rise time), a sine's
  amplitude, frequency and phase, a ringing's frequency, damping ratio and Q, a slope and its
  resistance, a corner frequency, the f_0, Q and bandwidth of a second-order filter, a slope in dB
  per decade, the growth of a diode's current. It goes to what the figure shows, an exponential to
  the one charge or discharge that was clicked on, or to what two time cursors mark. Each value has
  its standard error (160.2 ± 0.3 µs) and the curve its R²; a fit to a gain draws the phase that
  goes with it over the measured one. *On the figure: Note* writes the equation and the values as a
  textbook has them, where they hide none of the traces; *Fit again* follows the cursors, and Ctrl+Z
  takes any of it back.
- **The theory over the measurement.** *Theory*, in the same menus and under *Add traces*, draws a
  formula over the traces: RC charge and discharge, an RC low-pass with a square wave in, RL and RLC
  steps, sines and rectified sines; over frequency RC and RLC filters and an op-amp stage, gain and
  phase together; resistor and diode characteristics - or a formula of one's own. The values stand
  on top, to be changed (`R = 1.6k; C = 100n`), the curve follows while typing, and a mistake is
  named in words. A formula can use the traces too: `(ch2 - ch1)/R` is the current. A saved figure
  keeps the formula, not the points.
- **Formulas as they are written in a lab.** Numbers take prefixes and units (`1.6k`, `100n`,
  `2pi`), and there are `db()` for a ratio in decibels and `step()` - in figures, the math channel
  and the wave editor alike.
- **A serif face for figures** (*Font*: Sans or Serif, in the figure's inspector and in Settings,
  Images and figures). Serif is Liberation Serif, with the widths of Times New Roman, so a figure
  sits in a report set in Times without a second typeface. Everything on the figure takes it,
  numbers and read-outs too; the title band and the signature keep the brand's face.
- **Figure PDFs in vectors.** A figure saved as PDF is now lines, curves and real text with the
  fonts embedded (only the letters used): sharp at any zoom and in print, the text selectable
  and searchable, and a few tens of kilobytes. LaTeX (`\includegraphics`) and Word take it as it
  is.
- **Figures that hold at large text.** With large labels on a small page, the page gives way
  step by step instead of letting boxes run into each other or off the page: the measurement table
  drops its mean, min and max, moves under the plot in two or three groups, or shrinks, whichever
  keeps the plot largest; the legend goes under the plot when no corner is free; the scope's
  settings line shrinks a little, takes a second row or, last of all, is left out; axis labels thin
  out to every 2nd or 5th division; a long title shrinks or wraps; and the title, the title band
  and the signature grow at half the rate of the labels. The legend, the read-out and the table
  never lie on one another; the cursors' flags and the tracking dots' labels move out of their way,
  and out of the way of the traces and the notes. The inspector says what gave way and that a
  larger page or smaller text gives it room.
- **Units the way journals and the SI set them.** A figure's axes name the unit once, in the
  title, over plain numbers: *Time (ms)* over 0.5, 1.0, 1.5, *Frequency (Hz)* over 100, 1k, 10k,
  in the prefix that suits the axis. *Units*, in the inspector and in Settings, puts them on every
  label instead, as on a scope. Numbers and units keep a narrow space between them (3.3 V, 50 %,
  but 45°), negative numbers a true minus sign, and squared units a raised 2. The Hantek look
  keeps the scope's own writing.
- **Subscripts and superscripts in a figure's texts.** V_out, f_c, R_1C_1, V_{CE(sat)}, 10^-6,
  x^2 and e^{-t/τ} are set as such in titles, notes, axis titles and the traces' names, on screen
  and in every file. Names that only look the part (ch1_V, my_file) stay as they are, and `\_` or
  `\^` is a plain sign.
- **Symbols at hand.** The Ω at the end of every text field of a figure opens a palette of 48
  symbols (µ, Ω, °, τ, φ, ω, ±, ≈, √, ∥, → ...) and examples of sub- and superscripts; a click puts
  one in at the text cursor.
- **Points and line styles.** Each trace of a figure takes a line - solid, dashed, dotted, dash-dot
  or none - and points: circles, squares, triangles, diamonds, crosses or plus signs, filled or
  open, in any size. A short table has one on every sample, a long record has them spread evenly
  along the line, so traces can be told apart in a black-and-white print. The legend shows the
  trace as it is drawn.
- **Measured points beside a calculated curve.** A CSV column with a value here and there between
  blank cells (24 points measured by hand beside a computed curve, say) opens as open circles on
  the curve, without a line through them.
- **Graphs and Bode plots exported like the figures.** The images of the Graphs and the Bode view
  are drawn as figures are: in the app's typeface (or the serif one chosen for figures), numbers
  written the SI way under axis titles that name the unit once, the plots of a column on one line,
  the names of the traces over the plot instead of on it, and the statistics as a table without
  its empty columns. They print as wide as Settings says, with labels of the size set there; the
  new size *1920 wide, as high as needed* keeps them readable with several graphs on one image. The
  export dialog says how large the image and its labels will be on paper, and warns when they are
  too small to read. SVG and PDF are vectors, and the Bode view saves both besides PNG.
- **SVG files that look the same on every computer.** The text of an SVG is drawn as shapes, so
  Word, LibreOffice and a browser show it as HUSBB does, without the fonts. *Text in SVG files* in
  Settings, Images and figures, keeps it as text instead, to edit in Inkscape or Illustrator.
- **Letters set by the fonts' own kerning**, the same in PNG, SVG and PDF; the words of a PDF used
  to run a little wider.
- **The settings line names the channels.** Where no corner of a figure in the Scope style is free
  of traces, CH1 and CH2 stand in the line of the scope's settings, in their colours, in place of a
  legend over a trace. The V/div and time/div in that line go with the figure's grid when it is
  zoomed or a trace gets another scale.
- **Margins and corners on the Bode plot.** The phase margin is an arrow from -180° up to the
  curve and the gain margin one up to 0 dB, each with its value; the corner frequency is named on
  the gain plot and the phase there on the phase plot. The two plots start on one line, on screen
  and in the file.
- **The spectrum shows the signal's harmonics.** The FFT view opens on the first ten harmonics
  and follows the signal in round steps, where it used to show everything up to half the sample
  rate and a 1 kHz signal sat in the first hundredth of the axis. The peak list names the
  harmonics (H1, H3...), and a peak outside the span has an arrow at the edge of the view.
  Double-click, or *Span* in the Analysis tab, for the whole span. The spectrogram and the
  spectrum sent to a figure show the same frequencies, and dragging moves along a log axis too.
- **Named points in figures.** A tracking dot takes a name ("Vmax", "-3 dB") that its label
  carries; the peaks of a spectrum come named after their harmonics.
- **The command search (Ctrl+K) knows the open figure**: every fit and theory by its name ("vout
  expo", "theory rc"), adding traces, black and white, PNG, SVG and PDF, and its undo.
- **Current and power.** A channel can measure a current: with the shunt in ohms (or the volts per
  ampere of a probe) it shows amperes on the screen, in measurements, spectra, figures and files.
  With a voltage on the other channel there are real, apparent and reactive power, power factor and
  cos φ, over whole periods, with statistics, trend, limits, log and remote commands like any other
  measurement; *CH1 x CH2* is then in watts and *CH1 / CH2* in ohms.
- **Harmonics as bars, the way a power analyser shows them.** *Spectrum | Harmonics*, at the top of
  the FFT and the Time + FFT view, puts a bar for each multiple of the fundamental in place of the
  spectrum: up to the 10th, 25th or 50th, in percent of the fundamental, as RMS or in decibels, side
  by side for CH1, CH2 and MATH, each with its value over it. The THD, the fundamental, its RMS value
  and the mean of each source stand above them, a table of the strongest beside them. They are taken
  over whole periods, whose length HUSBB finds to a hundredth of a sample, so a square wave has its
  33.3 %, 20.0 %, 14.3 % at any time base; the fundamental can also be told (50 Hz, 60 Hz, any other).
  The wheel makes small harmonics larger and pointing at a bar reads it. A click keeps one, and in
  Time + FFT the sum of the harmonics up to it is drawn over the trace: how a square wave is put
  together, on the record itself. The table goes to a spreadsheet through the clipboard, or to a CSV
  file (Export, or E).
- **The limits of the standards at the harmonics.** *Limits* puts a line across each bar at the most
  that EN 50160 (edition of 2010) allows in the voltage of the mains, or IEC 61000-3-2 class A in the
  current of a device. What is over it is red, a line above the bars names it - *H3, H15, THD over* -
  and says how many limits lie in the noise. They go into figures, as dashes with a row of the table
  that follow a new record, and into the CSV file; a formula has them as `en50160(n)` and
  `iec61000a(n)`.
- **The power of each harmonic.** With a voltage on one channel and a current on the other the bars
  can be in watts: upwards what the load takes, downwards what flows back, with P, the power factor,
  S, Q, cos φ and the part of the mean values beside them, and the angle between voltage and current
  of each harmonic. Goes into figures and the CSV file like the others.
- **Phasor diagrams for reports.** *From screen > Phasors* in the Figure view draws the fundamentals of
  the traces as arrows, as long as their RMS values and turned by their phases, on axes with equal
  scales. With a voltage and a current the table has |Z|, its angle, R, X and the L or C in series;
  U puts a new record into it.
- **The harmonics for scripts**: `:HARMonics:RMS?`, `PERCent?`, `PHASe?`, `FUNDamental?` of a trace and
  `:HARMonics:POWer?` answer with a value for each order.
- **THD as a measurement**, in the table with the others: the 2nd to the 50th harmonic together, in
  percent of the fundamental, with statistics, limits, trend and log like any other, the periods it
  is taken over marked on the screen, and `:MEASure:THD? CH1` for scripts. The spectrum's list and its
  figure give this same number now, from a period and a half on the screen on.
- **Harmonics in a figure, and the theory beside them.** *Send to figure* in that view makes a bar
  chart for a report: the orders under the bars, the values over them, THD, fundamental and RMS in
  the table. A theory - a square wave by its duty cycle, a triangle, a sawtooth, a rectified sine, a
  square wave behind an RC low-pass, or a formula in n of one's own - marks with a dash where each bar
  should end, and takes the duty cycle, the frequency and the first harmonic from the measurement.
- **Bars and dashes for any trace of a figure.** *Curve: Bars* draws a bar from zero to each sample,
  those of several traces side by side, with the values over them where there is room; *Dashes* is a
  new shape of point, for a level.
- **New data in a finished figure.** *Update* (U, or the button in the figure's toolbar) puts a new
  record, spectrum, sweep, graph or file into a figure that is done already, as when a measurement is
  made once more. Its title, notes, cursors, names, colours and size stay; the measurements, the
  settings line, the points found in the data (-3 dB, peaks) and the fitted curves follow. One Ctrl+Z
  takes all of it back.
- **A figure's table, to be edited.** The new *Table* section takes rows of one's own (*R measured*,
  *τ expected*, *Error*) beside the measured ones; every row can be renamed, hidden and dragged to
  another place. A fit puts its values there or in a note, with their standard errors or without, and
  they follow when it is fitted again.
- **One look for all the figures of a report.** *Save as default*, at the end of a figure's settings,
  makes new figures start with the settings of this one, and *Use default* gives them to an older one.
  Figures of a CSV or an LTspice file start with them too, and Settings, Images and figures has the
  style and the place of the table besides.
- **Circles that stay round.** *Equal scales* keeps a unit as long across as it is up, on a grid of
  squares, whatever is added to the page, through zooming and typed limits; XY figures made from a
  file have it as well.
#### On the screen and in the window
- **Direct manipulation on the scope screen.** Drag a channel's marker to move its trace (math
  too), the T marker for the trigger level and the trigger point at the top for the horizontal
  position: the trace follows the pointer with a guide line and the value, and the setting goes to
  the scope on release; a double-click centres a marker (the trigger level goes to the middle of
  the signal). A **right-click menu** adds a measurement of the trace under the pointer (ticked
  when it is already in the table) and offers cursors, whole record, clear markers, hold, copy,
  export and auto setup, with their keys.
- **Where a value comes from.** Pointing at a measurement in the table, in the Measure tab or in
  the screen's menu marks on the screen the levels, edges and spans it is taken at - one period,
  a pulse width, the 10 % and 90 % levels and the edge of a rise or fall time, the levels of
  peak-peak, top, base, mean or RMS, the delay between the channels - with a line on how it is
  measured. A selected row keeps its marks; Esc unselects it.
- **A tidier measurement table.** Rows are dragged into any order (a line shows where the row
  goes, and the list scrolls at its edges); Delete removes the selected row; both can be undone.
  Every measurement has a one-line definition, shown when the pointer is on its name in the
  Measure tab or in the screen's menu.
- **Undo (Ctrl+Z).** A channel or math position, trigger level or trigger point dragged (or
  double-clicked) on the screen, an auto setup, a measurement added or removed, the default
  measurements and markers taken away are put back, newest first, up to 20 steps. The confirmation
  at the bottom of the screen has an Undo button and stays while the pointer is on it; Ctrl+K lists
  the next step. Undoing an auto setup sends the settings the scope had before it. Opening a setup
  or session, or switching between the demo and the scope, starts a new list.
- **Command search (Ctrl+K).** One search box over every action - run/stop, views, a measurement of
  each trace ("meas rise ch2"), cursors, export, setup and session files, theme, interface size,
  remote control - with its key; Enter runs the selected one. The magnifier in the toolbar opens it
  too; `--set open=commands` and `--set commands=<query>` for automation.
- **Copy the measurement table.** A Copy button on the Measurements tab and a right-click menu on
  every row: copy the value, the row or the table, show the trend, set limits, remove. The table
  goes to the clipboard as tab-separated text that pastes into a spreadsheet, formatted as on
  screen or as plain numbers with a unit column.
- **Decode list linked to the screen.** Pointing at an item in the decode list marks it on the
  screen; clicking it holds the record (live records would move it away), zooms so the item takes
  about a sixth of the screen and keeps it marked. Esc goes back to live. The list draws only the
  rows in view, so long records scroll smoothly.
- **Spectrum menu.** Right-click the spectrum to zoom to the fundamental and its first ten
  harmonics, go back to the whole span, switch the log axis, the window, the averaging and the
  number of listed peaks, copy the screen or export.
- **Names for the traces.** CH1, CH2 and MATH can be named (Vin, Vout, ...) in their settings; the
  name is shown at the trace's marker on the screen and used in the measurement table, the copied
  table, the trend and graphs, the cursor readouts, the peak list and the PDF report. Files,
  commands and the remote control keep CH1, CH2 and MATH. Names travel with setup and session
  files; `--set name1=<name>`, `name2`, `namem`.
- **Connection help on the screen.** Until the first record arrives, the screen shows how far the
  connection got - VISA driver (and which library), the DSO2D15 on USB (and the other USB
  instruments VISA lists, if the scope is not among them), the session (and why the last try
  failed) - with tips for each case and buttons for the VISA download, the demo, a saved session
  and the key list. A short card on the first run shows what the mouse does on the scope screen;
  Ctrl+K "Getting started tips" brings it back. `--set link=off` starts with the live link off.
- **Interface size** from 90 to 150 % in Settings, or Ctrl + and Ctrl - (Ctrl 0 resets); it is kept
  between runs.
- **Recent files.** The last eight sessions and setups opened or saved: Export menu, Open recent;
  "Open recent" in Ctrl+K; and one click on the connection page for the latest sessions.
- **User manual** in English and Turkish ([docs/MANUAL.md](docs/MANUAL.md),
  [docs/MANUAL.tr.md](docs/MANUAL.tr.md)): the window, every panel and the common tasks step by
  step, how measurements are taken, and troubleshooting. Linked from the Keys and mouse list (F1),
  Ctrl+K and the READMEs.

#### Measurements and analysis
- **Measure a part of the record.** The measurements (and the limits, the log and the remote
  control) can be taken over the whole record, over what the screen shows when zoomed in, or
  between the time cursors, with the rest of the screen dimmed; the statistics start again when
  the part changes. A button above the table, the Measure panel, the screen menu and Ctrl+K choose
  it; `--set gate=record|screen|cursors`, `--set cursors=<t1>,<t2>`, `--set zoom=<t1>,<t2>`,
  `:MEASure:GATE` and `:MEASure:GATE:CURSors`.
- **Statistics per cycle.** Period, frequency, widths, duty, rise and fall can count every cycle of
  a record in the statistics and the trend, instead of the record's mean, so min, max and σ show
  the jitter from cycle to cycle. `--set cycles=on`, `:MEASure:STATistics:MODE CYCLe`.
- **14 new measurements** (39 per trace): ±slew rate, upper (90 %) and lower (10 %) level, area,
  cycle area, crest factor, time of max and min, burst width, ±pulse count, rising and falling edge
  count.
- **Limits on measurements.** A low and a high limit for any measurement of the table (Measure tab,
  Limits). Values turn green or red, failures are counted per measurement and per record (also over
  an opened session), and a failing record can beep (Windows), stop the scope and hold the record,
  be saved as CSV and PNG in the export folder, and be written to a CSV failure log. The PDF report
  shows PASS / FAIL; `--set limit=<row>:<low>:<high>` for automation.
- **Mask test (pass/fail).** A band around a reference trace with tolerances in divisions of time
  and level; every new record is checked, failing samples are marked on the screen, pass/fail counts
  are kept, and the scope can stop and hold the failing record. Masks are saved and loaded as CSV.
- **Frequency response (Bode) view.** Sweeps the DSO2D15's own generator over a logarithmic set of
  frequencies (5 to 50 points per decade), sets the timebase and V/div for every frequency, and
  measures gain and phase from the tone phasors of the input and output channels. Auto ranging,
  averaging, unwrapped phase, -3 dB bandwidth (low-pass, high-pass and band-pass), phase and gain
  margins, a result table, CSV and PNG export, `--view bode` and `--set bode=run`.
- **Formula math channel.** The math channel can be any formula of CH1, CH2 and t (seconds from the
  trigger) with its own unit: `+ - * / ^`, trigonometric, hyperbolic, exponential and logarithmic
  functions, `min`, `max`, `pow`, `hypot`, `clamp`, rounding, `pi` and `e`. A formula that does not
  parse says what is wrong with it; examples for power, shunt current, impedance, I/Q magnitude and
  phase and gain are one click away. Measurements, the FFT and exports use it like any other math
  trace. `--set mathf=<formula>` and `--set mathunit=<unit>`. The generator's formula uses the same
  parser and gains the new functions.
- **Spectrum:** THD+N, SFDR and the levels of H2-H5 in dBc.
- **CAN and LIN decoding.** CAN 2.0A and 2.0B from one line (CAN_H, CAN_L or a transceiver pin):
  stuff bits removed, CRC-15 and ACK checked, back-to-back frames, the bit rate detected or set.
  LIN: break and sync, the bit rate measured on every sync byte, identifier parity, classic and
  enhanced checksums, missing responses.
- **1-Wire decoder.** Resets and presence pulses, ROM commands, ROM codes with their CRC, searches
  (the code found), overdrive after an overdrive ROM command, the DS18B20 family's function
  commands and status slots; a thermometer's scratchpad reads as °C with its CRC checked. Decoding
  starts at a reset: the note says to trigger on it when none is in the record.
  `--set decode=onewire`.
- The decoded items of a record save as CSV (Decode tab).

#### Files and automation
- **Sessions.** Save session / Open session (Export menu, Record tab) write the whole history -
  every record with its settings and the analysis settings - to one compressed `.husbb` file, and
  open it later without the scope: it replaces the live view until Close session, its records can
  be stepped through, measured, decoded and exported, and the measurement statistics and the trend
  are computed over all of them. Saving and opening run in the background. A `.husbb` or `.ron` file
  dropped on the window or named on the command line is opened; `--set session=<file>` and
  `--set savesession=<file>` for automation.
- **Setup files.** Save setup / Open setup (Export menu) write and read one text file (RON) with the
  analysis settings and the scope's channels, timebase, trigger, acquisition and generator settings.
  The scope part is sent once the scope is connected; a recalled setup never switches the generator
  output on. `--set setup=<file>` opens one at start.
- **Remote control.** Scripts on the same computer (Python, MATLAB, LabVIEW...) can drive HUSBB
  over TCP with SCPI-style commands: read measurements, statistics and waveforms, wait for the next
  record, change the scope and generator settings (with the DSO2D15's own command names and the
  same checks as the window), set analysis options and save CSV, PNG, setup and session files. Off
  until switched on in Settings; it listens on 127.0.0.1 only and closes connections that start
  like a web request. `--set remote=on|<port>`; commands in `docs/REMOTE.md`, a client in
  `examples/remote.py`.
- **VISA on Linux and macOS:** the usual NI, R&S and Keysight library names and paths are searched;
  `HUSBB_VISA=<path>` selects a library explicitly.
- The demo generator drives a simulated resonant low-pass filter whose output is on CH2, so the Bode
  view can be tried without hardware.
- Continuous integration (format, clippy, tests on Windows and Linux) and a release workflow that
  builds the MSI for a version tag.
- Automation: `--set upload=<slot>:<file>` loads a waveform file into an ARB slot,
  `--set timebase=<s>` sets the time base, `--set decodecsv=<file>` saves the decoded items.
- **`HUSBB --help`** lists the command-line options; `--version` prints the version.

### Changed
- **A tidier window: each thing in one place.** The tools of the Figure view have their names under
  their icons, and the buttons over the measurement table say what they do. The side panel, the
  table and the command search are in the app menu alone, Settings is the gear alone, Resume and
  Close session are in the toolbar alone; the eye beside a channel is *Draw the trace* under *More*,
  and what the measurements are taken over shows above the table only when it is not the whole record.
- **A tidier window.** Each tab of the side panel opens with what is used all the time; what is
  seldom set (name, current, 20 MHz limit, invert, holdoff, noise reject) is under *More*, which
  says when something in there is not as usual. Explanations are behind an info mark beside the
  section's title in place of paragraphs. The toolbar has no second way to the help, GitHub is on
  the status bar, and the Figure view shows one Export and not two. Its Open, Save and page of
  panels are in one File menu; the inspector opens on what a figure needs, with *Page and text*,
  *Legend and read-outs* and the traces' looks a click away. The Export and app menus are half as
  long, with the rest in submenus. The state is one label (Triggered, Not triggered, Stopped), and
  the sample rate and record length stand once, under the traces. The measurements to choose from
  open on the usual ones, the settings of the spectrum, of figures and of CSV files on what matters
  most, each with *More* below. Right-click menus leave out what cannot be done now, a graph has one
  menu in place of a row of icons, and the list of keys (F1) opens on the page of the view.
- **Nothing hides behind a box.** The spectrum's list of peaks has a column of its own beside the
  plot, where it lay over it, and a trend's mean, σ and count stand in the line above it, where they
  hid the newest points. The letters of the time cursors go to the bottom when a trace runs along the
  top, and with the Hantek theme the trigger marker hangs from the top line, as on the scope.
- **Volts along both axes of the XY view**, with the names of the two channels.
- **A record on hold follows the settings.** A view, a window, a formula or a decoder chosen while a
  record is held, or shown from the history, is worked out for that record.
- **Pictures of the screen show the measurement alone**, without messages, switches and what the mouse
  points at.
- **Averaged spectra keep their average** when only the picture changes: the dB scale, the span, the
  axis, the length of the peak list.
- **Limits set by hand stay** when a trace is added to a figure, as long as it shows within them.
- The first column of a CSV has whole numbers when it counts something, such as the harmonics.
- **The spectrum and the harmonics go to a CSV file from every view**, not only while the FFT view
  shows them.
- **A figure's cursor read-out in textbook form.** t_A, t_B, Δt and 1/Δt for the time cursors,
  f_A, f_B and Δf over frequency (with their ratio on a log axis), V_A, V_B and ΔV for levels, each
  trace's value beside its name and a fitted curve's beside *Fit*, all lined up at the "=". Where no
  corner is free it stands under the plot as a flat strip of a line or two, so the plot keeps its
  width; *Below the plot* asks for that. The Hantek look keeps the scope's AX, BX and 1/|dX|.
- **Notes count when the boxes look for a place**: the legend, the read-out and the table keep off
  a text, an arrow or a box as they do off the traces. *Coloured edge* in a text's settings chooses
  between an edge in its colour and a thin grey one like the legend's.
- **Scripts within scripts.** e^{-t/τ_1} has its τ₁ lowered inside the exponent.
- **Trace colours that stay apart.** Every theme has six more colours for the traces that are no
  channel's - added and imported ones, references, trends - chosen by measuring how far they are
  from the channels' and from each other, also for readers who tell red and green apart badly.
  Before, two of six were the same in three of the themes. A reference has the same colour on the
  screen and in a figure.
- **Axes that end on a number, and names as they were written.** A record that ends one sample
  before 3 ms has its axis go on to 3 ms, with the label. A column named `v_out`, `i_c` or `t` keeps
  its case, and far decades on an axis without a unit read 10^-9 with a raised exponent, not 1e-9.
- **Tables that line up.** The cursor read-out of a figure has the values of a trace under each
  other. The table under a narrow graph moves its columns closer before it takes smaller letters,
  and a trend's no longer lists an RMS.
- **Graph images have exactly the pixels chosen**, opaque up to their edges.
- **A file from another program opens on common axes.** Volts against time from a simulator or a
  spreadsheet come up in the Plot style, all on one scale; the Scope style, each trace on a
  scale and position of its own, is for the scope's CH1, CH2 and MATH, and a click away.
- **Two vertical axes share one grid.** The numbers of a figure's right axis stand on the grid
  lines of the left one, at round values on both - a gain in steps of 10 dB beside its phase in
  steps of 45° - and a figure whose traces are all on the right has no empty left axis.
- **Graphs name the unit once on screen too**, in the axis titles over plain numbers. Their legend
  goes to the corner where it hides the least, the mean of a histogram and the σ lines of a
  distribution show on the screen as they do in the file, and statistics at the markers have
  their columns once there are markers.
- **Graphs hold together in a small window.** As a graph narrows, its header moves the actions
  into a menu, then calls the channels 1, 2 and M, then moves the settings of the graph into the
  menu too, and the toolbar does likewise; before, controls ran over one another or off the edge.
  The columns of the statistics keep inside the graph and never show half a number, and a legend
  that would cover a good part of a small graph leaves the names to the table under it.
- **Trends and distributions in the channels' colours**, and in the theme's for more of them,
  on screen, in files and in figures alike. A trend is named after what it shows (Trend of
  Frequency), its statistics have the digits to tell the values apart (999.60 Hz to 1.0008 kHz),
  and an axis of counts has no halves. A legend that would only repeat an axis is left out.
- **Marks at the edge of a figure's plot are whole**: the frame no longer runs over them.
- **Phase axes meet the right angles**: labels every 10, 15, 30, 45 or 90°, in figures and in the
  Bode view, instead of every 20 or 50.
- **A figure goes by its title**, or by the file its data came from, in the toolbar and in the
  names of its files. A quick export (E) replaces the figure's own earlier picture, never another
  figure's of the same name.
- **A shorter list of traces.** In the figure's inspector each trace is one line - the eye, a
  sample of its line, the name - that folds out to its colour, line, points, curve, axis or scale
  and shift.
- **The labels of tracking dots keep off the traces.** They are narrower - the value over the
  time or frequency - and go where they hide none of the traces, cursors and arrows, on a thin
  leader when that is further away. Drag one to put it elsewhere.
- **Levels in the spectrum are right wherever a tone falls.** A tone between two of the record's
  own frequencies read up to 1.4 dB low with the Hann window and 3.9 dB with the rectangular one;
  each peak is now read at its top, within a few hundredths of a dB. The curve is drawn with 16
  times as many points, so a close look shows round lobes, and SNR, SINAD and ENOB need 7 periods on
  the screen instead of 9 (Hann window).
- **The Export menu only exports**, in two sections: Image (Send to figure, the screen as PNG,
  the PDF report, Copy, an inverted copy for print, the scope's own screen) and Data (CSV, TXT,
  WAV, JSON, NumPy, spectrum CSV), then the export folder and the export settings. Sessions and
  setups moved to the app menu.
- **The scope screen's scale shows round values** (0 V, 1 V, 2 V...) with a tick at each, in
  the colour of its trace; when the traces lie apart, each has its own scale beside it, as in
  figures. Before, the divisions were labelled from CH1's offset (7.4 V, 6.4 V...).
- **The toolbars stay on one line** at any window width, theme and interface size: they measure
  themselves, and as the window narrows, the main one drops the model name and the link's label,
  then shows Single, Auto and Hold as icons, then puts the views in a drop-down. Those of the
  Graphs and the Bode view and the line over the measurement table do likewise. Before, fixed
  widths decided this, and a large interface size could push the right half off the window.
- **The window goes down to 960 x 600** (1180 x 760 before), so all of it fits a 1920 x 1080
  laptop screen at 150 %. The measurement table then shows the columns that fit whole, the value
  and its limit first, where it used to cut a number in half.
- **Every CSV is written in the CSV format of Settings**: waveform recordings, the measurement
  log, graphs, Bode sweeps and spectra too, not only Export. Recordings, logs and Bode sweeps
  carry the `#` lines with the scope's settings when the format has them.
- Graph exports *as on screen* take the theme's colours (Paper exports white, Hantek black with
  the scope's yellow and green) instead of one dark palette.
- Faster with long runs, lighter when idle. The Trend tab draws a run of hours (up to 200,000
  points a measurement) as fast as a short one, by drawing the first, lowest, highest and last
  point of each pixel column: about 11 ms a frame instead of 50 ms with 190,000 points. Trend and
  distribution graphs are built again only when a record comes, and graphs find their ranges and
  thin their lines in fewer passes (Graphs with two long trends: 13 ms a frame to build instead of
  28 ms). The window redraws once a second instead of ten times while the scope is stopped or
  away. `HUSBB_PERF=1` logs the frame times; the log notes the time to the first frame.
- A message about a saved or exported file has a **Show in folder** link that opens its folder
  with the file selected; stopping a recording or a log names the folder or file it wrote. Errors
  are marked in red and stay longer on the screen, and a quick export into an export folder that
  is no longer there (a deleted folder, an unplugged drive) says so and opens Settings.
- The Record tab: the waveform recording and the measurement log choose their folder in place
  (before, Settings only), "Record every record" is now "Start recording", and its buttons take
  the look of the rest of the side panel, as do the buttons of the Scope, Analysis and Math
  sections. The Display section's summary names the persistence instead of a bare "Off".
- An empty Decode tab says why (decoding off, no record yet, or nothing found in the record and
  what to check) and has a **Decode settings** button that opens the Serial decode section in
  the side panel. The tabs under the screen show only their own buttons: Reset statistics on
  Measurements, Add on Measurements and Trend.
- The measurement table is hidden while there is no record yet, which leaves the screen to the
  connection help; it comes back with the first record.
- Small windows: the toolbars fold into icons and menus instead of overlapping (the main toolbar
  from about 1300 px, the Graphs toolbar when the side panel is open on a laptop); Settings and
  the key list scroll when the window is short; the spectrum's peak table keeps the lines that fit
  and peak numbers that would overlap are left out; a short scope screen labels every other
  division; the measurement table starts at about a quarter of the window height.
- The Bode graphs show the sweep's frequency range from the start, and the sweep fills it.
- The key list (F1) also lists the mouse actions on the scope screen, and has a group for the
  measurement and decode tables.
- The screenshots in the READMEs and the manual show this version, with a new one of the marks
  a measurement row puts on the screen.
- Code formatted with a checked-in `rustfmt.toml`; a duplicate number formatter and an unused
  argument of the WAV writer removed.

### Fixed
- **The FFT view of a held record said there was no spectrum** when the record had been taken in
  another view.
- The spectrum's list took the strongest line for the fundamental, whatever the harmonics were named
  after: of a pulse whose 4th harmonic is the strongest it gave f0 as 4 kHz instead of 1 kHz, and a
  THD to match. Noise alone no longer gets a THD.
- *Harmonics* in the Figure view's *From screen* list took only the channel whose THD was being
  measured when the FFT view was not in front.
- Traces added to a figure from a file with a long name get a short one: those of a HUSBB export go
  by its time, *CH1 (17:25:09)*.
- A figure's table goes by the names of its traces: with CH2 renamed to Vout, its rows read *THD
  Vout*, also after new data have come in.
- The plot of a figure keeps its width as cursors come and go: the read-out goes to a free corner or
  under the plot where it would be wider than the table.
- Side lobes of the window are not listed as peaks any more: with 3 periods on the screen, a clean
  sine had a line at 2.11 times its frequency, named H2.
- **The THD of a clean sine is a bound**, *<0.41 %*, where no harmonic stands clear of the noise,
  and the steps of the converter are not taken for harmonics of a small signal.
- **Labels that could not be read in the Hantek theme**: the tags over the spectrum and the notes of a
  graph were white on white, the cursors' times nearly so. A test now measures how every text stands
  out from its ground, in all the themes; CH1 in Paper and the faint text of Lab are a little stronger
  for it.
- **Undo in a figure stopped at a selected text.** The slider of its size rounded the size on every
  frame, each time as a change to undo, so Ctrl+Z went no further back.
- The command search kept its full height under a short list of hits.
- **Zooming out no longer closes the program.** With the trigger point moved off the middle, the
  mouse wheel turned all the way out could end HUSBB at some time/div settings (1 µs/div with the
  trigger one division away, for one): rounding left the record a hair shorter than itself.
- **A figure file with impossible limits or page sizes** (damaged, or written by hand) opens with
  its data fitted to the page.
- A passive filter whose gain wavers about 0 dB in its pass band was given a phase margin; there
  is one now only where the gain has risen above 0 dB.
- A trend's first record was at 0.3 µs or so instead of 0 s.
- The message at the end of a Bode sweep lay over the frequency axis; in the Bode view the line
  beside the start button says it.
- On the light themes, the channels in the Graphs view were darker than everywhere else.
- HUSBB read through all the fonts of the computer at the start; exported images no longer need
  them.
- The small omega was drawn as the capital: "ω = 2πf" read "Ω = 2πf". The interface's font has
  that shape for both; ω now comes from the next font that tells them apart.
- Zoomed in, the scope screen's time labels ran out of digits (`1ms`, `1ms`, `1ms`); they now
  share a unit and have as many digits as the step needs.
- A reference waveform loaded from a CSV with decimal commas (`1,5;2,5`) was read in pieces, and
  one with time in ms or µs on a time axis a thousand times too long. References now read every
  form HUSBB writes.
- Fitting a figure left out the last sample, so a peak at the very end of the data could fall
  off the top of the plot.
- Tracking-dot labels that came close (the harmonics of a spectrum) covered each other; they now
  stack beside the dots, on a thin leader line when they have to move away.
- A line in a figure now breaks where the data has a gap instead of joining across it.
- Axis labels in steps of 1, 0.1 or 0.01 had a digit too many: `1.0kHz`, `2.0kHz` for 1 and 2 kHz.
- A CSV saved by Turkish Excel in its ANSI code page (with ı, ş or ğ in a column's name), or a
  UTF-16 file, failed to open ("stream did not contain valid UTF-8"). Figures, graphs and
  references now read UTF-8, UTF-16 and the Windows Turkish code page.
- A cursor value that is zero but for rounding (a sine read at its zero crossing) showed as
  `-0.000nV`; it now reads `0V`.
- In narrow windows, long captions in Settings and the figure's inspector ran past the panel and
  drop-down lists pushed it wider; captions now wrap and lists keep to the panel's width.
- HUSBB starts on macOS (with Metal; it only tried Direct3D 12 and Vulkan). On Linux it tries
  Vulkan, then OpenGL, and no longer logs a failed Direct3D 12 start first.
- A disabled button shows its label faded as well as its icon, so it no longer looks clickable;
  the main button of a view takes the text colour its theme gives it.
- The wave editor's point readout stays inside the plot near its right and top edges.
- Without a VISA library the message says so once ("no VISA library (visa64.dll: ...)") instead
  of twice; the command search lists the measurements in the order of the Measure tab.
- The measurement log keeps the columns it started with when the measurement table changes.
- Open folder and web links work on Linux and macOS too.
- THD and the figures derived from it are no longer reported when the record holds too few periods
  to separate the harmonics (a 3-period square wave read as 101 % THD); the spectrum says how many
  periods are needed instead.
- The rail of the history slider is visible in every theme.
- A held or saved record is processed again when the analysis settings change (math, FFT,
  decoding), instead of showing what it was first processed with.
- Records are processed while the window is minimized or hidden: the measurement log, waveform
  recording, limit and mask tests and a running Bode sweep no longer pause until the window is
  shown again.
- Labels of vertical markers in exported graphs no longer overlap.
- Decoding: the ASCII line shows data bytes only (no addresses); boxes too narrow for their text
  show the value alone; a marker's label is left out where it would run into the next item.
- On Linux, a copied screen or graph stays on the clipboard after the copy instead of vanishing
  with it.
- Opening a setup or session from another PC no longer changes the remote-control switch and
  port of this one.
- The XY view labels its axes "1V/div" (it showed "1V/") with the channels' names, the y label up
  the left edge where the status chips above no longer cover it in a small window; its phase
  readout and that of the XY graph use the names too.
- In the key list (F1) the line of the F key no longer runs into the next column; the command
  search describes the Measure and Record tabs by what they hold.

## [0.3.0] - 2026-12-09

### Changed
- Redesigned interface with three themes switchable at run time: Bugra (default), Bugra light (for
  printing) and Lab. All colours, radii and fonts come from one palette.
- New single-stroke SVG icon set, rendered crisply at any scale.
- Rebuilt controls: buttons, split Export button, run/stop key, segmented selectors, spin boxes,
  switches, chips, groups, dialogs and the snackbar.

## [0.2.0] - 2026-12-09

### Added
- Graphs view: waveform, spectrum, XY, histogram, trend and distribution panels, box and wheel zoom,
  linked axes, markers with region statistics, notes, snapshots, PNG / SVG / PDF / CSV export.
- Generator tab and wave editor with ARB1-ARB4 upload; channel, timebase, acquisition and trigger
  settings; the scope's own screen as an image.
- PC analysis: FFT with THD / SNR / SINAD / ENOB and spectrogram, math channel, UART / I2C / SPI
  decoding, history, recording, more file formats.
- Demo mode, F1 help, panel toggles, Windows Installer package.

### Fixed
- Start-up crash on AMD systems: wgpu now uses Direct3D 12, then Vulkan.

## [0.1.0] - 2026-11-07

### Added
- First release: both channels of a Hantek DSO2D15 live over USB through `:WAVeform:DATA:DISP?`,
  live link switch that hands the front panel back, track cursors, markers, hold and one-click
  export. READMEs in seven languages; the C runtime is linked statically.

[0.4.0]: https://github.com/bugragungoz/HUSBB/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/bugragungoz/HUSBB/commit/f2ebaa6
[0.2.0]: https://github.com/bugragungoz/HUSBB/commit/50876f0
[0.1.0]: https://github.com/bugragungoz/HUSBB/commit/2f3cb63
