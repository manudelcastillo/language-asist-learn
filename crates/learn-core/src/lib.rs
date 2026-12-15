pub mod ai;
mod app;
mod error;
pub mod exercise_fs;
pub mod exercise_spec;
pub mod exercises;
pub mod explore;
mod learn;
pub mod learnings;
mod lenient;
pub mod ops;
pub mod paths;
pub mod profile;
mod prompts;
pub mod quiz;
pub mod repo_fs;
pub mod repos;
pub mod review;
pub mod runner;
pub mod secrets;
pub mod settings;
pub mod store;
pub mod technologies;
mod usage;

pub use app::{App, ConnectionReport};
pub use error::{Error, Result};
// Los tipos de las firmas de la fachada de ejercicios, para la capa de
// comandos.
pub use exercise_fs::{FileContent, FileNode, NodeKind};
pub use exercises::{Exercise, ExerciseDetail};
pub use quiz::{QuizAttempt, QuizOption, QuizQuestion, QuizResult, QuizRound};
pub use review::{
    Card, CardInput, Concept, ConceptKind, ConceptRepo, ConceptSource, ConceptStatus, Grade,
    ReviewSummary, SuggestionReason,
};
pub use runner::{DockerReport, DockerStatus, ImagesUsage};
