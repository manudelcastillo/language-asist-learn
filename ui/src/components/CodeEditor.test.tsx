import { act, fireEvent, render, screen } from '@testing-library/react'
import { useState, type ReactElement } from 'react'
import { afterEach, describe, expect, test, vi } from 'vitest'
import CodeEditor from './CodeEditor'
import { loadMonaco, type Monaco } from './monaco'

// Los tests nunca cargan el paquete de verdad: por defecto `loadMonaco`
// falla (como en jsdom) y el editor se queda en el `<textarea>`.
vi.mock('./monaco', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./monaco')>()),
  loadMonaco: vi.fn(() => Promise.reject(new Error('sin Monaco'))),
}))

const loadMonacoMock = vi.mocked(loadMonaco)

function Editor({
  path = 'src/main.py',
  initial = 'print(1)\n',
  onSave,
  readOnly,
}: {
  path?: string
  initial?: string
  onSave?: () => void
  readOnly?: boolean
}) {
  const [value, setValue] = useState(initial)
  return (
    <>
      <CodeEditor path={path} value={value} onChange={setValue} onSave={onSave} readOnly={readOnly} />
      <output data-testid="value">{value}</output>
    </>
  )
}

describe('CodeEditor sin Monaco', () => {
  test('muestra el valor en un textarea con el nombre del archivo', () => {
    render(<Editor />)
    const textarea = screen.getByRole('textbox', { name: 'src/main.py' }) as HTMLTextAreaElement
    expect(textarea.value).toBe('print(1)\n')
    expect(textarea.readOnly).toBe(false)
  })

  test('escribir llama a onChange', () => {
    const onChange = vi.fn()
    render(<CodeEditor path="a.py" value="" onChange={onChange} />)
    fireEvent.change(screen.getByRole('textbox', { name: 'a.py' }), { target: { value: 'x = 1' } })
    expect(onChange).toHaveBeenCalledWith('x = 1')
  })

  test.each([
    ['Ctrl+S', { ctrlKey: true }],
    ['Cmd+S', { metaKey: true }],
  ])('%s llama a onSave y no deja que el navegador guarde la página', (_name, modifier) => {
    const onSave = vi.fn()
    render(<Editor onSave={onSave} />)
    const textarea = screen.getByRole('textbox', { name: 'src/main.py' })
    const notCancelled = fireEvent.keyDown(textarea, { key: 's', ...modifier })
    expect(onSave).toHaveBeenCalledTimes(1)
    expect(notCancelled).toBe(false)
    fireEvent.keyDown(textarea, { key: 's' })
    expect(onSave).toHaveBeenCalledTimes(1)
  })

  test('readOnly no deja editar', () => {
    render(<Editor readOnly />)
    const textarea = screen.getByRole('textbox', { name: 'src/main.py' }) as HTMLTextAreaElement
    expect(textarea.readOnly).toBe(true)
  })

  test('un valor nuevo desde fuera se muestra', () => {
    const { rerender } = render(<CodeEditor path="a.py" value="uno" onChange={() => {}} />)
    rerender(<CodeEditor path="a.py" value="dos" onChange={() => {}} />)
    expect((screen.getByRole('textbox', { name: 'a.py' }) as HTMLTextAreaElement).value).toBe('dos')
  })
})

/** Lo justo de la API de Monaco que usa `CodeEditor`. */
function fakeMonaco() {
  type Listener = () => void
  const models: FakeModel[] = []
  const editors: FakeEditor[] = []

  class FakeModel {
    disposed = false
    /** Ediciones que se podrían deshacer, como historial. */
    edits: string[] = []
    text: string
    language: string
    constructor(text: string, language: string) {
      this.text = text
      this.language = language
      models.push(this)
    }
    getValue() {
      return this.text
    }
    getFullModelRange() {
      return { full: true }
    }
    pushEditOperations(_before: unknown, edits: { text: string }[]) {
      this.type(edits[0].text)
      return null
    }
    pushStackElement() {}
    /** Lo que hace Monaco cuando el usuario escribe. */
    type(text: string) {
      this.text = text
      this.edits.push(text)
      for (const editor of editors) if (editor.model === this) editor.changed()
    }
    dispose() {
      this.disposed = true
    }
  }

  class FakeEditor {
    model: FakeModel | null = null
    listeners: Listener[] = []
    commands: { keybinding: number; run: () => void }[] = []
    options: Record<string, unknown>
    disposed = false
    constructor(options: Record<string, unknown>) {
      this.options = options
      editors.push(this)
    }
    setModel(model: FakeModel | null) {
      this.model = model
    }
    getModel() {
      return this.model
    }
    getValue() {
      return this.model?.getValue() ?? ''
    }
    onDidChangeModelContent(listener: Listener) {
      this.listeners.push(listener)
      return { dispose: () => {} }
    }
    changed() {
      for (const listener of this.listeners) listener()
    }
    addCommand(keybinding: number, run: () => void) {
      this.commands.push({ keybinding, run })
      return 'cmd'
    }
    updateOptions(options: Record<string, unknown>) {
      Object.assign(this.options, options)
    }
    dispose() {
      this.disposed = true
    }
  }

  const monaco = {
    KeyMod: { CtrlCmd: 2048 },
    KeyCode: { KeyS: 49 },
    editor: {
      create: (_el: HTMLElement, options: Record<string, unknown>) => new FakeEditor(options),
      createModel: (text: string, language: string) => new FakeModel(text, language),
      setTheme: vi.fn(),
    },
  }
  return { monaco: monaco as unknown as Monaco, models, editors }
}

