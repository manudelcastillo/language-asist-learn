import { AppError, type ApiClient } from './client'
import { effectiveModel } from './models'
import type {
  AiSettings,
  AppEvent,
  AppSettings,
  Attempt,
  ChatMessage,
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
  Repo,
  Review,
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

const NOT_PREPARED = 'entrada no válida: el ejercicio aún no está preparado'
const BUSY =
  'entrada no válida: el ejercicio tiene una operación en curso (preparar, ejecutar o comprobar): espera a que termine o cancélala'
const INVALID_PATH =
  'ruta no válida: relativa, separada por «/», sin «.», «..» ni partes vacías'
/** Carpeta, en la raíz de trabajo, donde "Ver solución" deja la solución. */
const SOLUTION_DIR = '_solucion'
/** Prefijo de las copias que hace "Restablecer archivos". */
const BACKUP_PREFIX = '_copia-'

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

/** Archivos de texto por ruta relativa (con `/`). */
export type FileMap = Record<string, string>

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
  /** `run` y `check`: el intento que se guarda (una comprobación que pasa supera el ejercicio). */
  attempt?: AttemptResult
  /** Uso que se suma a la operación (y al plan, si tiene). */
  usage?: Usage
}

/** Plan guardado: el `Learning` sin los campos que se calculan al leer. */
type StoredLearning = Omit<
  LearningDetail,
  'sectionsTotal' | 'sectionsDone' | 'repoName' | 'exercises'
>

/** Una entrada de la carpeta de trabajo en memoria. */
type WorkspaceEntry = { kind: 'dir' } | { kind: 'file'; text: string; modifiedAt: string }

/** Ejercicio guardado, con lo que en el core está en otras tablas y en disco. */
interface StoredExercise {
  exercise: Exercise
  /** El más reciente primero. */
  attempts: Attempt[]
  messages: ChatMessage[]
  review: Review | null
  /** Carpeta de trabajo por ruta; vacía hasta que se prepara. */
  workspace: Map<string, WorkspaceEntry>
  starter: FileMap
  solution: FileMap
}

type OperationTarget = Pick<
  Operation,
  'repoId' | 'learningId' | 'sectionId' | 'technologyId' | 'exerciseId'
>

const NO_TARGET: OperationTarget = {
  repoId: null,
  learningId: null,
  sectionId: null,
  technologyId: null,
  exerciseId: null,
}

/** `exercise_fs::parse`: los componentes de una ruta relativa válida. */
function parsePath(path: string): string[] {
  const parts = path.split('/')
  const valid =
    path !== '' &&
    !path.startsWith('/') &&
    !/[\\\0]/.test(path) &&
    parts.every((part) => part !== '' && part !== '.' && part !== '..')
  if (!valid) throw invalidPath(path)
  return parts
}

function invalidPath(path: string): AppError {
  return new AppError('invalidInput', `entrada no válida: «${path}»: ${INVALID_PATH}`)
}

function pathError(path: string, kind: 'notFound' | 'exists' | 'notAFile'): AppError {
  switch (kind) {
    case 'notFound':
      return new AppError('notFound', `no encontrado: «${path}»: no existe ese archivo o carpeta`)
    case 'exists':
      return new AppError(
        'invalidInput',
        `entrada no válida: «${path}»: ya existe un archivo o carpeta con ese nombre`,
      )
    case 'notAFile':
      return new AppError('invalidInput', `entrada no válida: «${path}»: no es un archivo`)
  }
}

function parentOf(path: string): string {
  const slash = path.lastIndexOf('/')
  return slash === -1 ? '' : path.slice(0, slash)
}

/** `path` o algo dentro de `path`. */
function isWithin(candidate: string, path: string): boolean {
  return candidate === path || candidate.startsWith(`${path}/`)
}

