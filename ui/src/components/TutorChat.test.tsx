import { act, fireEvent, screen, within } from '@testing-library/react'
import { useCallback, useState } from 'react'
import { beforeEach, describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, type ExerciseSeed } from '../api/fakeClient'
import type { ExerciseDetail } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import TutorChat from './TutorChat'

function Harness({
  client,
  initial,
  save,
}: {
  client: FakeClient
  initial: ExerciseDetail
  save: () => Promise<string[]>
}) {
  const [exercise, setExercise] = useState(initial)
  const reload = useCallback(async () => {
    const fresh = await client.getExercise(initial.id)
    setExercise(fresh)
    return fresh
  }, [client, initial.id])
  return <TutorChat exercise={exercise} save={save} onReload={reload} />
}

async function setup(seed: ExerciseSeed = {}, unsaved: string[] = []) {
  const client = new FakeClient()
  const exercise = client.seedExercise(seed)
  const save = vi.fn(async () => unsaved)
  const startHint = vi.spyOn(client, 'startHint')
  await renderWithApp(<Harness client={client} initial={exercise} save={save} />, client)
  await act(async () => {})
  return { client, exercise, save, startHint }
}

const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement
const input = () => screen.getByRole('textbox', { name: 'Mensaje para el tutor' }) as HTMLTextAreaElement
const log = () => screen.getByRole('log', { name: 'Conversación con el tutor' })

async function accept() {
  const dialog = screen.getByRole('alertdialog', { name: 'Antes de enviar a la IA' })
  await act(async () => user.click(within(dialog).getByRole('button', { name: 'Entendido, enviar' })))
}

async function hintId(client: FakeClient) {
  const ops = await client.listOperations()
  return ops.find((op) => op.kind === 'hint' && op.status === 'running')!.id
}

beforeEach(() => {
  localStorage.clear()
})

