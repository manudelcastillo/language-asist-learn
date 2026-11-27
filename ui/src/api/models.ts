import type { AiSettings, ProviderKind } from './types'

/** Modelo por defecto de cada proveedor (`ProviderKind::default_model` del core). */
export const DEFAULT_MODEL: Record<ProviderKind, string | null> = {
  anthropic: 'claude-opus-5-5',
  openai: null,
  ollama: null,
}

/**
 * El modelo que usará el core (`AiSettings::effective_model`): el guardado
 * o, si no hay, el del proveedor; `null` si no hay ninguno.
 */
export function effectiveModel(ai: Pick<AiSettings, 'provider' | 'model'>): string | null {
  return ai.model ?? DEFAULT_MODEL[ai.provider]
}
