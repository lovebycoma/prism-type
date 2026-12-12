//! Times each one-time word list load and prints the memory they take.
use prism_core::layout::KoreanLayout;
use prism_core::lexicon::Lexicon;
use std::time::Instant;

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
        })
        .unwrap_or(0)
}

fn main() {
    let lex = Lexicon::global();
    let mut before = rss_kb();
    let mut step = |label: &str, run: &dyn Fn()| {
        let t = Instant::now();
        run();
        let now = rss_kb();
        println!(
            "{label}: {:?}, {} KiB",
            t.elapsed(),
            now.saturating_sub(before)
        );
        before = now;
    };
    step("English", &|| lex.warm(true, &[], false));
    step("Korean words", &|| {
        lex.ko_rank("가");
    });
    step("Korean keys", &|| {
        lex.warm(false, &[KoreanLayout::default()], false)
    });
    step("Japanese", &|| lex.warm(false, &[], true));
    println!("total: {} KiB", rss_kb());
}
