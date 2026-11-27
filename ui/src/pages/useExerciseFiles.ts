import { useEffect, useMemo, useRef, useState } from 'react'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { FileContent, FileNode } from '../api/types'
import { isWithin } from '../components/workspacePaths'
import {
  canAutosave,
  defaultFile,
  edited,
  failedSave,
  keptMine,
  loadedFromDisk,
  loadingFile,
  missing,
  movedTabs,
  replacedFromDisk,
  saved,
  unreadable,
  withDiskVersion,
  withoutTabs,
  type OpenFile,
  type Tabs,
} from './openFile'
import { SaveQueue } from './saveQueue'

export type { FileStatus, OpenFile } from './openFile'

/** Tras el último cambio de un archivo, se guarda pasado este tiempo. */
export const AUTOSAVE_DELAY_MS = 800
/** Lo más que se espera a los guardados pendientes al cerrar la ventana. */
export const CLOSE_SAVE_WAIT_MS = 2000

export interface ExerciseFiles {
  /** `null` hasta la primera carga. */
  tree: FileNode[] | null
  /** Error de la última carga del árbol. */
  treeError: unknown
  /** Pestañas, en el orden en que se abrieron. */
  files: OpenFile[]
  activePath: string | null
  /** `key` del editor: crece solo cuando se recarga desde disco el archivo activo. */
  epoch: number
  /** Abre `path` en una pestaña (o la activa); guarda lo pendiente de la anterior. */
  open(path: string): void
  /** Guarda lo pendiente y cierra; si no se puede guardar, la pestaña se queda. */
  close(path: string): Promise<void>
  /** Cierra sin guardar (un archivo que ya no existe). */
  discard(path: string): void
  edit(path: string, text: string): void
  /** Guarda ya (Ctrl+S); `false` si no se ha podido. */
  save(path: string): Promise<boolean>
  /** Guarda todo lo pendiente (antes de ejecutar o comprobar); `false` si queda algo sin guardar. */
  flush(): Promise<boolean>
  /** Hay cambios sin guardar o guardados por hacer (al momento, sin esperar al render). */
  pending(): boolean
  /** Rutas con cambios sin guardar (al momento, sin esperar al render). */
  unsaved(): string[]
  /** Vuelve a pedir el árbol y a leer las pestañas abiertas (cambios hechos fuera). */
  refresh(): Promise<void>
  /**
   * Cierra todas las pestañas sin guardar y vuelve a cargar el árbol y el
   * primer archivo de partida (tras "Restablecer archivos").
   */
  restart(): Promise<void>
  keepMine(path: string): void
  loadFromDisk(path: string): void
  /** Escribe de nuevo un archivo que ya no existe. */
  saveAgain(path: string): Promise<boolean>
  /** Crea un archivo vacío (si no existe ya) y lo abre. */
  createFile(path: string): Promise<void>
  createDir(path: string): Promise<void>
  /** Guarda antes lo pendiente de lo que se mueve; las pestañas siguen a sus archivos. */
  rename(from: string, to: string): Promise<void>
  /** Borra un archivo o una carpeta y cierra sus pestañas. */
  remove(path: string): Promise<void>
}

type Actions = Omit<ExerciseFiles, 'tree' | 'treeError' | 'files' | 'activePath' | 'epoch'>

/**
 * Archivos de un ejercicio preparado: el árbol y las pestañas abiertas, con
 * guardado automático (`AUTOSAVE_DELAY_MS` tras el último cambio, y al
 * cambiar de pestaña, cerrar, perder el foco la ventana o desmontar), una
 * escritura como mucho a la vez por archivo, y detección de los cambios
 * hechos en disco al volver a la ventana. Nunca se pierde lo escrito: si no
 * se puede guardar, sigue sin guardar en su pestaña.
 */
