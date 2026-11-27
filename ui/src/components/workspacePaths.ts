// Rutas de la carpeta de trabajo de un ejercicio: relativas, con `/`.

/** Carpeta, en la raíz, donde "Ver solución" deja la solución. */
const SOLUTION_DIR = '_solucion'
/** Prefijo de las copias que hace "Restablecer archivos". */
const BACKUP_PREFIX = '_copia-'

/** `path` es `base` o está dentro de la carpeta `base`. */
export function isWithin(path: string, base: string): boolean {
  return path === base || path.startsWith(`${base}/`)
}

/** Es `_solucion` o una `_copia-…` de la raíz, o está dentro: lo pone la app, no el usuario. */
export function isAppEntry(path: string): boolean {
  const root = path.split('/')[0]
  return root === SOLUTION_DIR || root.startsWith(BACKUP_PREFIX)
}

export function baseName(path: string): string {
  return path.slice(path.lastIndexOf('/') + 1)
}

/** `''` en la raíz. */
export function parentOf(path: string): string {
  const slash = path.lastIndexOf('/')
  return slash === -1 ? '' : path.slice(0, slash)
}

export function joinPath(dir: string, name: string): string {
  return dir === '' ? name : `${dir}/${name}`
}

/** Por qué no vale un nombre o una ruta: la clave de la traducción. */
export type PathProblem = 'empty' | 'separator' | 'invalidPath'

/** Nombre nuevo de una entrada (renombrar): no vacío, sin `/` ni `\`, ni `.` o `..`. */
export function nameProblem(name: string): PathProblem | null {
  if (name.trim() === '') return 'empty'
  if (/[/\\]/.test(name)) return 'separator'
  if (name === '.' || name === '..') return 'invalidPath'
  return null
}

/** Ruta de una entrada nueva: relativa, con `/`, sin `.`, `..` ni partes vacías. */
export function newPathProblem(path: string): PathProblem | null {
  if (path.trim() === '') return 'empty'
  const valid =
    !path.includes('\\') && path.split('/').every((part) => part !== '' && part !== '.' && part !== '..')
  return valid ? null : 'invalidPath'
}
