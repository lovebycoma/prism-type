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

The sentence files these scripts read are `number<TAB>sentence` lines, kept outside the repository. None of the sources has a non-commercial license (the Leipzig Corpora Collection, used up to 0.3.6, is CC BY-NC and is no longer used):

```sh
w() { curl -sL https://dumps.wikimedia.org/$1/latest/$1-latest-pages-articles.xml.bz2 | bzip2 -dc | python3 ../scripts/wiki-sentences.py $2 $3 > $1-sentences.txt; }
w kowiki ko; w jawiki ja 9000000              # Wikipedia, CC BY-SA 4.0
w kowikinews ko; w jawikinews ja; w enwikinews en   # Wikinews, CC BY
for l in kor jpn eng; do                      # Tatoeba, CC BY 2.0 FR
  curl -sL https://downloads.tatoeba.org/exports/per_language/$l/${l}_sentences.tsv.bz2 | bzip2 -dc | cut -f1,3 > tatoeba-$l-sentences.txt
done
# NSMC, Naver movie reviews, CC0 1.0
curl -sL https://raw.githubusercontent.com/e9t/nsmc/master/ratings.txt | tail -n +2 | cut -f1,2 > nsmc-sentences.txt
# Global Voices, CC BY 3.0 (OPUS)
curl -sL https://object.pouta.csc.fi/OPUS-GlobalVoices/v2018q4/mono/ko.txt.gz | gunzip | awk '{print NR "\t" $0}' > globalvoices-ko-sentences.txt
curl -sL https://object.pouta.csc.fi/OPUS-GlobalVoices/v2018q4/mono/jp.txt.gz | gunzip | awk '{print NR "\t" $0}' > globalvoices-ja-sentences.txt
# VOA Korean (public domain) and korea.kr policy news (KOGL type 1); slow, a few pages at a time
python3 ../scripts/news-sentences.py voa 4500 > voa-sentences.txt
python3 ../scripts/news-sentences.py korea-kr > koreakr-sentences.txt
# KLUE, CC BY-SA 4.0: the titles of ynat-v1.1_train.json and the news contexts of klue-mrc-v1.1_train.json,
# split into sentences, as klue-ynat-sentences.txt and klue-mrc-sentences.txt
# News comments of the Korean hate speech dataset (the unlabeled ones), CC BY-SA 4.0
for i in 1 2 3 4 5; do curl -sL https://raw.githubusercontent.com/kocohub/korean-hate-speech/master/unlabeled/unlabeled_comments_$i.txt; done | awk '{print NR "\t" $0}' > comments-sentences.txt
```

`dict/ko-web.txt` adds the Korean words of encyclopedia, news, review, and comment text that both lack (밝혔다, 맘, 뫼비우스), with their counts in the Korean files above, kept from 27 uses. Words seen under 100 times are scarce: common English typed with the same keys beats them (flavor, not 림팩), and a scarce word with a particle is left out, since the detector reads it from its stem. A `c` after the count marks a word that only the comments supply: it converts like any word, but word suggestions don't count it as a dictionary word. One sentence in ten stays out of the counts; `heldout` prints those for `eval --text`:

```sh
KO="kowiki-sentences.txt kowikinews-sentences.txt tatoeba-kor-sentences.txt nsmc-sentences.txt voa-sentences.txt koreakr-sentences.txt klue-ynat-sentences.txt klue-mrc-sentences.txt globalvoices-ko-sentences.txt comments-sentences.txt"
JA="jawiki-sentences.txt jawikinews-sentences.txt tatoeba-jpn-sentences.txt globalvoices-ja-sentences.txt"
python3 ../scripts/gen-ko-web.py list dict/ko.txt dict/ko-more.txt $KO > dict/ko-web.txt
python3 ../scripts/gen-ko-web.py heldout $KO > ko-heldout.txt
cargo run --release -p prism-core --example eval -- --text ko-heldout.txt 3000
```

`dict/ko-chat.txt` lists chat in initial consonants (ㄱㅅ, ㅇㅈ, ㅎㄷㄷ) that people type more often than the letters on the same 두벌식 keys, counted in the movie reviews and the news comments:

```sh
python3 ../scripts/gen-ko-chat.py nsmc-sentences.txt comments-sentences.txt > dict/ko-chat.txt
```

