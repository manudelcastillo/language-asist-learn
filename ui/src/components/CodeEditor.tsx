import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { languageForPath, loadMonaco, type Monaco, type MonacoEditor, type MonacoModel } from './monaco'

interface Props {
  /** Archivo que se edita (relativo a la carpeta del ejercicio); nombra el editor. */
  path: string
  /** Contenido del archivo. Si cambia desde fuera (p. ej. recargado de disco), se sustituye. */
  value: string
  /** Cada cambio del usuario, con el contenido completo. */
  onChange(value: string): void
  /** Ctrl+S o Cmd+S. */
  onSave?(): void
  readOnly?: boolean
}

/**
 * Editor de código: Monaco, cargado bajo demanda. Mientras carga, o si no
 * puede cargar (jsdom en los tests, un fallo del import), un `<textarea>`
 * con el mismo contrato. Rellena su contenedor, que debe darle el alto.
 *
 * Con Monaco hay un modelo por `path` mientras el editor está montado: al
 * volver a un archivo se recupera con su historial de deshacer.
 */
export default function CodeEditor(props: Props) {
  const monaco = useMonaco()
  return monaco ? <MonacoCodeEditor monaco={monaco} {...props} /> : <FallbackEditor {...props} />
}

function useMonaco(): Monaco | null {
  const [monaco, setMonaco] = useState<Monaco | null>(null)
  useEffect(() => {
    let active = true
    loadMonaco().then(
      (loaded) => {
        if (active) setMonaco(loaded)
      },
      () => {
        // Sin Monaco se queda el <textarea>.
      },
    )
    return () => {
      active = false
    }
  }, [])
  return monaco
}

function isSaveKey(event: { key: string; ctrlKey: boolean; metaKey: boolean }): boolean {
  return (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's'
}

function FallbackEditor({ path, value, onChange, onSave, readOnly = false }: Props) {
  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (!isSaveKey(event)) return
    event.preventDefault()
    onSave?.()
  }

  return (
    <textarea
      className="code-editor code-editor--fallback"
      aria-label={path}
      value={value}
      readOnly={readOnly}
      spellCheck={false}
      autoCapitalize="off"
      autoComplete="off"
      autoCorrect="off"
      wrap="off"
      onChange={(event) => onChange(event.target.value)}
      onKeyDown={onKeyDown}
    />
  )
}

const DARK = '(prefers-color-scheme: dark)'

function MonacoCodeEditor({ monaco, path, value, onChange, onSave, readOnly = false }: Props & { monaco: Monaco }) {
  const container = useRef<HTMLDivElement>(null)
  const [editor, setEditor] = useState<MonacoEditor | null>(null)
  const models = useRef(new Map<string, MonacoModel>())
  // Mientras se sustituye el contenido desde fuera no se avisa a `onChange`.
  const applyingValue = useRef(false)
  const latest = useRef({ onChange, onSave })

  useEffect(() => {
    latest.current = { onChange, onSave }
  })

  // El editor vive lo que el componente; con él se van todos sus modelos.
  useEffect(() => {
    const element = container.current
    if (!element) return
    const created = monaco.editor.create(element, {
      model: null,
      minimap: { enabled: false },
      wordWrap: 'off',
      automaticLayout: true,
      tabSize: 2,
      fontFamily: getComputedStyle(element).getPropertyValue('--font-mono').trim() || 'monospace',
      scrollBeyondLastLine: false,
      readOnly: false,
    })
    const changes = created.onDidChangeModelContent(() => {
      if (!applyingValue.current) latest.current.onChange(created.getValue())
    })
    created.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => latest.current.onSave?.())
    const owned = models.current
    setEditor(created)
    return () => {
      changes.dispose()
      created.dispose()
      for (const model of owned.values()) model.dispose()
      owned.clear()
    }
  }, [monaco])

  // Tema claro u oscuro según el sistema, también si cambia con la app abierta.
  useEffect(() => {
    const query = window.matchMedia(DARK)
    const apply = () => monaco.editor.setTheme(query.matches ? 'vs-dark' : 'vs')
    apply()
    query.addEventListener('change', apply)
    return () => query.removeEventListener('change', apply)
  }, [monaco])

  useEffect(() => {
    editor?.updateOptions({ readOnly, ariaLabel: path })
  }, [editor, readOnly, path])

  // El modelo de `path` (nuevo o el que ya tenía) con `value` como contenido.
  useEffect(() => {
    if (!editor) return
    let model = models.current.get(path)
    if (!model) {
      model = monaco.editor.createModel(value, languageForPath(path))
      models.current.set(path, model)
    } else if (model.getValue() !== value) {
      applyingValue.current = true
      try {
        // Como una edición más: se puede deshacer.
        model.pushEditOperations([], [{ range: model.getFullModelRange(), text: value }], () => null)
        model.pushStackElement()
      } finally {
        applyingValue.current = false
      }
    }
    if (editor.getModel() !== model) editor.setModel(model)
  }, [editor, monaco, path, value])

  return <div ref={container} className="code-editor" data-path={path} />
}
