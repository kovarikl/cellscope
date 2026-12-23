#!/usr/bin/env python3
"""Decodes BCCH blocks with Wireshark, for comparison with cellscope_gsm::rr.

No Cellscope code is involved: the blocks are wrapped in GSMTAP packets, tshark
dissects them, and this script only renames its fields.

Input is one of

- text with blocks of 23 octets as 46 hex digits, one per line, on standard input.
  Other words on a line are ignored, so the output of check-bcch-with-grgsm.py
  can be used. Each different block is decoded once;
- `--invent N`: N invented messages from a fixed seed, then one without content for
  every message type that is not parsed. They describe no real cell: every field is
  random, the country code is 001 (test networks) or 999.

Prints one line per block: the hex digits and the fields as name=value. Values are
taken from Wireshark's explanations where it has them ("Maximum 4
retransmissions"), so that its reading of the tables is compared too. Wireshark
4.0 does not show SI22IND and DN-IND. It cannot name the format of some lists in
type 2ter; then "format" is missing. It shows only three bits of BS-PA-MFRMS, so
8 and 9 multiframes appear as 0 and 1. Lists of more than some 70 channels are
incomplete; they are marked "arfcns=truncated". Message types it has no name for are marked "type=unknown".

BLOCKS FROM RECORDINGS IDENTIFY CELLS, and so does the output for them. Keep both
in fixtures/local/, never in Git.

Runs in a container, see docs/testing/validation.md:

  docker run -i --rm --network none -v "$PWD":/w:ro -w /w <image> \
      python3 scripts/check-si-with-tshark.py [--invent N] < blocks > expected
"""

import random
import re
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ElementTree

# Widths of the first value (TS 44.018 V19.0.0 figures 10.5.2.13.3.1 to
# 10.5.2.13.6.1), number of values (figures 10.5.2.1b.3.1 to 10.5.2.1b.6.1), and
# format bits with a zero for ORIG-ARFCN or F0 and the start of W(1).
RANGES = [(10, 16, 0x80), (9, 17, 0x88), (8, 21, 0x8A), (7, 28, 0x8C)]


def invent_list(rng, ter):
    """16 octets of a frequency list in a random format."""
    choice = rng.randrange(6)
    if choice == 0:
        # A few channels, or any.
        bits = rng.getrandbits(124) & (rng.getrandbits(124) if rng.random() < 0.5 else -1)
    elif choice == 1:
        bits = 0x8E << 120 | rng.getrandbits(121) & (rng.getrandbits(111) | 0x3FF << 111)
    else:
        first, count, head = RANGES[choice - 2]
        used = rng.randint(0, count)
        # F0, or the origin.
        bits, length = (head << 120 >> 122 | rng.getrandbits(1), 6) if first == 10 else (
            (head << 120 >> 121) << 10 | rng.getrandbits(10), 17)
        for k in range(1, count + 1):
            width = first + 1 - k.bit_length()
            bits = bits << width | (rng.randrange(1, 1 << width) if k <= used else 0)
            length += width
        bits <<= 128 - length
    # EXT-IND or half of the multiband reporting, and BA-IND.
    bits |= rng.getrandbits(2) << 124
    if ter:
        bits |= rng.getrandbits(1) << 126
    return bits.to_bytes(16, "big")


def invent_area(rng):
    mcc = rng.choice(["001", "999"])
    mnc = f"{rng.randrange(100):02}F" if rng.random() < 0.5 else f"{rng.randrange(1000):03}"
    digits = mcc[1] + mcc[0] + mnc[2] + mcc[2] + mnc[1] + mnc[0]
    return bytes.fromhex(digits) + rng.randbytes(2)


def invent(count):
    # Tables 9.1.31.1 to 9.1.36.1: pseudo length, message type, elements.
    rng = random.Random(5)
    for i in range(count):
        kind = i % 6
        access = rng.randbytes(3)
        if kind == 0:
            length, body = 21, b"\x19" + invent_list(rng, False) + access
            # The first octet of a Cell Channel Description has two spare bits.
            body = body[:1] + bytes([body[1] & 0xCF]) + body[2:]
        elif kind == 1:
            length, body = 22, b"\x1a" + invent_list(rng, False) + rng.randbytes(1) + access
        elif kind == 2:
            length, body = 21, b"\x02" + invent_list(rng, False) + access
        elif kind == 3:
            length, body = 18, b"\x03" + invent_list(rng, True)
        elif kind == 4:
            area = rng.randbytes(2) + invent_area(rng)
            length, body = 18, b"\x1b" + area + rng.randbytes(6) + access
        else:
            length, body = 12, b"\x1c" + invent_area(rng) + rng.randbytes(2) + access
        yield (bytes([length << 2 | 1, 0x06]) + body).ljust(23, b"\x2b")
    # Every other message type, without content.
    for octet in sorted(set(range(128)) - {0x19, 0x1A, 0x02, 0x03, 0x1B, 0x1C}):
        yield bytes([1 << 2 | 1, 0x06, octet]).ljust(23, b"\x2b")


