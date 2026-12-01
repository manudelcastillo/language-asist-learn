import { act, fireEvent, screen, waitFor } from '@testing-library/react'
import { MemoryRouter } from 'react-router'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient } from '../api/fakeClient'
import type { Section } from '../api/types'
import type { SectionGeneration } from '../pages/useSectionGeneration'
import { renderWithApp } from '../test/renderWithApp'
import SectionContent from './SectionContent'
import { notifyReviewChanged, useReviewChanged } from './reviewEvents'

const IDLE: SectionGeneration = {
  operation: undefined,
  stream: '',
  startError: null,
  starting: false,
  usage: undefined,
  start: () => {},
}

async function setup({
  content = 'Texto',
  generation = IDLE,
}: { content?: string | null; generation?: SectionGeneration } = {}) {
  const client = new FakeClient()
  const detail = client.seedLearning({
    sections: [{ title: 'Tres', content, concepts: ['Propiedad', 'Préstamos', 'Lifetimes'] }],
  })
  const section: Section = detail.sections[0]
  const add = vi.spyOn(client, 'addSectionConcepts')
  const changed = vi.fn()
  window.addEventListener('lal:review-changed', changed)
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
        practicePath="/p"
      />
    </MemoryRouter>,
    client,
  )
  return { client, section, add, changed }
}

const open = async () => {
  await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Me cuesta' })))
}
const addButton = () => screen.getByRole('button', { name: 'Añadir a mis repasos' }) as HTMLButtonElement
const pill = (name: string) => screen.getByRole('button', { name })

afterEach(() => vi.restoreAllMocks())

describe('StruggleButton', () => {
  test('solo aparece con contenido y sin generación en curso', async () => {
    await setup({ content: null })
    expect(screen.queryByRole('button', { name: 'Me cuesta' })).toBeNull()
  })

  test('no aparece mientras se genera', async () => {
    await setup({ generation: { ...IDLE, starting: true } })
    expect(screen.queryByRole('button', { name: 'Me cuesta' })).toBeNull()
  })

  test('el botón es tenue y abre un panel con una píldora por concepto', async () => {
    await setup()
    expect(screen.getByRole('button', { name: 'Me cuesta' }).className).toContain('button--quiet')
    await open()
    expect(screen.getByRole('dialog', { name: '¿Qué te cuesta?' })).toBeTruthy()
    for (const name of ['Propiedad', 'Préstamos', 'Lifetimes']) {
      expect(pill(name).getAttribute('aria-pressed')).toBe('false')
    }
    fireEvent.click(pill('Propiedad'))
    expect(pill('Propiedad').getAttribute('aria-pressed')).toBe('true')
  })

  test('las píldoras van en un grupo con nombre propio', async () => {
    await setup()
    await open()
    const group = screen.getByRole('group', { name: 'Conceptos clave de la sección' })
    expect(group.contains(pill('Propiedad'))).toBe(true)
  })

  test('"Añadir" está deshabilitado sin píldoras ni texto', async () => {
    await setup()
    await open()
    expect(addButton().disabled).toBe(true)
    fireEvent.change(screen.getByLabelText('¿Qué no te queda claro? (opcional)'), {
      target: { value: '   ' },
    })
    expect(addButton().disabled).toBe(true)
    fireEvent.click(pill('Lifetimes'))
    expect(addButton().disabled).toBe(false)
  })

  test('con dos píldoras y nota llama una vez, cierra, avisa y notifica', async () => {
    const { section, add, changed } = await setup()
    await open()
    fireEvent.click(pill('Propiedad'))
    fireEvent.click(pill('Lifetimes'))
    fireEvent.change(screen.getByLabelText('¿Qué no te queda claro? (opcional)'), {
      target: { value: 'No entiendo el borrow checker' },
    })
    await act(async () => fireEvent.click(addButton()))
    expect(add).toHaveBeenCalledTimes(1)
    expect(add).toHaveBeenCalledWith(
      section.id,
      ['Propiedad', 'Lifetimes'],
      'No entiendo el borrow checker',
    )
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(await screen.findByText('Añadido a tus repasos')).toBeTruthy()
    expect(changed).toHaveBeenCalledTimes(1)
  })

  test('con solo texto llama con una lista vacía y la nota', async () => {
    const { section, add } = await setup()
    await open()
    fireEvent.change(screen.getByLabelText('¿Qué no te queda claro? (opcional)'), {
      target: { value: 'Algo suelto' },
    })
    await act(async () => fireEvent.click(addButton()))
    expect(add).toHaveBeenCalledWith(section.id, [], 'Algo suelto')
  })

  test('Escape cierra sin llamar', async () => {
    const { add, changed } = await setup()
    await open()
    fireEvent.click(pill('Propiedad'))
    await act(async () => {
      fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' })
    })
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(add).not.toHaveBeenCalled()
    expect(changed).not.toHaveBeenCalled()
  })

  test('un fallo se ve en el panel y no cierra ni notifica', async () => {
    const { client, changed } = await setup()
    client.failWith('addSectionConcepts', new AppError('internal', 'fallo'))
    await open()
    fireEvent.click(pill('Propiedad'))
    await act(async () => fireEvent.click(addButton()))
    expect(screen.getByRole('dialog')).toBeTruthy()
    expect(changed).not.toHaveBeenCalled()
  })
})

describe('reviewEvents', () => {
  test('useReviewChanged recibe notifyReviewChanged', async () => {
    const calls = vi.fn()
    function Probe() {
      useReviewChanged(calls)
      return null
    }
    await renderWithApp(<Probe />, new FakeClient())
    act(() => notifyReviewChanged())
    expect(calls).toHaveBeenCalledTimes(1)
  })
})
