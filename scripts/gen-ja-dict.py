#!/usr/bin/env python3
"""Builds data/dict/ja.txt: hiragana readings with counts, most frequent first.

Usage: gen-ja-dict.py ja_50k.txt MOZC_DICTIONARY_DIR > data/dict/ja.txt

ja_50k.txt is FrequencyWords (content/2016/ja). Its entries are surface forms,
so each one is mapped to its most likely reading with the open source mozc
dictionary (src/data/dictionary_oss/dictionary*.txt).
"""

import glob
import os
import re
import sys
from collections import defaultdict

HIRAGANA = re.compile(r"^[ぁ-ゖー]+$")
KANA = re.compile(r"^[ぁ-ゖァ-ヺー]+$")


def to_hiragana(text):
    return "".join(
        chr(ord(c) - 0x60) if "ァ" <= c <= "ヶ" else c for c in text
    )


def main():
    freq_path, mozc_dir = sys.argv[1], sys.argv[2]
    best = {}
    for path in sorted(glob.glob(os.path.join(mozc_dir, "dictionary*.txt"))):
        with open(path, encoding="utf-8") as f:
            for line in f:
                parts = line.rstrip("\n").split("\t")
                if len(parts) != 5:
                    continue
                reading, _, _, cost, surface = parts
                cost = int(cost)
                if surface not in best or cost < best[surface][1]:
                    best[surface] = (reading, cost)

    counts = defaultdict(int)
    with open(freq_path, encoding="utf-8") as f:
        for line in f:
            parts = line.split()
            if len(parts) != 2:
                continue
            surface, count = parts[0], int(parts[1])
            if KANA.match(surface):
                reading = to_hiragana(surface)
            elif surface in best:
                reading = best[surface][0]
            else:
                continue
            if HIRAGANA.match(reading):
                counts[reading] += count

    for reading, count in sorted(counts.items(), key=lambda kv: (-kv[1], kv[0])):
        print(f"{reading} {count}")


if __name__ == "__main__":
    main()
