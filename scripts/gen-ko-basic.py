#!/usr/bin/env python3
"""Builds data/dict/ko-basic.txt: Korean words the other lists lack, from two
works of the National Institute of Korean Language, one a line.

- The graded basic vocabulary (국어 기초 어휘 선정 및 어휘 등급화 목록, 2023): no
  counts, only grades. Verbs and adjectives are left out: it names
  them by a dictionary form (가공하다) that text seldom uses.
- Words used MIN_USES times or more in the example sentences of the Basic
  Korean Dictionary (한국어기초사전), everyday words with their endings,
  which the list has none of.

Usage: gen-ko-basic.py LIST.xlsx DICTIONARY_FOLDER > data/dict/ko-basic.txt

DICTIONARY_FOLDER holds the XML files of the dictionary's own download. Nothing
says how often text uses these words, so the detector lets a listed English or
Japanese word typed with the same keys win.
"""

import collections
import glob
import html
import os
import re
import sys
import xml.etree.ElementTree as ET
import zipfile

NS = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
MIN_USES = 5
DICT = os.path.join(os.path.dirname(__file__), "../data/dict")
FEATURE = re.compile(r'<feat att="(\w+)" val="([^"]*)"')
VERBS = {"동사", "형용사", "보조 동사", "보조 형용사", "어미", "접사", "조사"}


def rows(path):
    book = zipfile.ZipFile(path)
    strings = [
        "".join(t.text or "" for t in item.iter(NS + "t"))
        for item in ET.fromstring(book.read("xl/sharedStrings.xml"))
    ]
    for name in sorted(book.namelist()):
        if not name.startswith("xl/worksheets/sheet"):
            continue
        for row in ET.fromstring(book.read(name)).iter(NS + "row"):
            cells = {}
            for cell in row.iter(NS + "c"):
                value = cell.find(NS + "v")
                if value is not None:
                    text = value.text
                    if cell.get("t") == "s":
                        text = strings[int(text)]
                    cells[re.sub(r"\d", "", cell.get("r"))] = text
            yield cells


def examples(folder):
    """How often each word is used in the example sentences."""
    seen = set()
    uses = collections.Counter()
    for path in sorted(glob.glob(os.path.join(folder, "*.xml"))):
        example = False
        with open(path, encoding="utf-8") as lines:
            for line in lines:
                line = line.strip()
                if line in ("<SenseExample>", "</SenseExample>"):
                    example = line == "<SenseExample>"
                    continue
                feature = FEATURE.match(line) if example else None
                if not feature or feature[1] != "example":
                    continue
                text = html.unescape(feature[2]).strip()
                if text in seen:
                    continue
                seen.add(text)
                # Words joined to letters or digits are pieces.
                text = re.sub(r"\S*[A-Za-z0-9]\S*", "", text)
                uses.update(set(re.findall("[가-힣]{2,}", text)))
    return uses


def words(name):
    with open(os.path.join(DICT, name), encoding="utf-8") as lines:
        return [line.split()[0] for line in lines if line.strip() and line[0] != "#"]


def main():
    path, folder = sys.argv[1:3]
    lists = ("ko.txt", "ko-more.txt", "ko-web.txt", "ko-extra.txt")
    known = {word for name in lists for word in words(name)}
    found = set()
    for cells in rows(path):
        word = cells.get("B", "")
        if not re.fullmatch(r"[1-5]등급", cells.get("A", "")):
            continue
        if re.fullmatch("[가-힣]{2,}", word) and not set(cells.get("D", "").split("/")) & VERBS:
            found.add(word)
    uses = examples(folder)
    found.update(word for word, count in uses.items() if count >= MIN_USES)
    print("\n".join(sorted(found - known)))


if __name__ == "__main__":
    main()
