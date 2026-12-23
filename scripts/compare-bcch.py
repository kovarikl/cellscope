#!/usr/bin/env python3
"""Compares BCCH blocks decoded by Cellscope with those of gr-gsm and Osmocom.

usage: compare-bcch.py <gr-gsm output> <Cellscope output>

The first file holds the output of scripts/check-bcch-with-grgsm.py, the second
that of the `synchronise` example of cellscope-scanner with -b; both may be
several outputs joined. Prints counts only, no octets and no channels, so that
its output does not identify cells.
"""

import sys


def read(path):
    """Octets (or "-") by recording, carrier, frame number and BSIC."""
    blocks = {}
    for line in open(path):
        fields = line.split()
        if fields[:1] == ["BCCH"]:
            _, name, mhz, frame, octets, bsic = fields[:6]
            blocks[name, float(mhz), int(frame), bsic] = octets
    return blocks


reference, ours = map(read, sys.argv[1:])
unknown = [key for key in reference if key[3] == "-"]
good = {k: v for k, v in reference.items() if v != "-" and k[3] != "-"}
failed = [k for k, v in reference.items() if v == "-" and k[3] != "-"]
result = {k: ours.get(k, "-") for k in good}
same = sum(result[k] == good[k] for k in good)
missed = sum(value == "-" for value in result.values())
print(f"blocks decoded by the reference       {len(good)}")
print(f"  same octets in Cellscope            {same}")
print(f"  different octets                    {len(good) - same - missed}")
print(f"  not decoded by Cellscope            {missed}")
print(f"  recordings and carriers             {len({key[:2] for key in good})}")
print(f"blocks the reference failed to decode {len(failed)}")
print(f"  of these decoded by Cellscope       {sum(ours.get(k, '-') != '-' for k in failed)}")
print(f"reference blocks of an unknown cell   {len(unknown)}, not compared")
decoded = sum(value != "-" for value in ours.values())
print(f"Cellscope, all its input              {decoded} of {len(ours)} blocks decoded")
