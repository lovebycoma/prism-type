#!/usr/bin/env python3
"""Builds data/dict/ko-web.txt: Korean words of web and news text that
ko.txt and ko-more.txt lack, as `word count` lines, most frequent first,
with a `c` after the count for words that only files named `*comments*`
supply.

Usage:
  gen-ko-web.py list data/dict/ko.txt data/dict/ko-more.txt SENTENCES... > data/dict/ko-web.txt
  gen-ko-web.py heldout SENTENCES... > heldout.txt

SENTENCES are `*-sentences.txt` files of `number<TAB>sentence` lines: Wikipedia and
Wikinews text (`scripts/wiki-sentences.py`), Tatoeba, and the other sources
`data/README.md` lists, none under a non-commercial license. One sentence in ten is left out
of the counts; `heldout` prints those, for `eval --text`.

A word followed by a particle that fits it is left out when it is scarce
(under SCARCE uses): the detector reads such a word from its stem. Keep
SCARCE in step with KO_SCARCE_COUNT in lexicon.rs.
"""

import collections
import os
import re
import sys
import zlib

MIN_COUNT = 27
# One syllable alone is often a piece of a name or a typo.
MIN_SYLLABLE_COUNT = 150
SCARCE = 100
WORD = re.compile(r"(?<![0-9A-Za-z가-힣\-])[가-힣]+(?![0-9A-Za-z가-힣\-])")
DETECT = os.path.join(os.path.dirname(__file__), "../crates/prism-core/src/detect.rs")


def sentences(paths, held):
    for path in paths:
        with open(path, encoding="utf-8", errors="ignore") as f:
            for line in f:
                s = line.split("\t", 1)[-1].strip()
                if (zlib.crc32(s.encode()) % 10 == 0) == held:
                    yield s


def particles():
    """The detector's particle list, so both agree on what a stem takes."""
    src = open(DETECT, encoding="utf-8").read()
    block = src[src.index("const PARTICLES: &[&str] = &["):]
    return re.findall(r'"([가-힣]+)"', block[:block.index("];")])


def fits(last, particle):
    """particle_fits in detect.rs."""
    final = (ord(last) - 0xAC00) % 28
    if particle in ("이", "을", "은", "과", "이랑", "이나", "이다", "이야", "이고", "이네", "이죠"):
        return final != 0
    if particle in ("가", "를", "는", "와", "랑", "나", "야", "네", "죠"):
        return final == 0
    if particle in ("으로", "으로는", "으로도"):
        return final not in (0, 8)
    if particle in ("로", "로는", "로도"):
        return final in (0, 8)
    return True


def main():
    if sys.argv[1] == "heldout":
        for s in sentences(sys.argv[2:], True):
            print(s)
        return
    have = set()
    for path in sys.argv[2:4]:
        have.update(l.split()[0] for l in open(path, encoding="utf-8") if l.strip())
    # Words that only comment files supply are marked: they convert like
    # any word, but word suggestions leave them out.
    counts, prose = collections.Counter(), collections.Counter()
    for path in sys.argv[4:]:
        into = collections.Counter()
        for s in sentences([path], False):
            into.update(WORD.findall(s))
        counts.update(into)
        if "comments" not in os.path.basename(path):
            prose.update(into)
    rows = [(w, n) for w, n in counts.most_common()
            if n >= MIN_COUNT and w not in have and (len(w) > 1 or n >= MIN_SYLLABLE_COUNT)]
    known = have | {w for w, _ in rows}
    tails = particles()

    def derived(word):
        return any(len(word) - len(p) >= 2 and word.endswith(p) and word[:-len(p)] in known
                   and fits(word[-len(p) - 1], p) for p in tails)

    for word, n in rows:
        if n >= SCARCE or not derived(word):
            print(word, n, *(["c"] if prose[word] < MIN_COUNT else []))


if __name__ == "__main__":
    main()