`dict/ko-basic.txt` adds Korean words those lists lack from two works of the National Institute of Korean Language: its graded basic vocabulary (국어 기초 어휘 선정 및 어휘 등급화 목록, 2023; save `국어 기초 어휘 선정 및 어휘 등급화 목록 전체.xlsx` from [its page](https://www.korean.go.kr/front/reportData/reportDataView.do?mn_id=45&report_seq=1160) as `LIST.xlsx`) and the example sentences of the [Basic Korean Dictionary](https://krdict.korean.go.kr) (한국어기초사전). `dict/ja-more.txt` adds the readings of Japanese words `ja.txt` lacks: common words of JMdict, and the words used most in Jiten's global frequency list. Neither says how often ordinary text uses a word, so these words rank last, count once complete, and give way to a listed word of another language on the same keys:

```sh
git clone --depth 1 https://github.com/spellcheck-ko/korean-dict-nikl
python3 ../scripts/gen-ko-basic.py LIST.xlsx korean-dict-nikl/krdict > dict/ko-basic.txt
curl -sLO http://ftp.edrdg.org/pub/Nihongo/JMdict_e.gz
curl -sL -o jiten.csv 'https://api.jiten.moe/api/frequency-list/download?downloadType=csv'
python3 ../scripts/gen-ja-more.py JMdict_e.gz jiten.csv > dict/ja-more.txt
```

`dict/en-extra.txt`, `dict/ko-extra.txt`, and `dict/ja-extra.txt` are kept by
hand for brand names, technical terms, and slang (밈) the other lists lack
(or, for English, that `en-more.txt` has but should rank as common words);
Japanese entries are hiragana readings. Run the eval with `--dict 100000`
after changing any list, and leave out words that cost more than they fix. Korean entries may mix in letters or jamo (`T야`, `ㄹㅇㅋㅋ`); those match as whole phrases, in any mode. Run `make tidy` before committing: it sorts the lists, drops duplicates, and drops words the main lists already have.

`dict/context-ko.txt` and `dict/context-ja.txt` tell apart keys that are an English word and a Korean or Japanese word too (sns and 눈, ai and あい) by the text before the cursor: `english native prior feature:weight ...` lines, built from the sentence files above. The words before a word and the three after it are its context (the session reads the word before again once the next is typed), and words in more than one sentence in a hundred are left out, since they only tell the kinds of text apart:

```sh
(cut -d' ' -f1 dict/en.txt; grep -v '^#' dict/en-extra.txt | cut -d' ' -f1; cat dict/en-more.txt) \
  | cargo run --release -p prism-core --example ambiguous > ambiguous.txt
python3 ../scripts/gen-context.py table ko ambiguous.txt $KO > corpus-ko.txt
python3 ../scripts/gen-context.py table ja ambiguous.txt $JA > corpus-ja.txt
for l in ko ja; do
  curl -sL https://dl.fbaipublicfiles.com/fasttext/vectors-crawl/cc.$l.300.vec.gz | gunzip | head -400001 > cc.$l.vec
  python3 ../scripts/gen-context.py vectors $l ambiguous.txt cc.$l.vec corpus-$l.txt > dict/context-$l.txt
done
(python3 ../scripts/gen-context.py cases ko ambiguous.txt $KO
 python3 ../scripts/gen-context.py cases ja ambiguous.txt $JA) > cases.tsv
cargo run --release -p prism-core --example eval -- --context cases.tsv
```

The `vectors` step (needs numpy) adds what news and web text rarely show: for each pair, the words nearest to each of the two in [fastText's word vectors](https://fasttext.cc/docs/en/crawl-vectors.html) (CC BY-SA 3.0) become features (cmd: bash, prompt, 명령), and pairs the sentences never showed get a line. `CONTEXT_KO=FILE` and `CONTEXT_JA=FILE` make the eval use another table, to compare settings without a rebuild. One sentence in ten is kept out of the tables and becomes the test cases. Rebuild the tables when a word list changes, since the pairs come from the lists.

The benchmark of `eval --mixed` is real sentences with everything in them, mixed scripts, digits, and punctuation included: the tenth of each sentence file that the lists and tables above leave out, by what a sentence holds (English, Korean, Korean with English words, Japanese, Japanese with English words), and the reviews and comments apart as chat. Nothing of it is kept in the repository:

```sh
g() { python3 ../scripts/gen-bench.py "$@"; }
g en enwikinews-sentences.txt tatoeba-eng-sentences.txt > bench-en.txt
g ko kowiki-sentences.txt kowikinews-sentences.txt tatoeba-kor-sentences.txt > bench-ko.txt
g ko-mixed kowiki-sentences.txt kowikinews-sentences.txt > bench-ko-mixed.txt
(g ko nsmc-sentences.txt comments-sentences.txt; g ko-mixed nsmc-sentences.txt comments-sentences.txt) > bench-ko-chat.txt
NEWS="voa-sentences.txt koreakr-sentences.txt klue-ynat-sentences.txt klue-mrc-sentences.txt globalvoices-ko-sentences.txt"
(g ko $NEWS; g ko-mixed $NEWS) > bench-ko-news.txt
g ja $JA > bench-ja.txt
g ja-mixed $JA > bench-ja-mixed.txt
for k in en ko ko-mixed ko-chat ko-news ja ja-mixed; do cargo run --release -p prism-core --example eval -- --mixed bench-$k.txt 3000; done
```

See `LICENSE` in this directory for the data licenses.
