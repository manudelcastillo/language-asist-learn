import { render, screen } from '@testing-library/react'
import { useEffect } from 'react'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { loadingFile, replacedFromDisk, type OpenFile } from '../pages/openFile'
import FileEditor from './FileEditor'

// Un editor que cuenta sus montajes y anota cada par ruta/texto que recibe.
const mounts = vi.fn()
const pairs: { path: string; value: string; readOnly: boolean }[] = []
vi.mock('./CodeEditor', () => ({
  default: function FakeEditor(props: { path: string; value: string; readOnly?: boolean }) {
    useEffect(() => {
      mounts()
    }, [])
    pairs.push({ path: props.path, value: props.value, readOnly: props.readOnly ?? false })
    return <output data-testid="editor">{`${props.path}|${props.value}`}</output>
  },
}))

function ready(path: string, text: string): OpenFile {
  return replacedFromDisk(loadingFile(path), { text, modifiedAt: '2026-11-27T10:00:00Z' })
}

function Editor({ file, epoch = 0 }: { file: OpenFile | null; epoch?: number }) {
  const noop = () => {}
  return (
    <FileEditor
      file={file}
      epoch={epoch}
      onEdit={noop}
      onSave={noop}
      onKeepMine={noop}
      onLoadFromDisk={noop}
      onSaveAgain={noop}
      onDiscard={noop}
    />
  )
}

describe('FileEditor', () => {
  afterEach(() => {
    mounts.mockClear()
    pairs.length = 0
  })

  test('cambiar de pestaña (A → B → A) no vuelve a montar el editor', () => {
    const a = ready('a.py', 'A')
    const b = ready('b.py', 'B')
    const { rerender } = render(<Editor file={a} />)
    const node = screen.getByTestId('editor')
    rerender(<Editor file={b} />)
    rerender(<Editor file={a} />)
    expect(mounts).toHaveBeenCalledTimes(1)
    expect(screen.getByTestId('editor')).toBe(node)
    expect(node.textContent).toBe('a.py|A')
  })

  test('abrir un archivo que pasa por "cargando" no monta otro editor ni mezcla ruta y texto', () => {
    const a = ready('a.py', 'A')
    const { rerender } = render(<Editor file={a} />)
    const loading = loadingFile('b.py')
    rerender(<Editor file={loading} />)
    expect(screen.getByText('Cargando…')).toBeTruthy()
    rerender(<Editor file={replacedFromDisk(loading, { text: 'B', modifiedAt: 'x' })} />)
    expect(mounts).toHaveBeenCalledTimes(1)
    // Mientras carga, el editor sigue con el par anterior y de solo lectura.
    for (const pair of pairs) {
      expect(pair.path === 'a.py' ? 'A' : 'B').toBe(pair.value)
    }
    expect(pairs.some((p) => p.path === 'a.py' && p.readOnly)).toBe(true)
    expect(pairs.at(-1)).toEqual({ path: 'b.py', value: 'B', readOnly: false })
  })

  test('un archivo binario o ilegible no desmonta el editor y explica por qué', () => {
    const a = ready('a.py', 'A')
    const { rerender } = render(<Editor file={a} />)
    rerender(<Editor file={{ ...loadingFile('logo.png'), status: 'binary' }} />)
    expect(screen.getByText(/no se puede editar aquí/)).toBeTruthy()
    rerender(<Editor file={a} />)
    expect(mounts).toHaveBeenCalledTimes(1)
  })

  test('sin archivos el editor está oculto y es de solo lectura', () => {
    render(<Editor file={null} />)
    expect(screen.getByText('Abre un archivo del explorador para editarlo.')).toBeTruthy()
    expect(pairs.at(-1)).toEqual({ path: '', value: '', readOnly: true })
    expect(screen.getByTestId('editor').closest('[hidden]')).not.toBeNull()
  })

  test('recargar desde disco el archivo activo (otro epoch) sí monta el editor de nuevo', () => {
    const a = ready('a.py', 'A')
    const { rerender } = render(<Editor file={a} epoch={0} />)
    rerender(<Editor file={replacedFromDisk(a, { text: 'A2', modifiedAt: 'y' })} epoch={1} />)
    expect(mounts).toHaveBeenCalledTimes(2)
  })
})
