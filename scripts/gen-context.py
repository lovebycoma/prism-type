#!/usr/bin/env python3
"""Builds data/dict/context-ko.txt and context-ja.txt: for keys that are an
English word and a Korean or Japanese word too (sns and 눈, ai and あい),
which words before the cursor point to which reading.

  gen-context.py table ko|ja ambiguous.txt FILE... > context-ko.txt
  gen-context.py cases ko|ja ambiguous.txt FILE... >> cases.tsv
  gen-context.py vectors ko|ja ambiguous.txt cc.LANG.300.vec TABLE > context-ko.txt

FILE is a `*-sentences.txt` of `number<TAB>sentence` lines (Wikipedia and
Wikinews text from `scripts/wiki-sentences.py`, Tatoeba, and the other
sources `data/README.md` lists; nothing under a non-commercial license).
`ambiguous.txt` comes from the `ambiguous` example. One
sentence in ten is kept out of the table; `cases` writes those for
`eval --context`: `lang label english native text`, tab separated.

A table line is `english native prior feature:weight ...`. Weights are log
odds of English against the other word, times four, shrunk by their
uncertainty so that a feature seen once says nothing. Features are the
words `prism_core::context::features` reads from the text; keep the two in
step.

News and web text rarely use technical words (cmd, git), so `vectors` adds
to a table built by `table`: for each pair, the words nearest to each of
the two in fastText's word vectors (https://fasttext.cc/docs/en/crawl-vectors.html,
CC BY-SA 3.0; the text format, of which the first VECTOR_WORDS lines are
read) become features where the table has none, and pairs the sentences
never showed get a line of their own, with the vectors' frequency order
for a prior. This step needs numpy.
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
MAX_FEATURES = 240
# Sentences a feature must share with the word it speaks for.
MIN_SUPPORT = 3
# A word in more sentences than this share says nothing about a topic (에서,
# 대한): it only tells the kinds of text apart that the two words come from.
MAX_RATE = 0.01
# How many standard errors a weight is pulled toward zero.
SHRINK = 1.5
CONTEXT = 40
# Words after the word that count as its context too.
AFTER = 3
# Words of the vector file that are read, most frequent first.
VECTOR_WORDS = 200_000
# The cosine a neighbor needs, how fast its weight grows past that, and the
# most one neighbor weighs: under what leaves a word's own mode, so that it
# takes two.
MIN_COSINE = 0.25
COSINE_SCALE = 30
MAX_VECTOR_WEIGHT = 5
MAX_NEIGHBORS = 150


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


def vector_feature(word):
    """The feature a word of the vector file stands for, if it is one."""
    found = TOKEN.fullmatch(word)
    if not found or (word[0].isascii() and len(word) < 2):
        return None
    if "一" <= word[0] <= "龥" and len(word) > 2:
        return None
    return (features(word) or [None])[0]


def vectors(lang, ambiguous, vec_path, table_path):
    import numpy as np

    words, rows = [], []
    with open(vec_path, encoding="utf-8", errors="ignore") as f:
        next(f)
        for line in f:
            if len(words) >= VECTOR_WORDS:
                break
            parts = line.rstrip().split(" ")
            if len(parts) == 301:
                words.append(parts[0])
                rows.append(np.asarray(parts[1:], dtype=np.float32))
    m = np.vstack(rows)
    # Without the mean and the two strongest directions, which mostly hold
    # frequency, cosines tell related words apart much better.
    m -= m[:50000].mean(0)
    for direction in np.linalg.svd(m[:50000], full_matrices=False)[2][:2]:
        m -= np.outer(m @ direction, direction)
    m /= np.linalg.norm(m, axis=1, keepdims=True) + 1e-9
    rank = {}
    for i, word in enumerate(words):
        rank.setdefault(word, i)
        rank.setdefault(word.lower(), i)
    feats = [vector_feature(w) for w in words]

    def neighbors(i, sign, skip):
        out = {}
        cosine = m @ m[i]
        for j in np.argsort(-cosine)[:300]:
            if cosine[j] < MIN_COSINE or len(out) >= MAX_NEIGHBORS:
                break
            f = feats[j]
            if f is None or f in skip or f in out:
                continue
            weight = round((float(cosine[j]) - MIN_COSINE) * COSINE_SCALE) + 1
            out[f] = sign * min(MAX_VECTOR_WEIGHT, weight)
        return out

    table = {}
    for line in open(table_path, encoding="utf-8"):
        parts = line.split()
        weights = dict((f.rsplit(":", 1)[0], int(f.rsplit(":", 1)[1])) for f in parts[3:])
        table[parts[0]] = (int(parts[2]), weights)
    column = 1 if lang == "ko" else 2
    for line in open(ambiguous, encoding="utf-8"):
        fields = line.split()
        english, native = fields[0], fields[column]
        if native == "-":
            continue
        en, na = rank.get(english), rank.get(native)
        if english in table:
            prior, weights = table[english]
        elif en is not None and na is not None:
            prior = max(-40, min(40, round(4 * math.log((na + 50) / (en + 50)))))
            weights = {}
        else:
            continue
        if en is not None:
            for_english = neighbors(en, 1, {native[:2]})
            for_native = neighbors(na, -1, {english}) if na is not None else {}
            for f, weight in list(for_english.items()) + list(for_native.items()):
                if not (f in for_english and f in for_native):
                    weights.setdefault(f, weight)
        row = " ".join(f"{f}:{w}" for f, w in sorted(weights.items()))
        print(f"{english} {native} {prior} {row}".rstrip())


def main():
    mode, lang, ambiguous = sys.argv[1:4]
    if mode == "vectors":
        vectors(lang, ambiguous, sys.argv[4], sys.argv[5])
        return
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
                        # The words after it speak for it too: the session
                        # reads the word before again once the next is typed.
                        after = [f for t, _ in tokens[i + 1 : i + 1 + AFTER] for f in features(t)]
                        for f in set(before[-CONTEXT:]) | set(after):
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
            if w and support >= MIN_SUPPORT and background[f] <= MAX_RATE * sentences:
                weights.append((f, w, support))
        weights.sort(key=lambda fw: (-abs(fw[1]) * math.log(fw[2]), fw[0]))
        weights = [(f, w) for f, w, _ in weights]
        prior = round(4 * math.log((ne + 1) / (nn + 1)))
        row = " ".join(f"{f}:{w}" for f, w in sorted(weights[:MAX_FEATURES]))
        print(f"{english} {native} {prior} {row}".rstrip())


main()
