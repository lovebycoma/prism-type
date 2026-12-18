#!/usr/bin/env python3
"""Plain sentences from a Wikimedia dump (Wikipedia: CC BY-SA 4.0,
Wikinews: CC BY), one `number<TAB>sentence` line each, which is what
gen-ko-web.py, gen-context.py, and gen-bench.py read.

  curl -sL https://dumps.wikimedia.org/kowiki/latest/kowiki-latest-pages-articles.xml.bz2 \\
    | bzip2 -dc | wiki-sentences.py ko [MAX] > kowiki-sentences.txt

Only running text of articles is kept: no templates, tables, lists,
headings, references, or captions. LANG is ko, ja, or en.
"""

import html
import re
import sys

COMMENT = re.compile(r"<!--.*?-->", re.S)
REF = re.compile(r"<ref[^>]*?/>|<ref.*?</ref>", re.S | re.I)
BLOCK = re.compile(
    r"<(gallery|math|source|syntaxhighlight|code|pre|timeline|score|poem|nowiki)\b.*?</\1>",
    re.S | re.I)
TEMPLATE = re.compile(r"\{\{[^{}]*\}\}")
TABLE = re.compile(r"\{\|[^{}]*?\|\}", re.S)
LINK = re.compile(r"\[\[([^\[\]]*)\]\]")
EXTERNAL = re.compile(r"\[(?:https?:)?//\S+ ?([^\]]*)\]")
URL = re.compile(r"https?://\S+")
TAG = re.compile(r"<[^>]*>")
QUOTES = re.compile(r"'{2,}")
SPACES = re.compile(r"\s+")
LEFT = re.compile(r"[{}\[\]|<>=\x00]|__")
# Parentheses left empty or with only punctuation once templates are gone.
EMPTY = re.compile(r"\s*[(（][\s,;:·、，]*[)）]")
GAP = "\x00"
AFTER_END = re.compile(r"(?<=[.!?。！？])\x00+")
SPLIT = {
    "ko": re.compile(r"(?<=[.!?])\s+"),
    "en": re.compile(r"(?<=[.!?])\s+(?=[A-Z\"'])"),
    "ja": re.compile(r"(?<=[。！？])"),
}
OWN = {
    "ko": re.compile(r"[가-힣]"),
    "ja": re.compile(r"[ぁ-ゖ]"),
    "en": re.compile(r"[a-z]"),
}
END = {"ko": ".!?", "en": ".!?", "ja": "。！？"}
LENGTH = {"ko": (15, 300), "en": (30, 400), "ja": (10, 200)}


def link(m):
    inner = m.group(1)
    target = inner.split("|", 1)[0]
    # File:, 분류:, Category:, ファイル:, and links to other languages.
    if ":" in target and not target.startswith(":") and " " not in target.split(":", 1)[0]:
        return ""
    return inner.rsplit("|", 1)[-1]


def template(m):
    """Wikinews links words with {{w|page|text}}; any other template leaves
    a hole (GAP), and a sentence with a hole in it is dropped."""
    parts = m.group(0)[2:-2].split("|")
    if parts[0].strip().lower() == "w" and len(parts) > 1 and "=" not in parts[-1]:
        return parts[-1]
    return GAP


def strip(text):
    text = html.unescape(text)
    text = COMMENT.sub("", text)
    text = REF.sub("", text)
    text = BLOCK.sub("", text)
    for pattern, to in ((TEMPLATE, template), (TABLE, ""), (LINK, link)):
        while True:
            text, n = pattern.subn(to, text)
            if not n:
                break
    # A note after a sentence's end (a citation) takes nothing from it.
    text = AFTER_END.sub("", text)
    text = EXTERNAL.sub(r"\1", text)
    text = URL.sub("", text)
    text = TAG.sub("", text)
    return QUOTES.sub("", text)


def sentences(text, lang):
    low, high = LENGTH[lang]
    for line in strip(text).split("\n"):
        line = line.strip()
        if not line or line[0] in "=*#:;|!{}":
            continue
        line = SPACES.sub(" ", EMPTY.sub("", line))
        for s in SPLIT[lang].split(line):
            s = s.strip()
            if (low <= len(s) <= high and s[-1] in END[lang] and OWN[lang].search(s)
                    and not LEFT.search(s)):
                yield s


def pages(stream):
    """The wikitext of each article (namespace 0, no redirects)."""
    text, article, redirect = None, False, False
    for line in stream:
        if text is not None:
            end = line.find("</text>")
            if end < 0:
                text.append(line)
                continue
            text.append(line[:end])
            if article and not redirect:
                yield "".join(text)
            text = None
        elif "<ns>" in line:
            article = "<ns>0</ns>" in line
            redirect = False
        elif "<redirect" in line:
            redirect = True
        elif "<text" in line:
            start = line.find(">", line.find("<text")) + 1
            if line.rstrip().endswith("/>"):
                continue
            end = line.find("</text>")
            if end >= 0:
                if article and not redirect:
                    yield line[start:end]
            else:
                text = [line[start:]]


def main():
    if len(sys.argv) < 2 or sys.argv[1] not in SPLIT:
        sys.exit(__doc__)
    lang = sys.argv[1]
    limit = int(sys.argv[2]) if len(sys.argv) > 2 else None
    n = 0
    stream = open(sys.stdin.fileno(), encoding="utf-8", errors="ignore")
    for page in pages(stream):
        for s in sentences(page, lang):
            n += 1
            print(f"{n}\t{s}")
            if limit and n >= limit:
                return


if __name__ == "__main__":
    main()
