import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import type { FileNode } from '../api/types'
import { userShim as user } from '../test/userShim'
import FileTree from './FileTree'

const NODES: FileNode[] = [
  { path: '_copia-20261127-100000', kind: 'dir', size: null },
  { path: '_copia-20261127-100000/main.py', kind: 'file', size: 3 },
  { path: '_solucion', kind: 'dir', size: null },
  { path: '_solucion/main.py', kind: 'file', size: 3 },
  { path: 'src', kind: 'dir', size: null },
  { path: 'src/pkg', kind: 'dir', size: null },
  { path: 'src/pkg/mod.py', kind: 'file', size: 3 },
  { path: 'src/main.py', kind: 'file', size: 3 },
  { path: 'README.md', kind: 'file', size: 3 },
]

function setup(overrides: Partial<Parameters<typeof FileTree>[0]> = {}) {
  const props = {
    nodes: NODES,
    error: null,
    activePath: 'src/main.py',
    onOpen: vi.fn(),
    onRefresh: vi.fn(),
    onCreateFile: vi.fn(() => Promise.resolve()),
    onCreateDir: vi.fn(() => Promise.resolve()),
    onRename: vi.fn(() => Promise.resolve()),
    onDelete: vi.fn(() => Promise.resolve()),
    ...overrides,
  }
  render(<FileTree {...props} />)
  return props
}

const tree = () => screen.getByRole('navigation', { name: 'Archivos' })
const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement

async function openMenu(name: string) {
  await act(async () => {
    user.click(button(`Opciones de ${name}`))
  })
}

