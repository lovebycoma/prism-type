# Data

`dict/en.txt` and `dict/ko.txt` hold `word count` lines, most frequent first.
They are compiled into the binaries. To rebuild them from FrequencyWords:

```sh
curl -sLO https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018/en/en_50k.txt
curl -sLO https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018/ko/ko_50k.txt
LC_ALL=C.UTF-8 awk '$1 ~ /^[a-z]+$/ {print $1" "$2}' en_50k.txt > dict/en.txt
LC_ALL=C.UTF-8 awk '$1 ~ /^[가-힣]+$/ {print $1" "$2}' ko_50k.txt > dict/ko.txt
```

See `LICENSE` in this directory for the data licenses.
