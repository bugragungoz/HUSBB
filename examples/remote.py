#!/usr/bin/env python3
"""Control HUSBB from Python over its remote-control port.

Switch it on in HUSBB first: Settings > Remote control (or start HUSBB with --set remote=on).
Only the standard library is needed. With PyVISA the same commands work through the resource
"TCPIP0::127.0.0.1::5025::SOCKET" (set read_termination and write_termination to "\\n").
All commands are listed in docs/REMOTE.md.

    python examples/remote.py [port]
"""

import socket
import sys

NOT_A_NUMBER = 9.91e37  # what HUSBB answers when a measurement has no value


class Husbb:
    def __init__(self, host="127.0.0.1", port=5025, timeout=15.0):
        self.sock = socket.create_connection((host, port), timeout=timeout)
        self.file = self.sock.makefile("r", encoding="utf-8", newline="\n")

    def write(self, command):
        """Sends a command that has no answer."""
        self.sock.sendall((command + "\n").encode())

    def query(self, command):
        """Sends a query and returns its answer as text."""
        self.write(command)
        line = self.file.readline()
        if not line:
            raise ConnectionError("HUSBB closed the connection")
        line = line.rstrip("\n")
        if line.startswith("ERROR:"):
            raise RuntimeError(f"{command}: {line}")
        return line

    def number(self, command):
        """A query whose answer is a number; None when there is no value."""
        v = float(self.query(command))
        return None if v == NOT_A_NUMBER else v

    def close(self):
        self.sock.close()


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 5025
    s = Husbb(port=port)
    print("Connected to", s.query("*IDN?"))
    print("Scope:", s.query(":SYSTem:CONNection?"))

    # wait for a fresh record, then measure it
    s.query(":ACQuire:NEXT? 5")
    f = s.number(":MEASure:FREQuency? CH1")
    vpp = s.number(":MEASure:VPP? CH1")
    print(f"CH1: {f} Hz, {vpp} V peak-peak")

    # the trace on the screen, in volts, with its time axis
    s.write(":WAVeform:SOURce CH1")
    dt = float(s.query(":WAVeform:XINCrement?"))
    t0 = float(s.query(":WAVeform:XORigin?"))
    volts = [float(v) for v in s.query(":WAVeform:DATA?").split(",")]
    print(f"{len(volts)} points, {dt * 1e6:.3f} us apart, the first at {t0 * 1e3:.3f} ms")

    # how much of each harmonic there is, in percent of the fundamental
    try:
        for order, share in enumerate(s.query(":HARMonics:PERCent? CH1").split(",")[:9], 1):
            print(f"H{order}: {float(share):.2f} %")
    except RuntimeError as e:
        print("No harmonics:", e)  # CH1 is off, or does not repeat in this record

    # a short sweep with the scope's own generator; the output is switched off afterwards
    s.write(":DDS:TYPE SINE")
    s.write(":DDS:AMP 2")
    s.write(":DDS:SWITch ON")
    try:
        for freq in (100, 1000, 10000):
            s.write(f":DDS:FREQ {freq}")
            s.query(":ACQuire:NEXT? 5")  # wait for two records, so that one was
            s.query(":ACQuire:NEXT? 5")  # taken after the change
            rms = s.number(":MEASure:VRMS? CH2")
            print(f"{freq:>6} Hz -> CH2 {rms} V rms")
    finally:
        s.write(":DDS:SWITch OFF")

    err = s.query(":SYSTem:ERRor?")
    if not err.startswith("0,"):
        print("Last error:", err)
    s.close()


if __name__ == "__main__":
    main()
