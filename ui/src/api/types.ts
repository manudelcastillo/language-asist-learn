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

/** Todos los `kind` que puede devolver `error.rs` (`Error::kind`). */
export const ERROR_KINDS = [
  'db',
  'io',
  'notFound',
  'invalidInput',
  'secretStoreUnavailable',
  'missingApiKey',
  'ai.auth',
  'ai.rateLimited',
  'ai.network',
  'ai.timeout',
  'ai.refusal',
  'ai.invalidResponse',
  'ai.http',
] as const

export type ErrorKind = (typeof ERROR_KINDS)[number]
