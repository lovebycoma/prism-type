# Data

`dict/en.txt`, `dict/ko.txt`, and `dict/ja.txt` hold `word count` lines, most
frequent first. `ja.txt` lists hiragana readings. They are compiled into the
binaries.

`en.txt` and `ja.txt` come from [wordfreq](https://github.com/rspeer/wordfreq)
3.1.1 (Wikipedia, subtitles, web text, Twitter, Reddit, and more, through
about 2021); counts are per billion words. `ja.txt` maps wordfreq's words to
readings with the open source mozc dictionary:

```sh
curl -sLO https://files.pythonhosted.org/packages/24/61/62835c475d69872d30689f284497853fe33fe1d6dd18f57346d13305861d/wordfreq-3.1.1-py3-none-any.whl
unzip -q wordfreq-3.1.1-py3-none-any.whl 'wordfreq/data/*'
mkdir mozc && for i in 00 01 02 03 04 05 06 07 08 09; do
  curl -sL -o mozc/dictionary$i.txt \
    https://raw.githubusercontent.com/google/mozc/master/src/data/dictionary_oss/dictionary$i.txt
done
python3 ../scripts/gen-wordfreq.py words en wordfreq/data/large_en.msgpack.gz 50000 > dict/en.txt
python3 ../scripts/gen-wordfreq.py words ja wordfreq/data/large_ja.msgpack.gz 80000 > ja-words.txt
python3 ../scripts/gen-ja-dict.py ja-words.txt mozc > dict/ja.txt
```

`dict/en-more.txt` holds the rest of wordfreq's English list (about 200,000 words: names, brands, technical terms), one word per line, ranked after `en.txt`. These words count once a word is complete, never mid-word. The filter leaves out Korean typed in the wrong mode, romaji of Japanese words, and words of four letters or fewer:

```sh
python3 ../scripts/gen-wordfreq.py words en wordfreq/data/large_en.msgpack.gz 1000000 | tail -n +50001 | cut -d' ' -f1 \
  | cargo run --release -p prism-core --example en-more > dict/en-more.txt
```

`ko.txt` comes from FrequencyWords, because conversion compares whole words
between spaces (밥을, 내가) and wordfreq counts Korean morphemes (밥, 을):

```sh
curl -sLO https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018/ko/ko_full.txt
LC_ALL=C.UTF-8 awk '$1 ~ /^[가-힣]+$/ {print $1" "$2}' ko_full.txt | head -100000 > dict/ko.txt
```

`dict/ko-more.txt` adds Korean words from wordfreq that `ko.txt` lacks (카톡,
구독), leaving out stems and endings:

```sh
python3 ../scripts/gen-wordfreq.py ko-more wordfreq/data/small_ko.msgpack.gz dict/ko.txt > dict/ko-more.txt
```

`dict/en-tech.txt` adds technical terms the English lists lack (webp, zstd, xlsx): tags of Stack Overflow made of four or more lowercase letters and used 50 times or more, most used first, from `Tags.xml` of the Stack Exchange data dump (https://archive.org/details/stackexchange). They rank last and count once a word is complete; a Korean particle may follow one of four letters or more. The same filter as for `en-more.txt` leaves out Korean typed in the wrong mode and romaji of Japanese words:

```sh
python3 ../scripts/gen-en-tech.py Tags.xml dict/en.txt dict/en-more.txt dict/en-extra.txt \
  | cargo run --release -p prism-core --example en-more -- 4 > dict/en-tech.txt
```

`dict/ko-web.txt` adds the Korean words of web and news text that both lack (밝혔다, 맘, 뫼비우스), with their counts in eight Leipzig corpora (the Korean ones listed below). Words seen under 100 times are scarce: common English typed with the same keys beats them (flavor, not 림팩), and a scarce word with a particle is left out, since the detector reads it from its stem. One sentence in ten stays out of the counts; `heldout` prints those for `eval --text`:

```sh
python3 ../scripts/gen-ko-web.py list dict/ko.txt dict/ko-more.txt kor*/*-sentences.txt > dict/ko-web.txt
python3 ../scripts/gen-ko-web.py heldout kor*/*-sentences.txt > ko-heldout.txt
cargo run --release -p prism-core --example eval -- --text ko-heldout.txt 3000
```

`dict/en-extra.txt`, `dict/ko-extra.txt`, and `dict/ja-extra.txt` are kept by
hand for brand names, technical terms, and slang (밈) the other lists lack
(or, for English, that `en-more.txt` has but should rank as common words);
Japanese entries are hiragana readings. Run the eval with `--dict 100000`
after changing any list, and leave out words that cost more than they fix. Korean entries may mix in letters or jamo (`T야`, `ㄹㅇㅋㅋ`); those match as whole phrases, in any mode. Run `make tidy` before committing: it sorts the lists, drops duplicates, and drops words the main lists already have.

`dict/context-ko.txt` and `dict/context-ja.txt` tell apart keys that are an English word and a Korean or Japanese word too (sns and 눈, ai and あい) by the text before the cursor: `english native prior feature:weight ...` lines, built from sentence files of the [Leipzig Corpora Collection](https://wortschatz.uni-leipzig.de) (web and news corpora; not the Wikipedia ones, whose text is CC BY-SA):

```sh
(cut -d' ' -f1 dict/en.txt; grep -v '^#' dict/en-extra.txt | cut -d' ' -f1; cat dict/en-more.txt) \
  | cargo run --release -p prism-core --example ambiguous > ambiguous.txt
for c in kor-kr_web_2015_1M kor-kr_web_2020_1M kor_news_2007_1M kor_news_2019_1M kor_news_2020_1M kor_news_2022_1M kor_newscrawl_2015_1M kor_newscrawl_2016_1M \
    jpn-jp_web_2020_1M jpn_news_2011_1M jpn_newscrawl_2015_1M jpn_newscrawl_2016_1M jpn_newscrawl_2018_1M jpn_newscrawl_2019_1M; do
  curl -sL https://downloads.wortschatz-leipzig.de/corpora/$c.tar.gz | tar xz --wildcards '*-sentences.txt'
done
python3 ../scripts/gen-context.py table ko ambiguous.txt kor*/*-sentences.txt > corpus-ko.txt
python3 ../scripts/gen-context.py table ja ambiguous.txt jpn*/*-sentences.txt > corpus-ja.txt
for l in ko ja; do
  curl -sL https://dl.fbaipublicfiles.com/fasttext/vectors-crawl/cc.$l.300.vec.gz | gunzip | head -400001 > cc.$l.vec
  python3 ../scripts/gen-context.py vectors $l ambiguous.txt cc.$l.vec corpus-$l.txt > dict/context-$l.txt
done
(python3 ../scripts/gen-context.py cases ko ambiguous.txt kor*/*-sentences.txt
 python3 ../scripts/gen-context.py cases ja ambiguous.txt jpn*/*-sentences.txt) > cases.tsv
cargo run --release -p prism-core --example eval -- --context cases.tsv
```

The `vectors` step (needs numpy) adds what news and web text rarely show: for each pair, the words nearest to each of the two in [fastText's word vectors](https://fasttext.cc/docs/en/crawl-vectors.html) (CC BY-SA 3.0) become features (cmd: bash, prompt, 명령), and pairs the sentences never showed get a line. `CONTEXT_KO=FILE` and `CONTEXT_JA=FILE` make the eval use another table, to compare settings without a rebuild. One sentence in ten is kept out of the tables and becomes the test cases. Rebuild the tables when a word list changes, since the pairs come from the lists.

The benchmark of `eval --mixed` is real sentences with everything in them, mixed scripts, digits, and punctuation included: the tenth of each Leipzig file that the lists and tables above leave out, by what a sentence holds (English, Korean, Korean with English words, Japanese, Japanese with English words). Nothing of it is kept in the repository:

```sh
for c in eng_news_2020_1M eng-com_web-public_2018_1M kor-kr_web_2020_1M kor_news_2022_1M jpn-jp_web_2020_1M jpn_news_2011_1M; do
  curl -sL https://downloads.wortschatz-leipzig.de/corpora/$c.tar.gz | tar xz --wildcards '*-sentences.txt'
done
python3 ../scripts/gen-bench.py en eng*/*-sentences.txt > bench-en.txt
for k in ko ko-mixed; do python3 ../scripts/gen-bench.py $k kor*/*-sentences.txt > bench-$k.txt; done
for k in ja ja-mixed; do python3 ../scripts/gen-bench.py $k jpn*/*-sentences.txt > bench-$k.txt; done
for k in en ko ko-mixed ja ja-mixed; do cargo run --release -p prism-core --example eval -- --mixed bench-$k.txt 3000; done
```

See `LICENSE` in this directory for the data licenses.
