import { AppError, type ApiClient } from './client'
import { FakeWorkspace, slug, type FileMap, type StoredExercise } from './fakeExercises'
import { effectiveModel } from './models'
import type {
  AiSettings,
  AppEvent,
  AppSettings,
  Attempt,
  Card,
  CardInput,
  ChatMessage,
  Concept,
  ConnectionReport,
  Difficulty,
  Direction,
  DockerProblem,
  DockerReport,
  Exercise,
  ExerciseDetail,
  ExerciseKind,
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
  OperationError,
  OperationKind,
  ProviderKind,
  QuizResult,
  QuizRound,
  Repo,
  Review,
  ReviewSummary,
  Section,
  StartedLearning,
  StartLearning,
  TechStatus,
  Technology,
  Usage,
} from './types'

/** Ajustes por defecto del core (`AppSettings::default()`), en español. */
export function makeSettings(overrides: Partial<AppSettings> = {}): AppSettings {
  return {
    uiLanguage: 'es',
    contentLanguage: null,
    ai: {
      provider: 'anthropic',
      model: null,
      anthropicBaseUrl: 'https://api.anthropic.com',
      openaiBaseUrl: 'https://api.openai.com/v1',
      ollamaBaseUrl: 'http://localhost:11434',
    },
    workspaceDir: null,
    ...overrides,
  }
}

/** Entrada de perfil válida para tests. */
export function makeProfileInput(overrides: Partial<LearnerProfileInput> = {}): LearnerProfileInput {
  return {
    knownLanguages: [{ name: 'Python', level: 'intermediate' }],
    yearsExperience: null,
    projectKinds: '',
    learningPreferences: '',
    notes: '',
    ...overrides,
  }
}

/** Operación `running` sin objetivo ni progreso; los tests ponen lo que usan. */
export function makeOperation(overrides: Partial<Operation> = {}): Operation {
  return {
    id: crypto.randomUUID(),
    kind: 'detect',
    repoId: null,
    learningId: null,
    sectionId: null,
    technologyId: null,
    exerciseId: null,
    conceptId: null,
    status: 'running',
    progress: null,
    stage: null,
    percent: null,
    error: null,
    usage: noUsage(),
    ...overrides,
  }
}

function noUsage(): Usage {
  return { inputTokens: 0, cachedInputTokens: 0, outputTokens: 0 }
}

function addUsage(a: Usage, b: Usage): Usage {
  return {
    inputTokens: a.inputTokens + b.inputTokens,
    cachedInputTokens: a.cachedInputTokens + b.cachedInputTokens,
    outputTokens: a.outputTokens + b.outputTokens,
  }
}

/** `repos::DEFAULT_EXCLUSIONS` */
const DEFAULT_EXCLUSIONS = [
  '.env',
  '.env.*',
  '*.pem',
  '*.key',
  'id_rsa*',
  'id_ed25519*',
  'id_ecdsa*',
  'id_dsa*',
  '*.p12',
  '*.pfx',
  '*.keystore',
  'credentials*.json',
  'secrets.*',
  '*.kdbx',
  '.netrc',
  '.npmrc',
  '.pypirc',
]

/** Secciones de un plan nuevo, como las que generaría la IA. */
const GENERATED_SECTIONS = 5

/** Docker listo, como en este equipo. */
const DOCKER_READY: DockerReport = { state: 'ready', version: '29.1', commands: [] }

/** `runner::DockerStatus` como texto, para el mensaje de `dockerUnavailable`. */
const DOCKER_PROBLEMS: Record<DockerProblem, string> = {
  notInstalled: 'Docker no está instalado',
  notRunning: 'el servicio de Docker no está en marcha',
  permissionDenied: 'sin permiso para usar Docker',
}

/** Lo que ocupa cada imagen de entorno en `envImagesUsage`. */
const ENV_IMAGE_BYTES = 512 * 1024 * 1024

/** Intentos que devuelve el detalle como mucho (`exercises::DETAIL_ATTEMPTS`). */
const DETAIL_ATTEMPTS = 20

/** `tutor::MAX_MESSAGE_CHARS` */
const MAX_MESSAGE_CHARS = 4000

/** Dificultades de los tres esquemas de `proposeExercises`. */
const PROPOSED: Difficulty[] = ['easy', 'medium', 'hard']

/** Clase de exclusión de las operaciones de ejercicio (`OperationKind::exercise_class`). */
const EXERCISE_CLASS: Partial<Record<OperationKind, number>> = {
  prepare: 0,
  run: 0,
  check: 0,
  hint: 1,
  review: 2,
}

/** `review::INTERVALS_DAYS`: días hasta el próximo repaso tras subir a la caja 1 a 5. */
const INTERVALS_DAYS = [1, 3, 7, 16, 35]
const MAX_LEVEL = 5
/** `review::MAX_CARDS` */
const MAX_CARDS = 3
/** "Comprobar" fallidos que hacen sugerir un ejercicio (`FAILED_CHECKS_TO_SUGGEST`). */
const FAILED_CHECKS_TO_SUGGEST = 2
/** Longitud del nombre de un concepto creado solo desde el texto. */
const NAME_FROM_NOTE_CHARS = 80

/** Las tarjetas que escribe la IA en el cliente falso. */
const DEFAULT_CARDS: CardInput[] = [
  { question: 'Pregunta de prueba 1', answer: 'Respuesta de prueba 1' },
  { question: 'Pregunta de prueba 2', answer: 'Respuesta de prueba 2' },
]

