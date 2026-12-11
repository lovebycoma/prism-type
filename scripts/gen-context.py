#!/usr/bin/env python3
"""Builds data/dict/context-ko.txt and context-ja.txt: for keys that are an
English word and a Korean or Japanese word too (sns and 눈, ai and あい),
which words before the cursor point to which reading.

  gen-context.py table ko|ja ambiguous.txt FILE... > context-ko.txt
  gen-context.py cases ko|ja ambiguous.txt FILE... >> cases.tsv

FILE is a `*-sentences.txt` of the Leipzig Corpora Collection
(https://wortschatz.uni-leipzig.de, CC BY; no Wikipedia corpora, whose text
is CC BY-SA). `ambiguous.txt` comes from the `ambiguous` example. One
sentence in ten is kept out of the table; `cases` writes those for
`eval --context`: `lang label english native text`, tab separated.

A table line is `english native prior feature:weight ...`. Weights are log
odds of English against the other word, times four, shrunk by their
uncertainty so that a feature seen once says nothing. Features are the
words `prism_core::context::features` reads from the text; keep the two in
step.
"""
import collections
import math
import re
import sys
import zlib

PARTICLES = set(
    "은 는 이 가 을 를 에 의 로 으로 와 과 도 만 에서 에게 한테 께 까지 부터 처럼 보다 랑 이랑"
    " 하고 에서는 에는 에도 으로는 이다 입니다 인".split()
)
TOKEN = re.compile(r"[A-Za-z]+|[가-힣]+|[ァ-ヶー]+|[一-龥]+|[ぁ-ん]+")
# Sentences seen with the English word before its line is worth keeping.
MIN_ENGLISH = 8
MAX_FEATURES = 80
# Sentences a feature must share with the word it speaks for.
MIN_SUPPORT = 3
# How many standard errors a weight is pulled toward zero.
SHRINK = 1.5
CONTEXT = 40


def features(token):
    """The context features of one run of letters."""
    c = token[0]
    if c.isascii():
        return [token.lower()] if len(token) >= 2 else []
    if "가" <= c <= "힣":
        return [token[:2]] if len(token) >= 2 else []
    if "ァ" <= c <= "ー":
        return [token] if len(token) >= 2 else []
    if "一" <= c <= "龥":
        if len(token) <= 2:
            return [token]
        return [token[i : i + 2] for i in range(len(token) - 1)]
    return []


def main():
    mode, lang, ambiguous = sys.argv[1:4]
    column = 1 if lang == "ko" else 2
    native_of = {}
    for line in open(ambiguous, encoding="utf-8"):
        parts = line.split()
        if parts[column] != "-":
            native_of[parts[0]] = parts[column]
    english_of = collections.defaultdict(list)
    for english, native in native_of.items():
        english_of[native].append(english)

    def target(token):
        """The ambiguous word a run of letters is, with its kind."""
        c = token[0]
        if c.isascii():
            return ("en", token.lower()) if token.lower() in native_of else None
        if lang == "ko" and "가" <= c <= "힣":
            for stem in (token, token[:-1], token[:-2], token[:-3]):
                if stem in english_of and (stem == token or token[len(stem) :] in PARTICLES):
                    return ("native", stem)
        if lang == "ja" and "ぁ" <= c <= "ん":
            for n in (4, 3, 2):
                if len(token) >= n and token[:n] in english_of:
                    return ("native", token[:n])
        return None

    seen = collections.defaultdict(collections.Counter)
    total = collections.Counter()
    background = collections.Counter()
    sentences = 0
    cases = collections.Counter()
    for path in sys.argv[4:]:
        for line in open(path, encoding="utf-8"):
            if "\t" not in line:
                continue
            text = line.split("\t", 1)[1].rstrip("\n")
            held_out = zlib.crc32(text.encode()) % 10 == 0
            if held_out != (mode == "cases"):
                continue
            tokens = [(m.group(), m.start()) for m in TOKEN.finditer(text)]
            before = []
            for i, (token, start) in enumerate(tokens):
                hit = target(token)
                # A Latin word next to another is part of an English phrase.
                phrase = token[0].isascii() and (
                    (i > 0 and tokens[i - 1][0][0].isascii())
                    or (i + 1 < len(tokens) and tokens[i + 1][0][0].isascii())
                )
                if hit and not phrase and len(before) >= 2:
                    kind, word = hit
                    if mode == "cases":
                        for english in [word] if kind == "en" else english_of[word]:
                            key = (kind, english)
                            if cases[key] < (60 if kind == "en" else 20):
                                cases[key] += 1
                                native = native_of[english]
                                print(f"{lang}\t{kind}\t{english}\t{native}\t{text[:start].strip()}")
                    else:
                        total[hit] += 1
                        for f in set(before[-CONTEXT:]):
                            seen[hit][f] += 1
                before += features(token)
            if mode == "table":
                sentences += 1
                for f in set(before):
                    background[f] += 1
    if mode == "cases":
        return

    def weight(ce, ne, cn, nn, rate, prior=5.0):
        le = math.log((ce + prior * rate) / (ne + prior))
        ln = math.log((cn + prior * rate) / (nn + prior))
        sd = math.sqrt(1 / (ce + prior * rate) + 1 / (cn + prior * rate))
        d = le - ln
        return math.copysign(max(0.0, abs(d) - SHRINK * sd), d)

    for english in sorted(native_of):
        native = native_of[english]
        ne, nn = total[("en", english)], total[("native", native)]
        if ne < MIN_ENGLISH:
            continue
        ce, cn = seen[("en", english)], seen[("native", native)]
        weights = []
        for f in set(ce) | set(cn):
            w = round(4 * max(-3.0, min(3.0, weight(ce[f], ne, cn[f], nn, background[f] / sentences))))
            # Every word of a sentence is seen once with its target: only a
            # word that comes back says something.
            support = ce[f] if w > 0 else cn[f]
            if w and support >= MIN_SUPPORT:
                weights.append((f, w, support))
        weights.sort(key=lambda fw: (-abs(fw[1]) * math.log(fw[2]), fw[0]))
        weights = [(f, w) for f, w, _ in weights]
        prior = round(4 * math.log((ne + 1) / (nn + 1)))
        row = " ".join(f"{f}:{w}" for f, w in sorted(weights[:MAX_FEATURES]))
        print(f"{english} {native} {prior} {row}".rstrip())


main()