describe('TutorChat', () => {
  test('muestra la conversación guardada', async () => {
    await setup({
      messages: [
        { id: '1', role: 'user', content: '¿Por dónde empiezo?', createdAt: '2026-11-27T10:00:00Z' },
        { id: '2', role: 'assistant', content: 'Mira la **función** `suma`.', createdAt: '2026-11-27T10:00:05Z' },
      ],
    })
    expect(log().getAttribute('aria-live')).toBe('polite')
    expect(within(log()).getByText('¿Por dónde empiezo?')).toBeTruthy()
    expect(within(log()).getByText('función').tagName).toBe('STRONG')
  })

  test('enviar guarda, avisa la primera vez, llama a startHint y vacía el cuadro', async () => {
    const { save, startHint } = await setup()
    user.type(input(), '¿Qué hago con b?')
    await act(async () => user.click(button('Enviar')))
    const dialog = screen.getByRole('alertdialog', { name: 'Antes de enviar a la IA' })
    expect(dialog.textContent).toContain('Anthropic')
    expect(startHint).not.toHaveBeenCalled()
    await accept()
    expect(save).toHaveBeenCalledTimes(1)
    expect(startHint).toHaveBeenCalledWith(expect.any(String), '¿Qué hago con b?')
    expect(input().value).toBe('')
    expect(await within(log()).findByText('¿Qué hago con b?')).toBeTruthy()
  })

  test('el aviso sale una sola vez y cancelar no envía ni borra lo escrito', async () => {
    const { client, startHint } = await setup()
    user.type(input(), 'primera')
    await act(async () => user.click(button('Enviar')))
    const dialog = screen.getByRole('alertdialog', { name: 'Antes de enviar a la IA' })
    await act(async () => user.click(within(dialog).getByRole('button', { name: 'Cancelar' })))
    expect(startHint).not.toHaveBeenCalled()
    expect(input().value).toBe('primera')
    await act(async () => user.click(button('Enviar')))
    await accept()
    expect(startHint).toHaveBeenCalledTimes(1)
    await act(async () => client.completeOperation(await hintId(client)))
    user.type(input(), 'segunda')
    await act(async () => user.click(button('Enviar')))
    expect(screen.queryByRole('alertdialog')).toBeNull()
    expect(startHint).toHaveBeenCalledTimes(2)
  })

  test('la respuesta se ve en streaming y al terminar queda en el historial', async () => {
    const { client } = await setup()
    user.type(input(), 'ayuda')
    await act(async () => user.click(button('Enviar')))
    await accept()
    const id = await hintId(client)
    act(() => client.emit({ type: 'textDelta', operationId: id, delta: 'Piensa en el **operador**' }))
    expect(await within(log()).findByText('operador')).toBeTruthy()
    expect(input().disabled).toBe(true)
    expect(button('Enviar').disabled).toBe(true)
    await act(async () => client.completeOperation(id, { content: 'Usa el operador `+`.' }))
    expect(await within(log()).findByText('+')).toBeTruthy()
    expect(within(log()).queryByText('operador')).toBeNull()
    expect(input().disabled).toBe(false)
  })

  test('un mensaje vacío no se envía', async () => {
    const { startHint } = await setup()
    user.type(input(), '   ')
    await act(async () => user.click(button('Enviar')))
    fireEvent.keyDown(input(), { key: 'Enter' })
    expect(screen.queryByRole('alertdialog')).toBeNull()
    expect(startHint).not.toHaveBeenCalled()
  })

  test('Intro envía y Mayús+Intro no', async () => {
    const { startHint } = await setup()
    localStorage.setItem('lal.aiNoticeAccepted', '1')
    user.type(input(), 'línea')
    fireEvent.keyDown(input(), { key: 'Enter', shiftKey: true })
    await act(async () => {})
    expect(startHint).not.toHaveBeenCalled()
    await act(async () => {
      fireEvent.keyDown(input(), { key: 'Enter' })
    })
    expect(startHint).toHaveBeenCalledWith(expect.any(String), 'línea')
  })

  test('los atajos envían su texto sin tocar lo escrito', async () => {
    const { startHint } = await setup()
    localStorage.setItem('lal.aiNoticeAccepted', '1')
    user.type(input(), 'borrador')
    await act(async () => user.click(button('No entiendo el error')))
    expect(startHint).toHaveBeenCalledWith(expect.any(String), 'No entiendo el error')
    expect(input().value).toBe('borrador')
  })

  test('dos envíos seguidos lanzan una sola pista', async () => {
    const { startHint } = await setup()
    localStorage.setItem('lal.aiNoticeAccepted', '1')
    await act(async () => {
      user.click(button('Dame una pista'))
      user.click(button('Dame una pista'))
    })
    expect(startHint).toHaveBeenCalledTimes(1)
  })

  test('cerca del límite muestra el contador', async () => {
    await setup()
    user.type(input(), 'a'.repeat(100))
    expect(screen.queryByText(/\/4000/)).toBeNull()
    user.type(input(), 'a'.repeat(3900))
    expect(screen.getByText('3900/4000')).toBeTruthy()
    expect(input().maxLength).toBe(4000)
  })

  test('con archivos sin guardar no envía y los nombra', async () => {
    const { startHint } = await setup({}, ['src/main.py'])
    localStorage.setItem('lal.aiNoticeAccepted', '1')
    user.type(input(), 'hola')
    await act(async () => user.click(button('Enviar')))
    expect(startHint).not.toHaveBeenCalled()
    expect(screen.getByRole('alert').textContent).toContain('src/main.py')
    expect(input().value).toBe('hola')
  })

  test('si falla muestra el error y conserva el mensaje del usuario', async () => {
    const { client } = await setup()
    localStorage.setItem('lal.aiNoticeAccepted', '1')
    user.type(input(), 'mi duda')
    await act(async () => user.click(button('Enviar')))
    const id = await hintId(client)
    await act(async () => client.failOperation(id, { kind: 'ai.network', message: 'sin conexión' }))
    expect(screen.getByRole('alert').textContent).toContain('sin conexión')
    expect(within(log()).getByText('mi duda')).toBeTruthy()
  })

  test('si no se puede pedir, el error y lo escrito sigue ahí', async () => {
    const { client } = await setup()
    localStorage.setItem('lal.aiNoticeAccepted', '1')
    client.failWith('startHint', new AppError('missingApiKey', 'falta la key'))
    user.type(input(), 'mi duda')
    await act(async () => user.click(button('Enviar')))
    expect(screen.getByRole('alert')).toBeTruthy()
    expect(input().value).toBe('mi duda')
  })

  test('Cancelar cancela la pista en curso', async () => {
    const { client } = await setup()
    localStorage.setItem('lal.aiNoticeAccepted', '1')
    const cancel = vi.spyOn(client, 'cancelOperation')
    await act(async () => user.click(button('Dame una pista')))
    await act(async () => user.click(button('Cancelar')))
    expect(cancel).toHaveBeenCalledTimes(1)
    expect(input().disabled).toBe(false)
  })

  test('una pista en curso al entrar se ve y nada se envía solo', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise()
    const id = await client.startHint(exercise.id, 'antes')
    const startHint = vi.spyOn(client, 'startHint')
    await renderWithApp(<Harness client={client} initial={exercise} save={async () => []} />, client)
    await act(async () => {})
    act(() => client.emit({ type: 'textDelta', operationId: id, delta: 'Respuesta a medias' }))
    expect(await screen.findByText('Respuesta a medias')).toBeTruthy()
    expect(button('Cancelar')).toBeTruthy()
    expect(startHint).not.toHaveBeenCalled()
  })
})
