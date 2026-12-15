// Tipos del IPC con el core. Reflejan los structs de `crates/learn-core`
// tal como se serializan: structs en camelCase, enums en minúsculas y
// `Option<T>` como `T | null`.

/** `settings::ProviderKind` */
export type ProviderKind = 'anthropic' | 'openai' | 'ollama'

/** `settings::UiLanguage` */
export type UiLanguage = 'es' | 'en'

/** `settings::AiSettings` */
export interface AiSettings {
  provider: ProviderKind
  model: string | null
  anthropicBaseUrl: string
  openaiBaseUrl: string
  ollamaBaseUrl: string
}

/** `settings::AppSettings` */
export interface AppSettings {
  uiLanguage: UiLanguage
  /** `null`: el contenido generado sigue al idioma de la interfaz. */
  contentLanguage: UiLanguage | null
  ai: AiSettings
  /**
   * Carpeta de trabajo de los ejercicios tal como la escribió el usuario
   * (admite `~`); `null`: la de por defecto, `~/language-asist-learn`.
   */
  workspaceDir: string | null
}

/** `profile::Level` */
export type Level = 'beginner' | 'intermediate' | 'advanced' | 'expert'

/** `profile::KnownLanguage` */
export interface KnownLanguage {
  name: string
  level: Level
}

/** `profile::LearnerProfileInput` */
export interface LearnerProfileInput {
  knownLanguages: KnownLanguage[]
  /** `Option<u8>` en Rust: entero de 0 a 255. */
  yearsExperience: number | null
  projectKinds: string
  learningPreferences: string
  notes: string
}

/** `profile::LearnerProfile`: la entrada va aplanada (`#[serde(flatten)]`). */
export interface LearnerProfile extends LearnerProfileInput {
  /** UUID v4. */
  id: string
  /** RFC 3339 UTC. */
  updatedAt: string
}

/** `ai::ModelInfo` */
export interface ModelInfo {
  id: string
  displayName: string | null
}

/** `app::ConnectionReport` */
export interface ConnectionReport {
  /** El modelo efectivo de los ajustes está en la lista del proveedor. */
  modelFound: boolean
  modelsCount: number
}

/** `ai::Usage`: tokens gastados por una o varias llamadas a la IA. */
export interface Usage {
  /** Entrada a precio normal (incluye la que se escribe en caché). */
  inputTokens: number
  /** Entrada leída de la caché de prompts. */
  cachedInputTokens: number
  outputTokens: number
}

// --- Repositorios ---

/** `repos::Repo` */
export interface Repo {
  /** UUID v4. */
  id: string
  /** Ruta canónica de la carpeta. */
  path: string
  name: string
  /** RFC 3339 UTC; `null` sin permiso de lectura vigente. */
  permissionGrantedAt: string | null
  /** Solo las exclusiones del usuario, sin las de `defaultExclusions()`. */
  exclusions: string[]
  updatedAt: string
}

/** `repos::FileRead`: un archivo leído por la IA. */
export interface FileRead {
  /** Ruta relativa a la raíz del repo. */
  path: string
  /** Herramienta con la que se leyó (`read_file`, `search`). */
  operation: string
  readAt: string
}

// --- Tecnologías ---

/** `technologies::TechKind`; `internal` es un framework o módulo propio del repo. */
export type TechKind = 'language' | 'framework' | 'tool' | 'concept' | 'internal'

/** `technologies::Confidence` */
export type Confidence = 'high' | 'doubt'

/** `technologies::TechOrigin` */
export type TechOrigin = 'ai' | 'user'

/** `technologies::TechStatus` */
export type TechStatus = 'proposed' | 'confirmed' | 'discarded'

/** `technologies::Technology` */
export interface Technology {
  id: string
  repoId: string
  name: string
  kind: TechKind
  reason: string
  /** Rutas del repo que la delatan. */
  evidence: string[]
  confidence: Confidence
  /** Pregunta para el usuario cuando la confianza es `doubt`. */
  question: string | null
  origin: TechOrigin
  status: TechStatus
}

// --- Aprendizajes ---

