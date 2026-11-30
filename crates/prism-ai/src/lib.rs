//! Writing tasks (grammar, fluency, rewrite, translate, explain, custom) and
//! the providers that run them.

pub mod catalog;
pub mod download;
pub mod local;
pub mod provider;
pub mod task;

pub use provider::{ChatRequest, Provider};
pub use task::{RunResult, TaskRequest};

pub type Result<T> = std::result::Result<T, String>;
