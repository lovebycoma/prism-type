#!/usr/bin/env python3
"""Builds data/dict/ja-more.txt: readings of Japanese words that ja.txt lacks,
one a line in hiragana.

- JMdict's words marked as common (あけましておめでとう).
- The words used most in the works Jiten counts (anime, novels, games): forms
  of everyday speech that wordfreq's morphemes have only in pieces.

Usage: gen-ja-more.py JMdict_e.gz JITEN.csv > data/dict/ja-more.txt

JITEN.csv is Jiten's global frequency list (`Word,Form,Rank`).
"""

import csv
import gzip
import os
import re
import sys

MAX_RANK = 50_000
# Two kana are a word by chance too often.
MIN_KANA = 3
DICT = os.path.join(os.path.dirname(__file__), "../data/dict")
KANA = re.compile("[ぁ-ゖー]{%d,}" % MIN_KANA)


def hiragana(text):
    return "".join(chr(ord(c) - 0x60) if "ァ" <= c <= "ヶ" else c for c in text)


def listed(name):
    with open(os.path.join(DICT, name), encoding="utf-8") as lines:
        return {hiragana(line.split()[0]) for line in lines if line.strip() and line[0] != "#"}


def main():
    jmdict, jiten = sys.argv[1:3]
    found = set()
    with gzip.open(jmdict, "rt", encoding="utf-8") as text:
        for reading in re.findall("<r_ele>(.*?)</r_ele>", text.read(), re.S):
            if "<re_pri>" in reading:
                found.add(hiragana(re.search("<reb>(.*?)</reb>", reading)[1]))
    with open(jiten, encoding="utf-8-sig", newline="") as rows:
        for row in csv.DictReader(rows):
            if int(row["Rank"]) <= MAX_RANK:
                found.add(hiragana(row["Form"]))
    found = {word for word in found if KANA.fullmatch(word)}
    print("\n".join(sorted(found - listed("ja.txt") - listed("ja-extra.txt"))))


if __name__ == "__main__":
    main()