/** `learnings::Learning`: un plan, sin sus secciones. */
export interface Learning {
  id: string
  /** Nombre de la tecnología o la palabra clave tal como se escribió. */
  technology: string
  technologyId: string | null
  repoId: string | null
  /** `null` si el plan no es de un repo o el repo se ha quitado. */
  repoName: string | null
  language: UiLanguage
  hasRepoNotes: boolean
  sectionsTotal: number
  sectionsDone: number
  updatedAt: string
}

/** `learnings::Section` */
export interface Section {
  id: string
  learningId: string
  /** 1..n dentro del plan. */
  position: number
  title: string
  goal: string
  concepts: string[]
  /** Markdown generado; `null` hasta que se genera. */
  content: string | null
  done: boolean
  /** Interruptor: la práctica de la sección incluye ejercicios de código. */
  codeExercises: boolean
}

/** `learnings::LearningDetail`: el aprendizaje va aplanado (`#[serde(flatten)]`). */
export interface LearningDetail extends Learning {
  /** Ordenadas por `position`. */
  sections: Section[]
  /**
   * Todos los ejercicios del plan: por sección y posición; los que no
   * tienen sección (se quitó o se regeneró el plan), al final.
   */
  exercises: Exercise[]
  /** Suma del uso de IA guardado para el plan. */
  usage: Usage
  /** Secciones con una propuesta de ejercicios esperando a la IA (en esta sesión de la app). */
  proposingSectionIds: string[]
  /** Secciones con una ronda de preguntas esperando a la IA (en esta sesión de la app). */
  quizProposingSectionIds: string[]
}

/** `quiz::QuizOption` */
export interface QuizOption {
  text: string
  /** Por qué esta opción es buena o mala. */
  why: string
}

/** `quiz::QuizQuestion`: 3 a 5 opciones, exactamente una mejor. */
export interface QuizQuestion {
  id: string
  position: number
  prompt: string
  concept: string
  options: QuizOption[]
  /** Índice de la mejor opción. */
  best: number
}

/** `quiz::QuizAttempt` */
export interface QuizAttempt {
  id: string
  roundId: string
  /** Opción elegida en cada pregunta, por posición. */
  answers: number[]
  correct: number
  total: number
  createdAt: string
}

/** `quiz::QuizRound` */
export interface QuizRound {
  id: string
  sectionId: string
  position: number
  questions: QuizQuestion[]
  lastAttempt: QuizAttempt | null
  createdAt: string
}

/** `quiz::QuizResult`: el intento y los conceptos sugeridos a Repasar. */
export interface QuizResult {
  attempt: QuizAttempt
  suggested: Concept[]
}

/** `learnings::Direction` */
export type Direction = 'up' | 'down'

/**
 * `learnings::StartLearning`: exactamente uno de los dos. La clave que no
 * se usa puede faltar (en Rust es `Option`).
 */
export type StartLearning =
  | { technologyId: string; keyword?: null }
  | { keyword: string; technologyId?: null }

/**
 * `learnings::StartedLearning`: el plan, si ya está (palabra clave, plan
 * directo o plan existente), o la exploración que lo creará; el plan llega
 * entonces en `learningId` de la operación terminada.
 */
export interface StartedLearning {
  learningId: string | null
  operationId: string | null
}

// --- Ejercicios ---

/** `exercises::Difficulty` */
export type Difficulty = 'easy' | 'medium' | 'hard'

/**
 * `exercises::ExerciseStatus`: `outlined` es solo el esquema (título, meta
 * y dificultad); `failed`, una preparación que no se pudo verificar (el
 * motivo va en `note`). Los dos se pueden preparar; `ready` y `passed` están
 * preparados.
 */
export type ExerciseStatus = 'outlined' | 'ready' | 'passed' | 'failed'

/** `exercises::ExerciseKind`: con tests y entorno, o solo de revisión por la IA. */
export type ExerciseKind = 'tested' | 'reviewOnly'

/** `exercises::Exercise` */
export interface Exercise {
  id: string
  learningId: string
  /** `null` si su sección se quitó o se regeneró el plan. */
  sectionId: string | null
  /** 1..n dentro de su sección (o de los que no tienen sección). */
  position: number
  title: string
  goal: string
  difficulty: Difficulty
  status: ExerciseStatus
  /** `null` hasta que se prepara. */
  kind: ExerciseKind | null
  /** Nota de la preparación (p. ej. por qué falló). */
  note: string | null
  /** Markdown del enunciado; `null` hasta que se prepara. */
  statement: string | null
  /** Tiene un comando para "Ejecutar". */
  canRun: boolean
  /** Carpeta de trabajo del usuario; `null` hasta que se prepara. */
  workspacePath: string | null
  /** La imagen de su entorno existe (si no, hay que reconstruirla). */
  envReady: boolean
  solutionRevealed: boolean
  updatedAt: string
}

