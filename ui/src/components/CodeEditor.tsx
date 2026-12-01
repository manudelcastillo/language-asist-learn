import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { defineThemes, languageForPath, loadMonaco, themeFor, type Monaco, type MonacoEditor, type MonacoModel } from './monaco'

interface Props {
  /**
   * Archivo que se edita (relativo a la carpeta del ejercicio); nombra el
   * editor. `path` y `value` van juntos: al cambiar de archivo, cambian los
   * dos en el mismo render (`value` es siempre el texto de `path`).
   */
  path: string
  /**
   * Contenido de `path`. Si el padre devuelve lo que el propio editor le
   * mandó por `onChange` (aunque llegue tarde), no se toca nada; cualquier
   * otro valor es un cambio de fuera (recargado de disco, restablecido) y
   * sustituye el contenido sin llamar a `onChange`.
   */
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
 * volver a un archivo se recupera con su historial de deshacer. La carga
 * del contenido de un archivo (mientras el usuario no lo ha tocado) no se
 * puede deshacer, así que deshacer nunca trae el texto de otro archivo.
 */
export default function CodeEditor(props: Props) {
  const monaco = useMonaco()
  return monaco ? (
    <MonacoCodeEditor monaco={monaco} {...props} />
  ) : (
    // Un <textarea> por archivo: al cambiar de archivo empieza de cero.
    <FallbackEditor key={props.path} {...props} />
  )
}

/** Valores emitidos por `onChange` que se recuerdan a la espera de su eco. */
const MAX_PENDING = 100

/**
 * Si `value` es el eco de algo que el editor emitió (`pending`, en orden),
 * lo que queda por llegar después de él; `null` si es un cambio de fuera.
 */
function afterEcho(pending: readonly string[], value: string): string[] | null {
  const index = pending.indexOf(value)
  return index === -1 ? null : pending.slice(index + 1)
}

function remember(pending: readonly string[], value: string): string[] {
  return [...pending, value].slice(-MAX_PENDING)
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

/**
 * El `<textarea>` guarda su propio texto: un `value` que es eco de lo que
 * emitió no lo pisa (el usuario pudo seguir escribiendo); uno de fuera, sí.
 */
function FallbackEditor({ path, value, onChange, onSave, readOnly = false }: Props) {
  const [text, setText] = useState(value)
  const [pending, setPending] = useState<string[]>([])
  const [seenValue, setSeenValue] = useState(value)

  // Cambio de `value` desde el padre: se ajusta el estado durante el render.
  if (value !== seenValue) {
    setSeenValue(value)
    const rest = afterEcho(pending, value)
    if (rest) {
      setPending(rest)
    } else {
      setText(value)
      setPending([])
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (!isSaveKey(event)) return
    event.preventDefault()
    onSave?.()
  }

  return (
    <textarea
      className="code-editor code-editor--fallback"
      aria-label={path}
      value={text}
      readOnly={readOnly}
      spellCheck={false}
      autoCapitalize="off"
      autoComplete="off"
      autoCorrect="off"
      wrap="off"
      onChange={(event) => {
        const next = event.target.value
        setText(next)
        setPending((current) => remember(current, next))
        onChange(next)
      }}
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
  // Lo emitido por `onChange` para el archivo actual que aún no ha vuelto en `value`.
  const pending = useRef<string[]>([])
  const shownPath = useRef<string | null>(null)
  // Modelos en los que el usuario ha escrito desde que se cargaron.
  const edited = useRef(new WeakSet<MonacoModel>())
  const latest = useRef({ onChange, onSave, readOnly })

  useEffect(() => {
    latest.current = { onChange, onSave, readOnly }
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
      readOnly: latest.current.readOnly,
    })
    const changes = created.onDidChangeModelContent(() => {
      if (applyingValue.current) return
      const model = created.getModel()
      if (model) edited.current.add(model)
      const next = created.getValue()
      pending.current = remember(pending.current, next)
      latest.current.onChange(next)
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
    const apply = () => {
      // Los colores del tema salen de las variables de `:root`, que cambian con el esquema.
      defineThemes(monaco)
      monaco.editor.setTheme(themeFor(query.matches))
    }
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
    if (shownPath.current !== path) {
      // Lo emitido para otro archivo ya no puede volver como eco de este.
      shownPath.current = path
      pending.current = []
    }
    let model = models.current.get(path)
    if (!model) {
      model = monaco.editor.createModel(value, languageForPath(path))
      models.current.set(path, model)
    } else if (model.getValue() === value) {
      pending.current = []
    } else {
      const rest = afterEcho(pending.current, value)
      if (rest) {
        // Eco tardío de lo que el usuario ya escribió: no se toca.
        pending.current = rest
      } else {
        replaceContent(model, value, edited.current.has(model))
        pending.current = []
      }
    }
    if (editor.getModel() !== model) editor.setModel(model)
  }, [editor, monaco, path, value])

  /**
   * Un cambio de fuera. Si el usuario no ha tocado el modelo es una carga
   * (`setValue` borra el historial: deshacer no trae el texto anterior, que
   * pudo ser de otro archivo); si lo ha tocado, una edición más que se
   * puede deshacer para recuperar lo suyo.
   */
  function replaceContent(model: MonacoModel, text: string, userEdited: boolean) {
    applyingValue.current = true
    try {
      if (userEdited) {
        model.pushEditOperations([], [{ range: model.getFullModelRange(), text }], () => null)
        model.pushStackElement()
      } else {
        model.setValue(text)
      }
    } finally {
      applyingValue.current = false
    }
  }

  return <div ref={container} className="code-editor" data-path={path} />
}
