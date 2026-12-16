//! Repaso espaciado: conceptos, tarjetas y rondas de preguntas.

use crate::Result;
use crate::learn;
use crate::ops::OperationKind;
use crate::quiz::{QuizRepo, QuizResult, QuizRound};
use crate::review::{
    CardInput, Concept, ConceptKind, ConceptRepo, ConceptStatus, Grade, ReviewSummary, local_today,
};
use crate::review::{actions, cards};
use uuid::Uuid;

use super::App;

impl App {
    /// "Me cuesta" en una lección: un concepto teórico activo, para hoy, por
    /// cada nombre (sin espacios alrededor; vacíos y repetidos fuera), con la
    /// nota. Sin nombres, el nombre es la nota cortada a 80 caracteres; sin
    /// nombres ni nota, `InvalidInput`. Un teórico activo del plan con el
    /// mismo nombre (sin distinguir mayúsculas) no se duplica: gana la nota
    /// si es nueva. Devuelve los conceptos afectados.
    ///
    /// Lanza [`App::start_concept_cards`] para cada concepto creado; si no
    /// se puede (sin IA, sin key, fuera del runtime de tokio), se ignora y
    /// el concepto queda sin tarjetas.
    pub fn add_section_concepts(
        &self,
        section_id: Uuid,
        names: Vec<String>,
        note: Option<String>,
    ) -> Result<Vec<Concept>> {
        let (concepts, created) =
            actions::add_section_concepts(&self.inner.store, section_id, names, note)?;
        for concept in &concepts {
            if created.contains(&concept.id) {
                self.launch_cards(concept);
            }
        }
        Ok(concepts)
    }

    /// Lanza las tarjetas de un concepto que acaba de crearse o activarse,
    /// si es teórico, está activo y no tiene ninguna. Si no se puede lanzar
    /// se ignora: el concepto queda sin tarjetas y se ofrece generarlas.
    fn launch_cards(&self, concept: &Concept) {
        if concept.kind == ConceptKind::Theory
            && concept.status == ConceptStatus::Active
            && concept.cards.is_empty()
        {
            let _ = self.start_concept_cards(concept.id);
        }
    }

    /// Tarjetas de un concepto teórico activo (`InvalidInput` si no lo es)
    /// escritas por la IA, en una operación `Cards` en segundo plano; con
    /// otra en curso para el mismo concepto, `InvalidInput`. Sin modelo o
    /// key falla como las demás operaciones, sin crear la operación. Las
    /// tarjetas que tuviera solo se sustituyen si la IA escribe al menos una
    /// válida.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo); fuera de
    /// él devuelve `Error::Internal` sin registrar nada.
    pub fn start_concept_cards(&self, id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        let job =
            cards::prepare_cards(&inner.store, inner.secrets.as_ref(), inner.http.clone(), id)?;
        let target = job.target();
        let app = self.clone();
        self.start_operation(OperationKind::Cards, target, move |id, cancel| async move {
            let inner = &app.inner;
            cards::run_cards(&inner.store, &inner.operations, id, &cancel, job).await
        })
    }

    /// "Me cuesta" en un ejercicio preparado (`InvalidInput` si no): un
    /// concepto práctico activo para hoy. Si ya tiene uno, lo activa si
    /// estaba sugerido o descartado y lo devuelve.
    pub fn add_exercise_concept(&self, exercise_id: Uuid) -> Result<Concept> {
        actions::add_exercise_concept(&self.inner.store, exercise_id)
    }

    /// Acepta una sugerencia o recupera un descartado: activo, caja 0, hoy.
    /// Si así se activa un teórico sin tarjetas, lanza sus tarjetas como
    /// [`App::add_section_concepts`].
    pub fn accept_concept(&self, id: Uuid) -> Result<Concept> {
        let (concept, activated) = actions::accept_concept(&self.inner.store, id)?;
        if activated {
            self.launch_cards(&concept);
        }
        Ok(concept)
    }

