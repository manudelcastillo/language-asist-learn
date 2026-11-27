import { useTranslation } from 'react-i18next'
import type { OpenFile } from '../pages/openFile'
import CodeEditor from './CodeEditor'
import ErrorMessage from './ErrorMessage'
import { baseName } from './workspacePaths'

interface Props {
  /** El archivo de la pestaña activa; `null` sin pestañas. */
  file: OpenFile | null
  onEdit(text: string): void
  onSave(): void
  onKeepMine(): void
  onLoadFromDisk(): void
  onSaveAgain(): void
  onDiscard(): void
}

/**
 * El archivo activo: el editor, con encima los avisos que piden decidir
 * (cambiado en disco con cambios sin guardar, borrado en disco) y el error
 * del último guardado; o por qué no se puede editar.
 */
export default function FileEditor({ file, onEdit, onSave, onKeepMine, onLoadFromDisk, onSaveAgain, onDiscard }: Props) {
  const { t } = useTranslation()
  if (!file) return <p className="hint file-editor__note">{t('exercise.editor.empty')}</p>

  const name = baseName(file.path)
  switch (file.status) {
    case 'loading':
      return <p className="hint file-editor__note">{t('app.loading')}</p>
    case 'binary':
      return <p className="hint file-editor__note">{t('exercise.editor.binary')}</p>
    case 'error':
      return (
        <div className="file-editor__note">
          <p>{t('exercise.editor.loadError', { name })}</p>
          <ErrorMessage error={file.loadError} />
        </div>
      )
  }

  return (
    <div className="file-editor">
      {file.conflict && (
        <div className="editor-banner">
          <p>{t('exercise.editor.conflict', { name })}</p>
          <div className="actions">
            <button type="button" onClick={onKeepMine}>
              {t('exercise.editor.keepMine')}
            </button>
            <button type="button" onClick={onLoadFromDisk}>
              {t('exercise.editor.loadDisk')}
            </button>
          </div>
        </div>
      )}
      {file.status === 'missing' && (
        <div className="editor-banner">
          <p>{t('exercise.editor.missing', { name })}</p>
          <div className="actions">
            <button type="button" onClick={onSaveAgain}>
              {t('exercise.editor.saveAgain')}
            </button>
            <button type="button" onClick={onDiscard}>
              {t('exercise.editor.closeFile')}
            </button>
          </div>
        </div>
      )}
      {file.saveError !== null && (
        <div className="editor-banner editor-banner--error">
          <p>{t('exercise.editor.saveError', { name })}</p>
          <ErrorMessage error={file.saveError} />
        </div>
      )}
      <div className="file-editor__code">
        {/* Con otra revisión (recargado de disco) el editor empieza de cero. */}
        <CodeEditor key={`${file.path}#${file.revision}`} path={file.path} value={file.text} onChange={onEdit} onSave={onSave} />
      </div>
    </div>
  )
}
