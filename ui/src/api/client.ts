import type {
  AiSettings,
  AppEvent,
  AppSettings,
  ConnectionReport,
  Direction,
  FileRead,
  LearnerProfile,
  LearnerProfileInput,
  Learning,
  LearningDetail,
  ModelInfo,
  Operation,
  ProviderKind,
  Repo,
  StartedLearning,
  StartLearning,
  TechStatus,
  Technology,
} from './types'

/** Contrato de la UI con el core. Un método por comando de Tauri. */
export interface ApiClient {
  getSettings(): Promise<AppSettings>
  saveSettings(settings: AppSettings): Promise<void>
  getProfile(): Promise<LearnerProfile | null>
  saveProfile(input: LearnerProfileInput): Promise<LearnerProfile>
  setApiKey(provider: ProviderKind, key: string): Promise<void>
  hasApiKey(provider: ProviderKind): Promise<boolean>
  deleteApiKey(provider: ProviderKind): Promise<void>
  /**
   * Modelos del proveedor descrito por `ai` (valores del formulario, sin
   * guardar). `apiKey`, si trae algo, se usa sin guardarla; si no, el core
   * usa la key del llavero. No guarda nada.
   */
  listModels(ai: AiSettings, apiKey?: string): Promise<ModelInfo[]>
  /** Como `listModels`, y comprueba si está el modelo efectivo de `ai`. */
  testConnection(ai: AiSettings, apiKey?: string): Promise<ConnectionReport>

  // --- Repositorios ---

  /** Añade la carpeta (sin permiso de lectura); si ya estaba, devuelve ese repo. */
  addRepo(path: string): Promise<Repo>
  /** Del actualizado más recientemente al más antiguo. */
  listRepos(): Promise<Repo[]>
  getRepo(id: string): Promise<Repo>
  /**
   * Borra el repo, sus tecnologías y lecturas, y cancela sus operaciones;
   * sus planes se quedan sin repo.
   */
  removeRepo(id: string): Promise<void>
  grantRepoPermission(id: string): Promise<Repo>
  /** Retira el permiso y cancela las operaciones en curso del repo. */
  revokeRepoPermission(id: string): Promise<Repo>
  /** Patrones del usuario; uno no válido es `invalidInput` y no se guarda nada. */
  setRepoExclusions(id: string, exclusions: string[]): Promise<Repo>
  /** Archivos leídos por la IA, del más reciente al más antiguo. */
  repoReads(id: string): Promise<FileRead[]>
  /** Exclusiones que se aplican siempre, además de las del usuario. */
  defaultExclusions(): Promise<string[]>
  /** Selector nativo de carpetas; `null` si el usuario cancela. */
  pickFolder(): Promise<string | null>

  // --- Tecnologías ---

  /** En orden de creación. */
  listTechnologies(repoId: string): Promise<Technology[]>
  /** Añade una palabra clave confirmada; si ya existe ese nombre, la confirma. */
  addKeyword(repoId: string, name: string): Promise<Technology>
  setTechnologyStatus(id: string, status: TechStatus): Promise<Technology>
  /** Lanza la detección (exige permiso) y devuelve el id de la operación. */
  startDetection(repoId: string): Promise<string>

  // --- Aprendizajes ---

  /**
   * Empieza un plan. Devuelve el plan si ya está (palabra clave, tecnología
   * con plan o de un repo sin permiso) o la operación `explore` que lo creará.
   */
  startLearning(req: StartLearning): Promise<StartedLearning>
  /** Del de actividad más reciente al más antiguo. */
  listLearnings(): Promise<Learning[]>
  getLearning(id: string): Promise<LearningDetail>
  /** Borra el plan con sus secciones y cancela sus operaciones. */
  deleteLearning(id: string): Promise<void>
  setSectionDone(sectionId: string, done: boolean): Promise<LearningDetail>
  moveSection(sectionId: string, direction: Direction): Promise<LearningDetail>
  /** Quitar la última sección que queda es `invalidInput`. */
  removeSection(sectionId: string): Promise<LearningDetail>
  /** Pide un plan nuevo y sustituye las secciones; espera a la IA. */
  regeneratePlan(learningId: string): Promise<LearningDetail>
  /** Vuelve a explorar el repo del plan (exige permiso); devuelve el id de la operación. */
  reexploreLearning(learningId: string): Promise<string>
  /** Genera el contenido de la sección en segundo plano; devuelve el id de la operación. */
  startSection(sectionId: string): Promise<string>

  // --- Operaciones ---

  /** En curso y terminadas hace menos de 10 minutos, en orden de inicio. */
  listOperations(): Promise<Operation[]>
  /** Pide cancelar; la operación acaba `cancelled` en su evento final. */
  cancelOperation(id: string): Promise<void>
  /**
   * Recibe los eventos del core (`app-event`). Devuelve la función que deja
   * de escuchar. Las páginas usan `useOperation` y `useSectionStream`.
   */
  subscribe(listener: (event: AppEvent) => void): () => void
}

/** Kind de los rechazos que no traen la forma `{kind, message}` del core. */
export const UNKNOWN_ERROR_KIND = 'unknown'

/**
 * Error del core. `kind` es uno de `ERROR_KINDS` (o `UNKNOWN_ERROR_KIND`)
 * y `message` el detalle legible que devuelve Rust.
 */
export class AppError extends Error {
  readonly kind: string

  constructor(kind: string, message: string) {
    super(message)
    this.name = 'AppError'
    this.kind = kind
  }

  /** Convierte un rechazo del IPC (`{kind, message}`) en `AppError`. */
  static from(raw: unknown): AppError {
    if (raw instanceof AppError) return raw
    if (isErrorPayload(raw)) return new AppError(raw.kind, raw.message)
    const message = raw instanceof Error ? raw.message : String(raw)
    return new AppError(UNKNOWN_ERROR_KIND, message)
  }
}

function isErrorPayload(raw: unknown): raw is { kind: string; message: string } {
  return (
    typeof raw === 'object' &&
    raw !== null &&
    typeof (raw as { kind?: unknown }).kind === 'string' &&
    typeof (raw as { message?: unknown }).message === 'string'
  )
}
