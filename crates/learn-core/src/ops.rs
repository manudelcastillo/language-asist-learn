//! Registro en memoria de las operaciones en segundo plano (detección,
//! exploración, sección, ejercicios, tarjetas de repaso) y los eventos que la UI recibe de ellas.
//!
//! El registro no se persiste: al reiniciar la app no queda ninguna operación
//! en curso. La contabilidad usa un `Mutex` de std, así que se puede usar
//! desde cualquier hilo sin runtime asíncrono. Los eventos se emiten después
//! de cambiar el estado, con una copia, y nunca con el cerrojo tomado.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::ai::Usage;
use crate::explore::ExploreProgress;
use crate::{Error, Result};

/// Cuánto tiempo siguen listadas las operaciones terminadas.
const RETENTION: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OperationKind {
    Detect,
    Explore,
    Section,
    /// Prepara el entorno de un ejercicio.
    Prepare,
    /// Ejecuta el código del ejercicio.
    Run,
    /// Comprueba el ejercicio con sus tests.
    Check,
    Hint,
    Review,
    /// Escribe las tarjetas de un concepto teórico de repaso.
    Cards,
}

impl OperationKind {
    /// Si trabaja sobre un ejercicio (`Prepare`, `Run`, `Check`, `Hint`,
    /// `Review`).
    pub fn is_exercise(self) -> bool {
        self.exercise_class().is_some()
    }

    /// Clase de exclusión sobre un mismo ejercicio: `Prepare`, `Run` y
    /// `Check` comparten una; `Hint` y `Review` tienen una cada una. `None`
    /// para los tipos que no trabajan sobre un ejercicio.
    fn exercise_class(self) -> Option<u8> {
        match self {
            OperationKind::Prepare | OperationKind::Run | OperationKind::Check => Some(0),
            OperationKind::Hint => Some(1),
            OperationKind::Review => Some(2),
            OperationKind::Detect
            | OperationKind::Explore
            | OperationKind::Section
            | OperationKind::Cards => None,
        }
    }
}

/// Fase de una operación larga de ejercicio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OperationStage {
    Generating,
    PullingImage,
    Installing,
    Verifying,
    Repairing,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OperationStatus {
    Running,
    Done,
    Failed,
    Cancelled,
}

/// Error con el que terminó una operación: el mismo `{kind, message}` que
/// devuelven los comandos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationError {
    pub kind: String,
    pub message: String,
}

impl From<&Error> for OperationError {
    fn from(err: &Error) -> Self {
        OperationError {
            kind: err.kind(),
            message: err.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    pub id: Uuid,
    pub kind: OperationKind,
    pub repo_id: Option<Uuid>,
    pub learning_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    /// Tecnología de la que la operación crea un plan (exploración enfocada
    /// de `App::start_learning`); `None` en las demás.
    pub technology_id: Option<Uuid>,
    pub exercise_id: Option<Uuid>,
    /// Concepto de repaso del que se escriben las tarjetas (`Cards`).
    pub concept_id: Option<Uuid>,
    pub status: OperationStatus,
    pub progress: Option<ExploreProgress>,
    /// Fase actual de las operaciones de ejercicio.
    pub stage: Option<OperationStage>,
    /// Avance (0 a 100) de la fase actual, si se conoce.
    pub percent: Option<u8>,
    pub error: Option<OperationError>,
    pub usage: Usage,
}

impl Operation {
    fn target(&self) -> OperationTarget {
        OperationTarget {
            repo_id: self.repo_id,
            learning_id: self.learning_id,
            section_id: self.section_id,
            technology_id: self.technology_id,
            exercise_id: self.exercise_id,
            concept_id: self.concept_id,
        }
    }
}

/// Evento para la UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AppEvent {
    /// Estado completo de una operación tras cualquier cambio.
    Operation(Operation),
    /// Fragmento de texto generado para una sección.
    SectionDelta {
        operation_id: Uuid,
        section_id: Uuid,
        delta: String,
    },
    /// Fragmento de texto generado por una operación de ejercicio (pista,
    /// revisión).
    TextDelta { operation_id: Uuid, delta: String },
}

/// Destino de los eventos (en la app, la ventana de Tauri).
pub trait EventSink: Send + Sync {
    fn emit(&self, event: AppEvent);
}

/// Sumidero que descarta los eventos.
pub struct NullSink;

impl EventSink for NullSink {
    fn emit(&self, _event: AppEvent) {}
}

/// Sobre qué trabaja una operación. Dos operaciones en curso del mismo tipo
/// no pueden tener el mismo objetivo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OperationTarget {
    pub repo_id: Option<Uuid>,
    pub learning_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    pub technology_id: Option<Uuid>,
    pub exercise_id: Option<Uuid>,
    pub concept_id: Option<Uuid>,
}

