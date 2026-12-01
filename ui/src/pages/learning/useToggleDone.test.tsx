import { act, renderHook } from '@testing-library/react'
import type { ReactNode } from 'react'
import { describe, expect, test, vi } from 'vitest'
import { ApiProvider } from '../../api/ApiContext'
import { AppError } from '../../api/client'
import { FakeClient } from '../../api/fakeClient'
import type { LearningDetail } from '../../api/types'
import { useToggleDone } from './useToggleDone'

/** Una promesa que el test resuelve a mano. */
function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (error: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

function setup() {
  const client = new FakeClient()
  const learning = client.seedLearning({
    sections: [{ title: 'Ownership', content: '# Ownership' }],
  })
  const section = learning.sections[0]
  const pending = deferred<LearningDetail>()
  const setSectionDone = vi.spyOn(client, 'setSectionDone').mockReturnValue(pending.promise)
  const onChange = vi.fn()
  const wrapper = ({ children }: { children: ReactNode }) => (
    <ApiProvider client={client}>{children}</ApiProvider>
  )
  const hook = renderHook(() => useToggleDone(section, onChange), { wrapper })
  return { learning, section, pending, setSectionDone, onChange, hook }
}

describe('useToggleDone', () => {
  test('marca la sección al revés de como está y entrega el detalle guardado', async () => {
    const { learning, section, pending, setSectionDone, onChange, hook } = setup()
    expect(hook.result.current.busy).toBe(false)

    act(() => hook.result.current.toggle())
    expect(setSectionDone).toHaveBeenCalledWith(section.id, !section.done)
    expect(hook.result.current.busy).toBe(true)
    expect(onChange).not.toHaveBeenCalled()

    const saved = { ...learning, sections: [{ ...section, done: !section.done }] }
    await act(async () => pending.resolve(saved))
    expect(hook.result.current.busy).toBe(false)
    expect(hook.result.current.error).toBeNull()
    expect(onChange).toHaveBeenCalledWith(saved)
  })

  test('si falla, deja el error y no avisa del cambio', async () => {
    const { pending, onChange, hook } = setup()
    const error = new AppError('db', 'base de datos bloqueada')

    act(() => hook.result.current.toggle())
    await act(async () => pending.reject(error))
    expect(hook.result.current.busy).toBe(false)
    expect(hook.result.current.error).toBe(error)
    expect(onChange).not.toHaveBeenCalled()
  })
})