/** Como `exercise_fs::tree`: carpetas antes que archivos en cada nivel, y por nombre. */
function treeOf(workspace: Map<string, WorkspaceEntry>): FileNode[] {
  const out: FileNode[] = []
  const bytes = new TextEncoder()
  const visit = (dir: string) => {
    const children = [...workspace.entries()]
      .filter(([path]) => parentOf(path) === dir)
      .sort(([a, ea], [b, eb]) => {
        if (ea.kind !== eb.kind) return ea.kind === 'dir' ? -1 : 1
        return a < b ? -1 : a > b ? 1 : 0
      })
    for (const [path, entry] of children) {
      if (entry.kind === 'dir') {
        out.push({ path, kind: 'dir', size: null })
        visit(path)
      } else {
        out.push({ path, kind: 'file', size: bytes.encode(entry.text).length })
      }
    }
  }
  visit('')
  return out
}

/** `_copia-AAAAMMDD-HHMMSS` en UTC. */
function backupBase(date: Date): string {
  const two = (n: number) => String(n).padStart(2, '0')
  return (
    `${BACKUP_PREFIX}${date.getUTCFullYear()}${two(date.getUTCMonth() + 1)}${two(date.getUTCDate())}` +
    `-${two(date.getUTCHours())}${two(date.getUTCMinutes())}${two(date.getUTCSeconds())}`
  )
}

