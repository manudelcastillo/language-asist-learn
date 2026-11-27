// La parte de `FakeClient` que en el core está en disco: la carpeta de
// trabajo de un ejercicio, en memoria, con las mismas reglas de rutas que
// `exercise_fs` (y sus mismos mensajes de error).

import { AppError } from './client'
import type { Attempt, ChatMessage, Exercise, FileContent, FileNode, Review } from './types'

/** Archivos de texto por ruta relativa (con `/`). */
export type FileMap = Record<string, string>

/** Carpeta, en la raíz de trabajo, donde "Ver solución" deja la solución. */
const SOLUTION_DIR = '_solucion'
/** Prefijo de las copias que hace "Restablecer archivos". */
const BACKUP_PREFIX = '_copia-'
/** Archivo de la carpeta de trabajo con el enunciado. */
const README = 'README.md'

const INVALID_PATH = 'ruta no válida: relativa, separada por «/», sin «.», «..» ni partes vacías'

/** Ejercicio guardado, con lo que en el core está en otras tablas y en disco. */
export interface StoredExercise {
  exercise: Exercise
  /** El más reciente primero. */
  attempts: Attempt[]
  messages: ChatMessage[]
  review: Review | null
  /** Vacía hasta que se prepara. */
  workspace: FakeWorkspace
  starter: FileMap
  solution: FileMap
}

/** Un nombre de carpeta a partir de un título (`exercise_fs::slug`, simplificado). */
export function slug(text: string): string {
  const clean = text
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
  return clean.slice(0, 60) || 'ejercicio'
}

/** `exercise_fs::parse`: rechaza la ruta si no es relativa y limpia. */
function checkPath(path: string): void {
  const valid =
    path !== '' &&
    !path.startsWith('/') &&
    !/[\\\0]/.test(path) &&
    path.split('/').every((part) => part !== '' && part !== '.' && part !== '..')
  if (!valid) throw invalidPath(path)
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

/** `_copia-AAAAMMDD-HHMMSS` en UTC. */
function backupBase(date: Date): string {
  const two = (n: number) => String(n).padStart(2, '0')
  return (
    `${BACKUP_PREFIX}${date.getUTCFullYear()}${two(date.getUTCMonth() + 1)}${two(date.getUTCDate())}` +
    `-${two(date.getUTCHours())}${two(date.getUTCMinutes())}${two(date.getUTCSeconds())}`
  )
}

/** `_solucion` o `_copia-…`: las carpetas que la app crea en la raíz. */
function isAppDir(path: string): boolean {
  const root = path.split('/')[0]
  return root === SOLUTION_DIR || root.startsWith(BACKUP_PREFIX)
}

/** Último `modifiedAt` dado, para que cada escritura tenga uno posterior. */
let lastModified = 0

function nextModifiedAt(): string {
  lastModified = Math.max(Date.now(), lastModified + 1)
  return new Date(lastModified).toISOString()
}

type Entry = { kind: 'dir' } | { kind: 'file'; text: string; modifiedAt: string }

/** Carpeta de trabajo de un ejercicio, en memoria. */
export class FakeWorkspace {
  private readonly entries = new Map<string, Entry>()

  /** Como `exercise_fs::tree`: carpetas antes que archivos en cada nivel, y por nombre. */
  tree(): FileNode[] {
    const out: FileNode[] = []
    const bytes = new TextEncoder()
    const visit = (dir: string) => {
      const children = [...this.entries]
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

  read(path: string): FileContent {
    checkPath(path)
    const entry = this.entries.get(path)
    if (!entry) throw pathError(path, 'notFound')
    if (entry.kind !== 'file') throw pathError(path, 'notAFile')
    return { path, text: entry.text, modifiedAt: entry.modifiedAt }
  }

  /** Crea o sustituye un archivo (y sus carpetas) con un `modifiedAt` nuevo. */
  write(path: string, text: string): FileContent {
    checkPath(path)
    if (this.entries.get(path)?.kind === 'dir') throw pathError(path, 'notAFile')
    this.ensureParents(path)
    const modifiedAt = nextModifiedAt()
    this.entries.set(path, { kind: 'file', text, modifiedAt })
    return { path, text, modifiedAt }
  }

  createDir(path: string): void {
    checkPath(path)
    if (this.entries.has(path)) throw pathError(path, 'exists')
    this.ensureParents(path)
    this.entries.set(path, { kind: 'dir' })
  }

  /** El destino no debe existir ni estar dentro del origen. */
  rename(from: string, to: string): void {
    const label = `${from} → ${to}`
    checkPath(from)
    checkPath(to)
    if (to !== from && isWithin(to, from)) throw invalidPath(label)
    if (!this.entries.has(from)) throw pathError(label, 'notFound')
    if (this.entries.has(to)) throw pathError(label, 'exists')
    this.ensureParents(to)
    for (const [path, entry] of [...this.entries]) {
      if (!isWithin(path, from)) continue
      this.entries.delete(path)
      this.entries.set(to + path.slice(from.length), entry)
    }
  }

  delete(path: string): void {
    checkPath(path)
    if (!this.entries.has(path)) throw pathError(path, 'notFound')
    this.removeTree(path)
  }

  /** "Ver solución": sustituye `_solucion/` por `solution`. */
  revealSolution(solution: FileMap): void {
    this.removeTree(SOLUTION_DIR)
    this.entries.set(SOLUTION_DIR, { kind: 'dir' })
    for (const [path, text] of Object.entries(solution)) this.write(`${SOLUTION_DIR}/${path}`, text)
  }

  /**
   * "Restablecer archivos": mueve todo salvo `_solucion/` y las copias
   * anteriores a `_copia-<fecha>/` (o `-2`, `-3`…), vuelve a poner el
   * código de partida y el enunciado, y devuelve el nombre de la copia.
   */
  reset(starter: FileMap, statement: string): string {
    const base = backupBase(new Date())
    let backup = base
    for (let n = 2; this.entries.has(backup); n++) backup = `${base}-${n}`
    const moved = [...this.entries].filter(([path]) => !isAppDir(path))
    for (const [path] of moved) this.entries.delete(path)
    this.entries.set(backup, { kind: 'dir' })
    for (const [path, entry] of moved) this.entries.set(`${backup}/${path}`, entry)
    this.restore(starter, statement)
    return backup
  }

  /** Escribe el código de partida y el `README.md` con el enunciado. */
  restore(starter: FileMap, statement: string): void {
    for (const [path, text] of Object.entries(starter)) this.write(path, text)
    this.write(README, statement)
  }

  clear(): void {
    this.entries.clear()
  }

  /** Crea las carpetas que faltan hasta el padre de `path`. */
  private ensureParents(path: string): void {
    const parts = path.split('/')
    for (let i = 1; i < parts.length; i++) {
      const dir = parts.slice(0, i).join('/')
      const entry = this.entries.get(dir)
      if (entry?.kind === 'file') {
        throw new AppError('io', `error de E/S: «${path}»: «${dir}» no es una carpeta`)
      }
      if (!entry) this.entries.set(dir, { kind: 'dir' })
    }
  }

  private removeTree(path: string): void {
    for (const entry of [...this.entries.keys()]) {
      if (isWithin(entry, path)) this.entries.delete(entry)
    }
  }
}
