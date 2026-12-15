import type {
  AiSettings,
  AppEvent,
  AppSettings,
  CardInput,
  Concept,
  ConnectionReport,
  Direction,
  DockerReport,
  Exercise,
  ExerciseDetail,
  FileContent,
  FileNode,
  FileRead,
  Grade,
  ImagesUsage,
  LearnerProfile,
  LearnerProfileInput,
  Learning,
  LearningDetail,
  ModelInfo,
  Operation,
  ProviderKind,
  QuizResult,
  QuizRound,
  Repo,
  ReviewSummary,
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

  // --- Ejercicios ---

  /** Estado de Docker con los comandos que lo arreglan. Nunca falla por Docker. */
  dockerStatus(): Promise<DockerReport>
  /**
   * Pide a la IA tres ejercicios (fácil, medio, difícil) para la sección y
   * los devuelve como esquemas (`outlined`). Espera a la IA. Exige que la
   * sección tenga contenido.
   */
  proposeExercises(sectionId: string): Promise<Exercise[]>
  /**
   * Prepara un ejercicio `outlined` o `failed` en segundo plano (operación
   * `prepare`); exige Docker listo (`dockerUnavailable`). Devuelve el id de
   * la operación.
   */
  startExercise(exerciseId: string): Promise<string>
  getExercise(id: string): Promise<ExerciseDetail>

  // --- Práctica con preguntas ---

  /** Enciende o apaga los ejercicios de código de la sección. */
  setSectionCodeExercises(sectionId: string, on: boolean): Promise<LearningDetail>
  /** Pide a la IA una ronda de preguntas para la sección. Espera a la IA. */
  proposeQuiz(sectionId: string): Promise<QuizRound>
  /** Rondas guardadas de la sección, de la más antigua a la más reciente. */
  quizRounds(sectionId: string): Promise<QuizRound[]>
  /** Guarda el intento (una opción por pregunta) y sugiere repasos de lo fallado. */
  finishQuiz(roundId: string, answers: number[]): Promise<QuizResult>

  // Archivos de la carpeta de trabajo de un ejercicio preparado. Las rutas
  // son relativas, con `/`, sin `.`, `..` ni partes vacías.

  /** Carpetas antes que archivos en cada nivel, y por nombre. */
  exerciseTree(id: string): Promise<FileNode[]>
  /** Un binario o un archivo de más de 1 MB es `invalidInput`. */
  readExerciseFile(id: string, path: string): Promise<FileContent>
  /** Crea o sustituye el archivo, y las carpetas que falten. */
  writeExerciseFile(id: string, path: string, text: string): Promise<FileContent>
  createExerciseDir(id: string, path: string): Promise<void>
  /** El destino no debe existir. */
  renameExerciseEntry(id: string, from: string, to: string): Promise<void>
  /** Borra un archivo o una carpeta entera. */
  deleteExerciseEntry(id: string, path: string): Promise<void>

  // Operaciones sobre un ejercicio: devuelven el id de la operación. Preparar
  // (y reconstruir), ejecutar y comprobar se excluyen en un mismo ejercicio.

  /** "Ejecutar": exige `canRun`, el entorno listo y Docker. */
  startRun(exerciseId: string): Promise<string>
  /** "Comprobar": exige un ejercicio `tested`, el entorno listo y Docker. */
  startCheck(exerciseId: string): Promise<string>
  /** Reconstruye el entorno (operación `prepare`); exige `tested` y Docker. */
  startRebuild(exerciseId: string): Promise<string>
  /** Pide una pista con `message`; el texto llega por `useTextStream`. */
  startHint(exerciseId: string, message: string): Promise<string>
  /** Pide la revisión de la solución; el texto llega por `useTextStream`. */
  startReview(exerciseId: string): Promise<string>
  /** Solo los `reviewOnly` con una revisión. */
  markExercisePassed(exerciseId: string): Promise<Exercise>
  /** Copia la solución de referencia a `_solucion/` en la carpeta de trabajo. */
  revealSolution(exerciseId: string): Promise<Exercise>
  /**
   * Mueve lo del usuario a `_copia-<fecha>/`, vuelve a poner el código de
   * partida y devuelve el nombre de la copia.
   */
  /**
   * "Restablecer archivos": devuelve el nombre de la copia, o `null` si la
   * carpeta ya no estaba y se ha vuelto a crear con el código de partida.
   */
  resetExercise(exerciseId: string): Promise<string | null>
  /** Cancela sus operaciones y lo borra; la carpeta de trabajo no se toca. */
  deleteExercise(exerciseId: string): Promise<void>
  /** Sin Docker, `{count: 0, bytes: 0}`. */
  envImagesUsage(): Promise<ImagesUsage>
  /** Borra las imágenes de entorno y devuelve cuántas. */
  removeEnvImages(): Promise<number>
  /** Abre la carpeta de trabajo en el gestor de archivos. */
  openExerciseFolder(exerciseId: string): Promise<void>

  // --- Repaso espaciado ---

  /**
   * "Me cuesta" en una lección: un concepto teórico activo por nombre (sin
   * nombres, el nombre es la nota cortada a 80 caracteres). Lanza las
   * tarjetas de los creados.
   */
  addSectionConcepts(sectionId: string, names: string[], note: string | null): Promise<Concept[]>
  /** "Me cuesta" en un ejercicio preparado: un concepto práctico activo. */
  addExerciseConcept(exerciseId: string): Promise<Concept>
  /** Acepta una sugerencia o recupera un descartado: activo, caja 0, hoy. */
  acceptConcept(id: string): Promise<Concept>
  /** Descarta una sugerencia (no se vuelve a sugerir). */
  dismissConcept(id: string): Promise<Concept>
  updateConcept(id: string, name: string, note: string | null): Promise<Concept>
  /** Sustituye las tarjetas (como mucho 3) de un concepto teórico. */
  setConceptCards(id: string, cards: CardInput[]): Promise<Concept>
  deleteConcept(id: string): Promise<void>
  /** Caja 0, para hoy. */
  restartConcept(id: string): Promise<Concept>
  gradeConcept(id: string, grade: Grade): Promise<Concept>
  /** "Rehacer ejercicio": como `resetExercise` y guarda la hora de inicio. */
  beginPracticeReview(id: string): Promise<string | null>
  /** Todos, también sugeridos y descartados. */
  listConcepts(): Promise<Concept[]>
  /** Los activos que tocan hoy o antes. */
  dueConcepts(): Promise<Concept[]>
  reviewSummary(): Promise<ReviewSummary>
  /** Operación `cards`: la IA escribe las tarjetas del concepto. Devuelve su id. */
  startConceptCards(id: string): Promise<string>

  // --- Operaciones ---

  /** En curso y terminadas hace menos de 10 minutos, en orden de inicio. */
  listOperations(): Promise<Operation[]>
  /** Pide cancelar; la operación acaba `cancelled` en su evento final. */
  cancelOperation(id: string): Promise<void>
  /**
   * Recibe los eventos del core (`app-event`). Devuelve la función que deja
   * de escuchar. Las páginas usan `useOperation`, `useSectionStream` y
   * `useTextStream`.
   */
  subscribe(listener: (event: AppEvent) => void): () => void
  /**
   * Cuando el usuario cierra la ventana, espera a `handler` antes de dejar
   * que se cierre (el handler acota su propia espera). Devuelve la función
   * que deja de escuchar.
   */
  onWindowClose(handler: () => Promise<void>): () => void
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