describe('FileTree', () => {
  test('una carpeta de dependencias sale atenuada, sin abrirse y avisando de que no se copia', () => {
    setup({
      nodes: [
        { path: 'node_modules', kind: 'dir', size: null, skipped: true },
        { path: 'src', kind: 'dir', size: null },
        { path: 'src/main.py', kind: 'file', size: 3 },
      ],
    })
    const nav = tree()
    expect(within(nav).queryByRole('button', { name: 'node_modules' })).toBeNull()
    const entry = within(nav).getByText('node_modules')
    const item = entry.closest('li')
    expect(item?.className).toContain('file-tree__item--skipped')
    expect(item?.textContent).toContain('no se copia al contenedor')
    expect(entry.closest('[title]')?.getAttribute('title')).toContain('no se copia al contenedor')
    // Se puede borrar desde su menú.
    expect(button('Opciones de node_modules')).toBeTruthy()
  })

  test('carpetas plegables: las de primer nivel abiertas, las de dentro plegadas y las de la app atenuadas', () => {
    const props = setup()
    const nav = tree()
    expect(within(nav).getByRole('button', { name: 'main.py' })).toBeTruthy()
    expect(within(nav).queryByRole('button', { name: 'mod.py' })).toBeNull()
    const pkg = within(nav).getByRole('button', { name: 'pkg' })
    expect(pkg.getAttribute('aria-expanded')).toBe('false')
    user.click(pkg)
    user.click(within(nav).getByRole('button', { name: 'mod.py' }))
    expect(props.onOpen).toHaveBeenCalledWith('src/pkg/mod.py')
    user.click(button('src'))
    expect(within(nav).queryByRole('button', { name: 'main.py' })).toBeNull()

    expect(button('_solucion').closest('li')?.className).toContain('file-tree__item--app')
    expect(button('_copia-20261127-100000').closest('li')?.className).toContain('file-tree__item--app')
    expect(button('src').closest('li')?.className).not.toContain('file-tree__item--app')
  })

  test('el archivo abierto se marca', () => {
    setup()
    expect(button('main.py').getAttribute('aria-current')).toBe('true')
    expect(button('README.md').getAttribute('aria-current')).toBeNull()
  })

  test('"Actualizar" pide de nuevo el árbol', () => {
    const props = setup()
    user.click(button('Actualizar'))
    expect(props.onRefresh).toHaveBeenCalledTimes(1)
  })

  test('crear un archivo: Enter confirma con la ruta escrita', async () => {
    const props = setup()
    user.click(button('Nuevo archivo'))
    const input = screen.getByRole('textbox', { name: 'Nombre del archivo nuevo' })
    user.type(input, 'src/util.py')
    await act(async () => {
      fireEvent.keyDown(input, { key: 'Enter' })
    })
    expect(props.onCreateFile).toHaveBeenCalledWith('src/util.py')
    expect(screen.queryByRole('textbox')).toBeNull()
  })

  test('crear: un nombre vacío o con ".." se rechaza sin llamar a nada; Escape cancela', async () => {
    const props = setup()
    user.click(button('Nueva carpeta'))
    const input = screen.getByRole('textbox', { name: 'Nombre de la carpeta nueva' })
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(screen.getByText('Escribe un nombre.')).toBeTruthy()
    user.type(input, '../fuera')
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(screen.getByText(/Usa una ruta relativa/)).toBeTruthy()
    expect(props.onCreateDir).not.toHaveBeenCalled()
    fireEvent.keyDown(input, { key: 'Escape' })
    expect(screen.queryByRole('textbox')).toBeNull()
  })

  test('un error del core al crear se muestra en línea', async () => {
    setup({ onCreateDir: vi.fn(() => Promise.reject(new AppError('invalidInput', 'ya existe'))) })
    user.click(button('Nueva carpeta'))
    const input = screen.getByRole('textbox', { name: 'Nombre de la carpeta nueva' })
    user.type(input, 'nueva')
    await act(async () => {
      fireEvent.keyDown(input, { key: 'Enter' })
    })
    expect(screen.getByRole('alert').textContent).toContain('ya existe')
    expect(screen.getByRole('textbox', { name: 'Nombre de la carpeta nueva' })).toBeTruthy()
  })

  test('crear algo que ya está en el árbol se rechaza sin llamar a nada', () => {
    const props = setup()
    user.click(button('Nuevo archivo'))
    const input = screen.getByRole('textbox', { name: 'Nombre del archivo nuevo' })
    user.type(input, 'src/main.py')
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(screen.getByText('Ya existe un archivo o carpeta con ese nombre.')).toBeTruthy()
    expect(props.onCreateFile).not.toHaveBeenCalled()
  })

  test('renombrar: rechaza "a/b" y vacío; un nombre válido renombra en la misma carpeta', async () => {
    const props = setup()
    await openMenu('main.py')
    user.click(button('Renombrar'))
    const input = screen.getByRole('textbox', { name: 'Nuevo nombre de main.py' }) as HTMLInputElement
    expect(input.value).toBe('main.py')
    user.type(input, 'a/b')
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(screen.getByText(/no puede llevar/)).toBeTruthy()
    user.type(input, '  ')
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(screen.getByText('Escribe un nombre.')).toBeTruthy()
    expect(props.onRename).not.toHaveBeenCalled()
    user.type(input, 'app.py')
    await act(async () => {
      fireEvent.keyDown(input, { key: 'Enter' })
    })
    expect(props.onRename).toHaveBeenCalledWith('src/main.py', 'src/app.py')
  })

  test('borrar pide confirmación; en una carpeta avisa de que se borra su contenido', async () => {
    const props = setup()
    await openMenu('src')
    user.click(button('Borrar'))
    const confirm = screen.getByRole('group', { name: 'Borrar' })
    expect(confirm.textContent).toContain('con todo su contenido')
    expect(props.onDelete).not.toHaveBeenCalled()
    await act(async () => {
      user.click(within(confirm).getByRole('button', { name: 'Confirmar' }))
    })
    expect(props.onDelete).toHaveBeenCalledWith('src')
  })

  test('un error al borrar se muestra en línea', async () => {
    setup({ onDelete: vi.fn(() => Promise.reject(new AppError('notFound', 'no existe'))) })
    await openMenu('README.md')
    user.click(button('Borrar'))
    await act(async () => {
      user.click(button('Confirmar'))
    })
    expect(screen.getByRole('alert').textContent).toContain('No se ha encontrado')
  })
  test('las acciones de la cabecera son botones de icono con nombre, junto al nombre de la carpeta', () => {
    setup({ rootName: '01-esqueleto' })
    expect(within(tree()).getByText('01-esqueleto')).toBeTruthy()
    for (const name of ['Nuevo archivo', 'Nueva carpeta', 'Actualizar', 'Plegar carpetas']) {
      const action = button(name)
      expect(action.textContent).toBe('')
      expect(action.querySelector('svg')).not.toBeNull()
    }
  })

  test('"Plegar carpetas" cierra todas las carpetas abiertas', async () => {
    setup({
      nodes: [
        { path: 'src', kind: 'dir', size: null },
        { path: 'src/main.py', kind: 'file', size: 3 },
      ],
    })
    expect(button('main.py')).toBeTruthy()
    await act(async () => {
      fireEvent.click(button('Plegar carpetas'))
    })
    expect(screen.queryByRole('button', { name: 'main.py' })).toBeNull()
    expect(button('src').getAttribute('aria-expanded')).toBe('false')
  })

  test('el icono de un archivo de lenguaje conocido lleva su color; el resto, el neutro', () => {
    setup({
      nodes: [
        { path: 'main.py', kind: 'file', size: 3 },
        { path: 'notas.xyz', kind: 'file', size: 3 },
      ],
    })
    const py = button('main.py').querySelector<SVGElement>('.file-tree__icon--colored')
    expect(py?.style.getPropertyValue('--file-color')).toBe('#3572a5')
    expect(button('notas.xyz').querySelector('.file-tree__icon--colored')).toBeNull()
  })
})
