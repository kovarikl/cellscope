#!/usr/bin/env python3
"""Finds GSM broadcast carriers in cu8 recordings, independently of Cellscope.

A broadcast carrier sends frequency correction bursts: 148 symbols of a tone
1625/24 kHz above the carrier (TS 45.002 V19.0.0 clause 5.2.4), 10 or 11 TDMA
frames apart (clause 7: frames 0, 10, 20, 30, 40 of 51). This looks for such
tones on each 200 kHz channel and counts those with a successor in that
spacing. It also prints the level above the lower quartile of the channels
within 1 MHz. Provides vector set GSM-CARRIERS-1 (docs/testing/validation.md).

Aliases of a strong carrier show the same pattern: repeat at another sample
rate if a hit lies one sample rate away from a stronger one.

usage: find-fcch-carriers.py <sample rate Hz> <recording.sigmf-meta>...
Needs numpy. Uses about 1 GB of memory for 1 s recordings at 2.4 MS/s.
"""

import json
import sys
from concurrent.futures import ProcessPoolExecutor

import numpy as np

FRAME = 120e-3 / 26  # seconds
TONE = 1625e3 / 24
SIZE = 4096


def analyse(path, rate):
    center = json.load(open(path))["captures"][0]["core:frequency"]
    raw = np.fromfile(path.replace("-meta", "-data"), np.uint8).astype(np.float32)
    x = (raw[0::2] - 127.5 + 1j * (raw[1::2] - 127.5)) / 127.5
    window = np.blackman(SIZE)
    f = (np.arange(SIZE) - SIZE / 2) * rate / SIZE
    segments = x[: len(x) // SIZE * SIZE].reshape(-1, SIZE) * window
    spectrum = np.fft.fftshift((abs(np.fft.fft(segments, axis=1)) ** 2).mean(0))
    spectrum /= SIZE * (window**2).sum()

    step = round(rate / 50e3)
    low_rate = rate / step
    burst = round(0.54e-3 * low_rate)
    n = np.arange(len(x))
    result = []
    first = np.ceil((center - rate * 5 / 12 + 100e3) / 200e3) * 200e3
    for carrier in np.arange(first, center + rate * 5 / 12 - 100e3 + 1, 200e3):
        offset = carrier - center
        power = spectrum[abs(f - offset) <= 60e3].sum()
        y = x * np.exp(-2j * np.pi * ((offset + TONE) / rate * n % 1))
        y = y[: len(y) // step * step].reshape(-1, step).mean(1)
        energy = np.convolve(abs(y) ** 2, np.ones(burst), "valid")
        # Share of the energy of 0.54 ms that a single tone explains.
        purity = np.zeros(len(energy))
        for df in range(-3000, 3001, 250):
            shifted = y * np.exp(-2j * np.pi * df / low_rate * np.arange(len(y)))
            tone = abs(np.convolve(shifted, np.ones(burst), "valid")) ** 2
            purity = np.maximum(purity, tone / (burst * energy))
        times = []
        while purity.max() > 0.7 and len(times) < 200:
            i = purity.argmax()
            times.append(i / low_rate)
            purity[max(0, i - 100) : i + 100] = 0
        t = np.array(times)
        gaps = (t[None] - t[:, None]) / FRAME
        spaced = (abs(gaps - 10) < 0.05) | (abs(gaps - 11) < 0.05)
        result.append((carrier, 10 * np.log10(power), len(t), int(spaced.any(1).sum())))
    return result


def main():
    rate, paths = float(sys.argv[1]), sys.argv[2:]
    with ProcessPoolExecutor(4) as pool:
        rows = sorted(sum(pool.map(analyse, paths, [rate] * len(paths)), []))
    print("carrier MHz   dBFS  above floor  tones  in FCCH spacing")
    for carrier, level, tones, spaced in rows:
        near = sorted(l for c, l, _, _ in rows if abs(c - carrier) <= 1e6)
        above = level - near[(len(near) - 1) // 4]
        if spaced >= 0.5 * tones and spaced >= 8:
            print(f"{carrier / 1e6:11.1f} {level:6.1f} {above:9.1f} {tones:9d} {spaced:9d}")


if __name__ == "__main__":
    main()
