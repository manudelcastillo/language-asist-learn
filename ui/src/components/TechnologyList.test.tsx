import { fireEvent, screen, within } from '@testing-library/react'
import { MemoryRouter } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, type TechnologySeed } from '../api/fakeClient'
import type { Technology } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import TechnologyList from './TechnologyList'

const SEEDS: TechnologySeed[] = [
  {
    name: 'React',
    kind: 'framework',
    reason: 'Hay componentes .tsx',
    evidence: ['ui/src/App.tsx', 'ui/package.json'],
  },
  { name: 'Docker', kind: 'tool', status: 'confirmed', confidence: 'doubt', question: '¿Usas Docker?' },
  { name: 'Kafka', kind: 'tool', confidence: 'doubt', question: '¿Se usa Kafka en producción?' },
  { name: 'Perl', kind: 'language', status: 'discarded' },
  { name: 'Lua', kind: 'language', confidence: 'doubt', question: '¿Lua?', status: 'discarded' },
]

async function renderList(plans: Record<string, string> = {}, seeds: TechnologySeed[] = SEEDS) {
  const client = new FakeClient()
  const repo = client.seedRepo({ name: 'mi-repo' })
  const technologies = client.seedTechnologies(repo.id, seeds)
  const onChange = vi.fn<(tech: Technology) => void>()
  await renderWithApp(
    <MemoryRouter>
      <TechnologyList technologies={technologies} plans={plans} onChange={onChange} />
    </MemoryRouter>,
    client,
  )
  const byName = (name: string) => technologies.find((t) => t.name === name)!
  return { client, technologies, onChange, byName }
}

const group = (name: string) => screen.getByRole('region', { name })
const item = (name: string) => screen.getByRole('listitem', { name })

