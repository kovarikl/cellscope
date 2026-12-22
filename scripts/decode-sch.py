#!/usr/bin/env python3
"""Decodes GSM synchronisation bursts from cu8 recordings, independently of
Cellscope's code and by a different method.

For each carrier given in MHz:

- Bursts are found by their training sequence (TS 45.002 V19.0.0 Table 5.2.5-3)
  over the whole capture, without the frequency correction burst.
- With the quarter turn per symbol removed (differential encoding, TS 45.004
  V19.0.0 clause 2.3), a bit is a sign along the phase of the training
  sequence. Neighbouring symbols interfere at right angles to it. Bits are
  plain sign decisions, without a channel estimate or reliabilities.
- The convolutional code of TS 45.003 V19.0.0 clause 4.7 is not searched but
  solved: e(2k) + e(2k+1) = u(k-1). Only blocks without a single wrong bit
  survive the check against all 78 bits.
- The BCC must equal the training sequence code of the BCCH (TS 45.002 clause
  5.2.3). Its bursts are in frames 2 to 5 of 51; only the known training
  bits are looked at.

Prints per carrier the BSIC, the training sequence code votes, the number of
blocks, the first frame number, and the UTC time at which frame 0 was sent
according to it. That time must be the same for one cell in all recordings,
modulo the hyperframe of 3 h 28 min 53.76 s. With --bits it also prints the
78 coded bits of the first block. Provides vector set GSM-SCH-AIR-1
(docs/testing/validation.md).

usage: decode-sch.py [--bits] <recording.sigmf-meta> <MHz>...
Needs numpy.
"""

import json
import sys
from collections import Counter
from datetime import datetime, timedelta

import numpy as np

SYMBOL_RATE = 1625e3 / 6
OVERSAMPLING = 4
FRAME = 1250 * OVERSAMPLING
SB_TRAINING = "1011100101100010000001000000111100101101010001010111011000011011"
NB_TRAINING = [
    "00100101110000100010010111",
    "00101101110111100010110111",
    "01000011101110100100001110",
    "01000111101101000100011110",
    "00011010111001000001101011",
    "01001110101100000100111010",
    "10100111110110001010011111",
    "11101111000100101110111100",
]
HYPERFRAME = 26 * 51 * 2048


def signs(bits):
    return np.array([1 - 2 * int(c) for c in bits])


def correlate(y, pattern):
    """Correlation of a known bit pattern with y, for each start sample."""
    end = len(y) - (len(pattern) - 1) * OVERSAMPLING
    return sum(
        p * y[i * OVERSAMPLING : end + i * OVERSAMPLING] for i, p in enumerate(pattern)
    )


def baseband(x, rate, offset):
    """The carrier at four samples per symbol, cut out of the spectrum."""
    n = np.arange(len(x))
    spectrum = np.fft.fft(x * np.exp(-2j * np.pi * (offset / rate * n % 1)))
    size = round(len(x) / rate * SYMBOL_RATE * OVERSAMPLING)
    f = np.fft.fftfreq(len(x), 1 / rate)
    spectrum[abs(f) > 110e3] = 0
    half = size // 2
    return np.fft.ifft(np.concatenate([spectrum[: size - half], spectrum[-half:]]))


def decode(coded):
    """Information bits of a block without errors, or None."""
    e = coded.reshape(39, 2)
    u = np.append((e[:, 0] ^ e[:, 1])[1:], 0)  # u(38) is a tail bit
    past = np.concatenate([np.zeros(4, int), u])
    now, d1, d3, d4 = past[4:], past[3:-1], past[1:-3], past[:-4]
    if (now ^ d3 ^ d4 != e[:, 0]).any() or (now ^ d1 ^ d3 ^ d4 != e[:, 1]).any():
        return None
    # Polynomial division; the remainder must be all ones.
    value = int("".join(map(str, u[:35])), 2)
    for shift in range(24, -1, -1):
        if value >> (shift + 10) & 1:
            value ^= 0b10101110101 << shift
    return u[:25] if value == 0b1111111111 and not u[35:].any() else None


