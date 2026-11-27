pub mod ai;
mod app;
mod error;
pub mod explore;
mod lenient;
pub mod ops;
pub mod paths;
pub mod profile;
pub mod repo_fs;
pub mod repos;
pub mod secrets;
pub mod settings;
pub mod store;

pub use app::{App, ConnectionReport};
pub use error::{Error, Result};
