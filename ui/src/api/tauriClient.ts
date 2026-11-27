import { invoke, type InvokeArgs } from '@tauri-apps/api/core'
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

// Único sitio de la UI que llama a `invoke`.
async function call<T>(command: string, args?: InvokeArgs): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (raw) {
    throw AppError.from(raw)
  }
}

/** `ApiClient` real: cada método invoca el comando de `src-tauri/src/commands.rs`. */
export class TauriClient implements ApiClient {
  getSettings(): Promise<AppSettings> {
    return call('get_settings')
  }

  saveSettings(settings: AppSettings): Promise<void> {
    return call('save_settings', { settings })
  }

  getProfile(): Promise<LearnerProfile | null> {
    return call('get_profile')
  }

  saveProfile(input: LearnerProfileInput): Promise<LearnerProfile> {
    return call('save_profile', { input })
  }

  setApiKey(provider: ProviderKind, key: string): Promise<void> {
    return call('set_api_key', { provider, key })
  }

  hasApiKey(provider: ProviderKind): Promise<boolean> {
    return call('has_api_key', { provider })
  }

  deleteApiKey(provider: ProviderKind): Promise<void> {
    return call('delete_api_key', { provider })
  }

  listModels(ai: AiSettings, apiKey?: string): Promise<ModelInfo[]> {
    return call('list_models', { ai, apiKey: apiKey ?? null })
  }

  testConnection(ai: AiSettings, apiKey?: string): Promise<ConnectionReport> {
    return call('test_connection', { ai, apiKey: apiKey ?? null })
  }
}
