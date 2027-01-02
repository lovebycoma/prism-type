> [!WARNING]
> このプロジェクトは個人がバイブコーディングで作っているものです。更新が止まる可能性があります。[支援](https://litt.ly/itsinhachae)していただけると、プロジェクトを続けて育てていく大きな力になります。

<div align="center">

[English](README.md) | [한국어](README.ko.md) | **日本語**

![Prism Type](docs/cover.avif)

# Prism Type

文章を書いているあいだ、そばで手伝うタイピングアシスタントです。fcitx5 用。

</div>

&nbsp;

Prism Type は、文章を書くときの小さな手間を入力メソッドの中で引き受けます。間違った入力モードで打った単語、何度も打つ同じ住所、合っているか確かめるために翻訳サイトに貼る文、といったものです。

| 機能 | すること | 例 |
| --- | --- | --- |
| 自動変換 | 入力モードを間違えたまま打った単語を、英語・韓国語・日本語のあいだで直します。 | `oyasumi` → `おやすみ`、`qhrh tlvek` → `보고 싶다` |
| オートメーション | ブロックを並べて、よく使う文章を入れたり、コマンドを実行したり、AI に聞いたりします。 | `;sig` + Space → 署名 |
| AI アシスタント | ショートカットひとつで文を直したり、整えたり、翻訳したりします。ローカルモデルか、サインイン済みの CLI ツールを使います。 | `I am miss you` → `I miss you` |
| 単語の候補 | ふだん書く文章から覚えて、次の単語を提案します。 | `good` → `night` |

すべてオフの状態で始まるので、必要なものだけオンにしてください。モデルをダウンロードするときと、オートメーションに自分で入れたコマンドがネットワークを使うときのほかは、ネットワークを使いません。

## 目次

- [あらかじめ知っておくこと](#あらかじめ知っておくこと)
- [クイックスタート](#クイックスタート)
- [使い方](#使い方)
  - [自動変換](#自動変換) · [じゃまになるとき](#じゃまになるとき) · [オートメーション](#オートメーション) · [入力トリガー](#入力トリガー) · [AI](#ai) · [単語の候補](#単語の候補) · [プロファイル](#プロファイル) · [コマンドライン](#コマンドライン)
- [しくみ](#しくみ)
  - [自動変換はどう動くのか](#自動変換はどう動くのか) · [どのくらい速いのか](#どのくらい速いのか)
- [うまくいかないとき](#うまくいかないとき)
- [プライバシー](#プライバシー)
- [アンインストール](#アンインストール)
- [自分でビルドする](#自分でビルドする)
- [ライセンス](#ライセンス)

## あらかじめ知っておくこと

- **AI ではなく、単語リストと統計で判断します。** そのため速く、オフラインで動きますが、ときどき間違えます。`cmd` と `층` は同じ 3 つのキーで、どちらなのかはまわりの文からしかわかりません。
- **間違えても、キーひとつで戻せます。** 切り替えキー(韓国語キーボードの 한/영 など、入力モードを切り替えるキー)を 1、2 回押すと、打ったとおりに戻ります。何度か戻した単語は、もう変換しません。
- **いまは日常の文章に向いています。** チャット、メモ、投稿などです。ゲーム、vim、コードエディターでは設定がひとつずつ必要です([じゃまになるとき](#じゃまになるとき))。

おかしな変換があったら、[デバッグログを送ってください](#デバッグログを送る)。ひとつの例を直すと、たいてい似た例もまとめて直ります。

## クイックスタート

**1. 準備。** fcitx5 と、そのグループに入れた、ふだん使う入力メソッドが必要です。自動変換はそれらのあいだで動き、ひとつだけならオフのままです。

| 言語 | 入力メソッド | パッケージ |
| --- | --- | --- |
| 英語 | `keyboard-us` などのキーボード配列 | `fcitx5` |
| 韓国語 | `hangul` | `fcitx5-hangul` |
| 日本語 | `mozc` (ローマ字入力) | `fcitx5-mozc` |

![General ページ: fcitx5 グループの入力メソッド](docs/screens/en/general.avif)

**2. インストール。** お使いのシステムの行をコピーして実行し、fcitx5 を再起動してください(`fcitx5 -rd`)。もう一度実行すると更新され、設定と学習した単語はそのまま残ります。

```sh
# Debian 13
curl -fLO https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-debian13-amd64.deb
sudo apt install ./prism-type-debian13-amd64.deb

# Ubuntu 24.04 以上
curl -fLO https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-ubuntu2404-amd64.deb
sudo apt install ./prism-type-ubuntu2404-amd64.deb

# Fedora (現行リリース)
sudo dnf install https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-fedora-x86_64.rpm

# Arch、Artix
sudo pacman -U https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-arch-x86_64.pkg.tar.zst

# FreeBSD (ソースからビルドしてホームディレクトリにインストール。VM でのみテスト済み)
pkg install git rust cmake fcitx5
fetch -o - https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh

# OpenBSD (同じ)
pkg_add git rust cmake fcitx
ftp -o - https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
```

パッケージは x86_64 用で、以前のものは[リリースページ](https://github.com/lovebycoma/prism-type/releases)にあります。別のディストリビューションやアーキテクチャは[自分でビルドする](#自分でビルドする)を見てください。NixOS では flake を追加します。

```nix
# flake.nix inputs
prism-type.url = "github:lovebycoma/prism-type";

# configuration.nix
i18n.inputMethod = {
  enable = true;
  type = "fcitx5";
  fcitx5.addons = [
    inputs.prism-type.packages.${pkgs.system}.default
    pkgs.fcitx5-hangul   # if you write Korean
    pkgs.fcitx5-mozc     # if you write Japanese
  ];
};
```

**3. オンにする。** `prism-type-gui` で設定を開き、プロファイルのページで必要なものをオンにします。設定は変えるとすぐに保存され、Ctrl+Z で元に戻せます。

**4. AI(使う場合)。** llama.cpp をインストールし、Settings → Models でモデルの GGUF ファイルをリンクから追加します。既定のモデルはありません。サインイン済みの CLI ツールも使えます([AI](#ai))。

## 使い方

### 自動変換

いつもどおりに打つだけです。間違ったモードで打った単語は、単語の終わり(スペース、句点、Enter)で直ります。ひとつの言語としか読めなくなれば、それより早く直ります。

![Auto-conversion ページ](docs/screens/en/conversion.avif)

| わかってくれること | 例 |
| --- | --- |
| 両方の言語で意味が通る単語は、次の単語を待ちます | `rm tkfka` → `그 사람` |
| いま書いている文章の内容 | 人工知能 の後の `ai` は英語のまま、映画 の後の あい は日本語のまま |
| 英語の後ろに付く助詞 | `playlist를`、`kitchenから`、`A씨는` |
| 韓国語の子音だけのチャット表現 | `ㅇㅇ`、`ㄱㅅ`、`ㅋㅋㅋ` は打ったまま残ります |
| 数字や記号の混ざった言葉 | `100마리`、`#태그`、`K-팝`、`S26U` |
| 打ち間違い(書こうとした言語で見せます) | `dkdsud` → `앙녕` |
| 文の途中に入れる単語 | 少し手を止めるか矢印キーを押すと変換します |

**取り消す。** 変換の直後か、次の単語を打っている途中で切り替えキーをすばやく 2 回押すと、元に戻ります。どちらの言語でも単語になるキー(`so` と 내)なら、1 回で戻ります。確かな変換(`dkssud` → 안녕)の後に 1 回だけ押すと、文字はそのままで、続けて打つための入力モードだけが変わります。元に戻した後にもう一度押すと、変換が戻ります。間違ったモードのまま残った単語(`dkssud`)の後に押すと、その単語を変換します。自分でモードを切り替えた直後に打った単語は、決して変換しません。

**教える。** 新しい単語は、打ってそのまま残したのが 2 回になると覚えます。3 回戻した単語は、もう変換しません。Settings → Learned data では、覚えたものをすべて見て消したり、自分で単語を追加したりできます。

**知っておくとよい設定。** 言語の組み合わせごとにスイッチがあります。"Convert when you pause"(既定でオン)は、少し手を止めるとスペースと同じように扱います。"First word only" は、入力欄に入ってから最初の単語だけを変換します。自分の切り替えキーの操作を信じる人向けです。

### じゃまになるとき

入力メソッドに見えるのはキーだけで、いま何をしているのかはわかりません。キーがコマンドになる場所では、設定ひとつで Prism Type がじゃまをしなくなります。

| どこで | すること |
| --- | --- |
| ゲーム | Settings → Automations → New automation → "Off in a program" を選び、Program のトリガーにゲームの名前(または `steam_.*`)を入れます。 |
| チャットのあるゲーム | "A game's chat" のレシピを使います。Enter を押すとチャットのために Prism Type がオンになり、もう一度押すか Esc を押すとオフになります。 |
| ターミナルの vim、neovim、helix | 設定なしに動きます。Esc を押すと Prism Type がオフになって英語に切り替わり、i、a、o を押すとまたオンになります("Vim commands" と "Vim insert mode" のオートメーション)。 |
| ターミナルの中の特定のプログラム | ウィンドウに名前を付け(`foot --app-id=nvim nvim`、`kitty --class yazi yazi`)、その名前をプログラムとして使います。 |
| コードエディター | エディターに自動変換をオフにしたプロファイルを割り当てます([プロファイル](#プロファイル))。コードに見える言葉(`build.sh`、`a/b`、`x_y`)は、どこでも触りません。 |
| メールや数字の入力欄 | "Input fields" プロファイルにより、最初からオフです。 |
| いまのモードがわからないとき | Input method ページの "Show the input mode" で、カーソルのそばに A、한、あ が出ます。 |

プログラムの名前がわからなければ、Settings → Learned data で "Remember where you typed last" をオンにすると、最後に入力したプログラム 8 件から選べます。

### オートメーション

オートメーションは、始めると決めておいたことを代わりにしてくれます。署名を入れる、AI モデルに聞く、コマンドを実行する、といったことです。Tasker やショートカットのように、ブロックを並べて作ります。それぞれに 3 つのリストがあります。**When**(トリガー)、**Conditions**(条件)、**Do**(上から順に実行されるブロック)です。

![オートメーションの一覧](docs/screens/en/automations.avif)

**When。** どれかひとつのトリガーで始まります。

| トリガー | 始まるとき |
| --- | --- |
| Typed text | `;sig` のように決めておいた文字を打ったとき([入力トリガー](#入力トリガー)) |
| Shortcut | ショートカットを押したとき。キーはプログラムに届きません。 |
| Key | キーを押したとき。キーはプログラムにもそのまま届きます。 |
| Combo | 二つ以上のキーを同時に押したとき。例: `r` と `t` で「ありがとうございます」([コンボ](#コンボ)) |
| Input panel | カーソルのそばに開く一覧(`Ctrl+Alt+Space`)から選んだとき |
| Program | 別のプログラムからそのプログラムに移ってきたとき |

![オートメーションの入力トリガー](docs/screens/en/trigger.avif)

**Conditions。** すべて当てはまる必要があります。条件で見るのは、プログラムの名前、入力欄の種類(`email`、`number`、`url`、`terminal`、`name`、`text`)、入力モード(`en`、`ko`、`ja`)です。オートメーションを実行するプロファイルもここで選びます。同じショートカットのオートメーションが複数あれば、一覧の上から見て最初に条件が合ったものが実行されます。

![オートメーションの条件](docs/screens/en/condition.avif)

**Do。** ブロックが作ったものは変数に保存でき、あとのブロックで `{name}` のように使えます。どのオートメーションでも、`{text}`(選択した文章かいまの行)、`{program}`、`{field}`、`{mode}`、`{your_language}`、`{date}`、`{time}` は最初から使えます。

![選べるブロック](docs/screens/en/blocks.avif)

| ブロック | すること |
| --- | --- |
| Set a variable | 文章を保存します。 |
| Date、Time | 日付や時刻を、選んだ形式で保存します。 |
| Random text | パスワードのような、毎回新しく作るランダムな文字列を保存します。 |
| Ask for text | 先に、カーソルのそばに開く行で尋ねます。 |
| Ask a model | ローカルモデルにプロンプトを送ります([AI](#ai))。 |
| Run a command | `{text}` を標準入力に入れてシェルコマンドを実行し、出力を保存します。コマンドは `sh` の文法で書きます。自分のシェル(bash、zsh、fish)を選ぶと、その文法で書けます。 |
| Only if | 条件に合わなければ、オートメーションをそこで終えます。 |
| List the automations | オートメーションの一覧をカーソルのそばに開きます。 |
| Press the switch key | 切り替えキーを押したのと同じです。コンボやショートカットを切り替えキーにできます。 |
| Use a profile、Select an input method | いまいる場所のプロファイルや入力モードを変えます([プロファイル](#プロファイル))。 |
| Give the answer | 文章を渡して終えます。カーソルの位置に入力するか、変更、置き換える文章、答えのどれかとして先に見せます。 |
| Show a note | カーソルのそばに文章を少しの間見せて終えます。何も入力しません。 |

![Ask a model ブロック](docs/screens/en/ask.avif)

![Give the answer ブロック](docs/screens/en/reply.avif)

**例。**

| トリガー | ブロック | 結果 |
| --- | --- | --- |
| `;sig` | Give the answer `よろしくお願いします。田中` | `;sig` + Space が署名に変わります。 |
| `;pw {length:number}` | `{length}` 文字の Random text、`password` に保存 → Give the answer `{password}` | `;pw 16` + Enter が新しいパスワードに変わります。 |
| Shortcut `Ctrl+Alt+N` | Run a command `notify-send "Prism Type" {text}` | 選択した文章がデスクトップ通知に出ます。 |
| Shortcut `Ctrl+Alt+E`、`foot` か `kitty` の中だけ | Ask for text → Ask a model `これをするシェルコマンドをひとつだけ書いて: {instruction}` → Give the answer `{result}` | ターミナルで、説明したとおりのコマンドを書きます。 |

**レシピ。** "New automation" には、すぐに追加できるものがあります: プログラムの中でオフにする、Vim、ゲームのチャット、CLI ツールに聞く、どこでも AI に聞く(`;ai … !`)、Webhook、Home Assistant、オフライン翻訳、辞書、計算(`;calc 12*7.5?`)、メモ、通知、リマインダー(`!remind 30m`)、今日の日付。実行するツールはインストールしておく必要があります。

**シークレット。** コマンドに必要なトークン(`WEBHOOK_URL`、`HA_TOKEN`)は、Automations ページの Secrets に置きます。自分だけが読める `~/.config/prism-type/secrets.env` に保存され、コマンドは環境変数として受け取ります。

以前のバージョンのプリセット、スニペット、ルールは、自動でオートメーションに変わります。

#### コンボ

コンボに決めたキーを同時に押すと、オートメーションが動きます。押す順番は問いません。どの入力モードでも同じ位置のキーです。Press the switch key ブロックを入れると、`f` と `j` のようなコンボを切り替えキーとして使えます。

コンボがオンの間、そのキーは入力される前に少しだけほかのキーを待ちます。最大 50 ms で、Automations ページの Options で変えられます。別のキーを先に押すか、指を離すと、押したとおりに入力されます。待ち時間を長くするとコンボを押しやすくなりますが、速く打ったときに誤って動くことがあります。ふだん続けて打つことの少ないキーがおすすめです。

#### 入力トリガー

トリガーの文字を打ってスペースか Enter を押すと、その場でオートメーションが動きます。最初の 1 文字はどの記号でもよいので(文字、数字、スペースは使えません)、`;sig` と `!calc` を一緒に使えます。1 語のトリガーは、スペースなしで、打ち終えたらすぐ動くようにもできます。

トリガーには複数の単語とプレースホルダーを入れられ、プレースホルダーは変数になります: `;today date {format}`。Space は、それより長いトリガーが続きえないときに始めます。Enter はいつでも始めます。どのトリガーにも合わない単語は、打ったまま残ります。

| プレースホルダー | 受け取るもの |
| --- | --- |
| `{name}` | 単語ひとつ |
| `{name:number}` | `16` や `2.5` のような数字ひとつ |
| `{name:word}` | 文字、数字、`_`、`.`、`-` でできた単語ひとつ |
| `{name:text}` | 文全体。その後ろに、文を終えるものが必要です: `;ai {instruction:text} !` |

**コマンド**は、安全のために次のように動きます。

- **値がコードになることはありません。** プレースホルダーと変数は、引用符で囲んだ引数としてだけコマンドに渡ります。`echo {x}` なら、`a; rm -rf ~` を打っても `a; rm -rf ~` が出力されるだけです。
- **意図しないオプションを防ぎます。** `{x}` と `{x:text}` に `-` で始まる値を打つと拒否します。
- **自分の設定ファイルだけがコマンドを実行します。** 他人が `config.toml` に書き込めると、直すまでコマンドはオフになります。
- **root は毎回確認します。** polkit(`pkexec`)を使います。

| トリガー | Run a command | 打つもの | 出るもの |
| --- | --- | --- | --- |
| `;up` | `uptime -p` | `;up` + Space | `up 3 hours, 12 minutes` |
| `;ja {sentence:text} .` | `trans -b :ja {sentence}` | `;ja see you tomorrow.` + Enter | `また明日` |
| `;restart {unit:word}` | `systemctl restart {unit}` (root) | `;restart bluetooth` + Enter | polkit の確認のあとサービスを再起動 |

出力を保存するコマンドは、ブロックで別の時間を決めなければ 30 秒で止まります。

#### AI

文を選択するか 1 行を書き終えてから、`Ctrl+Alt+Space` を押します。オートメーションを選ぶと結果がカーソルのそばに出て、Enter で適用、Esc でキャンセルします。文法、推敲、書き直し、翻訳、説明は最初から入っていて、Ask a model のブロックで自分のものも作れます。

**指示を書く。** `Ctrl+Alt+I` は、まずすることを尋ねます。したいこと(`短く丁寧に`)を打って Enter を押します。空の行では、新しい文章を書きます。↑ で前の指示を呼び出せます。指示はログアウトするまでだけ残ります。

**ローカルモデル。** モデルは、インターネットなしでコンピューターの中で動く .gguf ファイルです。Settings → Models で追加し、"Try it" を押すと答えるかどうかを確かめられます。

**CLI ツール。** サインイン済みの AI ツールは、Run a command のブロックを通して答えます。API キーなしで、自分のサブスクリプションで使えます。必要なブロックは "Ask a CLI tool" のレシピに入っています。別のツールを使うにはコマンドを変えます。

| ツール | コマンド |
| --- | --- |
| Claude Code | `claude -p {prompt} < /dev/null` |
| Codex | `codex exec {prompt} < /dev/null` |
| Mistral Vibe | `vibe -p {prompt} < /dev/null` |
| Antigravity CLI | `agy -p {prompt} < /dev/null` |
| opencode | `opencode run {prompt} < /dev/null` |

### 単語の候補

スペースの後で少し手を止めると、次によく打つ単語が出ます。Tab で入力するか、Alt+数字で選びます。自分の書いた文章から覚えるので、最初は空です。

### プロファイル

プロファイルは設定のひとまとまりで、アプリごとに違う使い方をするためのものです。たとえば、コードエディターでだけ自動変換をオフにできます。すべてのプロファイルは既定のプロファイルに従い、自分で変えた設定だけを別に持ちます。オートメーション、モデル、覚えたデータは共通です。

プロファイルをどこで使うかは、オートメーションの **Use a profile** と **Select an input method** のブロックで決めます。Program のトリガーと組み合わせるとそのプログラムの中で、Key のトリガーと組み合わせるとそのキーを押したときから効きます。

### コマンドライン

```sh
echo "I am miss you" | prism-type grammar
prism-type run "To English" "今日の夜、何食べる?"
prism-type grammar -r Gemma "I am miss you"   # 別のモデルで
prism-type run instruction -i "丁寧にして" "ファイル送って"
prism-type automations               # 一覧
prism-type convert "dkssudgktpdy"    # 안녕하세요
```

## しくみ

### 自動変換はどう動くのか

```mermaid
flowchart LR
    A[キー入力] --> B[3 つの言語で読む]
    B --> C[単語リストと比べる]
    C -->|ひとつの言語に決まる| D[変換]
    C -->|どちらも意味が通る| E[保留]
    E -->|文が決める| D
```

**1. 同じキーを 3 つの言語で読む。** Prism Type はキーボード上のキーの位置を記録するので、同じキーを英語、ハングル、ローマ字として同時に読めます。

| 押したキー | 英語として読む | ハングルとして読む | ローマ字として読む |
| --- | --- | --- | --- |
| `dkssud` | dkssud | **안녕** | (意味なし) |
| `hello` | **hello** | ㅗ디ㅣㅐ | (意味なし) |
| `arigatou` | arigatou | (意味なし) | **ありがとう** |

配列は fcitx5 で選んだものに従うので、設定することはありません。英語はどのキーボードでも(自分の XKB 配列も、たとえば Gallium)、ハングルは fcitx5-hangul のすべての配列(두벌식、세벌식 390、최종、순아래、옛글、Romaja、안마태)と [fcitx5-semoe](https://github.com/lovebycoma/fcitx5-semoe) が使えます。

**2. 単語リストが決める。** それぞれの読みを言語ごとの単語リスト(英語 約 26 万、韓国語 約 26 万、日本語 約 6 万語)で探します。いまのモードで単語になるならそのまま残し、ほかの言語でだけ意味が通るときに変換します。

**3. 確かになったらすぐに。** ふつうは単語の終わりで変換し、ひとつの言語としか読めなくなれば単語の途中でも変換します。ハングルモードで打った `the` は `소다` になるかもしれないので待ちますが、`ther` になると英語にします。

**4. 残りは文が決める。** `to` と `새` のように両方の言語でよくある単語は待ち(最大 6 個)、次のはっきりした単語と一緒に直します。すでに書いてある文章も見ます。文章に `cmd` が出てきたあとは英語のまま残り、実際の文から作った表が、人工知能 の後には `ai`、映画 の後には あい が来ることを教えます。

**5. 覚える。** そのまま残した単語、戻した変換、自分でモードを切り替えた直後に打った単語を覚えます。決めた日数のあいだ使わなければ、忘れさせることもできます。

**6. 安全に直す。** アプリが知らせてくる文章に予想どおりの文字があるときだけ、アプリを通して消します。そうでなければ BackSpace を送ります。

### どのくらい速いのか

| 項目 | 時間 |
| --- | --- |
| キーひとつの処理 | 平均 約 4 µs、キーの 99% が 17 µs 以内、最悪でも約 1 ms |
| 単語の始まりでカーソルの前の文章を読む | 約 30 µs |
| 単語リストの読み込み(fcitx5 の起動時に一度、バックグラウンドで) | 約 70 ms、3 言語すべてでメモリ 46 MB |
| `prism-type` コマンドの起動 | 1 ms 未満 |

Ryzen のデスクトップで `cargo run --release -p prism-core --example bench` と `--example loads` で測った値です。判断は fcitx5 の中で行われ、別に動くプロセスはありません。キーを処理するあいだはディスクを読み書きせず、使わない言語はまったく読み込みません。

## うまくいかないとき

| 症状 | すること |
| --- | --- |
| 自動変換がまったく動かない | fcitx5 のグループに入力メソッドが 2 つ以上あるか、プロファイルで自動変換をオンにしたかを確かめてください。インストールの後は fcitx5 を再起動します(`fcitx5 -rd`)。 |
| 単語が間違って変換される | 切り替えキーをすばやく 2 回押すと戻ります。ほかの人も出会いそうな間違いなら、[デバッグログを送ってください](#デバッグログを送る)。 |
| ゲームでキーが効かない、vim のコマンドがハングルになる | [じゃまになるとき](#じゃまになるとき)を見てください。 |
| 特定のアプリでだけ問題が起きる | オートメーションで、そこでの自動変換か Prism Type をオフにします([プロファイル](#プロファイル))。 |
| AI の結果がクリップボードにコピーされた | 結果が届くまでのあいだに文章が変わったので、上書きしませんでした。貼り付けて使ってください。 |

### アプリによって動きが違う理由

Prism Type は、アプリが入力メソッドに知らせてくるカーソルまわりの文章を読みます。少ししか知らせないアプリや、違うものを知らせるアプリがあるので(VS Code は隠れたバッファーを送り、Zen は選択範囲を知らせません)、同じ文がアプリによって少し違う結果になることがあります。

### デバッグログを送る

1. Settings → About でデバッグログをオンにし、Clear を押します。
2. 問題が起きたアプリで、同じ文章をもう一度打ちます。
3. "Recorded log" で Copy を押します。
4. アプリの名前と、本来期待した結果を添えて [Issue](https://github.com/lovebycoma/prism-type/issues) に貼り付けます。

ログには打ったキーとまわりの文章が残ります。投稿する前に個人情報がないか確かめ、使い終わったらオフにしてください。

## プライバシー

自動変換、単語の候補、ローカルモデルは、コンピューターの中だけで動きます。文章が外に出るのは、自分で追加したコマンドが送るときだけです。Webhook や、自分のサービスに文章を送る CLI ツールがそれにあたります。

入力から覚えた内容は `~/.local/share/prism-type` にだけ保存されます。オートメーションに打った指示と、最後に入力したプログラムの一覧(既定はオフ、名前だけ)は、ログアウトすると消えます。Settings → Learned data ですべて見て消すことができ、学習の種類ごとにスイッチがあります。

## アンインストール

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh -s -- uninstall --purge
```

これは `install.sh` でインストールした場合のものです。パッケージの場合は、`prism-type purge` で設定を消してからパッケージを削除してください。

## 自分でビルドする

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
```

git でソースを取得してビルドし、root 権限なしでホームディレクトリにインストールします。git、Rust 1.88 以上、cmake、C++ コンパイラ、fcitx5 5.1 以上とその開発用ファイルが必要です。もう一度実行すると更新されます。

取得したソースからパッケージを作るには、`cd packaging/arch && makepkg -si`(Arch)、`packaging/fedora/build.sh`(Fedora)、`packaging/debian/build.sh`(Debian 13、Ubuntu 24.04 以上)を使います。コードを触る場合は `cargo build --release` と `make test` を使います。構成は [AGENTS.md](AGENTS.md)、機能の一覧は [TODO.md](TODO.md) にあります。

## ライセンス

コードは MIT、単語リストは CC BY-SA 4.0(技術用語は Stack Overflow のタグから取りました)、文脈の表と韓国語のウェブ単語リストも CC BY-SA 4.0 です(Wikipedia、ウィキニュース、Tatoeba、Global Voices、VOA、korea.kr、KLUE、韓国語のレビューとコメントのデータセット 2 つから作りました)。韓国語の単語は国立国語院の語彙リスト(KOGL 第 1 類型)と[韓国語基礎辞典](https://krdict.korean.go.kr)(CC BY-SA 2.0 KR)から、日本語の単語は Electronic Dictionary Research and Development Group の [JMdict](https://www.edrdg.org/jmdict/j_jmdict.html) と [Jiten](https://jiten.moe)(どちらも CC BY-SA 4.0)からも加えました。くわしくは [data/LICENSE](data/LICENSE) にあります。アイコンは Microsoft の [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons)(MIT)で、アイコンとプログラムに組み込まれたすべてのライブラリのライセンスは [packaging/THIRD-PARTY-LICENSES](packaging/THIRD-PARTY-LICENSES) にあります。
