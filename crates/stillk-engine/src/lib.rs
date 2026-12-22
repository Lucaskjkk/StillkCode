pub mod copilot;
pub mod dataset;
pub mod error;
pub mod files;
pub mod git;
pub mod notebook;
pub mod paths;
pub mod projects;
pub mod runtime;
pub mod sql;
pub mod store;
pub mod venv;

pub use error::{EngineError, Result};
pub use store::Store;
