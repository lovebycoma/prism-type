//! Times keystrokes through Session: one-time word list loads and the
//! steady per-key cost, to find slow paths.
use prism_core::{ActionKind, Lang, Langs, Learned, Session, Settings};
use std::time::Instant;

fn main() {
    let settings = Settings {
        langs: Langs::of(&Lang::ALL),
        ..Settings::default()
    };
    let learned = Learned::default();
    // First keys in each mode load what that mode needs.
    for (label, keys, mode) in [
        ("first Latin word", "dkssud ", Lang::Latin),
        ("first Hangul word", "hello ", Lang::Hangul),
        ("first Kana word", "hello ", Lang::Kana),
        ("second Latin word", "rkatk ", Lang::Latin),
    ] {
        let mut s = Session::new();
        let t = Instant::now();
        for ch in keys.chars() {
            s.key(ch, mode, &settings, &learned);
        }
        println!("{label}: {:?}", t.elapsed());
    }
    let text = "dkssudgktpdy so github, gitlab dptj anjtdmf gO wnfRk? the build is green now \
rm T-tmvkt akfrh www.naver.com wjqthrgktpdy arigatou gozaimasu dkssud qksrkqtmqslek ";
    // Whatever the text loads late is loaded here, as the addon's warm-up does.
    let once = Instant::now();
    for mode in [Lang::Latin, Lang::Hangul] {
        let mut s = Session::new();
        for ch in text.chars() {
            s.key(ch, mode, &settings, &learned);
        }
    }
    println!("first pass over the text: {:?}", once.elapsed());
    // As the addon types: each word starts by reading the text before the
    // cursor, here a long document.
    // The addon passes the last 3000 characters before the cursor.
    let page = "회의 끝나고 github 에 올린 build 로그를 확인했는데 the test is green now. \
오늘은 서버 설정을 바꾸고 cmd 창에서 다시 실행해 봤습니다. 映画を見てから帰ります。 "
        .repeat(40);
    let mut keys = Vec::new();
    let mut starts = Vec::new();
    for _ in 0..20 {
        for mut mode in [Lang::Latin, Lang::Hangul] {
            let mut s = Session::new();
            let mut before = page.clone();
            for word in text.split_inclusive(' ') {
                let t = Instant::now();
                let from = before.char_indices().rev().nth(2999).map_or(0, |(i, _)| i);
                s.seed_context(&before[from..], "");
                starts.push(t.elapsed());
                for ch in word.chars() {
                    let t = Instant::now();
                    let action = s.key(ch, mode, &settings, &learned);
                    keys.push(t.elapsed());
                    // The addon applies the action and typing goes on in
                    // the mode it chose.
                    if action.kind != ActionKind::None {
                        s.applied();
                        mode = action.lang;
                    }
                }
                before.push_str(word);
            }
        }
    }
    for (label, times) in [("key", &mut keys), ("word start", &mut starts)] {
        times.sort_unstable();
        let at = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
        let total: std::time::Duration = times.iter().sum();
        println!(
            "{label}: average {:?}, median {:?}, 99% {:?}, worst {:?}",
            total / times.len() as u32,
            at(0.5),
            at(0.99),
            at(1.0)
        );
    }
}