/// Fuente de la hora para la retención; inyectable en los tests.
pub type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

struct Entry {
    op: Operation,
    token: CancellationToken,
    /// Se pidió cancelar: termine como termine, acaba `Cancelled`.
    cancel_requested: bool,
    finished_at: Option<Instant>,
}

pub struct Operations {
    sink: Arc<dyn EventSink>,
    clock: Clock,
    /// En orden de inicio.
    entries: Mutex<Vec<Entry>>,
}

impl Operations {
    pub fn new(sink: Arc<dyn EventSink>) -> Operations {
        Operations::with_clock(sink, Arc::new(Instant::now))
    }

    pub fn with_clock(sink: Arc<dyn EventSink>, clock: Clock) -> Operations {
        Operations {
            sink,
            clock,
            entries: Mutex::new(Vec::new()),
        }
    }

    /// Registra una operación `Running`. Falla con `InvalidInput` si ya hay
    /// otra en curso del mismo tipo y con los mismos tres ids.
    pub fn start(
        &self,
        kind: OperationKind,
        repo_id: Option<Uuid>,
        learning_id: Option<Uuid>,
        section_id: Option<Uuid>,
    ) -> Result<(Uuid, CancellationToken)> {
        self.start_target(
            kind,
            OperationTarget {
                repo_id,
                learning_id,
                section_id,
                ..OperationTarget::default()
            },
        )
    }

    /// Registra una operación `Running` sobre `target`. Falla con
    /// `InvalidInput` si ya hay otra en curso del mismo tipo y con el mismo
    /// objetivo, o si es de ejercicio y `target` no trae `exercise_id`.
    pub fn start_target(
        &self,
        kind: OperationKind,
        target: OperationTarget,
    ) -> Result<(Uuid, CancellationToken)> {
        if kind.exercise_class().is_some() && target.exercise_id.is_none() {
            return Err(Error::InvalidInput(
                "una operación de ejercicio necesita el id del ejercicio".into(),
            ));
        }
        let op = Operation {
            id: Uuid::new_v4(),
            kind,
            repo_id: target.repo_id,
            learning_id: target.learning_id,
            section_id: target.section_id,
            technology_id: target.technology_id,
            exercise_id: target.exercise_id,
            concept_id: target.concept_id,
            status: OperationStatus::Running,
            progress: None,
            stage: None,
            percent: None,
            error: None,
            usage: Usage::default(),
        };
        let token = CancellationToken::new();
        {
            let mut entries = self.lock_pruned();
            let duplicate = entries.iter().any(|entry| {
                entry.op.status == OperationStatus::Running
                    && match kind.exercise_class() {
                        Some(class) => {
                            entry.op.kind.exercise_class() == Some(class)
                                && entry.op.exercise_id == target.exercise_id
                        }
                        None => entry.op.kind == kind && entry.op.target() == target,
                    }
            });
            if duplicate {
                return Err(Error::InvalidInput(
                    "ya hay una operación en curso para este objetivo".into(),
                ));
            }
            entries.push(Entry {
                op: op.clone(),
                token: token.clone(),
                cancel_requested: false,
                finished_at: None,
            });
        }
        let id = op.id;
        self.sink.emit(AppEvent::Operation(op));
        Ok((id, token))
    }

    /// La operación en curso de tipo `kind` que crea un plan de la
    /// tecnología `technology_id`, si la hay.
    pub fn running_for_technology(&self, kind: OperationKind, technology_id: Uuid) -> Option<Uuid> {
        self.lock_pruned()
            .iter()
            .find(|entry| {
                entry.op.status == OperationStatus::Running
                    && entry.op.kind == kind
                    && entry.op.technology_id == Some(technology_id)
            })
            .map(|entry| entry.op.id)
    }

    /// Las operaciones en curso sobre el ejercicio, en orden de inicio.
    pub fn running_for_exercise(&self, exercise_id: Uuid) -> Vec<Operation> {
        self.running_where(|op| op.exercise_id == Some(exercise_id))
    }

    /// Las operaciones en curso del plan, en orden de inicio.
    pub fn running_for_learning(&self, learning_id: Uuid) -> Vec<Operation> {
        self.running_where(|op| op.learning_id == Some(learning_id))
    }

    fn running_where(&self, matches: impl Fn(&Operation) -> bool) -> Vec<Operation> {
        self.lock_pruned()
            .iter()
            .filter(|entry| entry.op.status == OperationStatus::Running && matches(&entry.op))
            .map(|entry| entry.op.clone())
            .collect()
    }

    pub fn progress(&self, id: Uuid, progress: ExploreProgress) {
        self.update_running(id, |op| op.progress = Some(progress));
    }