def parse(d):
    """BSIC and frame number (TS 44.018 figure 9.1.30a.1, bit 1 first)."""
    octets = [sum(int(b) << i for i, b in enumerate(d[o : o + 8])) for o in (0, 8, 16, 24)]
    t1 = (octets[0] & 3) * 512 + octets[1] * 2 + octets[2] // 128
    t2, t3 = octets[2] // 4 % 32, 10 * ((octets[2] & 3) * 2 + octets[3]) + 1
    return octets[0] // 4, 51 * ((t3 - t2) % 26) + t3 + 51 * 26 * t1


def main():
    args = sys.argv[1:]
    show_bits = args[0] == "--bits"
    path, *carriers = args[show_bits:]
    meta = json.load(open(path))
    capture, rate = meta["captures"][0], meta["global"]["core:sample_rate"]
    start = datetime.fromisoformat(capture["core:datetime"].replace("Z", "+00:00"))
    raw = np.fromfile(path.replace("-meta", "-data"), np.uint8).astype(np.float32)
    x = (raw[0::2] - 127.5 + 1j * (raw[1::2] - 127.5)) / 127.5

    for mhz in carriers:
        y = baseband(x, rate, float(mhz) * 1e6 - capture["core:frequency"])
        y = y * np.exp(-0.5j * np.pi * (np.arange(len(y)) / OVERSAMPLING % 4))
        halves = [signs(SB_TRAINING[:32]), signs(SB_TRAINING[32:])]
        early = correlate(y, halves[0])[: -32 * OVERSAMPLING]
        late = correlate(y, halves[1])[32 * OVERSAMPLING :]
        power = np.convolve(abs(y) ** 2, np.ones(64 * OVERSAMPLING), "valid")
        early, late = early[: len(power)], late[: len(power)]
        score = (abs(early) + abs(late)) / np.sqrt(64 * power / OVERSAMPLING + 1e-30)
        # Phase advance per symbol left over from the frequency offset.
        slope = np.angle(late * early.conj()) / 32
        cells = {}
        for n in np.flatnonzero(score >= 0.8):
            burst = y[max(n - 42 * OVERSAMPLING, 0) :: OVERSAMPLING][:148]
            if n < 42 * OVERSAMPLING or len(burst) < 148:
                continue
            burst = burst * np.exp(-1j * slope[n] * (np.arange(148) - 42))
            phase = (burst[42:106] * signs(SB_TRAINING)).sum()
            bits = ((burst * phase.conj()).real < 0).astype(int)
            coded = np.concatenate([bits[3:42], bits[106:145]])
            d = decode(coded)
            if d is None:
                continue
            bsic, fn = parse(d)
            epoch = (n / FRAME - fn) % HYPERFRAME
            for key in cells:
                if key[0] == bsic and abs(key[1] - epoch) < 0.01:
                    cells[key][fn] = (n, coded)
                    break
            else:
                cells[(bsic, epoch)] = {fn: (n, coded)}
        for (bsic, _), blocks in cells.items():
            votes = Counter()
            for fn, (n, _) in blocks.items():
                for frame in (f for f in range(1, 10) if (fn + f) % 51 in (2, 3, 4, 5)):
                    m = n + frame * FRAME + (61 - 42) * OVERSAMPLING
                    # The position may be a symbol off after clock drift.
                    window = y[m - 4 : m + 25 * OVERSAMPLING + 5]
                    if len(window) == 25 * OVERSAMPLING + 9:
                        match = [abs(correlate(window, signs(t))).max() for t in NB_TRAINING]
                        votes[int(np.argmax(match))] += 1
            fn, (n, coded) = min(blocks.items(), key=lambda item: item[1][0])
            seconds = (n - 42 * OVERSAMPLING) / OVERSAMPLING / SYMBOL_RATE
            zero = start + timedelta(seconds=seconds - fn * 0.12 / 26)
            print(
                f"{mhz} MHz  BSIC {bsic} (NCC {bsic >> 3}, BCC {bsic & 7})"
                f"  BCCH training sequences {dict(votes)}  blocks {len(blocks)}"
                f"  first FN {fn} at {seconds * 1e3:.3f} ms  frame 0 at {zero:%H:%M:%S.%f}"
            )
            if show_bits:
                print("  " + "".join(map(str, coded)))


if __name__ == "__main__":
    main()
