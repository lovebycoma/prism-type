//! Times keystrokes through Session: one-time word list loads and the
//! steady per-key cost, to find slow paths.
use prism_core::{Lang, Langs, Learned, Session, Settings};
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
    let mut n = 0;
    let mut worst = std::time::Duration::ZERO;
    let start = Instant::now();
    for _ in 0..20 {
        for mode in [Lang::Latin, Lang::Hangul] {
            let mut s = Session::new();
            for ch in text.chars() {
                let t = Instant::now();
                s.key(ch, mode, &settings, &learned);
                worst = worst.max(t.elapsed());
                n += 1;
            }
        }
    }
    println!(
        "steady: {:.1} µs/key average, worst {:?}",
        start.elapsed().as_secs_f64() * 1e6 / n as f64,
        worst
    );
}
