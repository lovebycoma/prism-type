#!/usr/bin/env python3
"""Builds word lists from wordfreq (https://github.com/rspeer/wordfreq).

Usage:
  gen-wordfreq.py words LANG WORDFREQ_DATA LIMIT > list.txt
      `word count` lines, most frequent first: data/dict/en.txt directly, and
      the input of gen-ja-dict.py for data/dict/ja.txt. Counts are per
      billion words.
  gen-wordfreq.py ko-more WORDFREQ_DATA data/dict/ko.txt > data/dict/ko-more.txt
      Korean words that ko.txt lacks, ranked after all of ko.txt.

WORDFREQ_DATA is large_en, large_ja, or small_ko .msgpack.gz from the wordfreq
wheel (wordfreq/data). Only the standard library is used.

wordfreq splits Korean into morphemes, while ko.txt holds whole words between
spaces, which conversion needs, so ko.txt stays and only adds words. Stems (받)
and endings (는데) are left out (see korean_word).
"""

import gzip
import re
import struct
import sys

# Particles that don't double as verb endings (은 in 붉은, 을 in 먹을).
PARTICLES = ("가", "를", "도", "에", "의", "와", "과", "만", "에서", "에게", "처럼",
             "보다", "까지", "부터", "랑", "이랑", "이나", "들", "으로")
# Korean words rarer than this (per word of text) are left out.
KO_MIN_FREQ = 1e-6
WORD = {
    "en": re.compile(r"^[a-z]+$"),
    "ko": re.compile(r"^[가-힣]+$"),
    "ja": re.compile(r"^[ぁ-ゖァ-ヺー一-龯々]+$"),
}


def unpack(data):
    """Decodes the msgpack subset wordfreq uses: maps, arrays, strings, ints."""
    pos = 0

    def read():
        nonlocal pos
        b = data[pos]
        pos += 1
        if b <= 0x7F:
            return b
        if 0x80 <= b <= 0x8F:
            return {read(): read() for _ in range(b & 0x0F)}
        if 0x90 <= b <= 0x9F:
            return [read() for _ in range(b & 0x0F)]
        if 0xA0 <= b <= 0xBF:
            return text(b & 0x1F)
        sizes = {0xD9: ">B", 0xDA: ">H", 0xDB: ">I", 0xDC: ">H", 0xDD: ">I",
                 0xDE: ">H", 0xDF: ">I", 0xCC: ">B", 0xCD: ">H", 0xCE: ">I"}
        if b in sizes:
            fmt = sizes[b]
            (n,) = struct.unpack_from(fmt, data, pos)
            pos += struct.calcsize(fmt)
            if b in (0xD9, 0xDA, 0xDB):
                return text(n)
            if b in (0xDC, 0xDD):
                return [read() for _ in range(n)]
            if b in (0xDE, 0xDF):
                return {read(): read() for _ in range(n)}
            return n
        if b == 0xC0:
            return None
        if b in (0xC2, 0xC3):
            return b == 0xC3
        raise ValueError(f"unsupported msgpack byte {b:#x} at {pos - 1}")

    def text(n):
        nonlocal pos
        s = data[pos:pos + n].decode("utf-8")
        pos += n
        return s

    return read()


_starts = None
_inner = None


def korean_word(token, main):
    """True when a morpheme from wordfreq reads as a word of its own: main-list
    words follow it with particles, or hardly use it at all (a new word such
    as 밈). Stems (받) and endings (는데) sit inside many main-list words."""
    global _starts, _inner
    if _starts is None:
        _starts, _inner = {}, {}
        for w in main:
            for a in range(len(w)):
                for b in range(a + 1, min(len(w), a + 5) + 1):
                    if a == 0:
                        if b < len(w):
                            _starts.setdefault(w[:b], []).append(w[b:])
                    else:
                        _inner[w[a:b]] = _inner.get(w[a:b], 0) + 1
    # Endings and tense markers (으므로, 였으며).
    if token[0] in "으였었았겠셨":
        return False
    rests = _starts.get(token, [])
    with_particle = sum(1 for r in rests if r in PARTICLES)
    other = len(rests) - with_particle
    inner = _inner.get(token, 0)
    if with_particle:
        return with_particle * 2 >= other and inner < 20 * with_particle
    # Without that evidence, one syllable is too often a stem (붉, 앓); such
    # words go in ko-extra.txt by hand.
    return len(token) >= 2 and other == 0 and inner <= 2


def load(path):
    with gzip.open(path) as f:
        packed = unpack(f.read())
    header, bins = packed[0], packed[1:]
    assert header.get("format") == "cB", header
    # Bin i holds words with frequency 10 ** (-i / 100).
    for i, bin_words in enumerate(bins):
        for w in bin_words:
            yield 10 ** (-i / 100), w


def words(lang, path, limit):
    count = 0
    for freq, w in load(path):
        if WORD[lang].match(w):
            print(f"{w} {max(1, round(freq * 1e9))}")
            count += 1
            if count >= limit:
                break


def ko_more(path, main_path):
    with open(main_path, encoding="utf-8") as f:
        main = {line.split(" ", 1)[0] for line in f}
    seen = set()
    for freq, w in load(path):
        if freq < KO_MIN_FREQ:
            break
        if WORD["ko"].match(w) and w not in main and w not in seen and korean_word(w, main):
            seen.add(w)
            print(f"{w} {len(main)}")


def main():
    if sys.argv[1] == "words":
        words(sys.argv[2], sys.argv[3], int(sys.argv[4]))
    elif sys.argv[1] == "ko-more":
        ko_more(sys.argv[2], sys.argv[3])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