    /// Descarta una sugerencia (no se vuelve a sugerir). Un activo no se
    /// descarta: `InvalidInput`.
    pub fn dismiss_concept(&self, id: Uuid) -> Result<Concept> {
        actions::dismiss_concept(&self.inner.store, id)
    }

    /// Cambia el nombre (no vacío) y la nota (vacía la quita).
    pub fn update_concept(&self, id: Uuid, name: String, note: Option<String>) -> Result<Concept> {
        actions::update_concept(&self.inner.store, id, name, note)
    }

    /// Sustituye las tarjetas de un concepto teórico (como mucho 3, con
    /// pregunta y respuesta).
    /// La edición a mano gana: cancela la generación de tarjetas en curso
    /// del concepto, que acaba `Cancelled` sin tocar lo guardado.
    pub fn set_concept_cards(&self, id: Uuid, cards: Vec<CardInput>) -> Result<Concept> {
        let operations = &self.inner.operations;
        actions::set_concept_cards(&self.inner.store, id, cards, || {
            learn::cancel_concept_operations(operations, id)
        })
    }

    /// Borra el concepto con sus tarjetas y su historial, tras cancelar la
    /// generación de tarjetas en curso, si la hay.
    pub fn delete_concept(&self, id: Uuid) -> Result<()> {
        learn::cancel_concept_operations(&self.inner.operations, id);
        actions::delete_concept(&self.inner.store, id)
    }

    /// Vuelve a empezar un concepto activo: caja 0, para hoy.
    pub fn restart_concept(&self, id: Uuid) -> Result<Concept> {
        actions::restart_concept(&self.inner.store, id)
    }

    /// Califica el repaso de un concepto activo (`InvalidInput` si no lo
    /// está): nueva caja y fecha desde hoy (fecha local), historial y fin
    /// del repaso práctico en curso.
    pub fn grade_concept(&self, id: Uuid, grade: Grade) -> Result<Concept> {
        actions::grade_concept(&self.inner.store, id, grade)
    }

    /// "Rehacer ejercicio" de un concepto práctico activo: exactamente
    /// [`App::reset_exercise`] sobre su ejercicio (mismos errores) y, si va
    /// bien, guarda la hora de inicio del repaso. Devuelve lo mismo que
    /// `reset_exercise`.
    pub fn begin_practice_review(&self, id: Uuid) -> Result<Option<String>> {
        let inner = &self.inner;
        let paths = self.paths();
        actions::begin_practice_review(&inner.store, id, |exercise_id| {
            learn::reset_exercise(&inner.store, &inner.operations, paths, exercise_id)
        })
    }

    /// Las rondas de preguntas de la sección, la más reciente primero.
    pub fn quiz_rounds(&self, section_id: Uuid) -> Result<Vec<QuizRound>> {
        QuizRepo::rounds(&self.inner.store, section_id)
    }

    /// Corrige una ronda con una respuesta por pregunta, guarda el intento y
    /// sugiere a Repasar el concepto de cada pregunta fallada.
    pub fn finish_quiz(&self, round_id: Uuid, answers: Vec<u32>) -> Result<QuizResult> {
        QuizRepo::finish(&self.inner.store, round_id, answers)
    }

    /// Todos los conceptos (también sugeridos y descartados), por plan y
    /// nombre.
    pub fn concepts(&self) -> Result<Vec<Concept>> {
        self.inner.store.with_tx(ConceptRepo::list_in)
    }

    /// Los activos que tocan hoy (fecha local) o antes, por fecha y plan.
    pub fn due_concepts(&self) -> Result<Vec<Concept>> {
        let today = local_today();
        self.inner
            .store
            .with_tx(|conn| ConceptRepo::due_in(conn, today))
    }

    /// Cuántos tocan hoy y cuántas sugerencias esperan.
    pub fn review_summary(&self) -> Result<ReviewSummary> {
        let today = local_today();
        self.inner
            .store
            .with_tx(|conn| ConceptRepo::summary_in(conn, today))
    }
}
