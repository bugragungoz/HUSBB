# Building, options and the code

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
--set theme=<name>           start with this theme: bugra, bugra-light, lab, hantek, nord... (all
                             names in docs/THEMES.md)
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

`tests/usb.rs` (Linux, needs a C compiler) drives the whole way to the scope against `tests/fake_visa.c`,
a VISA library that plays those packets and can be unplugged. `tests/damaged.rs` feeds every file
reader some fourteen thousand damaged files.

To see the window on that library: `cc -shared -fPIC -o /tmp/libfakevisa.so tests/fake_visa.c`, then start
HUSBB with `HUSBB_VISA=/tmp/libfakevisa.so FAKE_VISA_DATA=tests/data FAKE_VISA_CTL=/tmp/visa.txt`; the
word `unplugged` in that last file pulls the cable, `ok` plugs it in.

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
| `src/single.rs` | one running copy: a second start hands its files to the first |
| `src/update.rs` | new versions: the latest release on GitHub, its download and SHA-256, putting it in place |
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
| `src/ui/window.rs` | HUSBB's own title bar: moving, sizing and the window's buttons |
| `src/ui/settings.rs`, `app_menu.rs`, `palette.rs` | Settings, the app menu, command search |
| `src/ui/theme.rs`, `icons.rs`, `widgets.rs` | the themes, the icon set and the controls |
| `installer/`, `tools/build_msi.ps1` | Windows Installer package (WiX) |
| `docs/PROTOCOL.md` | what the firmware analysis found |
| `docs/MANUAL.md`, `docs/MANUAL.tr.md` | the user manual, in English and Turkish |
| `docs/REMOTE.md`, `examples/remote.py` | the remote-control commands, and a Python client |

## Releases and updates

Tag `vX.Y.Z`; the workflow builds `HUSBB-X.Y.Z-x64.msi` and `HUSBB-X.Y.Z.exe`. The update inside the
program looks for exactly these names in the release marked *latest*, so keep them, and do not mark it
as a pre-release. It shows the CHANGELOG sections of the versions since the running one. Started by
hand, the workflow also installs the release that is out and lets the new build update it
(`tools/try_update.ps1`). In a debug build `HUSBB_UPDATE_TRIAL=file:///...json` stands in for GitHub's
answer.

## Why it exists

On firmware **3.0.1 (2025-04-18)** Hantek's own PC software for the DSO2D15 shows nothing: it asks
for `PRIVate:WAVeform:DATA:ALL?`, which this firmware no longer answers. The documented
`:WAVeform:DATA:ALL?` answers, but with both channels on it sends one channel twice.

Reverse engineering the DSO2D15's firmware turned up `:WAVeform:DATA:DISP?`: every channel that is
on, each from its own buffer of the same acquisition - exactly the record the scope is drawing.
HUSBB uses it, so there is no channel switching, no lost samples (all 3850 on-screen points per
channel) and real timing between CH1 and CH2. Once both channels are on the PC, everything else
is computed there. Details: [docs/PROTOCOL.md](PROTOCOL.md).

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
License 1.1 (`assets/fonts/OFL-*.txt`). Themes: [THEMES.md](THEMES.md). Not affiliated with Hantek; no Hantek software or firmware is
included in this repository.