    /// Cambia la fase; `percent` (recortado a 0..=100) sustituye al anterior,
    /// y `None` lo borra.
    pub fn set_stage(&self, id: Uuid, stage: OperationStage, percent: Option<u8>) {
        self.update_running(id, |op| {
            op.stage = Some(stage);
            op.percent = percent.map(|p| p.min(100));
        });
    }

    pub fn add_usage(&self, id: Uuid, usage: Usage) {
        self.update_running(id, |op| op.usage = op.usage + usage);
    }

    /// Asocia el aprendizaje (la exploración crea el plan al terminar).
    pub fn set_learning(&self, id: Uuid, learning_id: Uuid) {
        self.update_running(id, |op| op.learning_id = Some(learning_id));
    }

    /// Emite un fragmento de texto de la sección si la operación sigue en curso.
    pub fn section_delta(&self, id: Uuid, section_id: Uuid, delta: &str) {
        let running = self
            .lock()
            .iter()
            .any(|entry| entry.op.id == id && entry.op.status == OperationStatus::Running);
        if running {
            self.sink.emit(AppEvent::SectionDelta {
                operation_id: id,
                section_id,
                delta: delta.to_owned(),
            });
        }
    }

    /// Emite un fragmento de texto de la operación si sigue en curso.
    pub fn text_delta(&self, id: Uuid, delta: &str) {
        let running = self
            .lock()
            .iter()
            .any(|entry| entry.op.id == id && entry.op.status == OperationStatus::Running);
        if running {
            self.sink.emit(AppEvent::TextDelta {
                operation_id: id,
                delta: delta.to_owned(),
            });
        }
    }

    /// Termina la operación y devuelve su estado final: `Done`, `Failed`, o
    /// `Cancelled` si el error es de cancelación o si se pidió cancelar
    /// (aunque la tarea acabara bien; el llamador debe descartar entonces su
    /// resultado). Si ya había terminado devuelve su estado sin cambiarlo;
    /// `None` si no existe.
    pub fn finish(&self, id: Uuid, result: Result<()>) -> Option<OperationStatus> {
        let op = {
            let mut entries = self.lock();
            let entry = entries.iter_mut().find(|entry| entry.op.id == id)?;
            if entry.op.status != OperationStatus::Running {
                return Some(entry.op.status);
            }
            match result {
                _ if entry.cancel_requested => entry.op.status = OperationStatus::Cancelled,
                Ok(()) => entry.op.status = OperationStatus::Done,
                Err(Error::Cancelled) => entry.op.status = OperationStatus::Cancelled,
                Err(err) => {
                    entry.op.status = OperationStatus::Failed;
                    entry.op.error = Some(OperationError::from(&err));
                }
            }
            entry.finished_at = Some((self.clock)());
            entry.op.clone()
        };
        let status = op.status;
        self.sink.emit(AppEvent::Operation(op));
        Some(status)
    }

    /// Pide cancelar: dispara el token de la operación. La operación sigue
    /// `Running` hasta que la tarea llama a [`Operations::finish`].
    pub fn cancel(&self, id: Uuid) -> Result<()> {
        let mut entries = self.lock();
        let entry = entries
            .iter_mut()
            .find(|entry| entry.op.id == id)
            .ok_or_else(|| Error::NotFound(format!("operación {id}")))?;
        if entry.op.status == OperationStatus::Running {
            entry.cancel_requested = true;
            entry.token.cancel();
        }
        Ok(())
    }

    pub fn get(&self, id: Uuid) -> Option<Operation> {
        self.lock_pruned()
            .iter()
            .find(|entry| entry.op.id == id)
            .map(|entry| entry.op.clone())
    }

    /// Las operaciones en curso y las terminadas en los últimos 10 minutos,
    /// en orden de inicio.
    pub fn list(&self) -> Vec<Operation> {
        self.lock_pruned()
            .iter()
            .map(|entry| entry.op.clone())
            .collect()
    }

    fn update_running(&self, id: Uuid, change: impl FnOnce(&mut Operation)) {
        let op = {
            let mut entries = self.lock();
            let Some(entry) = entries
                .iter_mut()
                .find(|entry| entry.op.id == id && entry.op.status == OperationStatus::Running)
            else {
                return;
            };
            change(&mut entry.op);
            entry.op.clone()
        };
        self.sink.emit(AppEvent::Operation(op));
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Entry>> {
        // Un pánico con el cerrojo tomado no deja el registro a medias: cada
        // cambio es una asignación simple.
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Toma el cerrojo tras quitar las terminadas hace más de 10 minutos.
    fn lock_pruned(&self) -> MutexGuard<'_, Vec<Entry>> {
        let now = (self.clock)();
        let mut entries = self.lock();
        entries.retain(|entry| {
            entry
                .finished_at
                .is_none_or(|at| now.saturating_duration_since(at) < RETENTION)
        });
        entries
    }
}
