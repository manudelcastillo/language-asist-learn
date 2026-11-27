import { screen, within } from '@testing-library/react'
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

async function renderList(plans: Record<string, string> = {}) {
  const client = new FakeClient()
  const repo = client.seedRepo({ name: 'mi-repo' })
  const technologies = client.seedTechnologies(repo.id, SEEDS)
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
})
