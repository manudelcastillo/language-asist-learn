import { screen, within } from '@testing-library/react'
import { MemoryRouter } from 'react-router'
import { describe, expect, test } from 'vitest'
import { FakeClient } from '../api/fakeClient'
import type { Section } from '../api/types'
import type { SectionGeneration } from '../pages/useSectionGeneration'
import { renderWithApp } from '../test/renderWithApp'
import SectionContent from './SectionContent'

const IDLE: SectionGeneration = {
  operation: undefined,
  stream: '',
  startError: null,
  starting: false,
  usage: undefined,
  start: () => {},
}

const words = (n: number) => Array.from({ length: n }, () => 'palabra').join(' ')

async function setup({
  content,
  practicePath = '/learnings/x/practice?s=y',
  generation = IDLE,
}: {
  content: string | null
  practicePath?: string | null
  generation?: SectionGeneration
}) {
  const client = new FakeClient()
  const detail = client.seedLearning({ sections: [{ title: 'Tres', content }] })
  const section: Section = { ...detail.sections[0], position: 3 }
  await renderWithApp(
    <MemoryRouter>
      <SectionContent
        section={section}
        total={9}
        language="es"
        generation={generation}
        generationLocked={false}
        locked={false}
        onChange={() => {}}
        practicePath={practicePath}
      />
    </MemoryRouter>,
    client,
  )
}

describe('SectionContent', () => {
  test('el antetítulo lleva los minutos de lectura y el título de la sección es el h1', async () => {
    await setup({ content: words(450) })
    expect(screen.getByText('Sección 3 de 9 · 3 min')).toBeTruthy()
    expect(screen.getByRole('heading', { level: 1, name: 'Tres' })).toBeTruthy()
  })

  test('sin contenido el antetítulo no lleva minutos', async () => {
    await setup({ content: null })
    expect(screen.getByText('Sección 3 de 9')).toBeTruthy()
  })

  test('"Ir a la práctica" enlaza a practicePath', async () => {
    await setup({ content: 'Texto' })
    const link = screen.getByRole('link', { name: 'Ir a la práctica' })
    expect(link.getAttribute('href')).toBe('/learnings/x/practice?s=y')
  })

  test('sin practicePath, sin contenido o generando no hay enlace a la práctica', async () => {
    await setup({ content: 'Texto', practicePath: null })
    expect(screen.queryByRole('link', { name: 'Ir a la práctica' })).toBeNull()
  })

  test('sin contenido no hay enlace a la práctica', async () => {
    await setup({ content: null })
    expect(screen.queryByRole('link', { name: 'Ir a la práctica' })).toBeNull()
  })

  test('mientras se genera no hay enlace a la práctica', async () => {
    await setup({ content: 'Texto', generation: { ...IDLE, starting: true } })
    expect(screen.queryByRole('link', { name: 'Ir a la práctica' })).toBeNull()
    expect(within(screen.getByRole('article')).getByRole('button', { name: /Generando/ })).toBeTruthy()
  })
})