def capture(blocks):
    """A pcap file: Ethernet, IPv4, UDP, GSMTAP (version 2, Um, BCCH)."""
    out = [struct.pack("<IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, 65535, 1)]
    for block in blocks:
        data = bytes([2, 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]) + block
        data = struct.pack(">HHHH", 4729, 4729, 8 + len(data), 0) + data
        local = bytes([127, 0, 0, 1])
        data = struct.pack(">BBHIBBH", 0x45, 0, 20 + len(data), 0, 64, 17, 0) + local * 2 + data
        data = bytes(12) + b"\x08\x00" + data
        out.append(struct.pack("<IIII", 0, 0, len(data), len(data)) + data)
    return b"".join(out)


def first(pattern, text):
    match = re.search(pattern, text)
    return match and match.group(1)


def ccch(text):
    if "combined with SDCCHs" not in text:
        return "reserved"
    return "combined" if "not combined" not in text else first(r"(\d) basic", text)


def message_type(show, text):
    if "Unknown" in text:
        return "unknown"
    return first(r"System Information Type (\w+)$", text) or show


def dtx(text):
    found = first(r"MSs (may|shall not|shall)", text)
    return found.replace(" ", "_") if found else "reserved"


def arfcns(text):
    # tshark cuts explanations at 239 characters: some 70 channels.
    if len(text) >= 239:
        return "truncated"
    return ",".join(str(n) for n in sorted({int(n) for n in text.split("=")[1].split()}))


def number(show):
    return str(int(show, 0))


# Wireshark's field: our name, and the value from what it shows and explains.
FIELDS = {
    "gsm_a.rr.l2_pseudo_len": ("length", lambda show, text: number(show)),
    "gsm_a.dtap.msg_rr_type": ("type", lambda show, text: message_type(show, text)),
    "gsm_a.bssmap.cell_ci": ("ci", lambda show, text: number(show)),
    "e212.lai.mcc": ("mcc", lambda show, text: first(r"\((\d+)\)$", text).zfill(3)),
    "e212.lai.mnc": ("mnc", lambda show, text: first(r"\((\d+)\)$", text)),
    "gsm_a.lac": ("lac", lambda show, text: number(show)),
    "gsm_a.rr.mscr": ("mscr", lambda show, text: show),
    "gsm_a.rr.att": ("att", lambda show, text: show),
    "gsm_a.rr.bs_ag_blks_res": ("ag_blocks", lambda show, text: show),
    "gsm_a.rr.ccch_conf": ("ccch", lambda show, text: ccch(text)),
    "gsm_a.rr.cbq3": ("cbq3", lambda show, text: show),
    "gsm_a.rr.bs_pa_mfrms": ("pa_mfrms_mod_8", lambda show, text: show),
    "gsm_a.rr.t3212": ("t3212", lambda show, text: show),
    "gsm_a.rr.pwrc": ("pwrc", lambda show, text: show),
    "gsm_a.rr.dtx_bcch": ("dtx", lambda show, text: dtx(text)),
    "gsm_a.rr.radio_link_timeout": ("rlt", lambda show, text: first(r": (\d+)", text)),
    "gsm_a.rr.cell_reselect_hyst": ("hysteresis_steps", lambda show, text: show),
    "gsm_a.rr.ms_txpwr_max_cch": ("txpwr", lambda show, text: show),
    "gsm_a.rr.acs": ("acs", lambda show, text: show),
    "gsm_a.rr.neci": ("neci", lambda show, text: show),
    "gsm_a.rr.rxlev_access_min": ("rxlev", lambda show, text: show),
    "gsm_a.rr.max_retrans": ("retrans", lambda show, text: first(r"Maximum (\d)", text)),
    "gsm_a.rr.tx_integer": ("slots", lambda show, text: first(r": (\d+) slots", text)),
    "gsm_a.rr.cell_barr_access": ("barred", lambda show, text: show),
    "gsm_a.rr.re": ("re", lambda show, text: show),
    "gsm_a.rr.acc": ("acc", lambda show, text: number(show)),
    "gsm_a.rr.ncc_permitted": ("ncc", lambda show, text: number(show)),
    "gsm_a.rr.ext_ind": ("ext", lambda show, text: show),
    "gsm_a.rr.ba_ind": ("ba", lambda show, text: show),
    "gsm_a.rr.multiband_reporting": ("multiband", lambda show, text: show),
    "gsm_a.rr.format_id": ("format", lambda show, text: None if "Unknown" in text
                           else first(r": (.*) \(", text).replace(" ", "_")),
    "gsm_a.rr.arfcn_list": ("arfcns", lambda show, text: arfcns(text)),
}


def decode(blocks):
    with tempfile.NamedTemporaryFile(suffix=".pcap") as f:
        f.write(capture(blocks))
        f.flush()
        command = ["tshark", "-r", f.name, "-T", "pdml"]
        output = subprocess.run(command, check=True, capture_output=True).stdout
    packets = ElementTree.fromstring(output).findall("packet")
    assert len(packets) == len(blocks)
    for block, packet in zip(blocks, packets):
        fields = {}
        for field in packet.iter("field"):
            name, value = FIELDS.get(field.get("name"), (None, None))
            if name and name not in fields:
                text = value(field.get("show"), field.get("showname"))
                if text is not None:
                    fields[name] = text
        if fields.get("type") not in ("1", "2", "2bis", "2ter", "3", "4"):
            # Not parsed: only recognised.
            fields = {k: v for k, v in fields.items() if k in ("length", "type")}
        yield block.hex() + "".join(f" {k}={v}" for k, v in fields.items())


def main():
    if sys.argv[1:2] == ["--invent"]:
        blocks = list(invent(int(sys.argv[2])))
    else:
        found = re.findall(r"\b[0-9a-f]{46}\b", sys.stdin.read())
        blocks = [bytes.fromhex(block) for block in dict.fromkeys(found)]
    print("\n".join(decode(blocks)))


if __name__ == "__main__":
    main()