/** `YYYY-MM-DD` de la fecha local, `days` días después de hoy. */
function localDate(days = 0): string {
  const d = new Date()
  d.setDate(d.getDate() + days)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

/** `review::schedule`: nueva caja y fecha tras calificar un concepto en la caja `level`. */
function scheduleBox(level: number, grade: Grade): { level: number; dueOn: string } {
  const next =
    grade === 'again' ? 0 : Math.min(level + (grade === 'easy' ? 2 : 1), MAX_LEVEL)
  return { level: next, dueOn: localDate(next === 0 ? 1 : INTERVALS_DAYS[next - 1]) }
}

/** `review::same_name`: sin espacios alrededor y sin distinguir mayúsculas. */
function sameName(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase()
}

/** El texto sin espacios alrededor; vacío es `null`. */
function cleanText(text: string | null): string | null {
  const clean = text?.trim() ?? ''
  return clean === '' ? null : clean
}

const compareText = (a: string, b: string) => a.toLowerCase().localeCompare(b.toLowerCase())

const NOT_PREPARED = 'entrada no válida: el ejercicio aún no está preparado'
const BUSY =
  'entrada no válida: el ejercicio tiene una operación en curso (preparar, ejecutar o comprobar): espera a que termine o cancélala'

/** Código de partida por defecto de un ejercicio preparado. */
const DEFAULT_STARTER: FileMap = { 'src/main.py': 'def suma(a, b):\n    pass\n' }
const DEFAULT_SOLUTION: FileMap = { 'src/main.py': 'def suma(a, b):\n    return a + b\n' }

/** `technologies::name_key`: recortado, espacios reducidos y en minúsculas. */
function nameKey(name: string): string {
  return name.trim().split(/\s+/).join(' ').toLowerCase()
}

function isTerminal(op: Operation): boolean {
  return op.status !== 'running'
}

function now(): string {
  return new Date().toISOString()
}

/** Una tecnología para `seedTechnologies` o la detección: solo `name` es obligatorio. */
export type TechnologySeed = Partial<Omit<Technology, 'repoId'>> & { name: string }

/** Un plan para `seedLearning`; lo que falta toma valores de prueba. */
export interface LearningSeed
  extends Partial<Omit<Learning, 'sectionsTotal' | 'sectionsDone' | 'repoName'>> {
  /** Por defecto, 5 secciones generadas. */
  sections?: Partial<Omit<Section, 'learningId' | 'position'>>[]
  usage?: Usage
}

export type { FileMap } from './fakeExercises'

/**
 * Un ejercicio para `seedExercise`. Por defecto está preparado (`ready`,
 * `tested`, con entorno) en la primera sección de un plan nuevo; con
 * `status: 'outlined'` o `'failed'` queda sin preparar (sin enunciado, tipo,
 * carpeta ni archivos). Lo que no se indica se deduce de `status` y `kind`.
 */
export interface ExerciseSeed extends Partial<Omit<Exercise, 'learningId' | 'sectionId'>> {
  /** Plan del ejercicio; por defecto, uno nuevo de `seedLearning()`. */
  learningId?: string
  /** Por defecto, la primera sección del plan; `null`, sin sección. */
  sectionId?: string | null
  /** Código de partida de un ejercicio preparado (además del `README.md` con el enunciado). */
  files?: FileMap
  /** Solución de referencia (la que copia `revealSolution`). */
  solution?: FileMap
  /** El más reciente primero. */
  attempts?: Attempt[]
  messages?: ChatMessage[]
  review?: Review | null
}

/** Lo que deja una preparación terminada bien (`completeOperation` de un `prepare`). */
export interface PrepareResult {
  /** Por defecto, `tested`. */
  kind?: ExerciseKind
  statement?: string
  note?: string | null
  /** Por defecto, si es `tested`. */
  canRun?: boolean
  /** Por defecto, si es `tested`. */
  envReady?: boolean
  /** Código de partida (por defecto, uno de prueba). */
  files?: FileMap
  solution?: FileMap
}

/** El resultado de "Ejecutar" o "Comprobar" (`completeOperation` de un `run` o `check`). */
export interface AttemptResult {
  /** Veredicto de "Comprobar" (por defecto pasa); en "Ejecutar" siempre `null`. */
  passed?: boolean
  /** Por defecto 0, o 1 si no pasa, o `null` si se agotó el tiempo. */
  exitCode?: number | null
  timedOut?: boolean
  durationMs?: number
  output?: string
}

/** Efecto que aplica `completeOperation` según el tipo de operación. */
export interface CompleteOptions {
  /**
   * `detect`: tecnologías detectadas, que se fusionan como en el core (las
   * existentes conservan origen y estado; las nuevas entran como propuestas
   * de la IA; las propuestas sin decidir que ya no salen se borran).
   */
  technologies?: TechnologySeed[]
  /**
   * `section`: el Markdown que se guarda; `hint`: la respuesta del tutor;
   * `review`: la revisión. Por defecto, un texto de prueba.
   */
  content?: string
  /**
   * `prepare` de un ejercicio sin preparar: el ejercicio preparado. Un
   * `prepare` de uno ya preparado es una reconstrucción y solo deja el
   * entorno listo.
   */
  prepare?: PrepareResult
  /**
   * `cards`: las tarjetas que escribe la IA (como mucho 3; por defecto, 2
   * fijas). Sin ninguna válida no se toca lo guardado.
   */
  cards?: CardInput[]
  /** `run` y `check`: el intento que se guarda (una comprobación que pasa supera el ejercicio). */
  attempt?: AttemptResult
  /** Uso que se suma a la operación (y al plan, si tiene). */
  usage?: Usage
}

/** Un concepto para `seedConcept`; lo que falta toma valores de prueba. */
export interface ConceptSeed
  extends Partial<
    Omit<Concept, 'technology' | 'sectionTitle' | 'exerciseTitle' | 'cards' | 'learningId'>
  > {
  /** Plan del concepto; por defecto, el del ejercicio o la sección, o uno nuevo. */
  learningId?: string
  cards?: CardInput[]
}

/** Plan guardado: el `Learning` sin los campos que se calculan al leer. */
type StoredLearning = Omit<
  LearningDetail,
  'sectionsTotal' | 'sectionsDone' | 'repoName' | 'exercises' | 'proposingSectionIds' | 'quizProposingSectionIds'
>

type OperationTarget = Pick<
  Operation,
  'repoId' | 'learningId' | 'sectionId' | 'technologyId' | 'exerciseId' | 'conceptId'
>

const NO_TARGET: OperationTarget = {
  repoId: null,
  learningId: null,
  sectionId: null,
  technologyId: null,
  exerciseId: null,
  conceptId: null,
}

const DEFAULT_MODELS: Record<ProviderKind, ModelInfo[]> = {
  anthropic: [{ id: 'claude-opus-5-5', displayName: 'Claude Opus 5.5' }],
  openai: [],
  ollama: [],
}

export interface FakeClientOptions {
  settings?: Partial<AppSettings>
  profile?: LearnerProfile | null
  /** Modelos que devuelve `listModels` por proveedor. */
  models?: Partial<Record<ProviderKind, ModelInfo[]>>
  apiKeys?: Partial<Record<ProviderKind, string>>
  /** Lo que devuelve `pickFolder` (por defecto `null`: el usuario cancela). */
  pickedFolder?: string | null
  /** Lo que devuelve `dockerStatus` (por defecto, listo); se cambia con `setDocker`. */
  docker?: DockerReport
}

type Method = keyof ApiClient

/**
 * `ApiClient` en memoria para tests. Reproduce las validaciones y reglas del
 * core que usan las páginas (perfil, API keys, permiso de los repos,
 * operaciones duplicadas, cancelaciones en cascada, requisitos de los
 * ejercicios y de Docker) y devuelve copias, nunca referencias a su estado.
 *
 * Las operaciones (`startDetection`, `startLearning` con exploración,
 * `reexploreLearning`, `startSection`, `startConceptCards` y las de ejercicio) se quedan
 * `running`: el test las avanza con `updateOperation` (fase, porcentaje,
 * progreso) o `emit` (fragmentos) y las termina con `completeOperation` o
 * `failOperation`. No comprueba modelo ni key en las operaciones de IA:
 * para esos errores, `failWith`.
 *
 * Los ejercicios preparados tienen su carpeta de trabajo en memoria;
 * `touchFile` simula que otro programa cambia un archivo en disco.
 */
export class FakeClient implements ApiClient {
  private settings: AppSettings
  private profile: LearnerProfile | null
  private readonly models: Record<ProviderKind, ModelInfo[]>
  private readonly apiKeys: Partial<Record<ProviderKind, string>>
  private readonly pickedFolder: string | null
  private readonly failures = new Map<Method, AppError>()
  private repos: Repo[] = []
  private readonly reads = new Map<string, FileRead[]>()
  private technologies: Technology[] = []
  private learnings: StoredLearning[] = []
  private exercises: StoredExercise[] = []
  /**
   * Secciones con una propuesta en curso, como el guarda del core: salen en
   * `proposingSectionIds` y `proposeExercises` se niega. Los tests las ponen
   * y quitan a mano para simular una petición de otra visita.
   */
  readonly proposingSections = new Set<string>()
  /** Lo mismo para las rondas de preguntas (`quizProposingSectionIds`). */
  readonly quizProposingSections = new Set<string>()
  /** Rondas guardadas, por orden de creación. */
  private rounds: QuizRound[] = []
  private docker: DockerReport
  /** En orden de inicio. */
  private concepts: Concept[] = []
  private readonly operations: Operation[] = []
  private readonly listeners = new Set<(event: AppEvent) => void>()
  private readonly closeHandlers = new Set<() => Promise<void>>()
  /** Ejercicios cuya carpeta de trabajo ya no está (`removeWorkspace`). */
  private readonly missingWorkspaces = new Set<string>()

  constructor(options: FakeClientOptions = {}) {
    this.settings = makeSettings(options.settings)
    this.profile = structuredClone(options.profile ?? null)
    this.models = { ...DEFAULT_MODELS, ...options.models }
    this.apiKeys = { ...options.apiKeys }
    this.pickedFolder = options.pickedFolder ?? null
    this.docker = structuredClone(options.docker ?? DOCKER_READY)
  }

  /** Hace que `method` rechace con `error` hasta llamar a `clearFailure`. */
  failWith(method: Method, error: AppError): void {
    this.failures.set(method, error)
  }

  clearFailure(method: Method): void {
    this.failures.delete(method)
  }

  async getSettings(): Promise<AppSettings> {
    this.check('getSettings')
    return structuredClone(this.settings)
  }

  async saveSettings(settings: AppSettings): Promise<void> {
    this.check('saveSettings')
    this.settings = structuredClone(settings)
  }

  async getProfile(): Promise<LearnerProfile | null> {
    this.check('getProfile')
    return structuredClone(this.profile)
  }

  async saveProfile(input: LearnerProfileInput): Promise<LearnerProfile> {
    this.check('saveProfile')
    if (input.knownLanguages.length === 0) {
      throw new AppError('invalidInput', 'entrada no válida: indica al menos un lenguaje conocido')
    }
    if (input.knownLanguages.some((k) => k.name.trim() === '')) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: el nombre del lenguaje no puede estar vacío',
      )
    }
    this.profile = {
      ...structuredClone(input),
      knownLanguages: input.knownLanguages.map((k) => ({ ...k, name: k.name.trim() })),
      id: this.profile?.id ?? crypto.randomUUID(),
      updatedAt: new Date().toISOString(),
    }
    return structuredClone(this.profile)
  }

  async setApiKey(provider: ProviderKind, key: string): Promise<void> {
    this.check('setApiKey')
    if (provider === 'ollama') {
      throw new AppError('invalidInput', 'entrada no válida: Ollama no usa API key')
    }
    if (key.trim() === '') {
      throw new AppError('invalidInput', 'entrada no válida: la API key está vacía')
    }
    this.apiKeys[provider] = key.trim()
  }

  async hasApiKey(provider: ProviderKind): Promise<boolean> {
    this.check('hasApiKey')
    return provider !== 'ollama' && this.apiKeys[provider] !== undefined
  }

  async deleteApiKey(provider: ProviderKind): Promise<void> {
    this.check('deleteApiKey')
    delete this.apiKeys[provider]
  }

  async listModels(ai: AiSettings, apiKey?: string): Promise<ModelInfo[]> {
    this.check('listModels')
    return this.modelsOf(ai.provider, apiKey)
  }

  async testConnection(ai: AiSettings, apiKey?: string): Promise<ConnectionReport> {
    this.check('testConnection')
    const models = this.modelsOf(ai.provider, apiKey)
    const effective = effectiveModel(ai)
    return {
      modelFound: models.some((m) => m.id === effective),
      modelsCount: models.length,
    }
  }

  // --- Ayudas para tests ---

  /** Guarda un repo (sin permiso salvo que se indique) y lo devuelve. */
  seedRepo(overrides: Partial<Repo> = {}): Repo {
    const name = overrides.name ?? `repo-${this.repos.length + 1}`
    const repo: Repo = {
      id: crypto.randomUUID(),
      path: `/home/usuario/proyectos/${name}`,
      name,
      permissionGrantedAt: null,
      exclusions: [],
      updatedAt: now(),
      ...overrides,
    }
    this.repos.push(repo)
    return structuredClone(repo)
  }

  /** Añade lecturas de la IA al repo (las más recientes primero). */
  seedReads(repoId: string, reads: FileRead[]): void {
    this.reads.set(repoId, [...structuredClone(reads), ...(this.reads.get(repoId) ?? [])])
  }

  /** Guarda tecnologías del repo, por defecto propuestas por la IA con confianza alta. */
  seedTechnologies(repoId: string, seeds: TechnologySeed[]): Technology[] {
    const created = seeds.map((seed) => this.newTechnology(repoId, seed))
    this.technologies.push(...created)
    return structuredClone(created)
  }

  /** Guarda un plan (por defecto de "Rust", sin repo y con 5 secciones) y devuelve su detalle. */
  seedLearning(seed: LearningSeed = {}): LearningDetail {
    const { sections, usage, ...learning } = seed
    const id = learning.id ?? crypto.randomUUID()
    const technology = learning.technology ?? 'Rust'
    const stored: StoredLearning = {
      id,
      technology,
      technologyId: null,
      repoId: null,
      language: this.contentLanguage(),
      hasRepoNotes: false,
      updatedAt: now(),
      ...learning,
      sections: sections
        ? sections.map((s, i) => ({
            ...this.newSection(id, technology, i + 1),
            ...s,
            learningId: id,
            position: i + 1,
          }))
        : this.newSections(id, technology),
      usage: usage ?? noUsage(),
    }
    this.learnings.push(stored)
    return this.detail(stored)
  }

  /** Guarda un ejercicio (ver `ExerciseSeed`) y devuelve su detalle. */
  seedExercise(seed: ExerciseSeed = {}): ExerciseDetail {
    const {
      learningId,
      sectionId,
      files,
      solution,
      attempts,
      messages,
      review,
      ...fields
    } = seed
    const learning = this.findLearning(learningId ?? this.seedLearning().id)
    const section = sectionId === undefined ? (learning.sections[0]?.id ?? null) : sectionId
    const status = fields.status ?? 'ready'
    const prepared = status === 'ready' || status === 'passed'
    const kind = fields.kind !== undefined ? fields.kind : prepared ? 'tested' : null
    const title = fields.title ?? `Ejercicio ${this.exercises.length + 1}`
    const exercise: Exercise = {
      id: crypto.randomUUID(),
      position: this.nextPosition(learning.id, section),
      goal: `Practicar: ${title}`,
      difficulty: 'medium',
      note: null,
      statement: prepared ? `# ${title}\n\nEnunciado de prueba.` : null,
      canRun: kind === 'tested',
      workspacePath: prepared ? this.workspacePath(learning, title) : null,
      envReady: kind === 'tested',
      solutionRevealed: false,
      updatedAt: now(),
      ...fields,
      learningId: learning.id,
      sectionId: section,
      title,
      status,
      kind,
    }
    const stored: StoredExercise = {
      exercise,
      attempts: structuredClone(attempts ?? []),
      messages: structuredClone(messages ?? []),
      review: structuredClone(review ?? null),
      workspace: new FakeWorkspace(),
      starter: { ...(files ?? DEFAULT_STARTER) },
      solution: { ...(solution ?? DEFAULT_SOLUTION) },
    }
    if (prepared) this.restoreStarter(stored)
    this.exercises.push(stored)
    return this.exerciseDetail(stored)
  }

  /**
   * Guarda un concepto (ver `ConceptSeed`) y lo devuelve. Por defecto es
   * teórico, activo, de la primera sección de un plan nuevo, en la caja 0 y
   * para hoy; con `exerciseId` es práctico y toma su plan y sección.
   */
  seedConcept(seed: ConceptSeed = {}): Concept {
    const { cards, learningId, ...fields } = seed
    const exercise = fields.exerciseId
      ? this.findExercise(fields.exerciseId).exercise
      : undefined
    const section = fields.sectionId ? this.findSection(fields.sectionId) : undefined
    const learning = this.findLearning(
      learningId ?? exercise?.learningId ?? section?.learning.id ?? this.seedLearning().id,
    )
    const kind = fields.kind ?? (exercise ? 'practice' : 'theory')
    const id = crypto.randomUUID()
    const stamp = now()
    const concept: Concept = {
      id,
      learningId: learning.id,
      technology: learning.technology,
      sectionId: exercise?.sectionId ?? learning.sections[0]?.id ?? null,
      sectionTitle: null,
      exerciseId: null,
      exerciseTitle: null,
      kind,
      name: exercise?.title ?? `Concepto ${this.concepts.length + 1}`,
      note: null,
      status: 'active',
      source: 'manual',
      reason: null,
      level: 0,
      dueOn: localDate(),
      reviewedAt: null,
      reviewStartedAt: null,
      reviewCount: 0,
      cards: [],
      createdAt: stamp,
      updatedAt: stamp,
      ...fields,
    }
    concept.cards = (cards ?? []).map((c, i) => this.card(id, i + 1, c))
    this.concepts.push(concept)
    return this.conceptView(concept)
  }

  /** Cambia lo que devuelve `dockerStatus` y lo que exigen las operaciones que usan Docker. */
  setDocker(report: DockerReport): void {
    this.docker = structuredClone(report)
  }

  /**
   * Simula que otro programa escribe `text` en un archivo de la carpeta de
   * trabajo (lo crea si no existe): cambia su `modifiedAt`.
   */
  touchFile(exerciseId: string, path: string, text: string): void {
    this.findExercise(exerciseId).workspace.write(path, text)
  }

  /**
   * Cambia una operación en curso (fase, porcentaje, progreso…) y emite su
   * evento, como el core al avanzar.
   */
  updateOperation(
    id: string,
    change: Partial<Pick<Operation, 'stage' | 'percent' | 'progress' | 'usage'>>,
  ): void {
    this.emit({ type: 'operation', ...this.runningOperation(id), ...change })
  }

  /**
   * Entrega `event` a los suscriptores, como haría el core. Un evento
   * `operation` actualiza además la operación guardada (o la añade si no
   * existía), salvo que ya hubiera terminado.
   */
  emit(event: AppEvent): void {
    if (event.type === 'operation') {
      const { type: _type, ...op } = event
      const index = this.operations.findIndex((o) => o.id === op.id)
      if (index === -1) this.operations.push(structuredClone(op))
      else if (!isTerminal(this.operations[index])) this.operations[index] = structuredClone(op)
    }
    for (const listener of [...this.listeners]) listener(structuredClone(event))
  }

  /**
   * Termina bien una operación `running`: aplica su efecto (tecnologías de
   * la detección; plan creado o secciones sustituidas de la exploración, con
   * `learningId` en la operación; contenido de la sección; ejercicio
   * preparado o entorno reconstruido; intento; respuesta del tutor;
   * revisión) y emite el evento `done`.
   */
  completeOperation(id: string, options: CompleteOptions = {}): void {
    const op = this.runningOperation(id)
    const usage = options.usage ?? noUsage()
    let learningId = op.learningId
    switch (op.kind) {
      case 'detect':
        this.mergeDetected(op.repoId!, options.technologies ?? [])
        break
      case 'explore':
        learningId = this.applyExploration(op)
        break
      case 'section': {
        const { section } = this.findSection(op.sectionId!)
        section.content = options.content ?? `# ${section.title}\n\nContenido de prueba.`
        break
      }
      case 'prepare':
        this.applyPrepare(this.findExercise(op.exerciseId!), options.prepare ?? {})
        break
      case 'run':
      case 'check':
        this.addAttempt(this.findExercise(op.exerciseId!), op.kind, options.attempt ?? {})
        break
      case 'hint': {
        const stored = this.findExercise(op.exerciseId!)
        stored.messages.push(this.message('assistant', options.content ?? 'Pista de prueba.'))
        break
      }
      case 'cards': {
        const concept = this.findConcept(op.conceptId!)
        const cards = this.validCards(options.cards ?? DEFAULT_CARDS)
        if (cards.length > 0) {
          concept.cards = cards.map((c, i) => this.card(concept.id, i + 1, c))
          concept.updatedAt = now()
        }
        break
      }
      case 'review': {
        const stored = this.findExercise(op.exerciseId!)
        stored.review = {
          id: crypto.randomUUID(),
          content: options.content ?? 'Revisión de prueba.',
          createdAt: now(),
        }
        break
      }
    }
    const learning = this.learnings.find((l) => l.id === learningId)
    if (learning) {
      learning.usage = addUsage(learning.usage, usage)
      learning.updatedAt = now()
    }
    this.finish(id, { status: 'done', learningId, usage: addUsage(op.usage, usage) })
  }

  /**
   * Termina una operación `running` con `error` y emite el evento `failed`.
   * Como en el core, una preparación que falla con `exerciseUnverifiable`
   * deja el ejercicio `failed` con el mensaje como nota.
   */
  failOperation(id: string, error: OperationError): void {
    const op = this.runningOperation(id)
    if (op.kind === 'prepare' && error.kind === 'exerciseUnverifiable') {
      const stored = this.findExercise(op.exerciseId!)
      if (stored.exercise.status === 'outlined' || stored.exercise.status === 'failed') {
        Object.assign(stored.exercise, { status: 'failed', note: error.message, updatedAt: now() })
      }
    }
    this.finish(id, { status: 'failed', error: { kind: error.kind, message: error.message } })
  }

  // --- Repositorios ---

  async addRepo(path: string): Promise<Repo> {
    this.check('addRepo')
    const clean = path.trim().replace(/\/+$/, '')
    if (clean === '') {
      throw new AppError('invalidInput', `entrada no válida: no es una carpeta existente: ${path}`)
    }
    const existing = this.repos.find((r) => r.path === clean)
    if (existing) return structuredClone(existing)
    return this.seedRepo({ path: clean, name: clean.split('/').at(-1) ?? clean })
  }

  async listRepos(): Promise<Repo[]> {
    this.check('listRepos')
    const order = (r: Repo) => this.repos.indexOf(r)
    const sorted = [...this.repos].sort(
      (a, b) => b.updatedAt.localeCompare(a.updatedAt) || order(b) - order(a),
    )
    return structuredClone(sorted)
  }

  async getRepo(id: string): Promise<Repo> {
    this.check('getRepo')
    return structuredClone(this.findRepo(id))
  }

  async removeRepo(id: string): Promise<void> {
    this.check('removeRepo')
    this.repos = this.repos.filter((r) => r.id !== id)
    this.reads.delete(id)
    const removedTechs = new Set(
      this.technologies.filter((t) => t.repoId === id).map((t) => t.id),
    )
    this.technologies = this.technologies.filter((t) => t.repoId !== id)
    for (const learning of this.learnings) {
      if (learning.repoId === id) learning.repoId = null
      if (learning.technologyId && removedTechs.has(learning.technologyId)) {
        learning.technologyId = null
      }
    }
    this.cancelWhere((op) => op.repoId === id)
  }

  async grantRepoPermission(id: string): Promise<Repo> {
    this.check('grantRepoPermission')
    return this.updateRepo(id, { permissionGrantedAt: now() })
  }

  async revokeRepoPermission(id: string): Promise<Repo> {
    this.check('revokeRepoPermission')
    const repo = this.updateRepo(id, { permissionGrantedAt: null })
    this.cancelWhere((op) => op.repoId === id)
    return repo
  }

  async setRepoExclusions(id: string, exclusions: string[]): Promise<Repo> {
    this.check('setRepoExclusions')
    const clean = [...new Set(exclusions.map((e) => e.trim()).filter((e) => e !== ''))]
    return this.updateRepo(id, { exclusions: clean })
  }

  async repoReads(id: string): Promise<FileRead[]> {
    this.check('repoReads')
    return structuredClone(this.reads.get(id) ?? [])
  }

  async defaultExclusions(): Promise<string[]> {
    this.check('defaultExclusions')
    return [...DEFAULT_EXCLUSIONS]
  }

  async pickFolder(): Promise<string | null> {
    this.check('pickFolder')
    return this.pickedFolder
  }

  // --- Tecnologías ---

  async listTechnologies(repoId: string): Promise<Technology[]> {
    this.check('listTechnologies')
    return structuredClone(this.technologies.filter((t) => t.repoId === repoId))
  }

  async addKeyword(repoId: string, name: string): Promise<Technology> {
    this.check('addKeyword')
    const key = nameKey(name)
    if (key === '') {
      throw new AppError('invalidInput', 'entrada no válida: la palabra clave está vacía')
    }
    this.findRepo(repoId)
    const existing = this.technologies.find((t) => t.repoId === repoId && nameKey(t.name) === key)
    if (existing) {
      existing.status = 'confirmed'
      return structuredClone(existing)
    }
    const [created] = this.seedTechnologies(repoId, [
      {
        name: name.trim(),
        kind: 'concept',
        confidence: 'high',
        origin: 'user',
        status: 'confirmed',
      },
    ])
    return created
  }

  async setTechnologyStatus(id: string, status: TechStatus): Promise<Technology> {
    this.check('setTechnologyStatus')
    const tech = this.findTechnology(id)
    tech.status = status
    return structuredClone(tech)
  }

  async startDetection(repoId: string): Promise<string> {
    this.check('startDetection')
    this.requirePermission(this.findRepo(repoId))
    return this.startOperation('detect', { ...NO_TARGET, repoId })
  }

  // --- Aprendizajes ---

  async startLearning(req: StartLearning): Promise<StartedLearning> {
    this.check('startLearning')
    const technologyId = req.technologyId ?? null
    const keyword = req.keyword ?? null
    if (technologyId === null && keyword !== null) {
      const technology = keyword.trim()
      if (technology === '') {
        throw new AppError('invalidInput', 'entrada no válida: la palabra clave está vacía')
      }
      return { learningId: this.seedLearning({ technology }).id, operationId: null }
    }
    if (technologyId !== null && keyword === null) {
      const tech = this.findTechnology(technologyId)
      const existing = this.learnings.find((l) => l.technologyId === technologyId)
      if (existing) return { learningId: existing.id, operationId: null }
      const exploring = this.runningWhere(
        (op) => op.kind === 'explore' && op.technologyId === technologyId,
      )
      if (exploring) return { learningId: null, operationId: exploring.id }
      const repo = this.findRepo(tech.repoId)
      tech.status = 'confirmed'
      if (repo.permissionGrantedAt !== null) {
        const operationId = this.startOperation('explore', {
          ...NO_TARGET,
          repoId: repo.id,
          technologyId,
        })
        return { learningId: null, operationId }
      }
      const learning = this.seedLearning({
        technology: tech.name,
        technologyId,
        repoId: repo.id,
      })
      return { learningId: learning.id, operationId: null }
    }
    throw new AppError(
      'invalidInput',
      'entrada no válida: indica una tecnología o una palabra clave (solo una)',
    )
  }

  async listLearnings(): Promise<Learning[]> {
    this.check('listLearnings')
    const order = (l: StoredLearning) => this.learnings.indexOf(l)
    return [...this.learnings]
      .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt) || order(b) - order(a))
      .map((stored) => {
        const {
          sections: _sections,
          exercises: _exercises,
          usage: _usage,
          ...learning
        } = this.detail(stored)
        return learning
      })
  }

  async getLearning(id: string): Promise<LearningDetail> {
    this.check('getLearning')
    return this.detail(this.findLearning(id))
  }

  async deleteLearning(id: string): Promise<void> {
    this.check('deleteLearning')
    this.findLearning(id)
    this.cancelWhere((op) => op.learningId === id)
    this.learnings = this.learnings.filter((l) => l.id !== id)
    this.concepts = this.concepts.filter((c) => c.learningId !== id)
    this.exercises = this.exercises.filter((e) => e.exercise.learningId !== id)
  }

  async setSectionDone(sectionId: string, done: boolean): Promise<LearningDetail> {
    this.check('setSectionDone')
    const { learning, section } = this.findSection(sectionId)
    section.done = done
    learning.updatedAt = now()
    return this.detail(learning)
  }

  async moveSection(sectionId: string, direction: Direction): Promise<LearningDetail> {
    this.check('moveSection')
    const { learning, section } = this.findSection(sectionId)
    const from = learning.sections.indexOf(section)
    const to = direction === 'up' ? from - 1 : from + 1
    if (to >= 0 && to < learning.sections.length) {
      learning.sections.splice(from, 1)
      learning.sections.splice(to, 0, section)
      this.renumber(learning)
    }
    return this.detail(learning)
  }

  async removeSection(sectionId: string): Promise<LearningDetail> {
    this.check('removeSection')
    const { learning, section } = this.findSection(sectionId)
    if (learning.sections.length === 1) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: un plan necesita al menos una sección',
      )
    }
    learning.sections = learning.sections.filter((s) => s !== section)
    this.renumber(learning)
    this.orphanExercises(learning)
    return this.detail(learning)
  }

  async regeneratePlan(learningId: string): Promise<LearningDetail> {
    this.check('regeneratePlan')
    const learning = this.findLearning(learningId)
    if (this.runningWhere((op) => op.learningId === learningId)) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: el plan tiene una operación en curso',
      )
    }
    learning.sections = this.newSections(learning.id, learning.technology)
    learning.updatedAt = now()
    this.orphanExercises(learning)
    return this.detail(learning)
  }

  async reexploreLearning(learningId: string): Promise<string> {
    this.check('reexploreLearning')
    const learning = this.findLearning(learningId)
    if (learning.repoId === null) {
      throw new AppError('invalidInput', 'entrada no válida: el plan no es de un repositorio')
    }
    this.requirePermission(this.findRepo(learning.repoId))
    return this.startOperation('explore', { ...NO_TARGET, repoId: learning.repoId, learningId })
  }

  async startSection(sectionId: string): Promise<string> {
    this.check('startSection')
    const { learning } = this.findSection(sectionId)
    if (this.runningWhere((op) => op.kind === 'explore' && op.learningId === learning.id)) {
      throw new AppError('invalidInput', 'entrada no válida: el plan se está explorando')
    }
    return this.startOperation('section', { ...NO_TARGET, learningId: learning.id, sectionId })
  }

  // --- Ejercicios ---

  async dockerStatus(): Promise<DockerReport> {
    this.check('dockerStatus')
    return structuredClone(this.docker)
  }

  async proposeExercises(sectionId: string): Promise<Exercise[]> {
    this.check('proposeExercises')
    const { learning, section } = this.findSection(sectionId)
    if ((section.content ?? '').trim() === '') {
      throw new AppError(
        'invalidInput',
        'entrada no válida: la sección aún no tiene contenido: genéralo antes de pedir ejercicios',
      )
    }
    this.requireNotExploring(learning.id)
    if (this.proposingSections.has(sectionId)) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: ya se están proponiendo ejercicios para esta sección: espera a que termine',
      )
    }
    return PROPOSED.map((difficulty, i) =>
      this.seedExercise({
        learningId: learning.id,
        sectionId,
        status: 'outlined',
        difficulty,
        title: `${section.title}: ejercicio ${i + 1}`,
      }),
    ).map(({ attempts: _a, messages: _m, review: _r, ...exercise }) => exercise)
  }

  // --- Práctica con preguntas ---

  async setSectionCodeExercises(sectionId: string, on: boolean): Promise<LearningDetail> {
    this.check('setSectionCodeExercises')
    const { learning, section } = this.findSection(sectionId)
    section.codeExercises = on
    return this.detail(learning)
  }

  async proposeQuiz(sectionId: string): Promise<QuizRound> {
    this.check('proposeQuiz')
    const { learning, section } = this.findSection(sectionId)
    if ((section.content ?? '').trim() === '') {
      throw new AppError(
        'invalidInput',
        'entrada no válida: la sección aún no tiene contenido: genéralo antes de pedir preguntas',
      )
    }
    this.requireNotExploring(learning.id)
    if (this.quizProposingSections.has(sectionId)) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: ya se está preparando una ronda de preguntas para esta sección: espera a que termine',
      )
    }
    const position = this.rounds.filter((r) => r.sectionId === sectionId).length + 1
    const round: QuizRound = {
      id: crypto.randomUUID(),
      sectionId,
      position,
      // Preguntas de 3, 4 y 5 opciones; la mejor, en sitios distintos.
      questions: [3, 4, 5, 3, 4].map((n, i) => ({
        id: crypto.randomUUID(),
        position: i + 1,
        prompt: `Pregunta ${i + 1} de ${section.title}`,
        concept: `Concepto de pregunta ${i + 1}`,
        options: Array.from({ length: n }, (_, o) => ({
          text: `Opción ${o + 1}`,
          why: `Porqué de la opción ${o + 1}`,
        })),
        best: i % n,
      })),
      lastAttempt: null,
      createdAt: now(),
    }
    this.rounds.push(round)
    return structuredClone(round)
  }

  async quizRounds(sectionId: string): Promise<QuizRound[]> {
    this.check('quizRounds')
    this.findSection(sectionId)
    // Como el core: la más reciente primero.
    return structuredClone(this.rounds.filter((r) => r.sectionId === sectionId).reverse())
  }

  async finishQuiz(roundId: string, answers: number[]): Promise<QuizResult> {
    this.check('finishQuiz')
    const round = this.rounds.find((r) => r.id === roundId)
    if (!round) throw new AppError('notFound', `no encontrado: ronda de preguntas ${roundId}`)
    const { questions } = round
    if (
      answers.length !== questions.length ||
      answers.some((a, i) => !Number.isInteger(a) || a < 0 || a >= questions[i].options.length)
    ) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: las respuestas no encajan con las preguntas de la ronda',
      )
    }
    const failed = questions.filter((q, i) => answers[i] !== q.best)
    const attempt = {
      id: crypto.randomUUID(),
      roundId,
      answers: [...answers],
      correct: questions.length - failed.length,
      total: questions.length,
      createdAt: now(),
    }
    round.lastAttempt = attempt
    const { learning } = this.findSection(round.sectionId)
    const known = (name: string) =>
      this.concepts.some(
        (c) => c.learningId === learning.id && c.name.trim().toLowerCase() === name.trim().toLowerCase(),
      )
    const suggested: Concept[] = []
    for (const { concept } of failed) {
      if (concept.trim() === '' || known(concept)) continue
      suggested.push(
        this.seedConcept({
          learningId: learning.id,
          sectionId: round.sectionId,
          name: concept.trim(),
          kind: 'theory',
          status: 'suggested',
          source: 'auto',
          reason: 'quiz',
        }),
      )
    }
    return structuredClone({ attempt, suggested })
  }

  async startExercise(exerciseId: string): Promise<string> {
    this.check('startExercise')
    const { exercise } = this.findExercise(exerciseId)
    if (exercise.status !== 'outlined' && exercise.status !== 'failed') {
      throw new AppError('invalidInput', 'entrada no válida: el ejercicio ya está preparado')
    }
    this.requireNotExploring(exercise.learningId)
    this.requireDocker()
    return this.startExerciseOperation('prepare', exercise)
  }

  async getExercise(id: string): Promise<ExerciseDetail> {
    this.check('getExercise')
    return this.exerciseDetail(this.findExercise(id))
  }

  async exerciseTree(id: string): Promise<FileNode[]> {
    this.check('exerciseTree')
    return this.workspaceOf(id).tree()
  }

  async readExerciseFile(id: string, path: string): Promise<FileContent> {
    this.check('readExerciseFile')
    return this.workspaceOf(id).read(path)
  }

  async writeExerciseFile(id: string, path: string, text: string): Promise<FileContent> {
    this.check('writeExerciseFile')
    return this.workspaceOf(id).write(path, text)
  }

  async createExerciseDir(id: string, path: string): Promise<void> {
    this.check('createExerciseDir')
    this.workspaceOf(id).createDir(path)
  }

  async renameExerciseEntry(id: string, from: string, to: string): Promise<void> {
    this.check('renameExerciseEntry')
    this.workspaceOf(id).rename(from, to)
  }

  async deleteExerciseEntry(id: string, path: string): Promise<void> {
    this.check('deleteExerciseEntry')
    this.workspaceOf(id).delete(path)
  }

  async startRun(exerciseId: string): Promise<string> {
    this.check('startRun')
    return this.startPractice('run', exerciseId)
  }

  async startCheck(exerciseId: string): Promise<string> {
    this.check('startCheck')
    return this.startPractice('check', exerciseId)
  }

  async startRebuild(exerciseId: string): Promise<string> {
    this.check('startRebuild')
    return this.startPractice('prepare', exerciseId)
  }

  async startHint(exerciseId: string, message: string): Promise<string> {
    this.check('startHint')
    const content = message.trim()
    if (content === '') throw new AppError('invalidInput', 'entrada no válida: escribe un mensaje')
    if ([...content].length > MAX_MESSAGE_CHARS) {
      throw new AppError(
        'invalidInput',
        `entrada no válida: el mensaje es demasiado largo (como mucho ${MAX_MESSAGE_CHARS} caracteres)`,
      )
    }
    const stored = this.preparedExercise(exerciseId)
    const id = this.startExerciseOperation('hint', stored.exercise)
    // El core guarda el mensaje del usuario al empezar la tarea.
    stored.messages.push(this.message('user', content))
    this.suggestIfStuck(stored)
    return id
  }

  async startReview(exerciseId: string): Promise<string> {
    this.check('startReview')
    return this.startExerciseOperation('review', this.preparedExercise(exerciseId).exercise)
  }

  async markExercisePassed(exerciseId: string): Promise<Exercise> {
    this.check('markExercisePassed')
    const stored = this.findExercise(exerciseId)
    const { exercise } = stored
    if (exercise.kind !== 'reviewOnly') {
      throw new AppError(
        'invalidInput',
        'entrada no válida: solo los ejercicios de revisión se marcan como superados a mano',
      )
    }
    if (exercise.status === 'passed') return structuredClone(exercise)
    if (exercise.status !== 'ready') throw new AppError('invalidInput', NOT_PREPARED)
    if (!stored.review) {
      throw new AppError('invalidInput', 'entrada no válida: pide primero la revisión de la solución')
    }
    Object.assign(exercise, { status: 'passed', updatedAt: now() })
    return structuredClone(exercise)
  }

  async revealSolution(exerciseId: string): Promise<Exercise> {
    this.check('revealSolution')
    const stored = this.preparedExercise(exerciseId)
    if (Object.keys(stored.solution).length === 0) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: este ejercicio no tiene solución de referencia',
      )
    }
    this.workspaceOf(exerciseId).revealSolution(stored.solution)
    Object.assign(stored.exercise, { solutionRevealed: true, updatedAt: now() })
    return structuredClone(stored.exercise)
  }

  async resetExercise(exerciseId: string): Promise<string | null> {
    this.check('resetExercise')
    const busy = this.runningWhere(
      (op) => op.exerciseId === exerciseId && EXERCISE_CLASS[op.kind] === 0,
    )
    if (busy) throw new AppError('invalidInput', BUSY)
    const stored = this.preparedExercise(exerciseId)
    if (this.missingWorkspaces.delete(exerciseId)) {
      // Como el core: la vuelve a crear con el código de partida, sin copia.
      this.restoreStarter(stored)
      return null
    }
    return stored.workspace.reset(stored.starter, stored.exercise.statement ?? '')
  }

  /** Solo tests: el usuario movió o borró la carpeta del ejercicio. */
  removeWorkspace(exerciseId: string): void {
    const stored = this.preparedExercise(exerciseId)
    stored.workspace.clear()
    this.missingWorkspaces.add(exerciseId)
  }

  async deleteExercise(exerciseId: string): Promise<void> {
    this.check('deleteExercise')
    this.findExercise(exerciseId)
    this.cancelWhere((op) => op.exerciseId === exerciseId)
    // Como el núcleo: el concepto activo pasa a teórico sin ejercicio; el resto se borra.
    this.concepts = this.concepts
      .filter((c) => c.exerciseId !== exerciseId || c.status === 'active')
      .map((c) =>
        c.exerciseId === exerciseId
          ? {
              ...c,
              kind: 'theory' as const,
              exerciseId: null,
              exerciseTitle: null,
              reviewStartedAt: null,
              updatedAt: now(),
            }
          : c,
      )
    this.exercises = this.exercises.filter((e) => e.exercise.id !== exerciseId)
  }

  async envImagesUsage(): Promise<ImagesUsage> {
    this.check('envImagesUsage')
    if (this.docker.state !== 'ready') return { count: 0, bytes: 0 }
    const count = this.exercises.filter((e) => e.exercise.envReady).length
    return { count, bytes: count * ENV_IMAGE_BYTES }
  }

  async removeEnvImages(): Promise<number> {
    this.check('removeEnvImages')
    this.requireDocker()
    const withEnv = this.exercises.filter((e) => e.exercise.envReady)
    for (const { exercise } of withEnv) Object.assign(exercise, { envReady: false, updatedAt: now() })
    return withEnv.length
  }

  async openExerciseFolder(exerciseId: string): Promise<void> {
    this.check('openExerciseFolder')
    this.preparedExercise(exerciseId)
  }

  // --- Repaso espaciado ---

  async addSectionConcepts(
    sectionId: string,
    names: string[],
    note: string | null,
  ): Promise<Concept[]> {
    this.check('addSectionConcepts')
    const { learning } = this.findSection(sectionId)
    const text = cleanText(note)
    const unique: string[] = []
    for (const raw of names) {
      const name = raw.trim()
      if (name !== '' && !unique.some((u) => sameName(u, name))) unique.push(name)
    }
    if (unique.length === 0) {
      if (text === null) {
        throw new AppError(
          'invalidInput',
          'entrada no válida: elige al menos un concepto o escribe qué no te queda claro',
        )
      }
      unique.push([...text].slice(0, NAME_FROM_NOTE_CHARS).join('').trimEnd())
    }
    const affected: Concept[] = []
    const created: Concept[] = []
    for (const name of unique) {
      const existing = this.concepts.find(
        (c) =>
          c.learningId === learning.id &&
          c.kind === 'theory' &&
          c.status === 'active' &&
          sameName(c.name, name),
      )
      if (existing) {
        if (text !== null && existing.note !== text) {
          existing.note = existing.note === null ? text : `${existing.note}\n\n${text}`
          existing.updatedAt = now()
        }
        affected.push(existing)
      } else {
        const view = this.seedConcept({ learningId: learning.id, sectionId, name, note: text })
        const concept = this.findConcept(view.id)
        created.push(concept)
        affected.push(concept)
      }
    }
    for (const concept of created) this.launchCards(concept)
    return affected.map((c) => this.conceptView(c))
  }

  async addExerciseConcept(exerciseId: string): Promise<Concept> {
    this.check('addExerciseConcept')
    const { exercise } = this.findExercise(exerciseId)
    if (exercise.status !== 'ready' && exercise.status !== 'passed') {
      throw new AppError('invalidInput', 'entrada no válida: el ejercicio aún no está preparado')
    }
    const existing = this.concepts.find((c) => c.exerciseId === exerciseId)
    if (existing) {
      if (existing.status !== 'active') this.activate(existing)
      return this.conceptView(existing)
    }
    return this.seedConcept({ exerciseId })
  }

  async acceptConcept(id: string): Promise<Concept> {
    this.check('acceptConcept')
    const concept = this.findConcept(id)
    if (concept.status !== 'active') {
      this.activate(concept)
      this.launchCards(concept)
    }
    return this.conceptView(concept)
  }

  async dismissConcept(id: string): Promise<Concept> {
    this.check('dismissConcept')
    const concept = this.findConcept(id)
    if (concept.status === 'active') {
      throw new AppError('invalidInput', 'entrada no válida: el concepto no es una sugerencia')
    }
    if (concept.status === 'suggested') {
      concept.status = 'dismissed'
      concept.updatedAt = now()
    }
    return this.conceptView(concept)
  }

  async updateConcept(id: string, name: string, note: string | null): Promise<Concept> {
    this.check('updateConcept')
    const concept = this.findConcept(id)
    if (name.trim() === '') {
      throw new AppError('invalidInput', 'entrada no válida: el concepto no tiene nombre')
    }
    Object.assign(concept, { name: name.trim(), note: cleanText(note), updatedAt: now() })
    return this.conceptView(concept)
  }

  async setConceptCards(id: string, cards: CardInput[]): Promise<Concept> {
    this.check('setConceptCards')
    const concept = this.findConcept(id)
    if (cards.length > MAX_CARDS) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: un concepto tiene como mucho 3 tarjetas',
      )
    }
    const clean = cards.map((c) => ({ question: c.question.trim(), answer: c.answer.trim() }))
    if (clean.some((c) => c.question === '' || c.answer === '')) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: cada tarjeta necesita pregunta y respuesta',
      )
    }
    if (concept.kind === 'practice') {
      throw new AppError(
        'invalidInput',
        'entrada no válida: un concepto práctico no tiene tarjetas',
      )
    }
    // La edición a mano gana: cancela la generación de tarjetas en curso.
    this.cancelWhere((op) => op.conceptId === id)
    concept.cards = clean.map((c, i) => this.card(id, i + 1, c))
    concept.updatedAt = now()
    return this.conceptView(concept)
  }

  async deleteConcept(id: string): Promise<void> {
    this.check('deleteConcept')
    this.findConcept(id)
    this.cancelWhere((op) => op.conceptId === id)
    this.concepts = this.concepts.filter((c) => c.id !== id)
  }

  async restartConcept(id: string): Promise<Concept> {
    this.check('restartConcept')
    const concept = this.activeConcept(id)
    Object.assign(concept, {
      level: 0,
      dueOn: localDate(),
      reviewStartedAt: null,
      updatedAt: now(),
    })
    return this.conceptView(concept)
  }

  async gradeConcept(id: string, grade: Grade): Promise<Concept> {
    this.check('gradeConcept')
    const concept = this.activeConcept(id)
    const next = scheduleBox(concept.level, grade)
    Object.assign(concept, {
      ...next,
      reviewStartedAt: null,
      reviewedAt: now(),
      reviewCount: concept.reviewCount + 1,
      updatedAt: now(),
    })
    return this.conceptView(concept)
  }

  async beginPracticeReview(id: string): Promise<string | null> {
    this.check('beginPracticeReview')
    const concept = this.activeConcept(id)
    if (concept.kind !== 'practice' || concept.exerciseId === null) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: el concepto no tiene un ejercicio que rehacer',
      )
    }
    const backup = await this.resetExercise(concept.exerciseId)
    concept.reviewStartedAt = now()
    concept.updatedAt = now()
    return backup
  }

  async listConcepts(): Promise<Concept[]> {
    this.check('listConcepts')
    return [...this.concepts]
      .map((c) => this.conceptView(c))
      .sort((a, b) => compareText(a.technology, b.technology) || compareText(a.name, b.name))
  }

  async dueConcepts(): Promise<Concept[]> {
    this.check('dueConcepts')
    const today = localDate()
    return this.concepts
      .filter((c) => c.status === 'active' && c.dueOn <= today)
      .map((c) => this.conceptView(c))
      .sort(
        (a, b) =>
          a.dueOn.localeCompare(b.dueOn) ||
          compareText(a.technology, b.technology) ||
          compareText(a.name, b.name),
      )
  }

  async reviewSummary(): Promise<ReviewSummary> {
    this.check('reviewSummary')
    const today = localDate()
    return {
      due: this.concepts.filter((c) => c.status === 'active' && c.dueOn <= today).length,
      suggested: this.concepts.filter((c) => c.status === 'suggested').length,
    }
  }

  async startConceptCards(id: string): Promise<string> {
    this.check('startConceptCards')
    return this.startCards(this.findConcept(id))
  }

  // --- Operaciones ---

  async listOperations(): Promise<Operation[]> {
    this.check('listOperations')
    return structuredClone(this.operations)
  }

  /** Como el core al terminar la tarea cancelada: acaba `cancelled` sin error. */
  async cancelOperation(id: string): Promise<void> {
    this.check('cancelOperation')
    const op = this.operations.find((o) => o.id === id)
    if (!op) throw new AppError('notFound', `no encontrado: operación ${id}`)
    if (!isTerminal(op)) this.finish(id, { status: 'cancelled' })
  }

  subscribe(listener: (event: AppEvent) => void): () => void {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  onWindowClose(handler: () => Promise<void>): () => void {
    this.closeHandlers.add(handler)
    return () => {
      this.closeHandlers.delete(handler)
    }
  }

  /** Solo tests: como cerrar la ventana; resuelve cuando se cerraría. */
  async requestWindowClose(): Promise<void> {
    await Promise.all([...this.closeHandlers].map((handler) => handler()))
  }

  /** Solo tests: cuántos handlers de cierre hay registrados. */
  windowCloseHandlers(): number {
    return this.closeHandlers.size
  }

  // --- Internos ---

  private contentLanguage() {
    return this.settings.contentLanguage ?? this.settings.uiLanguage
  }

  private detail(stored: StoredLearning): LearningDetail {
    const repoName = this.repos.find((r) => r.id === stored.repoId)?.name ?? null
    return structuredClone({
      ...stored,
      repoName,
      sectionsTotal: stored.sections.length,
      sectionsDone: stored.sections.filter((s) => s.done).length,
      exercises: this.exercisesOf(stored),
      proposingSectionIds: stored.sections.filter((s) => this.proposingSections.has(s.id)).map((s) => s.id),
      quizProposingSectionIds: stored.sections
        .filter((s) => this.quizProposingSections.has(s.id))
        .map((s) => s.id),
    })
  }

  /** Como `ExerciseRepo::list_for_learning`: por sección y posición; sin sección, al final. */
  private exercisesOf(learning: StoredLearning): Exercise[] {
    const sectionOrder = (e: Exercise) =>
      learning.sections.find((s) => s.id === e.sectionId)?.position ?? Infinity
    const order = (e: Exercise) => this.exercises.findIndex((s) => s.exercise === e)
    return this.exercises
      .map((s) => s.exercise)
      .filter((e) => e.learningId === learning.id)
      .sort(
        (a, b) =>
          sectionOrder(a) - sectionOrder(b) || a.position - b.position || order(a) - order(b),
      )
  }

  private newTechnology(repoId: string, seed: TechnologySeed): Technology {
    return {
      id: crypto.randomUUID(),
      kind: 'framework',
      reason: '',
      evidence: [],
      confidence: 'high',
      question: null,
      origin: 'ai',
      status: 'proposed',
      ...seed,
      repoId,
    }
  }

  private newSection(learningId: string, technology: string, position: number): Section {
    return {
      id: crypto.randomUUID(),
      learningId,
      position,
      title: `${technology}: parte ${position}`,
      goal: `Objetivo de la parte ${position}`,
      concepts: [`concepto ${position}`],
      content: null,
      done: false,
      codeExercises: false,
    }
  }

  private newSections(learningId: string, technology: string): Section[] {
    return Array.from({ length: GENERATED_SECTIONS }, (_, i) =>
      this.newSection(learningId, technology, i + 1),
    )
  }

  private renumber(learning: StoredLearning): void {
    learning.sections.forEach((s, i) => {
      s.position = i + 1
    })
    learning.updatedAt = now()
  }

  private findRepo(id: string): Repo {
    const repo = this.repos.find((r) => r.id === id)
    if (!repo) throw new AppError('notFound', `no encontrado: repositorio ${id}`)
    return repo
  }

  private updateRepo(id: string, change: Partial<Repo>): Repo {
    const repo = this.findRepo(id)
    Object.assign(repo, change, { updatedAt: now() })
    return structuredClone(repo)
  }

  private requirePermission(repo: Repo): void {
    if (repo.permissionGrantedAt === null) {
      throw new AppError(
        'invalidInput',
        `entrada no válida: no hay permiso para leer el repositorio ${repo.name}`,
      )
    }
  }

  private findTechnology(id: string): Technology {
    const tech = this.technologies.find((t) => t.id === id)
    if (!tech) throw new AppError('notFound', `no encontrado: tecnología ${id}`)
    return tech
  }

  private findLearning(id: string): StoredLearning {
    const learning = this.learnings.find((l) => l.id === id)
    if (!learning) throw new AppError('notFound', `no encontrado: aprendizaje ${id}`)
    return learning
  }

  private findSection(id: string): { learning: StoredLearning; section: Section } {
    for (const learning of this.learnings) {
      const section = learning.sections.find((s) => s.id === id)
      if (section) return { learning, section }
    }
    throw new AppError('notFound', `no encontrado: sección ${id}`)
  }

  /** Como `technologies::merge_detected`. */
  private mergeDetected(repoId: string, detected: TechnologySeed[]): void {
    const keys = new Set(detected.map((d) => nameKey(d.name)))
    const withPlan = new Set(this.learnings.map((l) => l.technologyId))
    this.technologies = this.technologies.filter(
      (t) =>
        t.repoId !== repoId ||
        keys.has(nameKey(t.name)) ||
        !(t.origin === 'ai' && t.status === 'proposed') ||
        withPlan.has(t.id),
    )
    for (const seed of detected) {
      const existing = this.technologies.find(
        (t) => t.repoId === repoId && nameKey(t.name) === nameKey(seed.name),
      )
      if (existing) {
        const { name: _name, origin: _origin, status: _status, id: _id, ...update } = seed
        Object.assign(existing, update)
      } else {
        this.technologies.push(
          this.newTechnology(repoId, { ...seed, origin: 'ai', status: 'proposed' }),
        )
      }
    }
  }

  /** Crea el plan de la tecnología o sustituye las secciones del plan; devuelve su id. */
  private applyExploration(op: Operation): string {
    if (op.learningId !== null) {
      const learning = this.findLearning(op.learningId)
      learning.sections = this.newSections(learning.id, learning.technology)
      learning.hasRepoNotes = true
      this.orphanExercises(learning)
      return learning.id
    }
    const tech = this.findTechnology(op.technologyId!)
    return this.seedLearning({
      technology: tech.name,
      technologyId: tech.id,
      repoId: op.repoId,
      hasRepoNotes: true,
    }).id
  }

  /** La primera operación en curso que cumple `matches`. */
  private runningWhere(matches: (op: Operation) => boolean): Operation | undefined {
    return this.operations.find((op) => !isTerminal(op) && matches(op))
  }

  /**
   * Como `Operations::start_target`: rechaza una operación igual en curso
   * (mismo tipo y objetivo) o, en las de ejercicio, otra de su misma clase
   * sobre el mismo ejercicio.
   */
  private startOperation(kind: OperationKind, target: OperationTarget): string {
    const exerciseClass = EXERCISE_CLASS[kind]
    const duplicate = this.runningWhere((op) =>
      exerciseClass !== undefined
        ? EXERCISE_CLASS[op.kind] === exerciseClass && op.exerciseId === target.exerciseId
        : op.kind === kind &&
          op.repoId === target.repoId &&
          op.learningId === target.learningId &&
          op.sectionId === target.sectionId &&
          op.technologyId === target.technologyId &&
          op.exerciseId === target.exerciseId &&
          op.conceptId === target.conceptId,
    )
    if (duplicate) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: ya hay una operación en curso para este objetivo',
      )
    }
    const op = makeOperation({ kind, ...target })
    this.emit({ type: 'operation', ...op })
    return op.id
  }

  private runningOperation(id: string): Operation {
    const op = this.operations.find((o) => o.id === id)
    if (!op || isTerminal(op)) throw new Error(`no hay ninguna operación en curso con id ${id}`)
    return op
  }

  private finish(id: string, change: Partial<Operation>): void {
    const op = this.runningOperation(id)
    this.emit({ type: 'operation', ...op, ...change })
  }

  private cancelWhere(matches: (op: Operation) => boolean): void {
    for (const op of this.operations) {
      if (!isTerminal(op) && matches(op)) this.finish(op.id, { status: 'cancelled' })
    }
  }

  // --- Internos del repaso ---

  private findConcept(id: string): Concept {
    const concept = this.concepts.find((c) => c.id === id)
    if (!concept) throw new AppError('notFound', `no encontrado: concepto ${id}`)
    return concept
  }

  private activeConcept(id: string): Concept {
    const concept = this.findConcept(id)
    if (concept.status !== 'active') {
      throw new AppError('invalidInput', 'entrada no válida: el concepto no está en tus repasos')
    }
    return concept
  }

  /** Activo, en la caja 0 y para hoy. */
  private activate(concept: Concept): void {
    Object.assign(concept, {
      status: 'active',
      level: 0,
      dueOn: localDate(),
      updatedAt: now(),
    })
  }

  /**
   * El concepto como lo devuelve el core: con el plan, la sección y el
   * ejercicio de ahora (si ya no existen, `null`, como `ON DELETE SET NULL`).
   */
  private conceptView(concept: Concept): Concept {
    const learning = this.findLearning(concept.learningId)
    const section = learning.sections.find((s) => s.id === concept.sectionId)
    const exercise = this.exercises.find((e) => e.exercise.id === concept.exerciseId)?.exercise
    return structuredClone({
      ...concept,
      technology: learning.technology,
      sectionId: section?.id ?? null,
      sectionTitle: section?.title ?? null,
      exerciseId: exercise?.id ?? null,
      exerciseTitle: exercise?.title ?? null,
    })
  }

  private card(conceptId: string, position: number, input: CardInput): Card {
    return { id: crypto.randomUUID(), conceptId, position, ...input }
  }

  /** Las tarjetas con pregunta y respuesta, hasta `MAX_CARDS`. */
  private validCards(cards: CardInput[]): CardInput[] {
    return cards
      .map((c) => ({ question: c.question.trim(), answer: c.answer.trim() }))
      .filter((c) => c.question !== '' && c.answer !== '')
      .slice(0, MAX_CARDS)
  }

  /** Como `prepare_cards`: teórico y activo; la operación `cards` lleva el plan y el concepto. */
  private startCards(concept: Concept): string {
    if (concept.kind !== 'theory' || concept.status !== 'active') {
      throw new AppError(
        'invalidInput',
        'entrada no válida: solo un concepto teórico activo tiene tarjetas',
      )
    }
    return this.startOperation('cards', {
      ...NO_TARGET,
      learningId: concept.learningId,
      conceptId: concept.id,
    })
  }

  /** Como `App::launch_cards`: lanza las tarjetas de un teórico activo sin ninguna; si no se puede, se ignora. */
  private launchCards(concept: Concept): void {
    if (concept.kind === 'theory' && concept.status === 'active' && concept.cards.length === 0) {
      try {
        this.startCards(concept)
      } catch {
        // Queda sin tarjetas y se ofrece generarlas.
      }
    }
  }

  // --- Internos de los ejercicios ---

  private exerciseDetail(stored: StoredExercise): ExerciseDetail {
    return structuredClone({
      ...stored.exercise,
      attempts: stored.attempts.slice(0, DETAIL_ATTEMPTS),
      messages: stored.messages,
      review: stored.review,
    })
  }

  private findExercise(id: string): StoredExercise {
    const stored = this.exercises.find((e) => e.exercise.id === id)
    if (!stored) throw new AppError('notFound', `no encontrado: ejercicio ${id}`)
    return stored
  }

  /** Como `preparedExercise`, pero si su carpeta ya no está es `notFound` con la ruta. */
  private workspaceOf(id: string): StoredExercise['workspace'] {
    const stored = this.preparedExercise(id)
    if (this.missingWorkspaces.has(id)) {
      throw new AppError(
        'notFound',
        `no encontrado: la carpeta del ejercicio no existe: ${stored.exercise.workspacePath}`,
      )
    }
    return stored.workspace
  }

  /** El ejercicio, si está preparado (`ready` o `passed`); si no, `invalidInput`. */
  private preparedExercise(id: string): StoredExercise {
    const stored = this.findExercise(id)
    const { status, workspacePath } = stored.exercise
    if ((status !== 'ready' && status !== 'passed') || workspacePath === null) {
      throw new AppError('invalidInput', NOT_PREPARED)
    }
    return stored
  }

  /** Siguiente posición en la sección (o entre los que no tienen sección). */
  private nextPosition(learningId: string, sectionId: string | null): number {
    const positions = this.exercises
      .map((e) => e.exercise)
      .filter((e) => e.learningId === learningId && e.sectionId === sectionId)
      .map((e) => e.position)
    return Math.max(0, ...positions) + 1
  }

  /** `<carpeta>/<plan>/<NN-sección>/<NN-ejercicio>`, simplificado. */
  private workspacePath(learning: StoredLearning, title: string): string {
    const n = String(this.exercises.length + 1).padStart(2, '0')
    return `/home/usuario/language-asist-learn/${slug(learning.technology)}/${n}-${slug(title)}`
  }

  /** Los ejercicios cuya sección ya no está en el plan se quedan sin sección. */
  private orphanExercises(learning: StoredLearning): void {
    const sections = new Set(learning.sections.map((s) => s.id))
    for (const { exercise } of this.exercises) {
      if (exercise.learningId === learning.id && exercise.sectionId !== null) {
        if (!sections.has(exercise.sectionId)) exercise.sectionId = null
      }
    }
  }

  private requireNotExploring(learningId: string): void {
    if (this.runningWhere((op) => op.kind === 'explore' && op.learningId === learningId)) {
      throw new AppError(
        'invalidInput',
        'entrada no válida: se está explorando el repo del plan: espera a que termine',
      )
    }
  }

  private requireDocker(): void {
    if (this.docker.state !== 'ready') {
      throw new AppError(
        'dockerUnavailable',
        `Docker no está disponible: ${DOCKER_PROBLEMS[this.docker.state]}`,
      )
    }
  }

  /** Como `practice::prepare_practice`: ejercicio preparado que admite `kind`, y Docker. */
  private startPractice(kind: 'run' | 'check' | 'prepare', exerciseId: string): string {
    const { exercise } = this.preparedExercise(exerciseId)
    const fail = (message: string) => new AppError('invalidInput', `entrada no válida: ${message}`)
    if (exercise.kind !== 'tested') {
      throw kind === 'run'
        ? fail('este ejercicio no tiene un comando para ejecutar')
        : fail('este ejercicio es solo de revisión: no tiene tests ni entorno')
    }
    if (kind === 'run' && !exercise.canRun) {
      throw fail('este ejercicio no tiene un comando para ejecutar')
    }
    if (kind !== 'prepare' && !exercise.envReady) {
      throw fail('el entorno del ejercicio no está listo: reconstrúyelo')
    }
    this.requireDocker()
    return this.startExerciseOperation(kind, exercise)
  }

  private startExerciseOperation(kind: OperationKind, exercise: Exercise): string {
    return this.startOperation(kind, {
      ...NO_TARGET,
      learningId: exercise.learningId,
      exerciseId: exercise.id,
    })
  }

  /** Escribe el código de partida y el `README.md` con el enunciado. */
  private restoreStarter(stored: StoredExercise): void {
    stored.workspace.restore(stored.starter, stored.exercise.statement ?? '')
  }

  /** Una preparación terminada (o, si ya estaba preparado, una reconstrucción). */
  private applyPrepare(stored: StoredExercise, result: PrepareResult): void {
    const { exercise } = stored
    if (exercise.status === 'ready' || exercise.status === 'passed') {
      Object.assign(exercise, { envReady: true, updatedAt: now() })
      return
    }
    const kind = result.kind ?? 'tested'
    const learning = this.findLearning(exercise.learningId)
    Object.assign(exercise, {
      status: 'ready',
      kind,
      note: result.note ?? null,
      statement: result.statement ?? `# ${exercise.title}\n\nEnunciado de prueba.`,
      canRun: result.canRun ?? kind === 'tested',
      envReady: result.envReady ?? kind === 'tested',
      workspacePath: this.workspacePath(learning, exercise.title),
      updatedAt: now(),
    })
    stored.starter = { ...(result.files ?? DEFAULT_STARTER) }
    stored.solution = { ...(result.solution ?? DEFAULT_SOLUTION) }
    stored.workspace.clear()
    this.restoreStarter(stored)
  }

  /** Como `ExerciseRepo::add_attempt`: una comprobación que pasa supera el ejercicio. */
  private addAttempt(stored: StoredExercise, kind: 'run' | 'check', result: AttemptResult): void {
    const passed = kind === 'check' ? (result.passed ?? true) : null
    const timedOut = result.timedOut ?? false
    const defaultExit = timedOut ? null : passed === false ? 1 : 0
    stored.attempts.unshift({
      id: crypto.randomUUID(),
      kind,
      passed,
      exitCode: result.exitCode !== undefined ? result.exitCode : defaultExit,
      timedOut,
      durationMs: result.durationMs ?? 1200,
      output: result.output ?? '',
      createdAt: now(),
    })
    if (passed === true) stored.exercise.status = 'passed'
    stored.exercise.updatedAt = now()
    // Como el núcleo: un "Comprobar" con el tiempo agotado no dispara la detección.
    if (passed === false && !timedOut) this.suggestIfStuck(stored)
  }

  /**
   * Como `suggest_if_stuck_in`: con 2 o más "Comprobar" con los tests en
   * rojo (no cuentan los de tiempo agotado) o alguna pista pedida, y sin
   * concepto para el ejercicio (en cualquier estado), sugiere uno práctico.
   */
  private suggestIfStuck(stored: StoredExercise): void {
    const { exercise } = stored
    if (this.concepts.some((c) => c.exerciseId === exercise.id)) return
    const failedChecks = stored.attempts.filter(
      (a) => a.kind === 'check' && a.passed === false && !a.timedOut,
    ).length
    const hints = stored.messages.filter((m) => m.role === 'user').length
    const reason =
      failedChecks >= FAILED_CHECKS_TO_SUGGEST ? 'failedChecks' : hints > 0 ? 'hint' : null
    if (reason === null) return
    this.seedConcept({
      exerciseId: exercise.id,
      kind: 'practice',
      status: 'suggested',
      source: 'auto',
      reason,
    })
  }

  private message(role: ChatMessage['role'], content: string): ChatMessage {
    return { id: crypto.randomUUID(), role, content, createdAt: now() }
  }

  /** Como el core: la key recibida (no vacía) se usa sin guardarla. */
  private modelsOf(provider: ProviderKind, apiKey?: string): ModelInfo[] {
    const transient = apiKey !== undefined && apiKey.trim() !== ''
    if (provider !== 'ollama' && !transient && this.apiKeys[provider] === undefined) {
      throw new AppError('missingApiKey', `falta la API key de ${provider}`)
    }
    return structuredClone(this.models[provider])
  }

  private check(method: Method): void {
    const failure = this.failures.get(method)
    if (failure) throw failure
  }
}
