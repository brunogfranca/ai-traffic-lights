#!/usr/bin/env python3
"""Synthesise the alert sounds into app/src-tauri/sounds/*.wav.

    python3 scripts/make-sounds.py

Pure Python (no libraries): each sound is a few sine partials with an envelope.
They're original, so there are no licences to track. Mono, 44.1 kHz, 16-bit,
under a second, peak at -2 dBFS. Re-run after changing a recipe below; the
app bundles the WAVs at build time.
"""
import math
import pathlib
import struct
import wave

RATE = 44_100
OUT = pathlib.Path(__file__).resolve().parent.parent / "app" / "src-tauri" / "sounds"


def tone(freq, dur, partials=((1.0, 1.0),), attack=0.005, decay=None, start=0.0):
    """One note: partials are (frequency ratio, amplitude); exponential decay if given."""
    n = int(dur * RATE)
    out = []
    for i in range(n):
        t = i / RATE
        env = min(1.0, t / attack) if attack else 1.0
        if decay:
            env *= math.exp(-t / decay)
        # short fade at the very end so it never clicks
        env *= min(1.0, (n - i) / (0.004 * RATE))
        v = sum(a * math.sin(2 * math.pi * freq * r * t) for r, a in partials)
        out.append(v * env)
    return start, out


def mix(*notes, length):
    buf = [0.0] * int(length * RATE)
    for start, samples in notes:
        o = int(start * RATE)
        for i, v in enumerate(samples):
            if o + i < len(buf):
                buf[o + i] += v
    peak = max(abs(v) for v in buf) or 1.0
    gain = 10 ** (-2 / 20) / peak  # normalise to -2 dBFS
    return [v * gain for v in buf]


def at(start, note):
    return start, note[1]


SOUNDS = {
    # Needs you default: two quick rising beeps, clear and a little insistent.
    "pulse": lambda: mix(at(0.0, tone(880, 0.11, ((1, 1), (2, 0.25)), decay=0.09)),
                         at(0.15, tone(1175, 0.16, ((1, 1), (2, 0.25)), decay=0.12)), length=0.36),
    # Two soft low taps, like a knock on a desk.
    "knock": lambda: mix(at(0.0, tone(190, 0.12, ((1, 1), (2.7, 0.5), (5.1, 0.2)), attack=0.002, decay=0.025)),
                         at(0.16, tone(205, 0.12, ((1, 1), (2.7, 0.5), (5.1, 0.2)), attack=0.002, decay=0.025)), length=0.32),
    # A small bell: inharmonic partials with a longer ring.
    "bell": lambda: mix(at(0.0, tone(784, 0.9, ((1, 1), (2.4, 0.45), (3.9, 0.25), (5.4, 0.12)), attack=0.002, decay=0.28)), length=0.9),
    # Done default: a gentle rising major third.
    "chime": lambda: mix(at(0.0, tone(1047, 0.5, ((1, 1), (2, 0.15)), decay=0.22)),
                         at(0.12, tone(1319, 0.6, ((1, 1), (2, 0.15)), decay=0.26)), length=0.75),
    # One short high ping.
    "ping": lambda: mix(at(0.0, tone(1760, 0.4, ((1, 1), (3, 0.08)), attack=0.002, decay=0.09)), length=0.4),
}


def write(name, samples):
    OUT.mkdir(parents=True, exist_ok=True)
    with wave.open(str(OUT / f"{name}.wav"), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, v)) * 32767)) for v in samples))


if __name__ == "__main__":
    import argparse
    argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter).parse_args()
    for name, make in SOUNDS.items():
        write(name, make())
        print(OUT / f"{name}.wav")
