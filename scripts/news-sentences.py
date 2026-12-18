#!/usr/bin/env python3
"""Korean news sentences from two sites whose text may be reused, as
`number<TAB>sentence` lines like wiki-sentences.py writes.

  news-sentences.py voa [MAX_PAGES] > voa-sentences.txt
  news-sentences.py korea-kr [MAX_PAGES] > koreakr-sentences.txt

voa       voakorea.com. "All text, audio and video material produced
          exclusively by the Voice of America is in the public domain."
          Articles that say they draw on a news agency are skipped.
korea-kr  Policy news of korea.kr, only articles that carry the mark of
          KOGL type 1 (공공누리 제1유형: attribution; commercial use and
          changes allowed).

Pages are read from the sites' sitemaps, a few at a time.
"""

import concurrent.futures
import gzip
import html
import itertools
import re
import sys
import time
import urllib.request

AGENT = {"User-Agent": "Mozilla/5.0 (word statistics; one-time read)"}
LOC = re.compile(r"<loc>([^<]+)</loc>")
BLOCK = re.compile(r"<(script|style|figure|table|blockquote)\b.*?</\1>", re.S | re.I)
BREAK = re.compile(r"<(?:br|/p|/div|/li|/h\d)\b[^>]*>", re.I)
TAG = re.compile(r"<[^>]*>")
SPLIT = re.compile(r"(?<=[.!?])\s+")
HANGUL = re.compile(r"[가-힣]")
AGENCY = re.compile(r"참조했습니다|(AP|로이터|AFP|연합뉴스)\s*(통신)?\s*기사")


def get(url):
    for wait in (0, 2, 8):
        time.sleep(wait)
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=AGENT), timeout=30) as r:
                data = r.read()
            return gzip.decompress(data) if url.endswith(".gz") else data
        except Exception:
            continue
    return b""


def text_of(page, start, end):
    i = page.find(start)
    if i < 0:
        return ""
    j = page.find(end, i)
    body = BLOCK.sub(" ", page[i:j if j > 0 else len(page)])
    body = TAG.sub("", BREAK.sub("\n", body[body.find(">") + 1:]))
    return html.unescape(body).replace("\xa0", " ")


def voa():
    index = get("https://www.voakorea.com/sitemap.xml").decode("utf-8", "ignore")
    for sitemap in LOC.findall(index):
        if not sitemap.endswith(".xml.gz"):
            continue
        for url in LOC.findall(get(sitemap).decode("utf-8", "ignore")):
            if "/a/" in url:
                yield url


def voa_text(page):
    text = text_of(page, 'class="wsw"', 'class="media-block-wrap')
    return "" if AGENCY.search(text) else text


def korea_kr():
    for url in LOC.findall(get("https://www.korea.kr/sitemap_policy.xml").decode("utf-8", "ignore")):
        if "policyNewsView" in url:
            yield html.unescape(url)


def korea_kr_text(page):
    if "open_type_01" not in page:
        return ""
    return text_of(page, 'class="view_cont"', 'class="article_footer"')


SOURCES = {"voa": (voa, voa_text), "korea-kr": (korea_kr, korea_kr_text)}


def main():
    if len(sys.argv) < 2 or sys.argv[1] not in SOURCES:
        sys.exit(__doc__)
    urls, text = SOURCES[sys.argv[1]]
    limit = int(sys.argv[2]) if len(sys.argv) > 2 else None
    n = pages = 0

    def read(url):
        time.sleep(0.3)
        return text(get(url).decode("utf-8", "ignore"))

    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        todo = itertools.islice(urls(), limit)
        for body in pool.map(read, todo):
            pages += 1
            if pages % 500 == 0:
                print(pages, "pages", n, "sentences", file=sys.stderr, flush=True)
            for line in body.split("\n"):
                for s in SPLIT.split(" ".join(line.split())):
                    if 15 <= len(s) <= 300 and s[-1] in ".!?" and HANGUL.search(s):
                        n += 1
                        print(f"{n}\t{s}", flush=True)


if __name__ == "__main__":
    main()
