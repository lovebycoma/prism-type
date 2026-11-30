//! Offline Korean/English auto-conversion engine.

pub mod detect;
pub mod hangul;
pub mod layout;
mod layout_tables;
pub mod lexicon;
pub mod session;

pub use detect::{Detector, Judgement, Lang};
pub use layout::{KoreanLayout, LatinLayout, Layouts};
pub use session::{Action, ActionKind, Learned, Session, Settings};
