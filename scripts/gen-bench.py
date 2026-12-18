#!/usr/bin/env python3
"""Real sentences for `eval --mixed`: text as people write it, mixed scripts
and punctuation included.

  gen-bench.py KIND SENTENCES... > bench-KIND.txt

SENTENCES are `*-sentences.txt` files of `number<TAB>sentence` lines: Wikipedia and
Wikinews text (`scripts/wiki-sentences.py`), Tatoeba, and the other sources
`data/README.md` lists, none under a non-commercial license. Only the one sentence in ten
that gen-ko-web.py and gen-context.py leave out of their counts is printed,
so the benchmark never tests on text the lists and tables were built from.

KIND is what a sentence holds:
  en        English alone
  ko        Korean alone
  ko-mixed  Korean with English words in it
  ja        Japanese alone
  ja-mixed  Japanese with English words in it
"""

import re
import sys
import zlib

HANGUL = re.compile(r"[가-힣]")
JAMO = re.compile(r"[ㄱ-ㅣ]")
KANA = re.compile(r"[ぁ-ゖァ-ヺ]")
HAN = re.compile(r"[一-鿿]")
LATIN_WORD = re.compile(r"[A-Za-z]{2,}")
# What a keyboard types without help, besides the scripts above.
TYPABLE = re.compile(r"[\x20-\x7e가-힣ぁ-ゖァ-ヺ一-鿿、。「」ー・]*")


def kind(s):
    ko, ja = bool(HANGUL.search(s)), bool(KANA.search(s))
    han, latin = bool(HAN.search(s)), bool(LATIN_WORD.search(s))
    if JAMO.search(s) or not TYPABLE.fullmatch(s) or (ko and (ja or han)):
        return None
    if ko:
        return "ko-mixed" if latin else "ko"
    if ja:
        return "ja-mixed" if latin else "ja"
    if han:
        return None
    return "en" if latin else None


def main():
    if len(sys.argv) < 3 or sys.argv[1] not in ("en", "ko", "ko-mixed", "ja", "ja-mixed"):
        sys.exit(__doc__)
    want = sys.argv[1]
    for path in sys.argv[2:]:
        with open(path, encoding="utf-8") as f:
            for line in f:
                s = line.rstrip("\n").split("\t", 1)[-1].strip()
                if zlib.crc32(s.encode()) % 10 == 0 and kind(s) == want:
                    print(s)


if __name__ == "__main__":
    main()
