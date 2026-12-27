//! Offline Korean/English auto-conversion engine.

pub mod combo;
pub mod context;
pub mod detect;
pub mod hangul;
pub mod layout;
mod layout_tables;
pub mod lexicon;
mod libhangul;
pub mod predict;
pub mod romaji;
pub mod semoe;
mod sentence;
pub mod session;
pub mod snippet;
mod trail;
pub mod xkb;

pub use detect::{Detector, Judgement, Lang, Langs, Pairs};
pub use layout::{KoreanLayout, LatinLayout, Layouts};
pub use session::{
    Action, ActionKind, Learned, Session, Settings, Snippets, Switch, TypedWords, Used,
    fitting_punctuation, half_width_space,
};
