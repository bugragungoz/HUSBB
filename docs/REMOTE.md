# Remote control

HUSBB can be driven by scripts - Python, MATLAB, LabVIEW, a test sequencer - with SCPI-style text
commands over TCP. While HUSBB holds the scope's USB connection, this is how other programs reach
the DSO2D15: they read measurements and waveforms, change the scope and generator settings and
save files, and the window keeps showing what happens.

Switch it on in **Settings > Remote control**, which also has a short example for Python, MATLAB and
PyVISA to copy, or start HUSBB with `--set remote=on` (port 5025)
or `--set remote=<port>`. The status bar shows `remote :5025` while it is on.

- Off until it is switched on.
- Only programs on the same computer can connect: HUSBB listens on 127.0.0.1, never on the network.
- A connection that starts like a web request (`GET / HTTP/1.1`) is closed before anything is
  done, so a web page open in a browser cannot send commands.
- Scope settings go through the same checks as the window's controls: only the commands and values
  HUSBB knows the firmware accepts are sent. Calibration, EEPROM, serial number and the other
  internal commands of the firmware cannot be reached.
- At most 4 connections at a time.

## Connecting

Python, with the standard library only (a fuller example is [`examples/remote.py`](../examples/remote.py)):

```python
import socket

sock = socket.create_connection(("127.0.0.1", 5025), timeout=15)
reply = sock.makefile("r")

def write(cmd):
    sock.sendall((cmd + "\n").encode())

def query(cmd):
    write(cmd)
    return reply.readline().strip()

print(query("*IDN?"))                       # HUSBB,DSO2D15 bridge,CN2xxxxxxxx,0.5.1
query(":ACQuire:NEXT? 5")                   # wait for a new record
print(float(query(":MEAS:FREQ? CH1")))      # 1000.4
```

PyVISA: the resource `TCPIP0::127.0.0.1::5025::SOCKET`, with `read_termination = "\n"` and
`write_termination = "\n"`. MATLAB: `t = tcpclient("127.0.0.1", 5025); writeline(t, "*IDN?");
readline(t)`. By hand: `nc 127.0.0.1 5025` (Linux, macOS) or PuTTY in raw mode (Windows).

## Syntax

- One command per line, ended by a newline; several in one line are separated by `;`. The answers
  of the queries of one line come back as one line, separated by `;`.
- Each part of a command may be written long or short, in any case: `:MEASure:FREQuency?`,
  `:MEAS:FREQ?` and `meas:freq?` are the same. The leading colon may be left out. A number after
  a part selects a channel, `CHANnel2`; without one it is 1.
- Numbers may have an SI prefix and the unit: `500us`, `2.5mV`, `1k`, `1e3`.
- Text that contains a comma or a semicolon goes in double quotes: `:HUSBb:SET "mathf=min(ch1, ch2)"`.
- Numbers are answered in scientific notation in SI units (`1.00040E+03` is 1000.4 Hz);
  `9.91E+37` means "no value" (the frequency of a DC level, for example). On and off are `1` and `0`.
- A command that fails puts an error in the queue read by `:SYSTem:ERRor?` and shows it in the
  window. A query that fails answers `ERROR: <code>,"<text>"`, so that a script is not left waiting.
- Every command is done before the next one is read, so a query after a setting sees the setting
  sent. The scope itself takes a record or two to show a new setting: `:ACQuire:NEXT?` twice after
  a change waits for a record taken with it.

## Commands

### Common

| Command | |
|---|---|
| `*IDN?` | `HUSBB,DSO2D15 bridge,<scope serial or DEMO>,<version>` |
| `*OPC?` | `1`, once the commands before it are done |
| `*CLS` | empties the error queue |
| `*WAI` | nothing (commands are done in order anyway) |
| `:SYSTem:ERRor?` | the oldest error, `0,"No error"` when there is none |
| `:SYSTem:CONNection?` | `CONNECTED`, `DEMO`, `SEARCHING`, `CONNECTING`, `LOST`, `OFF` (live link off), `NOVISA` or `STARTING` |

### Acquisition

| Command | |
|---|---|
| `:RUN`, `:STOP`, `:SINGle`, `:AUToset`, `:TRIGger:FORCe` | as the buttons |
| `:RUNning ON\|OFF`, `:RUNning?` | run or stop, as the scope spells it |
| `:ACQuire:RECords?` | records processed since HUSBB started |
| `:ACQuire:NEXT? [<timeout>]` | waits for the next record (10 s if not given, 60 s at most) and answers its number; `0` if none came in time |
| `:ACQuire:RATE?` | records per second |

### Scope settings

Named as in the DSO2D15's own programming manual. A query answers what the scope reported last.

