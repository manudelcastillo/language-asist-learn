// Los archivos abiertos en el editor de un ejercicio (cada uno y la lista
// de pestañas) y sus transiciones, sin efectos: `useExerciseFiles` decide
// cuándo aplicarlas.

import type { FileNode } from '../api/types'
import { isAppEntry, isWithin } from '../components/workspacePaths'

/** El enunciado, que la preparación deja en la raíz. */
const README = 'README.md'

/**
 * `loading` hasta la primera lectura; `binary`, binario o de más de 1 MB (no
 * se edita aquí); `missing`, ya no existe en disco (el texto sigue en la
 * pestaña); `error`, no se pudo leer.
 */
export type FileStatus = 'loading' | 'ready' | 'binary' | 'missing' | 'error'

/** Lo que hay en disco, leído al volver a la ventana. */
export interface DiskVersion {
  text: string
  modifiedAt: string
}

export interface OpenFile {
  /** Relativa a la carpeta del ejercicio. */
  path: string
  /** Lo que hay en el editor. */
  text: string
  /** Lo que hay (o había, al leerlo o escribirlo) en disco. */
  savedText: string
  /** `modifiedAt` de la última lectura o escritura; `null` hasta leerlo. */
  modifiedAt: string | null
  /** Hay cambios en el editor que no están en disco. */
  dirty: boolean
  status: FileStatus
  /** Cambia cada vez que el contenido se sustituye desde disco (ver `Tabs.epoch`). */
  revision: number
  /**
   * El archivo cambió en disco mientras tenía cambios sin guardar: hay que
   * elegir. Mientras tanto no se guarda solo (pisaría lo del disco).
   */
  conflict: DiskVersion | null
  /** Error del último guardado; se reintenta al seguir escribiendo o con Ctrl+S. */
  saveError: unknown
  /** Por qué no se pudo leer (`binary` o `error`). */
  loadError: unknown
}

let lastRevision = 0

function nextRevision(): number {
  lastRevision += 1
  return lastRevision
}

export function loadingFile(path: string): OpenFile {
  return {
    path,
    text: '',
    savedText: '',
    modifiedAt: null,
    dirty: false,
    status: 'loading',
    revision: nextRevision(),
    conflict: null,
    saveError: null,
    loadError: null,
  }
}

/** El contenido del disco sustituye al del editor. */
export function replacedFromDisk(file: OpenFile, disk: DiskVersion): OpenFile {
  return {
    ...file,
    text: disk.text,
    savedText: disk.text,
    modifiedAt: disk.modifiedAt,
    dirty: false,
    status: 'ready',
    revision: nextRevision(),
    conflict: null,
    loadError: null,
  }
}

export function unreadable(file: OpenFile, status: 'binary' | 'error', error: unknown): OpenFile {
  return { ...file, status, loadError: error }
}

export function edited(file: OpenFile, text: string): OpenFile {
  // Un archivo que ya no está en disco sigue sin guardar aunque vuelva a su texto.
  return { ...file, text, dirty: file.status === 'missing' || text !== file.savedText }
}

/** `text` ya está en disco con `modifiedAt` (el editor pudo cambiar mientras tanto). */
export function saved(file: OpenFile, text: string, modifiedAt: string): OpenFile {
  return {
    ...file,
    savedText: text,
    modifiedAt,
    dirty: file.text !== text,
    status: 'ready',
    saveError: null,
  }
}

export function failedSave(file: OpenFile, error: unknown): OpenFile {
  return { ...file, saveError: error }
}

/** Ya no está en disco: lo que hay en el editor está sin guardar. */
export function missing(file: OpenFile): OpenFile {
  return { ...file, status: 'missing', dirty: true, conflict: null }
}

/**
 * Lo leído en disco al volver a la ventana. Igual que la última vez, nada;
 * igual que el editor, se toma como guardado; sin cambios locales, se
 * recarga; con cambios locales, se pregunta.
 */
export function withDiskVersion(file: OpenFile, disk: DiskVersion): OpenFile {
  if (file.status === 'ready' && disk.modifiedAt === file.modifiedAt) return file
  if (disk.text === file.text) {
    return { ...file, savedText: disk.text, modifiedAt: disk.modifiedAt, dirty: false, status: 'ready', conflict: null }
  }
  if (!file.dirty) return replacedFromDisk(file, disk)
  if (file.status === 'ready' && file.conflict === null && disk.text === file.savedText) {
    // Tocado sin cambiar el contenido: los cambios locales siguen siendo válidos.
    return { ...file, modifiedAt: disk.modifiedAt }
  }
  return { ...file, status: 'ready', conflict: disk }
}

/** "Conservar los míos": siguen sin guardar frente a lo que hay ahora en disco. */
export function keptMine(file: OpenFile): OpenFile {
  if (!file.conflict) return file
  const { text, modifiedAt } = file.conflict
  return { ...file, savedText: text, modifiedAt, conflict: null, dirty: file.text !== text }
}

/** "Cargar los del disco". */
export function loadedFromDisk(file: OpenFile): OpenFile {
  return file.conflict ? replacedFromDisk(file, file.conflict) : file
}

/** Se puede guardar solo: hay cambios, se sabe qué hay en disco y no hay que preguntar. */
export function canAutosave(file: OpenFile): boolean {
  return file.status === 'ready' && file.dirty && file.conflict === null
}

// --- Las pestañas ---

/** Las pestañas abiertas, en el orden en que se abrieron, y la activa. */
export interface Tabs {
  files: OpenFile[]
  activePath: string | null
  /**
   * Crece solo cuando el contenido del archivo activo se sustituye desde
   * disco: el editor se monta de nuevo (va en su `key`), porque un `value`
   * igual a algo que él mismo emitió lo tomaría por un eco. Cambiar de
   * pestaña o cargar un archivo no lo cambia: el editor conserva sus modelos.
   */
  epoch: number
}

/** Sin las que cumplen `removed`; si se cierra la activa, la vecina pasa a serlo. */
export function withoutTabs(tabs: Tabs, removed: (file: OpenFile) => boolean): Tabs {
  const files = tabs.files.filter((f) => !removed(f))
  if (tabs.activePath === null || files.some((f) => f.path === tabs.activePath)) {
    return { ...tabs, files }
  }
  const index = tabs.files.findIndex((f) => f.path === tabs.activePath)
  const neighbour = tabs.files.slice(index + 1).find((f) => !removed(f)) ?? files.at(-1)
  return { ...tabs, files, activePath: neighbour?.path ?? null }
}

/** Las pestañas de `from` (un archivo o lo que hay dentro de esa carpeta) pasan a `to`. */
export function movedTabs(tabs: Tabs, from: string, to: string): Tabs {
  const target = (path: string) => (isWithin(path, from) ? to + path.slice(from.length) : path)
  return {
    ...tabs,
    files: tabs.files.map((f) => ({ ...f, path: target(f.path) })),
    activePath: tabs.activePath === null ? null : target(tabs.activePath),
  }
}

/** El primer archivo de partida en el orden del árbol: ni el enunciado ni lo que pone la app. */
export function defaultFile(tree: FileNode[]): string | undefined {
  return tree.find((n) => n.kind === 'file' && n.path !== README && !isAppEntry(n.path))?.path
}
