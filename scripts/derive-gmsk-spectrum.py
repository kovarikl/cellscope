#!/usr/bin/env python3
"""Computes the constants in crates/cellscope-gsm/src/modulation.rs.

Generates a random GMSK signal from TS 45.004 V19.0.0 clauses 2.1 and 2.4 to
2.6 and integrates its averaged spectrum. Independent of the Rust code. Needs
numpy; takes a few seconds.
"""

from math import erf, log, pi, sqrt

import numpy as np

SYMBOL_RATE = 1.625e6 / 6  # 2.1
BT = 0.3  # 2.4
OVERSAMPLING = 8
SYMBOLS = 400_000
SIZE = 4096

# 2.4: g = h * rect, with h Gaussian of standard deviation delta (in symbols).
delta = sqrt(log(2)) / (2 * pi * BT)
t = (np.arange(-4 * OVERSAMPLING, 4 * OVERSAMPLING) + 0.5) / OVERSAMPLING
phi = lambda x: 0.5 * (1 + erf(x / delta / sqrt(2)))
g = np.array([phi(x + 0.5) - phi(x - 0.5) for x in t]) / OVERSAMPLING

# 2.5: phase = pi * h * sum(alpha_i * integral of g), h = 1/2.
alpha = np.random.default_rng(1).integers(0, 2, SYMBOLS) * 2 - 1
impulses = np.zeros(SYMBOLS * OVERSAMPLING)
impulses[::OVERSAMPLING] = alpha
x = np.exp(1j * pi / 2 * np.cumsum(np.convolve(impulses, g, "same")))

rate = SYMBOL_RATE * OVERSAMPLING
segments = x[: len(x) // SIZE * SIZE].reshape(-1, SIZE) * np.hanning(SIZE)
power = np.fft.fftshift((abs(np.fft.fft(segments, axis=1)) ** 2).mean(0))
power /= power.sum()
f = (np.arange(SIZE) - SIZE / 2) * rate / SIZE


def band(center, width):
    return power[abs(f - center) <= width / 2].sum()


def density(center, width):
    return power[abs(f - center) <= width / 2].mean()


def show(name, ratio):
    print(f"{name}: {ratio:.3g} ({10 * np.log10(ratio):.2f} dB)")


show("share in 120 kHz", band(0, 120e3))
show("share in 200 kHz", band(0, 200e3))
show("adjacent channel leakage, 120 kHz", band(200e3, 120e3) / band(0, 120e3))
show(
    "  with the carrier 3.4 kHz off",
    band(196.6e3, 120e3) / band(3.4e3, 120e3),
)
show("  in 200 kHz", band(200e3, 200e3) / band(0, 200e3))
show("second adjacent channel leakage", band(400e3, 120e3) / band(0, 120e3))
show("boundary density", density(100e3, 45e3) / density(0, 120e3))
