import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { OpenFile } from '../pages/openFile'
import CodeEditor from './CodeEditor'
import ErrorMessage from './ErrorMessage'
import { baseName } from './workspacePaths'

interface Props {
  /** El archivo de la pestaña activa; `null` sin pestañas. */
  file: OpenFile | null
  /** `key` del editor: solo cambia al recargar desde disco el archivo activo. */
  epoch: number
  /** Un cambio del usuario en `path` (el archivo que muestra el editor). */
  onEdit(path: string, text: string): void
  onSave(): void
  onKeepMine(): void
  onLoadFromDisk(): void
  onSaveAgain(): void
  onDiscard(): void
  /** No se puede escribir (p. ej. mientras se restablecen los archivos). */
  locked?: boolean
}

/** Lo que muestra el editor: un archivo y su texto, siempre juntos. */
interface Shown {
  path: string
  value: string
}

/** Antes de abrir ningún archivo: el editor existe, oculto y de solo lectura. */
const NOTHING: Shown = { path: '', value: '' }

function isEditable(file: OpenFile | null): file is OpenFile {
  return file !== null && (file.status === 'ready' || file.status === 'missing')
}

/**
 * El archivo activo: el editor, con encima los avisos que piden decidir
 * (cambiado en disco con cambios sin guardar, borrado en disco) y el error
 * del último guardado; o, si no se puede editar, por qué.
 *
 * El editor sigue montado al cambiar de pestaña y mientras un archivo carga
 * o no se puede editar (oculto, de solo lectura y con el último archivo que
 * mostró): así conserva el modelo y el historial de deshacer de cada
 * archivo, y nunca recibe la ruta de un archivo con el texto de otro.
 */
export default function FileEditor({
  file,
  epoch,
  onEdit,
  onSave,
  onKeepMine,
  onLoadFromDisk,
  onSaveAgain,
  onDiscard,
  locked = false,
}: Props) {
  const { t } = useTranslation()
  const editable = isEditable(file)
  // El último archivo editable mostrado, para mientras el activo no lo es.
  const [held, setHeld] = useState<Shown>(NOTHING)
  if (editable && (held.path !== file.path || held.value !== file.text)) {
    setHeld({ path: file.path, value: file.text })
  }
  const shown: Shown = editable ? { path: file.path, value: file.text } : held
  const name = file ? baseName(file.path) : ''

  return (
    <div className="file-editor">
      {editable && file.conflict && (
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
      {editable && file.status === 'missing' && (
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
      {editable && file.saveError !== null && (
        <div className="editor-banner editor-banner--error">
          <p>{t('exercise.editor.saveError', { name })}</p>
          <ErrorMessage error={file.saveError} />
        </div>
      )}
      <div className="file-editor__code">
        <div className="file-editor__editor" hidden={!editable}>
          <CodeEditor
            key={epoch}
            path={shown.path}
            value={shown.value}
            readOnly={!editable || locked}
            onChange={(text) => {
              if (editable && !locked) onEdit(shown.path, text)
            }}
            onSave={onSave}
          />
        </div>
        {!editable && <FileNote file={file} name={name} />}
      </div>
    </div>
  )
}

/** Por qué no hay nada que editar: sin pestañas, cargando, binario o ilegible. */
function FileNote({ file, name }: { file: OpenFile | null; name: string }) {
  const { t } = useTranslation()
  if (file?.status === 'error') {
    return (
      <div className="file-editor__note">
        <p>{t('exercise.editor.loadError', { name })}</p>
        <ErrorMessage error={file.loadError} />
      </div>
    )
  }
  const text =
    file === null
      ? t('exercise.editor.empty')
      : file.status === 'binary'
        ? t('exercise.editor.binary')
        : t('app.loading')
  return <p className="hint file-editor__note">{text}</p>
}
