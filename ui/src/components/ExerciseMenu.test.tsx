import { act, fireEvent, screen, waitFor } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { FakeClient } from '../api/fakeClient'
import type { ExerciseAction } from '../pages/useExerciseAction'
import { renderWithApp } from '../test/renderWithApp'
import ExerciseMenu from './ExerciseMenu'
import { DockerStatusProvider } from './dockerStatus'

const REBUILD = { busy: false, loaded: true } as unknown as ExerciseAction

async function setup(status: 'ready' | 'outlined', existing?: 'active' | 'dismissed') {
  const client = new FakeClient()
  const exercise = client.seedExercise({ status })
  if (existing) client.seedConcept({ exerciseId: exercise.id, status: existing })
  const add = vi.spyOn(client, 'addExerciseConcept')
  const list = vi.spyOn(client, 'listConcepts')
  const changed = vi.fn()
  window.addEventListener('lal:review-changed', changed)
  await renderWithApp(
    <DockerStatusProvider>
    <ExerciseMenu
      exercise={exercise}
      save={() => Promise.resolve([])}
      operationRunning={false}
      practiceRunning={false}
      resetting={false}
      rebuild={REBUILD}
      onSolutionRevealed={() => {}}
      resetFiles={() => Promise.resolve()}
      onDeleted={() => {}}
    />
    </DockerStatusProvider>,
    client,
  )
  return { client, exercise, add, list, changed }
}

const openMenu = () => act(async () => fireEvent.click(screen.getByRole('button', { name: 'Más' })))

describe('ExerciseMenu: Me cuesta', () => {
  test('con el ejercicio preparado la entrada añade el concepto, avisa y notifica', async () => {
    const { exercise, add, list, changed } = await setup('ready')
    expect(list).not.toHaveBeenCalled()
    await openMenu()
    const item = await screen.findByRole('button', { name: 'Me cuesta' })
    await waitFor(() => expect(list).toHaveBeenCalledTimes(1))
    await act(async () => fireEvent.click(item))
    expect(add).toHaveBeenCalledWith(exercise.id)
    expect(await screen.findByText('Añadido a tus repasos')).toBeTruthy()
    expect(changed).toHaveBeenCalledTimes(1)
  })

  test('sin preparar no aparece', async () => {
    await setup('outlined')
    await openMenu()
    expect(screen.queryByRole('button', { name: 'Me cuesta' })).toBeNull()
  })

  test('si ya está activo en los repasos sale deshabilitada', async () => {
    await setup('ready', 'active')
    await openMenu()
    const item = (await screen.findByRole('button', {
      name: 'Ya está en tus repasos',
    })) as HTMLButtonElement
    expect(item.disabled).toBe(true)
    expect(screen.queryByRole('button', { name: 'Me cuesta' })).toBeNull()
  })

  test('un concepto descartado no la deshabilita', async () => {
    await setup('ready', 'dismissed')
    await openMenu()
    const item = (await screen.findByRole('button', { name: 'Me cuesta' })) as HTMLButtonElement
    expect(item.disabled).toBe(false)
  })

  test('deshabilitada hasta saber si ya está en los repasos', async () => {
    const { client, list } = await setup('ready', 'active')
    let release: () => void = () => {}
    list.mockImplementation(async () => {
      await new Promise<void>((resolve) => (release = resolve))
      return FakeClient.prototype.listConcepts.call(client)
    })
    await openMenu()
    const item = (await screen.findByRole('button', { name: 'Me cuesta' })) as HTMLButtonElement
    expect(item.disabled).toBe(true)
    await act(async () => release())
    expect(
      ((await screen.findByRole('button', { name: 'Ya está en tus repasos' })) as HTMLButtonElement).disabled,
    ).toBe(true)
  })

  test('si no llega la lista, la entrada queda disponible', async () => {
    const { list } = await setup('ready')
    list.mockRejectedValue(new Error('sin lista'))
    await openMenu()
    const item = (await screen.findByRole('button', { name: 'Me cuesta' })) as HTMLButtonElement
    await waitFor(() => expect(item.disabled).toBe(false))
  })
})
