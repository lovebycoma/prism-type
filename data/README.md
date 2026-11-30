# Data

`dict/en.txt`, `dict/ko.txt`, and `dict/ja.txt` hold `word count` lines, most
frequent first. `ja.txt` lists hiragana readings.
They are compiled into the binaries. To rebuild them from FrequencyWords:

```sh
curl -sLO https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018/en/en_50k.txt
LC_ALL=C.UTF-8 awk '$1 ~ /^[a-z]+$/ {print $1" "$2}' en_50k.txt > dict/en.txt
curl -sLO https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018/ko/ko_full.txt
LC_ALL=C.UTF-8 awk '$1 ~ /^[가-힣]+$/ {print $1" "$2}' ko_full.txt | head -100000 > dict/ko.txt
```

`ja.txt` maps the Japanese list to readings with the open source mozc
dictionary:

```sh
curl -sLO https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2016/ja/ja_50k.txt
mkdir mozc && for i in 00 01 02 03 04 05 06 07 08 09; do
  curl -sL -o mozc/dictionary$i.txt \
    https://raw.githubusercontent.com/google/mozc/master/src/data/dictionary_oss/dictionary$i.txt
done
python3 ../scripts/gen-ja-dict.py ja_50k.txt mozc > dict/ja.txt
```

See `LICENSE` in this directory for the data licenses.
