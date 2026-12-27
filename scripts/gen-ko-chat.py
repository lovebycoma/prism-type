#!/usr/bin/env python3
"""Builds data/dict/ko-chat.txt: chat written in initial consonants (ㄱㅅ,
ㅇㅈ, ㅎㄷㄷ) that people type more often than the letters on the same 두벌식
keys (rt, dw, gee), as `jamo count` lines, most used first.

Usage: gen-ko-chat.py SENTENCES... > data/dict/ko-chat.txt

SENTENCES are `number<TAB>sentence` files of reviews and comments (see
data/README.md). Encyclopedia text says nothing about chat.
"""

import collections
import re
import sys

MIN_COUNT = 10
KEYS = dict(zip("ㅂㅈㄷㄱㅅㅁㄴㅇㄹㅎㅋㅌㅊㅍㅃㅉㄸㄲㅆ", "qwertasdfgzxcvQWERT"))
JAMO = re.compile(r"(?<![ㄱ-ㅎㅏ-ㅣ])[ㄱ-ㅎ]{2,4}(?![ㄱ-ㅎㅏ-ㅣ])")
LETTERS = re.compile(r"(?<![A-Za-z])[A-Za-z]{2,4}(?![A-Za-z])")


def main():
    chat, exact, small = (collections.Counter() for _ in range(3))
    for path in sys.argv[1:]:
        with open(path, encoding="utf-8", errors="replace") as lines:
            for line in lines:
                sentence = line.split("\t", 1)[-1]
                chat.update(JAMO.findall(sentence))
                for word in LETTERS.findall(sentence):
                    exact[word] += 1
                    small[word.lower()] += 1
    for jamo, count in sorted(chat.items(), key=lambda c: (-c[1], c[0])):
        if count < MIN_COUNT or any(j not in KEYS for j in jamo):
            continue
        keys = "".join(KEYS[j] for j in jamo)
        # Shift on every key may be a word in capitals; otherwise any case
        # of the letters counts.
        letters = exact[keys] if keys.isupper() else small[keys.lower()]
        if count > letters:
            print(jamo, count)


if __name__ == "__main__":
    main()