/** `exercises::AttemptKind` */
export type AttemptKind = 'run' | 'check'

/** `exercises::Attempt`: una ejecución o una comprobación. */
export interface Attempt {
  id: string
  kind: AttemptKind
  /** Veredicto de "Comprobar"; `null` en "Ejecutar". */
  passed: boolean | null
  /** `null` si se agotó el tiempo. */
  exitCode: number | null
  timedOut: boolean
  durationMs: number
  /** Los últimos 200 KB de la salida. */
  output: string
  createdAt: string
}

/** `exercises::MessageRole` */
export type MessageRole = 'user' | 'assistant'

/** `exercises::ChatMessage`: un mensaje de la conversación de pistas. */
export interface ChatMessage {
  id: string
  role: MessageRole
  content: string
  createdAt: string
}

/** `exercises::Review`: revisión de la solución por la IA (Markdown). */
export interface Review {
  id: string
  content: string
  createdAt: string
}

/** `exercises::ExerciseDetail`: el ejercicio va aplanado (`#[serde(flatten)]`). */
export interface ExerciseDetail extends Exercise {
  /** Los últimos 20, el más reciente primero. */
  attempts: Attempt[]
  /** Por fecha. */
  messages: ChatMessage[]
  /** La última. */
  review: Review | null
}

/** `exercise_fs::NodeKind` */
export type NodeKind = 'file' | 'dir'

/** `exercise_fs::FileNode`: una entrada de la carpeta de trabajo. */
export interface FileNode {
  /** Relativa a la carpeta de trabajo, con `/`. */
  path: string
  kind: NodeKind
  /** Bytes, solo en archivos normales. */
  size: number | null
  /**
   * Carpeta de dependencias o de compilación (`node_modules`, `target`…): no
   * se copia al contenedor y su contenido no se lista. Solo viene si es `true`.
   */
  skipped?: boolean
}

/** `exercise_fs::FileContent`: un archivo de texto (como mucho 1 MB). */
export interface FileContent {
  path: string
  text: string
  /** RFC 3339 UTC: cambia si el archivo cambia en disco. */
  modifiedAt: string
}

/** Lo que falta para usar Docker (`runner::DockerStatus` sin `ready`). */
export type DockerProblem = 'notInstalled' | 'notRunning' | 'permissionDenied'

/** `runner::DockerStatus`: va con la clave `state` y, si está listo, su versión. */
export type DockerStatus = { state: 'ready'; version: string } | { state: DockerProblem }

/**
 * `runner::DockerReport`: el estado aplanado junto a los comandos que lo
 * arreglan en esta distribución (vacía si no se conocen o está listo).
 */
export type DockerReport = DockerStatus & { commands: string[] }

/** `runner::ImagesUsage`: imágenes de entorno de los ejercicios. */
export interface ImagesUsage {
  count: number
  /** Espacio propio de los entornos: sin las capas de las imágenes base, que comparten. */
  bytes: number
}

// --- Repaso espaciado ---

/** `review::ConceptKind` */
export type ConceptKind = 'theory' | 'practice'
/** `review::ConceptStatus` */
export type ConceptStatus = 'suggested' | 'active' | 'dismissed'
/** `review::Grade`: cómo ha ido el repaso. */
export type Grade = 'again' | 'good' | 'easy'

/** `review::Card` */
export interface Card {
  id: string
  conceptId: string
  position: number
  question: string
  /** Markdown. */
  answer: string
}

/** `review::CardInput` */
export interface CardInput {
  question: string
  answer: string
}

