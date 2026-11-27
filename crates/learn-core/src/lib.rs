pub mod ai;
mod app;
mod error;
mod lenient;
pub mod paths;
pub mod profile;
pub mod repos;
pub mod secrets;
pub mod settings;
pub mod store;

pub use app::{App, ConnectionReport};
pub use error::{Error, Result};
