use serde::{Deserialize, Deserializer, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::lenient;
use crate::settings::UiLanguage;
use crate::store::Store;
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Beginner,
    Intermediate,
    Advanced,
    Expert,
}

impl Level {
    fn label(self, lang: UiLanguage) -> &'static str {
        match (lang, self) {
            (UiLanguage::Es, Level::Beginner) => "principiante",
            (UiLanguage::Es, Level::Intermediate) => "intermedio",
            (UiLanguage::Es, Level::Advanced) => "avanzado",
            (UiLanguage::Es, Level::Expert) => "experto",
            (UiLanguage::En, Level::Beginner) => "beginner",
            (UiLanguage::En, Level::Intermediate) => "intermediate",
            (UiLanguage::En, Level::Advanced) => "advanced",
            (UiLanguage::En, Level::Expert) => "expert",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KnownLanguage {
    pub name: String,
    /// Un nivel desconocido (de una versión más nueva) cae a `Intermediate`.
    #[serde(deserialize_with = "level_or_intermediate")]
    pub level: Level,
}

fn level_or_intermediate<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Level, D::Error> {
    lenient::or_else(d, || Level::Intermediate)
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LearnerProfileInput {
    pub known_languages: Vec<KnownLanguage>,
    pub years_experience: Option<u8>,
    pub project_kinds: String,
    pub learning_preferences: String,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnerProfile {
    pub id: Uuid,
    #[serde(flatten)]
    pub data: LearnerProfileInput,
    pub updated_at: String,
}

impl LearnerProfile {
    /// Bloque de texto para incluir en los prompts de IA.
    pub fn to_prompt_block(&self, lang: UiLanguage) -> String {
        let d = &self.data;
        let langs = d
            .known_languages
            .iter()
            .map(|k| format!("{} ({})", k.name, k.level.label(lang)))
            .collect::<Vec<_>>()
            .join(", ");
        let (known, years, kinds, prefs, notes, analogies) = match lang {
            UiLanguage::Es => (
                "Lenguajes que domina",
                "Años de experiencia",
                "Tipos de proyectos",
                "Preferencias de aprendizaje",
                "Notas",
                "Usa analogías con los lenguajes que domina para explicar los conceptos nuevos.",
            ),
            UiLanguage::En => (
                "Known languages",
                "Years of experience",
                "Kinds of projects",
                "Learning preferences",
                "Notes",
                "Use analogies with the languages the learner already knows to explain new concepts.",
            ),
        };
        let mut lines = vec![format!("{known}: {langs}")];
        if let Some(y) = d.years_experience {
            lines.push(format!("{years}: {y}"));
        }
        for (label, value) in [
            (kinds, &d.project_kinds),
            (prefs, &d.learning_preferences),
            (notes, &d.notes),
        ] {
            if !value.trim().is_empty() {
                lines.push(format!("{label}: {value}"));
            }
        }
        lines.push(analogies.to_owned());
        lines.join("\n")
    }
}

pub struct ProfileRepo;

fn now() -> Result<String> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|e| Error::InvalidInput(e.to_string()))
}

fn validate(input: &LearnerProfileInput) -> Result<()> {
    if input.known_languages.is_empty() {
        return Err(Error::InvalidInput(
            "indica al menos un lenguaje conocido".into(),
        ));
    }
    if input
        .known_languages
        .iter()
        .any(|k| k.name.trim().is_empty())
    {
        return Err(Error::InvalidInput(
            "el nombre del lenguaje no puede estar vacío".into(),
        ));
    }
    Ok(())
}

impl ProfileRepo {
    pub fn current(store: &Store) -> Result<Option<LearnerProfile>> {
        let row: Option<(String, String, String)> = store.with_conn(|conn| {
            match conn.query_row(
                "SELECT id, data, updated_at FROM profiles ORDER BY updated_at DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            ) {
                Ok(v) => Ok(Some(v)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(e) => Err(e),
            }
        })?;
        let Some((id, data, updated_at)) = row else {
            return Ok(None);
        };
        // Un perfil ilegible no debe impedir arrancar: se trata como si no
        // hubiera y el onboarding lo sobrescribe (`save` no lee los datos).
        let parsed = Uuid::parse_str(&id)
            .map_err(|e| format!("id no válido: {e}"))
            .and_then(|id| {
                serde_json::from_str(&data)
                    .map(|data| (id, data))
                    .map_err(|e| e.to_string())
            });
        match parsed {
            Ok((id, data)) => Ok(Some(LearnerProfile {
                id,
                data,
                updated_at,
            })),
            Err(e) => {
                eprintln!("language-asist-learn: perfil ilegible, se ignora: {e}");
                Ok(None)
            }
        }
    }

    /// Id del perfil más reciente, sin leer sus datos: así un perfil
    /// guardado corrupto se puede sobrescribir. Si el id tampoco es válido,
    /// `None`: se crea un perfil nuevo, que pasa a ser el más reciente.
    fn latest_id(store: &Store) -> Result<Option<Uuid>> {
        let id: Option<String> = store.with_conn(|conn| {
            match conn.query_row(
                "SELECT id FROM profiles ORDER BY updated_at DESC LIMIT 1",
                [],
                |r| r.get(0),
            ) {
                Ok(v) => Ok(Some(v)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(e) => Err(e),
            }
        })?;
        Ok(id.and_then(|id| Uuid::parse_str(&id).ok()))
    }

    pub fn save(store: &Store, mut input: LearnerProfileInput) -> Result<LearnerProfile> {
        validate(&input)?;
        for lang in &mut input.known_languages {
            lang.name = lang.name.trim().to_owned();
        }
        let json = serde_json::to_string(&input)
            .map_err(|e| Error::InvalidInput(format!("perfil no serializable: {e}")))?;
        let updated_at = now()?;
        let id = Self::latest_id(store)?.unwrap_or_else(Uuid::new_v4);
        store.with_conn(|conn| {
            conn.execute(
                "INSERT INTO profiles(id, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)
                 ON CONFLICT(id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
                (id.to_string(), &json, &updated_at),
            )?;
            Ok(())
        })?;
        Ok(LearnerProfile {
            id,
            data: input,
            updated_at,
        })
    }
}
