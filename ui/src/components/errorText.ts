import type { TFunction } from 'i18next'
import { ERROR_KINDS, type ErrorKind } from '../api/types'

function isKnownKind(kind: string): kind is ErrorKind {
  return (ERROR_KINDS as readonly string[]).includes(kind)
}

/** Texto traducido de un `kind` de error (`errors.<kind>`, o `errors.generic` si no se conoce). */
export function errorTitle(t: TFunction, kind: string): string {
  return isKnownKind(kind) ? t(`errors.${kind}`) : t('errors.generic')
}
