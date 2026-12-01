//! Offline Korean/English auto-conversion engine.

pub mod detect;
pub mod hangul;
pub mod layout;
mod layout_tables;
pub mod lexicon;
pub mod romaji;
pub mod session;
pub mod snippet;

pub use detect::{Detector, Judgement, Lang, Langs};
pub use layout::{KoreanLayout, LatinLayout, Layouts};
pub use session::{Action, ActionKind, Learned, Session, Settings, TypedWords};