/** `review::Concept`: algo que repasar, de un plan (teórico) o de un ejercicio (práctico). */
export interface Concept {
  id: string
  learningId: string
  technology: string
  sectionId: string | null
  sectionTitle: string | null
  exerciseId: string | null
  exerciseTitle: string | null
  kind: ConceptKind
  name: string
  note: string | null
  status: ConceptStatus
  /** `auto`: sugerido por la detección. */
  source: 'manual' | 'auto'
  /** Por qué se sugirió; `null` si no es una sugerencia automática. */
  reason: 'failedChecks' | 'hint' | 'quiz' | null
  /** La "caja", de 0 a 5. */
  level: number
  /** Fecha local `YYYY-MM-DD` del próximo repaso. */
  dueOn: string
  reviewedAt: string | null
  /** Hora de inicio del repaso práctico en curso. */
  reviewStartedAt: string | null
  reviewCount: number
  cards: Card[]
  createdAt: string
  updatedAt: string
}

/** `review::ReviewSummary`: lo que toca hoy y las sugerencias pendientes. */
export interface ReviewSummary {
  due: number
  suggested: number
}

// --- Operaciones en segundo plano ---

/**
 * `ops::OperationKind`. Las de ejercicio llevan `exerciseId`; `prepare`
 * prepara un ejercicio o reconstruye su entorno.
 */
export type OperationKind =
  | 'detect'
  | 'explore'
  | 'section'
  | 'prepare'
  | 'run'
  | 'check'
  | 'hint'
  | 'review'
  /** Tarjetas de repaso de un concepto teórico; lleva `conceptId`. */
  | 'cards'

/** `ops::OperationStage`: fase de una operación de ejercicio. */
export type OperationStage =
  | 'generating'
  | 'pullingImage'
  | 'installing'
  | 'verifying'
  | 'repairing'
  | 'running'

/** `ops::OperationStatus` */
export type OperationStatus = 'running' | 'done' | 'failed' | 'cancelled'

/** `explore::ExploreProgress`: avance tras cada herramienta ejecutada. */
export interface ExploreProgress {
  steps: number
  maxSteps: number
  bytesRead: number
  maxBytes: number
  /** Lo último que se ha hecho, en inglés neutro (`read_file src/main.rs`). */
  activity: string | null
}

/** `ops::OperationError`: el mismo `{kind, message}` que rechazan los comandos. */
export interface OperationError {
  kind: string
  message: string
}

/** `ops::Operation`: estado completo de una operación. */
export interface Operation {
  id: string
  kind: OperationKind
  repoId: string | null
  /** En una exploración que crea un plan, se rellena al crearlo. */
  learningId: string | null
  sectionId: string | null
  /** Tecnología de la que la exploración crea un plan; `null` en las demás. */
  technologyId: string | null
  /** En las operaciones de ejercicio; en las demás, `null`. */
  exerciseId: string | null
  /** En las tarjetas de repaso (`cards`); en las demás, `null`. */
  conceptId: string | null
  status: OperationStatus
  /** En detecciones y exploraciones, tras la primera herramienta; en secciones, `null`. */
  progress: ExploreProgress | null
  /** Fase actual de las operaciones de ejercicio, si se conoce. */
  stage: OperationStage | null
  /** Avance (0 a 100) de la fase actual, si se conoce. */
  percent: number | null
  /** Solo con `status: 'failed'`. */
  error: OperationError | null
  usage: Usage
}

/**
 * `ops::AppEvent`, el payload del evento `app-event`. En `operation` los
 * campos de la operación van aplanados junto a `type`.
 */
export type AppEvent =
  | ({ type: 'operation' } & Operation)
  | { type: 'sectionDelta'; operationId: string; sectionId: string; delta: string }
  /** Texto de una pista o una revisión mientras se genera. */
  | { type: 'textDelta'; operationId: string; delta: string }

/** Todos los `kind` que puede devolver `error.rs` (`Error::kind`). */
export const ERROR_KINDS = [
  'db',
  'io',
  'notFound',
  'invalidInput',
  'secretStoreUnavailable',
  'missingApiKey',
  'cancelled',
  'dockerUnavailable',
  'docker',
  'exerciseUnverifiable',
  'internal',
  'ai.auth',
  'ai.rateLimited',
  'ai.network',
  'ai.timeout',
  'ai.refusal',
  'ai.invalidResponse',
  'ai.http',
  'ai.toolsUnsupported',
  'ai.truncated',
] as const

export type ErrorKind = (typeof ERROR_KINDS)[number]
