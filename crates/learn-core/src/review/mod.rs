//! Repaso espaciado: conceptos (teóricos o prácticos), sus tarjetas y la
//! programación por cajas.

pub(crate) mod actions;
pub(crate) mod cards;
mod schedule;
mod store;

use serde::{Deserialize, Serialize, Serializer};
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

pub use schedule::{INTERVALS_DAYS, MAX_LEVEL, local_today, schedule};
pub use store::{ConceptChange, ConceptRepo, NewConcept};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConceptKind {
    Theory,
    Practice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConceptStatus {
    Suggested,
    Active,
    Dismissed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConceptSource {
    Manual,
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SuggestionReason {
    FailedChecks,
    Hint,
    Quiz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grade {
    Again,
    Good,
    Easy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: Uuid,
    pub concept_id: Uuid,
    pub position: u32,
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardInput {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Concept {
    pub id: Uuid,
    pub learning_id: Uuid,
    pub technology: String,
    pub section_id: Option<Uuid>,
    pub section_title: Option<String>,
    pub exercise_id: Option<Uuid>,
    pub exercise_title: Option<String>,
    pub kind: ConceptKind,
    pub name: String,
    pub note: Option<String>,
    pub status: ConceptStatus,
    pub source: ConceptSource,
    pub reason: Option<SuggestionReason>,
    /// La "caja", de 0 a 5.
    pub level: u8,
    #[serde(serialize_with = "serialize_date")]
    pub due_on: Date,
    #[serde(serialize_with = "serialize_opt_time")]
    pub reviewed_at: Option<OffsetDateTime>,
    #[serde(serialize_with = "serialize_opt_time")]
    pub review_started_at: Option<OffsetDateTime>,
    pub review_count: u32,
    pub cards: Vec<Card>,
    #[serde(serialize_with = "serialize_time")]
    pub created_at: OffsetDateTime,
    #[serde(serialize_with = "serialize_time")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSummary {
    pub due: u32,
    pub suggested: u32,
}

/// Tarjetas de un concepto como mucho.
pub(crate) const MAX_CARDS: usize = 3;

/// Si dos nombres de concepto son el mismo: sin espacios alrededor y sin
/// distinguir mayúsculas, también fuera del ASCII ("Índices" = "índices").
/// Es `to_lowercase`, no un plegado de mayúsculas completo: "ß" y "SS" no
/// se igualan.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// "YYYY-MM-DD".
pub(crate) fn format_date(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

pub(crate) fn parse_date(raw: &str) -> Option<Date> {
    let mut parts = raw.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = time::Month::try_from(parts.next()?.parse::<u8>().ok()?).ok()?;
    let day = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Date::from_calendar_date(year, month, day).ok()
}

pub(crate) fn format_time(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap_or_default()
}

pub(crate) fn parse_time(raw: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(raw, &Rfc3339).ok()
}

fn serialize_date<S: Serializer>(date: &Date, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format_date(*date))
}

pub(crate) fn serialize_time<S: Serializer>(t: &OffsetDateTime, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format_time(*t))
}

fn serialize_opt_time<S: Serializer>(t: &Option<OffsetDateTime>, s: S) -> Result<S::Ok, S::Error> {
    match t {
        Some(t) => serialize_time(t, s),
        None => s.serialize_none(),
    }
}