describe('TechnologyList', () => {
  test('reparte las entradas en Tecnologías, Dudas y Descartadas', async () => {
    await renderList()
    const confirmed = within(group('Tecnologías'))
    expect(confirmed.getByText('React')).toBeTruthy()
    expect(confirmed.getByText('Docker')).toBeTruthy()
    expect(confirmed.queryByText('Kafka')).toBeNull()

    const doubts = within(group('Dudas'))
    expect(doubts.getByText('¿Se usa Kafka en producción?')).toBeTruthy()
    expect(doubts.queryByText('React')).toBeNull()

    const discarded = within(group('Descartadas (2)'))
    expect(discarded.getByText('Perl')).toBeTruthy()
    expect(discarded.getByText('Lua')).toBeTruthy()
    expect(discarded.queryByText('¿Lua?')).toBeNull()
  })

  test('una tecnología muestra tipo, motivo y evidencia, con Aprender y Descartar', async () => {
    await renderList()
    const react = within(item('React'))
    expect(react.getByText('Framework')).toBeTruthy()
    expect(react.getByText('Hay componentes .tsx')).toBeTruthy()
    expect(react.getByText('ui/src/App.tsx')).toBeTruthy()
    expect(react.getByRole('button', { name: 'Aprender' })).toBeTruthy()
    expect(react.getByRole('button', { name: 'Descartar' })).toBeTruthy()
    // La pregunta solo se muestra mientras la duda está sin decidir.
    expect(screen.queryByText('¿Usas Docker?')).toBeNull()
  })

  test('con plan, "Ver plan" enlaza al plan en lugar de "Aprender"', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const [react] = client.seedTechnologies(repo.id, [{ name: 'React' }])
    await renderWithApp(
      <MemoryRouter>
        <TechnologyList technologies={[react]} plans={{ [react.id]: 'plan-1' }} onChange={() => {}} />
      </MemoryRouter>,
      client,
    )
    const row = within(item('React'))
    expect(row.queryByRole('button', { name: 'Aprender' })).toBeNull()
    expect(row.getByRole('link', { name: 'Ver plan' }).getAttribute('href')).toBe(
      '/learnings/plan-1',
    )
  })

  test('"Sí" en una duda la confirma', async () => {
    const { client, onChange, byName } = await renderList()
    const spy = vi.spyOn(client, 'setTechnologyStatus')
    user.click(within(item('Kafka')).getByRole('button', { name: 'Sí' }))
    await vi.waitFor(() => expect(onChange).toHaveBeenCalledTimes(1))
    expect(spy).toHaveBeenCalledWith(byName('Kafka').id, 'confirmed')
    expect(onChange.mock.calls[0][0].status).toBe('confirmed')
  })

  test('"No" en una duda la descarta', async () => {
    const { client, onChange, byName } = await renderList()
    const spy = vi.spyOn(client, 'setTechnologyStatus')
    user.click(within(item('Kafka')).getByRole('button', { name: 'No' }))
    await vi.waitFor(() => expect(onChange).toHaveBeenCalledTimes(1))
    expect(spy).toHaveBeenCalledWith(byName('Kafka').id, 'discarded')
  })

  test('"Descartar" la descarta', async () => {
    const { client, onChange, byName } = await renderList()
    const spy = vi.spyOn(client, 'setTechnologyStatus')
    user.click(within(item('React')).getByRole('button', { name: 'Descartar' }))
    await vi.waitFor(() => expect(onChange).toHaveBeenCalledTimes(1))
    expect(spy).toHaveBeenCalledWith(byName('React').id, 'discarded')
  })

  test('"Recuperar" una descartada la confirma', async () => {
    const { client, onChange, byName } = await renderList()
    const spy = vi.spyOn(client, 'setTechnologyStatus')
    user.click(within(item('Perl')).getByRole('button', { name: 'Recuperar' }))
    await vi.waitFor(() => expect(onChange).toHaveBeenCalledTimes(1))
    expect(spy).toHaveBeenCalledWith(byName('Perl').id, 'confirmed')
  })

  test('si cambiar el estado falla muestra el error y no avisa del cambio', async () => {
    const { client, onChange } = await renderList()
    client.failWith('setTechnologyStatus', new AppError('db', 'disco lleno'))
    user.click(within(item('React')).getByRole('button', { name: 'Descartar' }))
    expect((await screen.findByRole('alert')).textContent).toContain('disco lleno')
    expect(onChange).not.toHaveBeenCalled()
  })

  test('sin tecnologías no muestra ningún grupo', async () => {
    const client = new FakeClient()
    await renderWithApp(
      <MemoryRouter>
        <TechnologyList technologies={[]} plans={{}} onChange={() => {}} />
      </MemoryRouter>,
      client,
    )
    expect(screen.queryByRole('region', { name: 'Tecnologías' })).toBeNull()
    expect(screen.queryByRole('region', { name: 'Dudas' })).toBeNull()
    expect(screen.queryByRole('region', { name: /Descartadas/ })).toBeNull()
    expect(screen.getByText(/Aún no hay tecnologías/)).toBeTruthy()
  })

  describe('buscador y páginas', () => {
    /** 23 tecnologías que se pueden aprender, más una duda y una descartada. */
    const MANY: TechnologySeed[] = [
      ...Array.from({ length: 23 }, (_, i) => ({
        name: i === 14 ? 'Árbol B' : `Tech ${String(i + 1).padStart(2, '0')}`,
        kind: 'tool' as const,
      })),
      { name: 'Kafka', kind: 'tool', confidence: 'doubt', question: '¿Kafka?' },
      { name: 'Perl', kind: 'language', status: 'discarded' },
    ]
    const rows = () => within(group('Tecnologías')).getAllByRole('listitem')
    const search = (text: string) =>
      fireEvent.change(screen.getByLabelText('Buscar tecnología'), { target: { value: text } })
    const pageButton = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement

    test('muestra 10 por página y deja pasar de una a otra', async () => {
      await renderList({}, MANY)
      expect(rows()).toHaveLength(10)
      expect(screen.getByText('Página 1 de 3')).toBeTruthy()
      expect(pageButton('Anterior').disabled).toBe(true)

      user.click(pageButton('Siguiente'))
      expect(screen.getByText('Página 2 de 3')).toBeTruthy()
      expect(rows()).toHaveLength(10)
      expect(within(group('Tecnologías')).getByText('Tech 11')).toBeTruthy()

      user.click(pageButton('Siguiente'))
      expect(rows()).toHaveLength(3)
      expect(pageButton('Siguiente').disabled).toBe(true)
    })

    test('con 10 o menos no hay paginación', async () => {
      await renderList()
      expect(screen.queryByRole('navigation', { name: 'Páginas de tecnologías' })).toBeNull()
    })

    test('con menos de 3 letras no filtra', async () => {
      await renderList({}, MANY)
      search('te')
      expect(screen.getByText('Página 1 de 3')).toBeTruthy()
      expect(screen.getByText('Escribe al menos 3 letras para filtrar.')).toBeTruthy()
    })

    test('con 3 letras filtra por nombre en todos los grupos y vuelve a la página 1', async () => {
      await renderList({}, MANY)
      user.click(pageButton('Siguiente'))

      search('  ch 0')
      expect(rows()).toHaveLength(9)
      expect(screen.getByText('9 resultados')).toBeTruthy()
      expect(screen.queryByRole('navigation', { name: 'Páginas de tecnologías' })).toBeNull()
      expect(screen.queryByRole('region', { name: 'Dudas' })).toBeNull()

      search('kaf')
      expect(screen.queryByRole('region', { name: 'Tecnologías' })).toBeNull()
      expect(within(group('Dudas')).getByText('Kafka')).toBeTruthy()
      expect(screen.getByText('1 resultado')).toBeTruthy()
    })

    test('ignora mayúsculas y acentos', async () => {
      await renderList({}, MANY)
      search('ARBOL')
      expect(rows()).toHaveLength(1)
      expect(within(group('Tecnologías')).getByText('Árbol B')).toBeTruthy()
    })

    test('filtra por tipo, solo ofrece los tipos que hay y se combina con el buscador', async () => {
      await renderList()
      const chips = within(screen.getByRole('group', { name: 'Filtrar por tipo' }))
      const chip = (name: RegExp) => chips.getByRole('button', { name }) as HTMLButtonElement
      // SEEDS tiene framework, herramienta y lenguaje; no hay conceptos ni propios del repo.
      expect(chips.getAllByRole('button').map((b) => b.textContent)).toEqual([
        'Todas 5',
        'Lenguaje 2',
        'Framework 1',
        'Herramienta 2',
      ])
      expect(chip(/^Todas/).getAttribute('aria-pressed')).toBe('true')

      user.click(chip(/^Framework/))
      expect(chip(/^Framework/).getAttribute('aria-pressed')).toBe('true')
      expect(within(group('Tecnologías')).getByText('React')).toBeTruthy()
      expect(within(group('Tecnologías')).queryByText('Docker')).toBeNull()
      expect(screen.queryByRole('region', { name: 'Dudas' })).toBeNull()

      user.click(chip(/^Herramienta/))
      expect(within(group('Tecnologías')).getByText('Docker')).toBeTruthy()
      expect(within(group('Dudas')).getByText('Kafka')).toBeTruthy()

      // Los contadores siguen al buscador.
      search('kaf')
      expect(chip(/^Herramienta/).textContent).toBe('Herramienta 1')
      expect(chip(/^Framework/).textContent).toBe('Framework 0')

      // Pulsar de nuevo el tipo elegido quita el filtro.
      user.click(chip(/^Herramienta/))
      expect(chip(/^Todas/).getAttribute('aria-pressed')).toBe('true')
    })

    test('sin coincidencias lo dice', async () => {
      await renderList({}, MANY)
      search('zzz')
      expect(screen.getByText('Ninguna tecnología coincide con «zzz».')).toBeTruthy()
      expect(screen.queryByRole('region', { name: 'Tecnologías' })).toBeNull()
    })
  })
})
