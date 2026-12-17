import { X } from 'lucide-react'
import type { KeyboardEvent } from 'react'
import { useTranslation } from 'react-i18next'
import type { OpenFile } from '../pages/openFile'
import { baseName } from './workspacePaths'

interface Props {
  files: OpenFile[]
  activePath: string | null
  /** `id` de la pestaña de `index` (la usa el panel para nombrarse). */
  tabId(index: number): string
  /** `id` del panel que muestran las pestañas. */
  panelId: string
  onSelect(path: string): void
  onClose(path: string): void
}

/**
 * Pestañas de los archivos abiertos: un punto (y texto para lectores de
 * pantalla) en las que tienen cambios sin guardar, y un botón para cerrar
 * cada una; el botón central del ratón también la cierra. Las flechas
 * izquierda y derecha cambian de pestaña.
 */
export default function EditorTabs({ files, activePath, tabId, panelId, onSelect, onClose }: Props) {
  const { t } = useTranslation()

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
    const index = files.findIndex((f) => f.path === activePath)
    if (index === -1) return
    event.preventDefault()
    const step = event.key === 'ArrowRight' ? 1 : -1
    const next = (index + step + files.length) % files.length
    onSelect(files[next].path)
    document.getElementById(tabId(next))?.focus()
  }

  return (
    <div
      role="tablist"
      aria-label={t('exercise.editor.tabs')}
      className="editor-tabs"
      onKeyDown={onKeyDown}
    >
      {files.map((file, index) => {
        const name = baseName(file.path)
        const active = file.path === activePath
        return (
          <div
            key={file.path}
            role="presentation"
            className={active ? 'editor-tabs__item editor-tabs__item--active' : 'editor-tabs__item'}
            onMouseDown={(event) => {
              // Sin el desplazamiento automático del botón central.
              if (event.button === 1) event.preventDefault()
            }}
            onAuxClick={(event) => {
              if (event.button !== 1) return
              event.preventDefault()
              onClose(file.path)
            }}
          >
            <button
              type="button"
              role="tab"
              id={tabId(index)}
              className="editor-tabs__tab"
              aria-selected={active}
              aria-controls={panelId}
              tabIndex={active ? 0 : -1}
              title={file.path}
              onClick={() => onSelect(file.path)}
            >
              {name}
              {file.dirty && (
                <>
                  <span className="editor-tabs__dirty" aria-hidden="true">
                    ●
                  </span>
                  <span className="visually-hidden"> ({t('exercise.editor.unsaved')})</span>
                </>
              )}
            </button>
            <button
              type="button"
              className="editor-tabs__close"
              aria-label={t('exercise.editor.close', { name })}
              onClick={() => onClose(file.path)}
            >
              <X size={14} strokeWidth={1.5} aria-hidden="true" />
            </button>
          </div>
        )
      })}
    </div>
  )
}