/** Un nombre de carpeta a partir de un título (`exercise_fs::slug`, simplificado). */
function slug(text: string): string {
  const clean = text
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
  return clean.slice(0, 60) || 'ejercicio'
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
 * `reexploreLearning`, `startSection` y las de ejercicio) se quedan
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
  private docker: DockerReport
  /** Último `modifiedAt` dado, para que cada escritura tenga uno distinto. */
  private lastModified = 0
  /** En orden de inicio. */
  private readonly operations: Operation[] = []
  private readonly listeners = new Set<(event: AppEvent) => void>()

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
      workspace: new Map(),
      starter: { ...(files ?? DEFAULT_STARTER) },
      solution: { ...(solution ?? DEFAULT_SOLUTION) },
    }
    if (prepared) this.restoreStarter(stored)
    this.exercises.push(stored)
    return this.exerciseDetail(stored)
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
    this.putFile(this.findExercise(exerciseId), path, text)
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
    return treeOf(this.preparedExercise(id).workspace)
  }

  async readExerciseFile(id: string, path: string): Promise<FileContent> {
    this.check('readExerciseFile')
    const stored = this.preparedExercise(id)
    parsePath(path)
    const entry = stored.workspace.get(path)
    if (!entry) throw pathError(path, 'notFound')
    if (entry.kind !== 'file') throw pathError(path, 'notAFile')
    return { path, text: entry.text, modifiedAt: entry.modifiedAt }
  }

  async writeExerciseFile(id: string, path: string, text: string): Promise<FileContent> {
    this.check('writeExerciseFile')
    return this.putFile(this.preparedExercise(id), path, text)
  }

  async createExerciseDir(id: string, path: string): Promise<void> {
    this.check('createExerciseDir')
    const stored = this.preparedExercise(id)
    parsePath(path)
    if (stored.workspace.has(path)) throw pathError(path, 'exists')
    this.ensureParents(stored, path)
    stored.workspace.set(path, { kind: 'dir' })
  }

  async renameExerciseEntry(id: string, from: string, to: string): Promise<void> {
    this.check('renameExerciseEntry')
    const stored = this.preparedExercise(id)
    const label = `${from} → ${to}`
    parsePath(from)
    parsePath(to)
    if (to !== from && isWithin(to, from)) throw invalidPath(label)
    if (!stored.workspace.has(from)) throw pathError(label, 'notFound')
    if (stored.workspace.has(to)) throw pathError(label, 'exists')
    this.ensureParents(stored, to)
    for (const [path, entry] of [...stored.workspace]) {
      if (!isWithin(path, from)) continue
      stored.workspace.delete(path)
      stored.workspace.set(to + path.slice(from.length), entry)
    }
  }

  async deleteExerciseEntry(id: string, path: string): Promise<void> {
    this.check('deleteExerciseEntry')
    const stored = this.preparedExercise(id)
    parsePath(path)
    if (!stored.workspace.has(path)) throw pathError(path, 'notFound')
    this.removeTree(stored, path)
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
    this.removeTree(stored, SOLUTION_DIR)
    stored.workspace.set(SOLUTION_DIR, { kind: 'dir' })
    for (const [path, text] of Object.entries(stored.solution)) {
      this.putFile(stored, `${SOLUTION_DIR}/${path}`, text)
    }
    Object.assign(stored.exercise, { solutionRevealed: true, updatedAt: now() })
    return structuredClone(stored.exercise)
  }

  async resetExercise(exerciseId: string): Promise<string> {
    this.check('resetExercise')
    const busy = this.runningWhere(
      (op) => op.exerciseId === exerciseId && EXERCISE_CLASS[op.kind] === 0,
    )
    if (busy) throw new AppError('invalidInput', BUSY)
    const stored = this.preparedExercise(exerciseId)
    const base = backupBase(new Date())
    let backup = base
    for (let n = 2; stored.workspace.has(backup); n++) backup = `${base}-${n}`
    const isAppDir = (path: string) => {
      const root = path.split('/')[0]
      return root === SOLUTION_DIR || root.startsWith(BACKUP_PREFIX)
    }
    const moved = [...stored.workspace].filter(([path]) => !isAppDir(path))
    for (const [path] of moved) stored.workspace.delete(path)
    stored.workspace.set(backup, { kind: 'dir' })
    for (const [path, entry] of moved) stored.workspace.set(`${backup}/${path}`, entry)
    this.restoreStarter(stored)
    return backup
  }

  async deleteExercise(exerciseId: string): Promise<void> {
    this.check('deleteExercise')
    this.findExercise(exerciseId)
    this.cancelWhere((op) => op.exerciseId === exerciseId)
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
          op.exerciseId === target.exerciseId,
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

  /** Un `modifiedAt` posterior a todos los anteriores. */
  private nextModifiedAt(): string {
    this.lastModified = Math.max(Date.now(), this.lastModified + 1)
    return new Date(this.lastModified).toISOString()
  }

  /** Crea las carpetas que faltan hasta el padre de `path`. */
  private ensureParents(stored: StoredExercise, path: string): void {
    const parts = path.split('/')
    for (let i = 1; i < parts.length; i++) {
      const dir = parts.slice(0, i).join('/')
      const entry = stored.workspace.get(dir)
      if (entry?.kind === 'file') {
        throw new AppError('io', `error de E/S: «${path}»: «${dir}» no es una carpeta`)
      }
      if (!entry) stored.workspace.set(dir, { kind: 'dir' })
    }
  }

  /** Crea o sustituye un archivo (y sus carpetas) con un `modifiedAt` nuevo. */
  private putFile(stored: StoredExercise, path: string, text: string): FileContent {
    parsePath(path)
    if (stored.workspace.get(path)?.kind === 'dir') throw pathError(path, 'notAFile')
    this.ensureParents(stored, path)
    const modifiedAt = this.nextModifiedAt()
    stored.workspace.set(path, { kind: 'file', text, modifiedAt })
    return { path, text, modifiedAt }
  }

  private removeTree(stored: StoredExercise, path: string): void {
    for (const entry of [...stored.workspace.keys()]) {
      if (isWithin(entry, path)) stored.workspace.delete(entry)
    }
  }

  /** Escribe el código de partida y el `README.md` con el enunciado. */
  private restoreStarter(stored: StoredExercise): void {
    for (const [path, text] of Object.entries(stored.starter)) this.putFile(stored, path, text)
    this.putFile(stored, 'README.md', stored.exercise.statement ?? '')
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