export function useExerciseFiles(exerciseId: string): ExerciseFiles {
  const api = useApi()
  const [tree, setTree] = useState<{ nodes: FileNode[] | null; error: unknown }>({ nodes: null, error: null })
  const [tabs, setTabs] = useState<Tabs>({ files: [], activePath: null, epoch: 0 })
  const context = useRef({ api, exerciseId })
  useEffect(() => {
    context.current = { api, exerciseId }
  })
  // Lo mismo que `tabs`, al día sin esperar al render (lo leen las promesas).
  const tabsRef = useRef(tabs)

  const [{ actions, start }] = useState(() => {
    const commit = (change: (current: Tabs) => Tabs) => {
      tabsRef.current = change(tabsRef.current)
      setTabs(tabsRef.current)
    }
    const get = (path: string) => tabsRef.current.files.find((f) => f.path === path)
    /** Cambia una pestaña; si es la activa y se sustituye su contenido desde disco, sube `epoch`. */
    const update = (path: string, change: (file: OpenFile) => OpenFile) =>
      commit((t) => {
        let replaced = false
        const files = t.files.map((f) => {
          if (f.path !== path) return f
          const next = change(f)
          replaced = f.status !== 'loading' && next.revision !== f.revision
          return next
        })
        const epoch = replaced && path === t.activePath ? t.epoch + 1 : t.epoch
        return { ...t, files, epoch }
      })
    // Rutas que se están renombrando: ni se guardan solas ni se escriben (irían a la ruta vieja).
    const renaming = new Set<string>()
    const autosave = (path: string) => {
      const file = get(path)
      if (file && canAutosave(file) && !renaming.has(path)) saves.schedule(path)
    }

    const saves = new SaveQueue(async (path, force) => {
      const file = get(path)
      if (!file) return true
      if (renaming.has(path) || (!force && !canAutosave(file))) return !file.dirty
      const { api, exerciseId } = context.current
      const text = file.text
      try {
        const content = await api.writeExerciseFile(exerciseId, path, text)
        update(path, (f) => saved(f, text, content.modifiedAt))
        return true
      } catch (error) {
        update(path, (f) => failedSave(f, error))
        return false
      }
    }, AUTOSAVE_DELAY_MS)

    async function load(path: string) {
      const { api, exerciseId } = context.current
      try {
        const content = await api.readExerciseFile(exerciseId, path)
        update(path, (f) => (f.status === 'loading' ? replacedFromDisk(f, content) : f))
      } catch (error) {
        // Binario o de más de 1 MB: el core lo rechaza como `invalidInput`.
        const status = AppError.from(error).kind === 'invalidInput' ? 'binary' : 'error'
        update(path, (f) => (f.status === 'loading' ? unreadable(f, status, error) : f))
      }
    }

    async function reloadTree(): Promise<FileNode[] | null> {
      const { api, exerciseId } = context.current
      try {
        const nodes = await api.exerciseTree(exerciseId)
        setTree({ nodes, error: null })
        return nodes
      } catch (error) {
        setTree((current) => ({ ...current, error }))
        return null
      }
    }

    /**
     * Vuelve a leer una pestaña para ver si ha cambiado en disco. Si mientras
     * se leía ha empezado una escritura, lo leído puede ser anterior a ella:
     * se descarta y se lee otra vez (una sola), para no perder un cambio de
     * fuera de verdad.
     */
    async function recheck(path: string, retried = false): Promise<void> {
      await saves.settled(path)
      const file = get(path)
      if (!file || file.status === 'loading') return
      const { api, exerciseId } = context.current
      const generation = saves.generation(path)
      const stale = () => saves.generation(path) !== generation || saves.writing(path)
      let content: FileContent
      try {
        content = await api.readExerciseFile(exerciseId, path)
      } catch (error) {
        if (stale()) {
          if (!retried) await recheck(path, true)
          return
        }
        const kind = AppError.from(error).kind
        if (kind === 'notFound') {
          update(path, (f) => (f.status === 'ready' || f.status === 'missing' ? missing(f) : f))
        } else if (kind === 'invalidInput') {
          update(path, (f) => (f.dirty ? f : unreadable(f, 'binary', error)))
        }
        // Otro error (pasajero): se queda como estaba.
        return
      }
      if (stale()) {
        if (!retried) await recheck(path, true)
        return
      }
      update(path, (f) =>
        f.status === 'binary' || f.status === 'error' ? replacedFromDisk(f, content) : withDiskVersion(f, content),
      )
    }

    function open(path: string) {
      const previous = tabsRef.current.activePath
      if (previous !== null && previous !== path && get(previous)?.dirty) void saves.save(previous)
      if (get(path)) {
        commit((t) => ({ ...t, activePath: path }))
        return
      }
      commit((t) => ({ ...t, files: [...t.files, loadingFile(path)], activePath: path }))
      void load(path)
    }

    /** Carga el árbol y, sin pestañas abiertas, abre el primer archivo de partida. */
    async function loadDefault() {
      const nodes = await reloadTree()
      const path = nodes && defaultFile(nodes)
      if (path && tabsRef.current.files.length === 0) open(path)
    }

    let started = false
    /** Carga el árbol y abre el primer archivo de partida (una vez). */
    function start() {
      if (started) return
      started = true
      void loadDefault()
    }

    const actions: Actions = {
      open,
      save: (path) => saves.save(path),
      pending: () => tabsRef.current.files.some((f) => f.dirty || saves.busy(f.path)),
      unsaved: () => tabsRef.current.files.filter((f) => f.dirty).map((f) => f.path),
      async flush() {
        const paths = tabsRef.current.files.filter((f) => f.dirty || saves.busy(f.path)).map((f) => f.path)
        await Promise.all(paths.map((path) => saves.save(path)))
        return tabsRef.current.files.every((f) => !f.dirty)
      },
      async close(path) {
        if (get(path)?.dirty) await saves.save(path)
        if (get(path)?.dirty) {
          // No se ha podido guardar: se queda, a la vista, con su aviso.
          commit((t) => ({ ...t, activePath: path }))
          return
        }
        saves.cancel(path)
        commit((t) => withoutTabs(t, (f) => f.path === path))
      },
      discard(path) {
        saves.cancel(path)
        commit((t) => withoutTabs(t, (f) => f.path === path))
      },
      edit(path, text) {
        update(path, (f) => edited(f, text))
        autosave(path)
      },
      async refresh() {
        await Promise.all([reloadTree(), ...tabsRef.current.files.map((f) => recheck(f.path))])
      },
      async restart() {
        const paths = tabsRef.current.files.map((f) => f.path)
        paths.forEach((path) => saves.cancel(path))
        await Promise.all(paths.map((path) => saves.settled(path)))
        commit((t) => withoutTabs(t, () => true))
        await loadDefault()
      },
      keepMine(path) {
        update(path, keptMine)
        autosave(path)
      },
      loadFromDisk(path) {
        saves.cancel(path)
        update(path, loadedFromDisk)
      },
      async saveAgain(path) {
        await saves.settled(path)
        return saves.save(path, true)
      },
      async createFile(path) {
        const { api, exerciseId } = context.current
        // Crear es escribir: que nunca sustituya un archivo que ya existe.
        const nodes = await api.exerciseTree(exerciseId)
        if (nodes.some((n) => n.path === path)) {
          throw new AppError('invalidInput', `«${path}»: ya existe un archivo o carpeta con ese nombre`)
        }
        await api.writeExerciseFile(exerciseId, path, '')
        await reloadTree()
        open(path)
      },
      async createDir(path) {
        const { api, exerciseId } = context.current
        await api.createExerciseDir(exerciseId, path)
        await reloadTree()
      },
      async rename(from, to) {
        const moved = tabsRef.current.files.filter((f) => isWithin(f.path, from)).map((f) => f.path)
        // Lo pendiente se guarda donde estaba: si el renombrado falla, ya está en disco.
        await Promise.all(moved.map((path) => (get(path)?.dirty ? saves.save(path) : saves.settled(path))))
        // Mientras se renombra, nada se escribe en las rutas viejas (volvería a crearlas).
        moved.forEach((path) => {
          saves.cancel(path)
          renaming.add(path)
        })
        await Promise.all(moved.map((path) => saves.settled(path)))
        const { api, exerciseId } = context.current
        try {
          await api.renameExerciseEntry(exerciseId, from, to)
        } catch (error) {
          moved.forEach((path) => renaming.delete(path))
          moved.forEach(autosave)
          throw error
        }
        moved.forEach((path) => renaming.delete(path))
        commit((t) => movedTabs(t, from, to))
        tabsRef.current.files.filter((f) => isWithin(f.path, to)).forEach((f) => autosave(f.path))
        await reloadTree()
      },
      async remove(path) {
        const removed = tabsRef.current.files.filter((f) => isWithin(f.path, path))
        removed.forEach((f) => saves.cancel(f.path))
        // Que un guardado en curso no vuelva a crear lo que se borra.
        await Promise.all(removed.map((f) => saves.settled(f.path)))
        const { api, exerciseId } = context.current
        try {
          await api.deleteExerciseEntry(exerciseId, path)
        } catch (error) {
          removed.forEach((f) => autosave(f.path))
          throw error
        }
        commit((t) => withoutTabs(t, (f) => isWithin(f.path, path)))
        await reloadTree()
      },
    }
    return { actions, start }
  })

  // Árbol y primer archivo al montar; al desmontar, se guarda lo pendiente.
  useEffect(() => {
    start()
    return () => {
      void actions.flush()
    }
  }, [actions, start])

  // Al cerrar la ventana se guarda lo pendiente antes de dejarla cerrar, con
  // una espera acotada: un guardado colgado no impide cerrar.
  useEffect(
    () =>
      api.onWindowClose(async () => {
        let timer: ReturnType<typeof setTimeout> | undefined
        const timeout = new Promise<void>((resolve) => {
          timer = setTimeout(resolve, CLOSE_SAVE_WAIT_MS)
        })
        await Promise.race([actions.flush().catch(() => false), timeout])
        clearTimeout(timer)
      }),
    [api, actions],
  )

  // Al volver a la ventana se mira qué ha cambiado fuera; al dejarla, se guarda.
  useEffect(() => {
    const onFocus = () => void actions.refresh()
    const onBlur = () => void actions.flush()
    window.addEventListener('focus', onFocus)
    window.addEventListener('blur', onBlur)
    return () => {
      window.removeEventListener('focus', onFocus)
      window.removeEventListener('blur', onBlur)
    }
  }, [actions])

  return useMemo(
    () => ({ tree: tree.nodes, treeError: tree.error, ...tabs, ...actions }),
    [tree, tabs, actions],
  )
}
