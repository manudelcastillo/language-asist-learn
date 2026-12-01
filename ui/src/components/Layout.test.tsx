import { act } from '@testing-library/react'
import { Link, MemoryRouter, Route, Routes } from 'react-router'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { FakeClient, makeProfileInput } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import Layout from './Layout'

function Page({ name }: { name: string }) {
  return (
    <>
      <p>{name}</p>
      <div id="target">destino</div>
      <Link to="/a#target">ir al destino</Link>
      <Link to="/a#%E0%A4%A">hash mal formado</Link>
      <Link to="/a#no-existe">hash sin elemento</Link>
      <Link to="/b">ir a otra página</Link>
    </>
  )
}

async function setup() {
  const client = new FakeClient()
  await client.saveProfile(makeProfileInput({ knownLanguages: [{ name: 'Rust', level: 'advanced' }] }))
  const utils = await renderWithApp(
    <MemoryRouter initialEntries={['/a']}>
      <Routes>
        <Route element={<Layout />}>
          <Route path="/a" element={<Page name="a" />} />
          <Route path="/b" element={<Page name="b" />} />
        </Route>
      </Routes>
    </MemoryRouter>,
    client,
  )
  const root = utils.container.querySelector<HTMLElement>('[data-scroll-root]')!
  const target = utils.container.querySelector<HTMLElement>('#target')!
  const scrollIntoView = vi.fn()
  target.scrollIntoView = scrollIntoView
  return { root, scrollIntoView, link: (name: string) => utils.getByRole('link', { name }) }
}

describe('Layout: ancho del contenido', () => {
  test('Inicio usa el ancho amplio de página', async () => {
    const client = new FakeClient()
    await client.saveProfile(makeProfileInput({ knownLanguages: [{ name: 'Rust', level: 'advanced' }] }))
    const { container } = await renderWithApp(
      <MemoryRouter initialEntries={['/']}>
        <Routes>
          <Route element={<Layout />}>
            <Route path="/" element={<p>inicio</p>} />
          </Route>
        </Routes>
      </MemoryRouter>,
      client,
    )
    expect(container.querySelector('main')!.className).toBe('app-main app-main--page')
  })
})

describe('Layout: desplazamiento al cambiar de ruta', () => {
  afterEach(() => vi.restoreAllMocks())

  test('sin hash, una página nueva empieza arriba', async () => {
    const { root, link, scrollIntoView } = await setup()
    root.scrollTop = 120
    act(() => user.click(link('ir a otra página')))
    expect(root.scrollTop).toBe(0)
    expect(scrollIntoView).not.toHaveBeenCalled()
  })

  test('con un hash que apunta a un elemento no se reinicia el desplazamiento y se muestra el elemento', async () => {
    const { root, link, scrollIntoView } = await setup()
    root.scrollTop = 120
    act(() => user.click(link('ir al destino')))
    expect(root.scrollTop).toBe(120)
    expect(scrollIntoView).toHaveBeenCalledTimes(1)
  })

  test('pulsar de nuevo el enlace estando ya en la página vuelve a desplazar', async () => {
    const { link, scrollIntoView } = await setup()
    act(() => user.click(link('ir al destino')))
    act(() => user.click(link('ir al destino')))
    expect(scrollIntoView).toHaveBeenCalledTimes(2)
  })

  test.each(['hash mal formado', 'hash sin elemento'])('un %s no rompe la página y la lleva arriba', async (name) => {
    const { root, link, scrollIntoView } = await setup()
    root.scrollTop = 120
    act(() => user.click(link('ir a otra página')))
    root.scrollTop = 120
    act(() => user.click(link(name)))
    expect(root.scrollTop).toBe(0)
    expect(link('ir al destino')).toBeTruthy()
    expect(scrollIntoView).not.toHaveBeenCalled()
  })
})
