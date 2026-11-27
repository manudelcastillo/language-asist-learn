import type {
  AiSettings,
  AppSettings,
  ConnectionReport,
  LearnerProfile,
  LearnerProfileInput,
  ModelInfo,
  ProviderKind,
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
