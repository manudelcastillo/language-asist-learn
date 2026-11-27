import { useEffect, useMemo, useRef, useState } from 'react'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { FileNode } from '../api/types'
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

export interface ExerciseFiles {
  /** `null` hasta la primera carga. */
  tree: FileNode[] | null
  /** Error de la última carga del árbol. */
  treeError: unknown
  /** Pestañas, en el orden en que se abrieron. */
  files: OpenFile[]
  activePath: string | null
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
  /** Vuelve a pedir el árbol y a leer las pestañas abiertas (cambios hechos fuera). */
  refresh(): Promise<void>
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

type Actions = Omit<ExerciseFiles, 'tree' | 'treeError' | 'files' | 'activePath'>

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
  const [tabs, setTabs] = useState<Tabs>({ files: [], activePath: null })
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
    const update = (path: string, change: (file: OpenFile) => OpenFile) =>
      commit((t) => ({ ...t, files: t.files.map((f) => (f.path === path ? change(f) : f)) }))
    const autosave = (path: string) => {
      const file = get(path)
      if (file && canAutosave(file)) saves.schedule(path)
    }

    const saves = new SaveQueue(async (path, force) => {
      const file = get(path)
      if (!file) return true
      if (!force && !canAutosave(file)) return !file.dirty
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

    /** Vuelve a leer una pestaña para ver si ha cambiado en disco. */
    async function recheck(path: string) {
      await saves.settled(path)
      const file = get(path)
      if (!file || file.status === 'loading') return
      const { api, exerciseId } = context.current
      try {
        const content = await api.readExerciseFile(exerciseId, path)
        // Un guardado empezado mientras tanto ya ha decidido lo que hay en disco.
        if (saves.writing(path)) return
        update(path, (f) =>
          f.status === 'binary' || f.status === 'error' ? replacedFromDisk(f, content) : withDiskVersion(f, content),
        )
      } catch (error) {
        const kind = AppError.from(error).kind
        if (kind === 'notFound') {
          update(path, (f) => (f.status === 'ready' || f.status === 'missing' ? missing(f) : f))
        } else if (kind === 'invalidInput') {
          update(path, (f) => (f.dirty ? f : unreadable(f, 'binary', error)))
        }
        // Otro error (pasajero): se queda como estaba.
      }
    }

    function open(path: string) {
      const previous = tabsRef.current.activePath
      if (previous !== null && previous !== path && get(previous)?.dirty) void saves.save(previous)
      if (get(path)) {
        commit((t) => ({ ...t, activePath: path }))
        return
      }
      commit((t) => ({ files: [...t.files, loadingFile(path)], activePath: path }))
      void load(path)
    }

    let started = false
    /** Carga el árbol y abre el primer archivo de partida (una vez). */
    function start() {
      if (started) return
      started = true
      void reloadTree().then((nodes) => {
        const path = nodes && defaultFile(nodes)
        if (path && tabsRef.current.files.length === 0) open(path)
      })
    }

    const actions: Actions = {
      open,
      save: (path) => saves.save(path),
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
        const moved = tabsRef.current.files.filter((f) => isWithin(f.path, from))
        // Lo pendiente se guarda donde estaba: si el renombrado falla, ya está en disco.
        await Promise.all(moved.map((f) => (f.dirty ? saves.save(f.path) : saves.settled(f.path))))
        const { api, exerciseId } = context.current
        await api.renameExerciseEntry(exerciseId, from, to)
        moved.forEach((f) => saves.cancel(f.path))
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
