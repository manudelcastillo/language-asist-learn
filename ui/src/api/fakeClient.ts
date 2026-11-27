import { AppError, type ApiClient } from './client'
import type {
  AiSettings,
  AppSettings,
  ConnectionReport,
  LearnerProfile,
  LearnerProfileInput,
  ModelInfo,
  ProviderKind,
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
}

type Method = keyof ApiClient

/**
 * `ApiClient` en memoria para tests. Reproduce las validaciones del core
 * (perfil, API keys, key obligatoria salvo en Ollama) y devuelve copias,
 * nunca referencias a su estado.
 */
export class FakeClient implements ApiClient {
  private settings: AppSettings
  private profile: LearnerProfile | null
  private readonly models: Record<ProviderKind, ModelInfo[]>
  private readonly apiKeys: Partial<Record<ProviderKind, string>>
  private readonly failures = new Map<Method, AppError>()

  constructor(options: FakeClientOptions = {}) {
    this.settings = makeSettings(options.settings)
    this.profile = structuredClone(options.profile ?? null)
    this.models = { ...DEFAULT_MODELS, ...options.models }
    this.apiKeys = { ...options.apiKeys }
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
