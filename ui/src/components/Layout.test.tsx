import { act, within } from '@testing-library/react'
import { Link, MemoryRouter, Route, Routes } from 'react-router'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, makeProfileInput } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import { useBreadcrumbs } from './breadcrumbsContext'
import Layout from './Layout'
import { notifyReviewChanged } from './reviewEvents'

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

describe('Layout: marca', () => {
  test('la cabecera lleva el símbolo (decorativo) y el nombre LIA, que enlaza a Inicio', async () => {
    const { link } = await setup()
    const home = link('LIA')
    expect(home.getAttribute('href')).toBe('/')
    expect(home.querySelector('svg.brand-mark')?.getAttribute('aria-hidden')).toBe('true')
  })
})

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

  test('el ejercicio es una pantalla de trabajo: toda la ventana, con paneles', async () => {
    const client = new FakeClient()
    await client.saveProfile(makeProfileInput({ knownLanguages: [{ name: 'Rust', level: 'advanced' }] }))
    const { container } = await renderWithApp(
      <MemoryRouter initialEntries={['/exercises/e1']}>
        <Routes>
          <Route element={<Layout />}>
            <Route path="/exercises/:exerciseId" element={<p>ejercicio</p>} />
          </Route>
        </Routes>
      </MemoryRouter>,
      client,
    )
    expect(container.querySelector('[data-scroll-root]')!.className).toBe('app-scroll app-scroll--panes')
    expect(container.querySelector('main')!.className).toBe('app-main app-main--work')
  })

  test('el plan es la misma pantalla de trabajo que el ejercicio', async () => {
    const client = new FakeClient()
    await client.saveProfile(makeProfileInput({ knownLanguages: [{ name: 'Rust', level: 'advanced' }] }))
    const { container } = await renderWithApp(
      <MemoryRouter initialEntries={['/learnings/l1']}>
        <Routes>
          <Route element={<Layout />}>
            <Route path="/learnings/:learningId" element={<p>plan</p>} />
          </Route>
        </Routes>
      </MemoryRouter>,
      client,
    )
    expect(container.querySelector('[data-scroll-root]')!.className).toBe('app-scroll app-scroll--panes')
    expect(container.querySelector('main')!.className).toBe('app-main app-main--work')
  })
})

describe('Layout: migas', () => {
  function Crumbs() {
    useBreadcrumbs([{ label: 'React', to: '/learnings/l1' }, { label: 'Componentes' }])
    return <p>con migas</p>
  }

  test('la página pone sus tramos tras LIA; el último es la página actual y al salir se quitan', async () => {
    const client = new FakeClient()
    await client.saveProfile(makeProfileInput())
    const utils = await renderWithApp(
      <MemoryRouter initialEntries={['/c']}>
        <Routes>
          <Route element={<Layout />}>
            <Route path="/c" element={<><Crumbs /><Link to="/b">ir a otra página</Link></>} />
            <Route path="/b" element={<p>sin migas</p>} />
          </Route>
        </Routes>
      </MemoryRouter>,
      client,
    )
    const crumbs = utils.getByRole('navigation', { name: 'Dónde estás' })
    expect(within(crumbs).getByRole('link', { name: 'LIA' }).getAttribute('href')).toBe('/')
    expect(within(crumbs).getByRole('link', { name: 'React' }).getAttribute('href')).toBe('/learnings/l1')
    expect(within(crumbs).getByText('Componentes').getAttribute('aria-current')).toBe('page')

    await act(async () => user.click(utils.getByRole('link', { name: 'ir a otra página' })))
    expect(within(crumbs).queryByText('React')).toBeNull()
    expect(within(crumbs).getAllByRole('listitem')).toHaveLength(1)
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

describe('Layout: enlace al repaso', () => {
  async function renderAt(client: FakeClient) {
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
    // Deja llegar el resumen antes de mirar.
    await act(async () => {})
    return utils
  }

  async function withProfile() {
    const client = new FakeClient()
    await client.saveProfile(makeProfileInput({ knownLanguages: [{ name: 'Rust', level: 'advanced' }] }))
    return client
  }

  test('sin pendientes: "Repaso" enlaza a /repaso, sin píldora', async () => {
    const client = await withProfile()
    const { getByRole } = await renderAt(client)
    const link = getByRole('link', { name: 'Repaso' })
    expect(link.getAttribute('href')).toBe('/repaso')
    expect(link.querySelector('.chip')).toBeNull()
  })

  test('con pendientes: la cifra en una píldora y en el nombre accesible', async () => {
    const client = await withProfile()
    client.seedConcept({ name: 'Alfa' })
    client.seedConcept({ name: 'Beta' })
    client.seedConcept({ name: 'Sugerido', status: 'suggested', source: 'auto' })
    const { getByRole } = await renderAt(client)
    const link = getByRole('link', { name: 'Repaso, 2 pendientes' })
    expect(link.getAttribute('href')).toBe('/repaso')
    expect(link.querySelector('.chip')?.textContent).toBe('2')
  })

  test('vuelve a pedir la cifra al navegar y al cambiar los repasos', async () => {
    const client = await withProfile()
    const summary = vi.spyOn(client, 'reviewSummary')
    const { getByRole } = await renderAt(client)
    expect(summary).toHaveBeenCalledTimes(1)

    client.seedConcept({ name: 'Alfa' })
    await act(async () => user.click(getByRole('link', { name: 'ir a otra página' })))
    expect(summary).toHaveBeenCalledTimes(2)
    expect(getByRole('link', { name: 'Repaso, 1 pendiente' })).toBeTruthy()

    client.seedConcept({ name: 'Beta' })
    await act(async () => notifyReviewChanged())
    expect(summary).toHaveBeenCalledTimes(3)
    expect(getByRole('link', { name: 'Repaso, 2 pendientes' })).toBeTruthy()
  })

  test('si el resumen falla, "Repaso" sigue ahí sin píldora', async () => {
    const client = await withProfile()
    client.seedConcept({ name: 'Alfa' })
    client.failWith('reviewSummary', new AppError('internal', 'roto'))
    const { getByRole } = await renderAt(client)
    expect(getByRole('link', { name: 'Repaso' }).querySelector('.chip')).toBeNull()
  })
})
