import { useMemo, useState, type CSSProperties, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import type { FileNode } from '../api/types'
import ConfirmButton from './ConfirmButton'
import ErrorMessage from './ErrorMessage'
import NameInput, { type NameProblem } from './NameInput'
import RowMenu from './RowMenu'
import { baseName, isAppEntry, joinPath, nameProblem, newPathProblem, parentOf } from './workspacePaths'

interface Props {
  /** El árbol tal como lo da el core (carpetas antes que archivos); `null` mientras carga. */
  nodes: FileNode[] | null
  /** Error de la última carga del árbol. */
  error: unknown
  /** Aviso que va arriba del todo (p. ej. que la carpeta ya no está). */
  banner?: ReactNode
  /** El archivo de la pestaña activa. */
  activePath: string | null
  onOpen(path: string): void
  onRefresh(): void
  onCreateFile(path: string): Promise<void>
  onCreateDir(path: string): Promise<void>
  onRename(from: string, to: string): Promise<void>
  onDelete(path: string): Promise<void>
}

/**
 * Explorador de la carpeta de trabajo: carpetas plegables (las de primer
 * nivel, abiertas), un clic en un archivo lo abre, y crear, renombrar y
 * borrar (con confirmación) desde la cabecera y el menú de cada entrada.
 * `_solucion` y las `_copia-…` se muestran atenuadas, y también las carpetas
 * de dependencias o de compilación (`skipped`), que no se abren porque no se
 * copian al contenedor.
 */
export default function FileTree({
  nodes,
  error,
  banner,
  activePath,
  onOpen,
  onRefresh,
  onCreateFile,
  onCreateDir,
  onRename,
  onDelete,
}: Props) {
  const { t } = useTranslation()
  const [creating, setCreating] = useState<'file' | 'dir' | null>(null)
  const [renaming, setRenaming] = useState<string | null>(null)
  const [actionError, setActionError] = useState<unknown>(null)
  // Carpetas que el usuario ha abierto o plegado frente a como empiezan.
  const [toggled, setToggled] = useState<ReadonlySet<string>>(new Set())

  const children = useMemo(() => {
    const byParent = new Map<string, FileNode[]>()
    for (const node of nodes ?? []) {
      const parent = parentOf(node.path)
      byParent.set(parent, [...(byParent.get(parent) ?? []), node])
    }
    return byParent
  }, [nodes])
  const exists = (path: string) => nodes?.some((n) => n.path === path) ?? false

  async function run(action: () => Promise<void>): Promise<boolean> {
    setActionError(null)
    try {
      await action()
      return true
    } catch (e) {
      setActionError(e)
      return false
    }
  }

  function toggle(path: string) {
    setToggled((current) => {
      const next = new Set(current)
      if (!next.delete(path)) next.add(path)
      return next
    })
  }

  const validateNew = (value: string): NameProblem | null => {
    const path = value.trim()
    return newPathProblem(path) ?? (exists(path) ? 'exists' : null)
  }

  function renderEntries(dir: string, depth: number) {
    const entries = children.get(dir) ?? []
    if (entries.length === 0) return null
    return (
      <ul className="file-tree__list">
        {entries.map((node) => {
          const name = baseName(node.path)
          const isDir = node.kind === 'dir'
          const app = depth === 0 && isAppEntry(node.path)
          const skipped = node.skipped === true
          const expanded = !skipped && (depth === 0 && !app) !== toggled.has(node.path)
          const indent = { '--depth': depth } as CSSProperties
          const itemClass = [
            'file-tree__item',
            app && 'file-tree__item--app',
            skipped && 'file-tree__item--skipped',
          ]
            .filter(Boolean)
            .join(' ')
          return (
            <li key={node.path} className={itemClass}>
              <div className="file-tree__row" style={indent}>
                {renaming === node.path ? (
                  <NameInput
                    label={t('exercise.files.renameLabel', { name })}
                    initial={name}
                    validate={(value) => {
                      const problem = nameProblem(value.trim())
                      if (problem) return problem
                      const target = joinPath(parentOf(node.path), value.trim())
                      return target !== node.path && exists(target) ? 'exists' : null
                    }}
                    onSubmit={(value) => {
                      const target = joinPath(parentOf(node.path), value.trim())
                      if (target === node.path) return Promise.resolve(true)
                      return run(() => onRename(node.path, target))
                    }}
                    onCancel={() => setRenaming(null)}
                  />
                ) : skipped ? (
                  <span className="file-tree__entry" title={t('exercise.files.skipped')}>
                    <span className="file-tree__chevron" aria-hidden="true">
                      ▸
                    </span>
                    {name}
                    <span className="file-tree__note">{t('exercise.files.skipped')}</span>
                  </span>
                ) : isDir ? (
                  <button
                    type="button"
                    className="file-tree__entry"
                    aria-expanded={expanded}
                    onClick={() => toggle(node.path)}
                  >
                    <span className="file-tree__chevron" aria-hidden="true">
                      {expanded ? '▾' : '▸'}
                    </span>
                    {name}
                  </button>
                ) : (
                  <button
                    type="button"
                    className="file-tree__entry"
                    aria-current={node.path === activePath ? 'true' : undefined}
                    onClick={() => onOpen(node.path)}
                  >
                    {name}
                  </button>
                )}
                <RowMenu label={t('exercise.files.options', { name })}>
                  {(close) => (
                    <>
                      <button
                        type="button"
                        onClick={() => {
                          close()
                          setRenaming(node.path)
                        }}
                      >
                        {t('exercise.files.rename')}
                      </button>
                      <ConfirmButton
                        label={t('exercise.files.delete')}
                        message={t(isDir ? 'exercise.files.deleteDirConfirm' : 'exercise.files.deleteFileConfirm', {
                          name,
                        })}
                        onConfirm={() => {
                          close()
                          void run(() => onDelete(node.path))
                        }}
                      />
                    </>
                  )}
                </RowMenu>
              </div>
              {isDir && expanded && renderEntries(node.path, depth + 1)}
            </li>
          )
        })}
      </ul>
    )
  }

  return (
    <nav className="file-tree" aria-label={t('exercise.files.label')} data-scroll-root>
      <div className="file-tree__header">
        <button type="button" onClick={() => setCreating('file')}>
          {t('exercise.files.newFile')}
        </button>
        <button type="button" onClick={() => setCreating('dir')}>
          {t('exercise.files.newFolder')}
        </button>
        <button type="button" onClick={onRefresh}>
          {t('exercise.files.refresh')}
        </button>
      </div>
      {banner}
      {creating && (
        <NameInput
          key={creating}
          label={t(creating === 'file' ? 'exercise.files.newFileName' : 'exercise.files.newFolderName')}
          validate={validateNew}
          onSubmit={(value) => {
            const path = value.trim()
            return run(() => (creating === 'file' ? onCreateFile(path) : onCreateDir(path)))
          }}
          onCancel={() => setCreating(null)}
        />
      )}
      {actionError !== null && <ErrorMessage error={actionError} />}
      {error !== null && <ErrorMessage error={error} />}
      {nodes === null && error === null && !banner && <p className="hint">{t('app.loading')}</p>}
      {nodes?.length === 0 && <p className="hint">{t('exercise.files.empty')}</p>}
      {renderEntries('', 0)}
    </nav>
  )
}
