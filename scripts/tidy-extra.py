#!/usr/bin/env python3
"""Tidies data/dict/*-extra.txt: sorts entries (가나다 order for Korean, ABC
for English, gojūon for Japanese readings), drops duplicates, and drops
entries the main word list already ranks within 5000. Comment lines at the
top stay.

Usage: tidy-extra.py [--check]
  --check   change nothing; exit 1 if a file would change (for CI or hooks)

Run it before every commit that touches an extra list.
"""

import os
import sys
import unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
DICT = os.path.join(HERE, "..", "data", "dict")
# The lists each extra file adds to.
MAIN = {
    "en-extra": ["en.txt"],
    "ko-extra": ["ko.txt", "ko-more.txt"],
    "ja-extra": ["ja.txt"],
}


# Hand-kept words rank here (EXTRA_RANK in lexicon.rs). A rarer entry of a
# main list may stay in an extra list, which lifts it to this rank.
EXTRA_RANK = 5000


def common_words_of(path):
    """The words a main list ranks within EXTRA_RANK (one word per line,
    most common first)."""
    with open(path, encoding="utf-8") as f:
        words = [line.split(" ", 1)[0].strip() for line in f if line.strip()]
    return set(words[:EXTRA_RANK])


def tidy(lang):
    path = os.path.join(DICT, f"{lang}.txt")
    with open(path, encoding="utf-8") as f:
        lines = f.read().splitlines()
    header = []
    while lines and lines[0].startswith("#"):
        header.append(lines.pop(0))
    main = set()
    # Only the first list is ranked from the top; a `-more` list ranks last.
    main |= common_words_of(os.path.join(DICT, MAIN[lang][0]))
    entries = []
    seen = set()
    dropped = []
    for line in lines:
        word = unicodedata.normalize("NFC", line.strip())
        if not word or word.startswith("#"):
            continue
        if lang == "en-extra":
            word = word.lower()
        if word in seen:
            dropped.append(f"{word} (twice)")
            continue
        seen.add(word)
        if word in main:
            dropped.append(f"{word} (already common in {MAIN[lang][0]})")
            continue
        entries.append(word)
    entries.sort()
    text = "\n".join(header + entries) + "\n"
    with open(path, encoding="utf-8") as f:
        changed = f.read() != text
    return path, text, changed, dropped


def main():
    check = "--check" in sys.argv[1:]
    dirty = False
    for lang in MAIN:
        path, text, changed, dropped = tidy(lang)
        name = os.path.basename(path)
        for d in dropped:
            print(f"{name}: dropped {d}")
        if not changed:
            continue
        dirty = True
        if check:
            print(f"{name}: not tidy; run scripts/tidy-extra.py")
        else:
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
            print(f"{name}: tidied")
    if check and dirty:
        sys.exit(1)


if __name__ == "__main__":
    main()