describe('CodeEditor con Monaco', () => {
  afterEach(() => {
    loadMonacoMock.mockReset()
    loadMonacoMock.mockImplementation(() => Promise.reject(new Error('sin Monaco')))
  })

  async function renderWithFake(ui: ReactElement) {
    const fake = fakeMonaco()
    loadMonacoMock.mockResolvedValue(fake.monaco)
    const result = render(ui)
    await act(async () => {})
    return { ...result, ...fake }
  }

  test('un modelo por archivo: volver a una pestaña conserva su historial', async () => {
    const onChange = vi.fn()
    const { rerender, models, editors } = await renderWithFake(
      <CodeEditor path="a.py" value="a" onChange={onChange} />,
    )
    expect(screen.queryByRole('textbox')).toBeNull()
    const [editor] = editors
    expect(editor.options).toMatchObject({
      minimap: { enabled: false },
      wordWrap: 'off',
      automaticLayout: true,
      tabSize: 2,
    })
    expect(models.map((m) => [m.text, m.language])).toEqual([['a', 'python']])

    act(() => models[0].type('a2'))
    expect(onChange).toHaveBeenLastCalledWith('a2')

    rerender(<CodeEditor path="b.rs" value="b" onChange={onChange} />)
    expect(models.map((m) => [m.text, m.language])).toEqual([
      ['a2', 'python'],
      ['b', 'rust'],
    ])
    expect(editor.model).toBe(models[1])

    rerender(<CodeEditor path="a.py" value="a2" onChange={onChange} />)
    expect(models).toHaveLength(2)
    expect(editor.model).toBe(models[0])
    expect(models[0].edits).toEqual(['a2'])
  })

  test('un valor nuevo desde fuera sustituye el contenido sin llamar a onChange', async () => {
    const onChange = vi.fn()
    const { rerender, models } = await renderWithFake(
      <CodeEditor path="a.py" value="viejo" onChange={onChange} />,
    )
    rerender(<CodeEditor path="a.py" value="cambiado en disco" onChange={onChange} />)
    expect(models[0].text).toBe('cambiado en disco')
    expect(onChange).not.toHaveBeenCalled()
  })

  test('Ctrl+S llama a onSave y readOnly llega al editor', async () => {
    const onSave = vi.fn()
    const { rerender, editors } = await renderWithFake(
      <CodeEditor path="a.py" value="" onChange={() => {}} onSave={onSave} />,
    )
    const [editor] = editors
    const save = editor.commands.find((c) => c.keybinding === (2048 | 49))
    save?.run()
    expect(onSave).toHaveBeenCalledTimes(1)
    expect(editor.options.readOnly).toBe(false)
    rerender(<CodeEditor path="a.py" value="" onChange={() => {}} onSave={onSave} readOnly />)
    expect(editor.options.readOnly).toBe(true)
  })

  test('al desmontar se liberan el editor y todos sus modelos', async () => {
    const { rerender, unmount, models, editors } = await renderWithFake(
      <CodeEditor path="a.py" value="" onChange={() => {}} />,
    )
    rerender(<CodeEditor path="b.py" value="" onChange={() => {}} />)
    unmount()
    expect(editors[0].disposed).toBe(true)
    expect(models.every((m) => m.disposed)).toBe(true)
  })
})
