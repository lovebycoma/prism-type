//! Offline Korean/English auto-conversion engine.

pub mod context;
pub mod detect;
pub mod hangul;
pub mod layout;
mod layout_tables;
pub mod lexicon;
pub mod predict;
pub mod romaji;
mod sentence;
pub mod session;
pub mod snippet;

pub use detect::{Detector, Judgement, Lang, Langs, Pairs};
pub use layout::{KoreanLayout, LatinLayout, Layouts};
pub use session::{
    Action, ActionKind, Learned, Session, Settings, TypedWords, Used, fitting_punctuation,
    half_width_space,
};