| Command | |
|---|---|
| `:CHANnel<n>:DISPlay ON\|OFF` | channel on or off |
| `:CHANnel<n>:SCALe <V/div>` | vertical scale at the probe tip, in volts for a current as well |
| `:CHANnel<n>:OFFSet <V>` | vertical position |
| `:CHANnel<n>:COUPling DC\|AC\|GND`, `:PROBe 1\|10\|100\|1000`, `:BWLimit ON\|OFF`, `:INVert ON\|OFF` | |
| `:TIMebase:SCALe <s/div>`, `:TIMebase:POSition <s>`, `:TIMebase:MODE MAIN\|XY\|ROLL` | |
| `:TRIGger:EDGe:SOURce CHANnel<n>`, `:TRIGger:EDGe:LEVel <V>`, `:TRIGger:EDGe:SLOPe RISIng\|FALLing\|EITHer` | edge trigger |
| `:TRIGger:SWEep AUTO\|NORMal\|SINGle`, `:TRIGger:MODE EDGE\|PULSe\|SLOPe\|TIMeout\|WINdow\|INTerval\|UNDerthrow\|TV`, `:TRIGger:HOLDoff <s>`, `:TRIGger:NREJect ON\|OFF` | |
| `:TRIGger:PULSe:...`, `:TRIGger:SLOPe:...`, `:TRIGger:TIMeout:...`, `:TRIGger:WINDOw:...`, `:TRIGger:INTERVAl:...`, `:TRIGger:UNDER_Am:...`, `:TRIGger:TV:...` | the settings of the other trigger modes (source, polarity, condition, width or time, levels) |
| `:ACQuire:TYPE NORMal\|AVERage\|PEAK\|HRESolution`, `:ACQuire:COUNt 4\|8\|...\|128`, `:ACQuire:POINts 4000\|40000\|400000\|4000000\|8000000` | the scope's own acquisition |
| `:DDS:SWITch ON\|OFF`, `:DDS:TYPE SINE\|SQUAre\|RAMP\|EXP\|NOISe\|DC\|ARB1..ARB4`, `:DDS:FREQ <Hz>`, `:DDS:AMP <V>`, `:DDS:OFFSet <V>`, `:DDS:DUTY <%>` | the generator |
| `:DDS:WAVE:MODE ON\|OFF`, `:DDS:MODE:TYPE AM\|FM`, `:DDS:MODE:WAVE:TYPE`, `:DDS:MODE:FREQ`, `:DDS:MODE:DEPThordeviation` | modulation |
| `:DDS:BURSt:SWITch ON\|OFF`, `:DDS:BURSt:TYPE N_CYCLE\|INFInit`, `:DDS:BURSt:CNT`, `:DDS:BURSt:SRC EXT\|MANU`, `:DDS:BURSt:SLOPE`, `:DDS:BURSt:GATE:POLArity` | burst |

A value the firmware does not accept is not sent: error -224 lists the values that are.

### Measurements

Of the record on the screen (the held one while on hold), in SI units, over the part of it set by
`:MEASure:GATE`.

| Command | |
|---|---|
| `:MEASure:<name>? [<source>]` | one measurement: `:MEAS:FREQ? CH1`, `:MEAS:VPP? CH2`, `:MEAS:RTIM? MATH` |
| `:MEASure[:VALue]? <name>[,<source>]` | the same; the name may also be the table's, in quotes: `"Rise time"` |
| `:MEASure:UNIT? <name>[,<source>]` | its unit |
| `:MEASure:STATistics? <name>[,<source>]` | `mean,min,max,std dev,count` of a row of the measurement table |
| `:MEASure:STATistics:RESet` | starts the statistics again |
| `:MEASure:STATistics:MODE RECord\|CYCLe` (and `?`) | one value per record, or every cycle of a record for period, frequency, widths, duty, rise and fall |
| `:MEASure:GATE RECord\|SCReen\|CURSors` (and `?`) | measure the whole record, what the screen shows, or between the time cursors |
| `:MEASure:GATE:CURSors <t1>,<t2>` (and `?`) | places the time cursors (seconds from the trigger: `-1.2ms,1.1ms`) and turns them on |
| `:MEASure:ADD <name>[,<source>]`, `:MEASure:CLEar` | adds a row to the table, removes all rows |
| `:MEASure:TABle?` | the table: rows separated by `;`, each `name,source,value,unit,mean,min,max,std dev,count` |
| `:MEASure:LIST?` | the names below |

Sources: `CH1`, `CH2`, `MATH` (also `CHANnel1`, `C1`, `1`); CH1 when left out. Delay and phase
are always from CH1 to CH2.

