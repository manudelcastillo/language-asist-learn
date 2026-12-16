//! Planes, sus secciones y lo que se pide a la IA sobre ellos.

use crate::Result;
use crate::exercises::Exercise;
use crate::learn::{self, PlanStart};
use crate::learnings::{
    Direction, Learning, LearningDetail, LearningRepo, StartLearning, StartedLearning,
};
use crate::ops::OperationKind;
use crate::quiz::QuizRound;
use uuid::Uuid;

use super::App;

impl App {
    /// Empieza un plan de una tecnología del repo o de una palabra clave
    /// (exactamente una de las dos):
    /// - una tecnología que ya tiene plan devuelve ese plan, y una con
    ///   exploración en curso devuelve esa operación, sin pedir nada a la IA;
    /// - una palabra clave, o una tecnología de un repo sin permiso vigente,
    ///   crea un plan directo: espera a la IA y devuelve el plan;
    /// - una tecnología de un repo con permiso lanza una exploración enfocada
    ///   (operación `Explore`) y devuelve su id; el plan llega con la
    ///   operación terminada (`learningId`).
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo).
    pub async fn start_learning(&self, req: StartLearning) -> Result<StartedLearning> {
        let inner = &self.inner;
        let start = learn::prepare_learning(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            req,
        )?;
        match start {
            PlanStart::Ready(started) => Ok(started),
            PlanStart::Direct(job) => Ok(StartedLearning {
                learning_id: Some(
                    learn::create_direct_plan(&inner.store, &inner.direct_plans, job).await?,
                ),
                operation_id: None,
            }),
            PlanStart::Focused(job) => {
                let technology_id = job.technology_id();
                let target = job.target();
                let app = self.clone();
                let started = self.start_operation(
                    OperationKind::Explore,
                    target,
                    move |id, cancel| async move {
                        let inner = &app.inner;
                        learn::run_focused_plan(&inner.store, &inner.operations, id, &cancel, job)
                            .await
                    },
                );
                // Otra llamada pudo registrar la misma exploración después de
                // la comprobación: se devuelve esa.
                let operation_id = match started {
                    Ok(id) => id,
                    Err(err) => inner
                        .operations
                        .running_for_technology(OperationKind::Explore, technology_id)
                        .ok_or(err)?,
                };
                Ok(StartedLearning {
                    learning_id: None,
                    operation_id: Some(operation_id),
                })
            }
        }
    }

    /// Los planes, del de actividad más reciente al más antiguo.
    pub fn learnings(&self) -> Result<Vec<Learning>> {
        LearningRepo::list(&self.inner.store)
    }

    /// El plan con sus secciones, ejercicios, uso y las secciones que
    /// esperan una propuesta de ejercicios.
    pub fn learning(&self, id: Uuid) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::detail(&self.inner.store, id))
    }

    /// Rellena `proposing_section_ids` y `quiz_proposing_section_ids`, que no está en la base de datos.
    fn with_proposing(&self, detail: Result<LearningDetail>) -> Result<LearningDetail> {
        let mut detail = detail?;
        detail.proposing_section_ids = self.inner.proposals.sections_of(detail.learning.id);
        detail.quiz_proposing_section_ids =
            self.inner.quiz_proposals.sections_of(detail.learning.id);
        Ok(detail)
    }

    /// Borra el plan con sus secciones y sus ejercicios: cancela sus
    /// operaciones en curso, borra las filas y después las carpetas internas
    /// y las imágenes de entorno de sus ejercicios (sin Docker, sigue
    /// adelante). Las carpetas de trabajo del usuario no se tocan.
    pub async fn delete_learning(&self, id: Uuid) -> Result<()> {
        let inner = &self.inner;
        learn::delete_learning(
            &inner.store,
            &inner.operations,
            self.runtime().as_ref(),
            &inner.paths,
            id,
            self.delete_wait(),
        )
        .await
    }

    pub fn set_section_done(&self, section_id: Uuid, done: bool) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::set_section_done(
            &self.inner.store,
            section_id,
            done,
        ))
    }

    pub fn set_section_code_exercises(&self, section_id: Uuid, on: bool) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::set_section_code_exercises(
            &self.inner.store,
            section_id,
            on,
        ))
    }

    pub fn move_section(&self, section_id: Uuid, direction: Direction) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::move_section(
            &self.inner.store,
            section_id,
            direction,
        ))
    }

    /// Quita la sección (sus ejercicios se quedan, sin sección); quitar la
    /// última que queda es `InvalidInput`.
    pub fn remove_section(&self, section_id: Uuid) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::remove_section(&self.inner.store, section_id))
    }

    /// Pide un plan directo nuevo (con las notas del repo guardadas, si las
    /// hay, sin volver a explorar) y sustituye las secciones. Espera a la IA;
    /// si falla, las secciones anteriores se conservan, y los ejercicios se
    /// quedan siempre (sin sección si la suya desaparece). Se niega
    /// (`InvalidInput`) si el plan tiene una exploración, una sección, otra
    /// regeneración o una operación de ejercicio en curso; mientras espera,
    /// el plan no admite exploraciones, secciones ni preparar ejercicios.
    pub async fn regenerate_plan(&self, learning_id: Uuid) -> Result<LearningDetail> {
        let inner = &self.inner;
        let detail = learn::regenerate_plan(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            &inner.regenerations,
            learning_id,
        )
        .await;
        self.with_proposing(detail)
    }

    /// Pide a la IA tres ejercicios de dificultad creciente para la sección
    /// (que debe tener contenido) y los guarda a continuación de los que ya
    /// tenga. Espera a la IA, sin operación en segundo plano. Se niega
    /// (`InvalidInput`) sin contenido, o si el plan se está regenerando o
    /// explorando. Si la IA no devuelve ningún ejercicio utilizable es
    /// `InvalidResponse`; si devuelve más de tres, se guardan los tres primeros.
    pub async fn propose_exercises(&self, section_id: Uuid) -> Result<Vec<Exercise>> {
        let inner = &self.inner;
        learn::propose_exercises(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            &inner.regenerations,
            &inner.proposals,
            section_id,
        )
        .await
    }

    /// Pide a la IA una ronda de cinco preguntas de decisión sobre la sección
    /// (que debe tener contenido) y la guarda como la ronda más reciente.
    /// Espera a la IA, sin operación en segundo plano. Se niega
    /// (`InvalidInput`) sin contenido, si el plan se está regenerando o
    /// explorando, o si ya se prepara una ronda para la sección. Las preguntas
    /// mal formadas se descartan; si no queda ninguna válida es
    /// `InvalidResponse` y no se guarda nada.
    pub async fn propose_quiz(&self, section_id: Uuid) -> Result<QuizRound> {
        let inner = &self.inner;
        learn::propose_quiz(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            &inner.regenerations,
            &inner.quiz_proposals,
            section_id,
        )
        .await
    }

    /// Genera (o vuelve a generar) el contenido de la sección en una
    /// operación `Section` en segundo plano y devuelve su id. Cada fragmento
    /// llega como evento `SectionDelta`; el contenido completo se guarda al
    /// terminar bien, y hasta entonces se conserva el anterior (si falla o se
    /// cancela, no cambia nada). Los fallos previos (sección, modelo, key)
    /// salen aquí sin crear la operación; con el plan explorándose o
    /// regenerándose, o con otra generación de la misma sección en curso, es
    /// `InvalidInput`.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo), es decir,
    /// desde un comando asíncrono de Tauri; fuera de él devuelve
    /// `Error::Internal` sin registrar nada.
    pub fn start_section(&self, section_id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        let job = learn::prepare_section(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            &inner.regenerations,
            section_id,
        )?;
        let target = job.target();
        let app = self.clone();
        self.start_operation(
            OperationKind::Section,
            target,
            move |id, cancel| async move {
                let inner = &app.inner;
                learn::run_section(&inner.store, &inner.operations, id, &cancel, job).await
            },
        )
    }

    /// Vuelve a explorar el repo del plan (exige permiso vigente) en una
    /// operación `Explore` que, al terminar, sustituye las notas y las
    /// secciones (los ejercicios se quedan, sin sección). Devuelve el id de
    /// la operación. Con una regeneración del plan o una operación de un
    /// ejercicio suyo en curso es `InvalidInput`.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo); fuera de
    /// él devuelve `Error::Internal` sin registrar nada.
    pub fn reexplore_learning(&self, learning_id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        inner.regenerations.require_idle(learning_id)?;
        learn::require_no_exercise_operation(&inner.operations, learning_id)?;
        let job = learn::prepare_reexploration(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            learning_id,
        )?;
        let target = job.target();
        let app = self.clone();
        self.start_operation(
            OperationKind::Explore,
            target,
            move |id, cancel| async move {
                let inner = &app.inner;
                learn::run_reexploration(&inner.store, &inner.operations, id, &cancel, job).await
            },
        )
    }
}
