import { AppError, type ApiClient } from './client'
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
  OperationError,
  OperationKind,
  ProviderKind,
  Repo,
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
    status: 'running',
    progress: null,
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

/** Efecto que aplica `completeOperation` según el tipo de operación. */
export interface CompleteOptions {
  /**
   * `detect`: tecnologías detectadas, que se fusionan como en el core (las
   * existentes conservan origen y estado; las nuevas entran como propuestas
   * de la IA; las propuestas sin decidir que ya no salen se borran).
   */
  technologies?: TechnologySeed[]
  /** `section`: el Markdown que se guarda. Por defecto, un texto de prueba. */
  content?: string
  /** Uso que se suma a la operación (y al plan, si tiene). */
  usage?: Usage
}

/** Plan guardado: el `Learning` sin los campos que se calculan al leer. */
type StoredLearning = Omit<LearningDetail, 'sectionsTotal' | 'sectionsDone' | 'repoName'>

type OperationTarget = Pick<Operation, 'repoId' | 'learningId' | 'sectionId' | 'technologyId'>

const NO_TARGET: OperationTarget = {
  repoId: null,
  learningId: null,
  sectionId: null,
  technologyId: null,
}

const DEFAULT_MODELS: Record<ProviderKind, ModelInfo[]> = {
  anthropic: [{ id: 'claude-opus-5-5', displayName: 'Claude Opus 5.5' }],
  openai: [],
  ollama: [],
}

/** Modelo por defecto de cada proveedor (`ProviderKind::default_model`). */
const DEFAULT_MODEL: Record<ProviderKind, string | null> = {
  anthropic: 'claude-opus-5-5',
  openai: null,
  ollama: null,
}

export interface FakeClientOptions {
  settings?: Partial<AppSettings>
  profile?: LearnerProfile | null
  /** Modelos que devuelve `listModels` por proveedor. */
  models?: Partial<Record<ProviderKind, ModelInfo[]>>
  apiKeys?: Partial<Record<ProviderKind, string>>
  /** Lo que devuelve `pickFolder` (por defecto `null`: el usuario cancela). */
  pickedFolder?: string | null
}

type Method = keyof ApiClient

/**
 * `ApiClient` en memoria para tests. Reproduce las validaciones y reglas del
 * core que usan las páginas (perfil, API keys, permiso de los repos,
 * operaciones duplicadas, cancelaciones en cascada) y devuelve copias, nunca
 * referencias a su estado.
 *
 * Las operaciones (`startDetection`, `startLearning` con exploración,
 * `reexploreLearning`, `startSection`) se quedan `running`: el test las
 * avanza con `emit` (progreso, fragmentos) y las termina con
 * `completeOperation` o `failOperation`. No comprueba modelo ni key en las
 * operaciones de IA: para esos errores, `failWith`.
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
  /** En orden de inicio. */
  private readonly operations: Operation[] = []
  private readonly listeners = new Set<(event: AppEvent) => void>()

  constructor(options: FakeClientOptions = {}) {
    this.settings = makeSettings(options.settings)
    this.profile = structuredClone(options.profile ?? null)
    this.models = { ...DEFAULT_MODELS, ...options.models }
    this.apiKeys = { ...options.apiKeys }
    this.pickedFolder = options.pickedFolder ?? null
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
    const { provider, model } = ai
    const models = this.modelsOf(provider, apiKey)
    const effective = model ?? DEFAULT_MODEL[provider]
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
   * `learningId` en la operación; contenido de la sección) y emite el evento
   * `done`.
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
    }
    const learning = this.learnings.find((l) => l.id === learningId)
    if (learning) {
      learning.usage = addUsage(learning.usage, usage)
      learning.updatedAt = now()
    }
    this.finish(id, { status: 'done', learningId, usage: addUsage(op.usage, usage) })
  }

  /** Termina una operación `running` con `error` y emite el evento `failed`. */
  failOperation(id: string, error: OperationError): void {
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
        const { sections: _sections, usage: _usage, ...learning } = this.detail(stored)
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
    this.learnings = this.learnings.filter((l) => l.id !== id)
    this.cancelWhere((op) => op.learningId === id)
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
    })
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

  private startOperation(kind: OperationKind, target: OperationTarget): string {
    const duplicate = this.runningWhere(
      (op) =>
        op.kind === kind &&
        op.repoId === target.repoId &&
        op.learningId === target.learningId &&
        op.sectionId === target.sectionId &&
        op.technologyId === target.technologyId,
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