| Name | Short | Measurement |
|---|---|---|
| `FREQuency` | `FREQ` | Frequency |
| `PERiod` | `PER` | Period |
| `VPP` | `VPP` | Peak-peak |
| `VMAX` | `VMAX` | Maximum |
| `VMIN` | `VMIN` | Minimum |
| `VTOP` | `VTOP` | Top |
| `VBASe` | `VBAS` | Base |
| `VAMPlitude` | `VAMP` | Amplitude |
| `VAVerage` | `VAV` | Mean |
| `VRMS` | `VRMS` | RMS |
| `VACRms` | `VACR` | AC RMS |
| `PDUTy` | `PDUT` | +Duty |
| `NDUTy` | `NDUT` | -Duty |
| `PWIDth` | `PWID` | +Width |
| `NWIDth` | `NWID` | -Width |
| `RTIMe` | `RTIM` | Rise time |
| `FTIMe` | `FTIM` | Fall time |
| `OVERshoot` | `OVER` | Overshoot |
| `PREShoot` | `PRES` | Preshoot |
| `DELay` | `DEL` | Delay |
| `PHASe` | `PHAS` | Phase |
| `VMID` | `VMID` | Middle |
| `CMEan` | `CME` | Cycle mean |
| `CRMS` | `CRMS` | Cycle RMS |
| `DBV` | `DBV` | RMS in dBV |
| `DBU` | `DBU` | RMS in dBu |
| `DBM` | `DBM` | Power, dBm at 50 Ω |
| `TVMAX` | `TVMAX` | Time of max |
| `TVMIN` | `TVMIN` | Time of min |
| `PSLew` | `PSL` | +Slew rate |
| `NSLew` | `NSL` | -Slew rate |
| `VUPPer` | `VUPP` | Upper (90 %) |
| `VLOWer` | `VLOW` | Lower (10 %) |
| `AREA` | `AREA` | Area |
| `CARea` | `CAR` | Cycle area |
| `CRESt` | `CRES` | Crest factor |
| `PPULses` | `PPUL` | +Pulses |
| `NPULses` | `NPUL` | -Pulses |
| `REDGes` | `REDG` | Rising edges |
| `FEDGes` | `FEDG` | Falling edges |
| `BWIDth` | `BWID` | Burst width |
| `THD` | `THD` | Total harmonic distortion, % |
| `PACTive` | `PACT` | Real power; this and the next four need a voltage on one channel and a current on the other |
| `PAPParent` | `PAPP` | Apparent power |
| `PREactive` | `PRE` | Reactive power |
| `PFACtor` | `PFAC` | Power factor |
| `COSPhi` | `COSP` | cos φ |

### Waveforms

| Command | |
|---|---|
| `:WAVeform:SOURce CH1\|CH2\|MATH`, `:WAVeform:SOURce?` | the trace the queries below read when none is named |
| `:WAVeform:DATA? [<source>]` | the trace on the screen in volts (a current in amperes, the math trace in its unit), separated by commas |
| `:WAVeform:POINts? [<source>]` | number of samples |
| `:WAVeform:XINCrement?` | seconds between samples |
| `:WAVeform:XORigin?` | time of the first sample, from the trigger |
| `:WAVeform:UNIT? [<source>]` | `V`, `A` for a channel that measures a current, or the unit of the math trace |

### Harmonics

The answers have a value for each order, from the fundamental to the 50th or as far as the sample rate
reaches, separated by commas. The trace has to be on and to repeat in the record; without a name it is
CH1.

| Command | |
|---|---|
| `:HARMonics:RMS? [<source>]` | RMS values, in the unit of the trace |
| `:HARMonics:PERCent? [<source>]` | percent of the fundamental |
| `:HARMonics:PHASe? [<source>]` | phase in degrees beside the fundamental of the same trace |
| `:HARMonics:FUNDamental? [<source>]` | the frequency of the fundamental, in hertz |
| `:HARMonics:POWer?` | watts that each harmonic carries, negative where they flow back; needs a voltage on one channel and a current on the other |

The THD is a measurement: `:MEASure:THD? CH1`.

### HUSBB

| Command | |
|---|---|
| `:HOLD ON\|OFF`, `:HOLD?` | hold the record on the screen, or go back to live |
| `:DISPlay:VIEW TIME\|SPLit\|FFT\|XY\|GRAPhs\|BODE\|EDITor`, `:DISPlay:VIEW?` | the view |
| `:HUSBb:SET "<key>=<value>"` | an analysis setting, as `--set` on the command line: `"mathf=ch1*ch2"`, `"mathunit=W"`, `"decode=uart"`, `"mode=avg"`, `"window=flattop"`, `"limit=1:999:1001"`, `"theme=lab"`... |
| `:SAVE:CSV "<file>"` | the record on the screen |
| `:SAVE:IMAGe "<file>"` | the screen as PNG, written with the next frame (not while the window is minimized) |
| `:SAVE:SETup "<file>"` | a setup file |
| `:SAVE:SESSion "<file>"` | the history as a session, written in the background |

A relative file name is put in the export folder (Settings) when one is set, and the extension is
added when it is missing.

### Errors

| Code | |
|---|---|
| -109 | a parameter is missing |
| -113 | no such command |
| -200 | it could not be done: no scope, no record yet, the file could not be written... |
| -221 | statistics of a measurement that is not in the table |
| -224 | a value that is not accepted |

## Example: a frequency sweep with the generator

```python
for freq in (100, 1000, 10000, 100000):
    write(f":DDS:FREQ {freq}")
    query(":ACQuire:NEXT? 5")      # two records: the second was taken after the change
    query(":ACQuire:NEXT? 5")
    print(freq, query(":MEAS:VRMS? CH2"))
```

The Bode view does this, with ranging and phase, inside HUSBB; scripts are for the measurements it
does not make.
