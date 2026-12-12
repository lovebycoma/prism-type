#!/usr/bin/env python3
"""Lists technical terms that the English word lists lack, from the tags of
Stack Overflow (Tags.xml of the Stack Exchange data dump, CC BY-SA 4.0):

    gen-en-tech.py Tags.xml dict/en.txt dict/en-more.txt dict/en-extra.txt \\
      | cargo run --release -p prism-core --example en-more -- 4 > dict/en-tech.txt

Keeps tags made of four or more lowercase letters, used 50 times or more,
most used first. The `en-more` example then drops those that type Korean or
Japanese in the wrong mode.
"""

import re
import sys

MIN_COUNT = 50


def main():
    tags, *lists = sys.argv[1:]
    known = set()
    for path in lists:
        for line in open(path, encoding="utf-8"):
            line = line.strip()
            if line and not line.startswith("#"):
                known.add(line.split()[0])
    rows = []
    for line in open(tags, encoding="utf-8-sig"):
        m = re.search(r'TagName="([a-z]{4,})" Count="(\d+)"', line)
        if m and int(m.group(2)) >= MIN_COUNT and m.group(1) not in known:
            rows.append((int(m.group(2)), m.group(1)))
    for _, word in sorted(rows, key=lambda r: (-r[0], r[1])):
        print(word)


if __name__ == "__main__":
    main()
