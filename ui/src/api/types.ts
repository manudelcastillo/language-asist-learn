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
}

/** `learnings::LearningDetail`: el aprendizaje va aplanado (`#[serde(flatten)]`). */
export interface LearningDetail extends Learning {
  /** Ordenadas por `position`. */
  sections: Section[]
  /** Suma del uso de IA guardado para el plan. */
  usage: Usage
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

// --- Operaciones en segundo plano ---

/** `ops::OperationKind` */
export type OperationKind = 'detect' | 'explore' | 'section'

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
  status: OperationStatus
  /** En detecciones y exploraciones, tras la primera herramienta; en secciones, `null`. */
  progress: ExploreProgress | null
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

/** Todos los `kind` que puede devolver `error.rs` (`Error::kind`). */
export const ERROR_KINDS = [
  'db',
  'io',
  'notFound',
  'invalidInput',
  'secretStoreUnavailable',
  'missingApiKey',
  'cancelled',
  'internal',
  'ai.auth',
  'ai.rateLimited',
  'ai.network',
  'ai.timeout',
  'ai.refusal',
  'ai.invalidResponse',
  'ai.http',
  'ai.toolsUnsupported',
] as const

export type ErrorKind = (typeof ERROR_KINDS)[number]
