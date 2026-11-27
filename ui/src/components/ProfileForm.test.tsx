import { fireEvent, screen, waitFor } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, makeProfileInput } from '../api/fakeClient'
import type { LearnerProfile } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import ProfileForm from './ProfileForm'

function change(label: string, value: string) {
  fireEvent.change(screen.getByLabelText(label), { target: { value } })
}

function save() {
  fireEvent.click(screen.getByRole('button', { name: 'Guardar perfil' }))
}

describe('ProfileForm', () => {
  test('no deja guardar sin lenguajes y muestra el error', async () => {
    const client = new FakeClient()
    const saveProfile = vi.spyOn(client, 'saveProfile')
    const onSaved = vi.fn()
    await renderWithApp(<ProfileForm onSaved={onSaved} />, client)

    fireEvent.click(screen.getByRole('button', { name: 'Quitar lenguaje 1' }))
    save()

    expect(screen.getByRole('alert').textContent).toContain('Indica al menos un lenguaje conocido')
    expect(saveProfile).not.toHaveBeenCalled()
    expect(onSaved).not.toHaveBeenCalled()
  })

  test('no deja guardar un lenguaje sin nombre', async () => {
    const client = new FakeClient()
    const saveProfile = vi.spyOn(client, 'saveProfile')
    await renderWithApp(<ProfileForm onSaved={vi.fn()} />, client)

    change('Lenguaje 1', '   ')
    save()

    expect(screen.getByRole('alert').textContent).toContain(
      'El nombre del lenguaje no puede estar vacío',
    )
    expect(screen.getByLabelText('Lenguaje 1').getAttribute('aria-invalid')).toBe('true')
    expect(saveProfile).not.toHaveBeenCalled()
  })

  test('no deja guardar años fuera de rango', async () => {
    const client = new FakeClient()
    const saveProfile = vi.spyOn(client, 'saveProfile')
    await renderWithApp(<ProfileForm onSaved={vi.fn()} />, client)

    change('Lenguaje 1', 'Python')
    change('Años de experiencia programando', '300')
    save()

    expect(screen.getByRole('alert').textContent).toContain('entre 0 y 255')
    expect(saveProfile).not.toHaveBeenCalled()
  })

  test('texto no numérico en años muestra error en vez de guardar null', async () => {
    const client = new FakeClient()
    const saveProfile = vi.spyOn(client, 'saveProfile')
    await renderWithApp(<ProfileForm onSaved={vi.fn()} />, client)
    const yearsInput = screen.getByLabelText('Años de experiencia programando') as HTMLInputElement

    change('Lenguaje 1', 'Python')
    // Con texto no numérico (p. ej. "5e") el navegador deja `value` en '' y
    // marca `validity.badInput`. jsdom no calcula `badInput`: se simula.
    fireEvent.change(yearsInput, { target: { value: '5e' } })
    expect(yearsInput.value).toBe('')
    Object.defineProperty(yearsInput, 'validity', {
      configurable: true,
      value: { ...yearsInput.validity, badInput: true },
    })
    save()

    expect(screen.getByRole('alert').textContent).toContain('entre 0 y 255')
    expect(yearsInput.getAttribute('aria-invalid')).toBe('true')
    expect(saveProfile).not.toHaveBeenCalled()
  })

  test('guarda y llama a onSaved con dos lenguajes', async () => {
    const client = new FakeClient()
    const onSaved = vi.fn<(profile: LearnerProfile) => void>()
    const { setProfile } = await renderWithApp(<ProfileForm onSaved={onSaved} />, client)

    change('Lenguaje 1', 'Python')
    change('Nivel del lenguaje 1', 'advanced')
    fireEvent.click(screen.getByRole('button', { name: 'Añadir lenguaje' }))
    change('Lenguaje 2', ' Go ')
    change('Años de experiencia programando', '8')
    change('¿Qué tipo de proyectos haces?', 'APIs web')
    change('¿Cómo prefieres aprender?', 'Con ejemplos')
    change('Notas', 'Me cuesta la concurrencia')
    save()

    await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1))
    const saved = onSaved.mock.calls[0][0]
    expect(saved).toMatchObject({
      knownLanguages: [
        { name: 'Python', level: 'advanced' },
        { name: 'Go', level: 'beginner' },
      ],
      yearsExperience: 8,
      projectKinds: 'APIs web',
      learningPreferences: 'Con ejemplos',
      notes: 'Me cuesta la concurrencia',
    })
    expect(await client.getProfile()).toEqual(saved)
    expect(setProfile).toHaveBeenCalledWith(saved)
  })

  test('sin años guarda yearsExperience null', async () => {
    const client = new FakeClient()
    const onSaved = vi.fn<(profile: LearnerProfile) => void>()
    await renderWithApp(<ProfileForm onSaved={onSaved} />, client)

    change('Lenguaje 1', 'Rust')
    save()

    await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1))
    expect(onSaved.mock.calls[0][0].yearsExperience).toBeNull()
  })

  test('se rellena con los datos iniciales', async () => {
    const client = new FakeClient()
    const initial = makeProfileInput({
      knownLanguages: [
        { name: 'Java', level: 'expert' },
        { name: 'Kotlin', level: 'intermediate' },
      ],
      yearsExperience: 12,
      notes: 'Nada',
    })
    await renderWithApp(<ProfileForm initial={initial} onSaved={vi.fn()} />, client)

    expect((screen.getByLabelText('Lenguaje 1') as HTMLInputElement).value).toBe('Java')
    expect((screen.getByLabelText('Nivel del lenguaje 1') as HTMLSelectElement).value).toBe('expert')
    expect((screen.getByLabelText('Lenguaje 2') as HTMLInputElement).value).toBe('Kotlin')
    expect(
      (screen.getByLabelText('Años de experiencia programando') as HTMLInputElement).value,
    ).toBe('12')
    expect((screen.getByLabelText('Notas') as HTMLTextAreaElement).value).toBe('Nada')
  })

  test('quitar un lenguaje del medio conserva los demás', async () => {
    const client = new FakeClient()
    const initial = makeProfileInput({
      knownLanguages: [
        { name: 'C', level: 'expert' },
        { name: 'Perl', level: 'beginner' },
        { name: 'Lua', level: 'advanced' },
      ],
    })
    await renderWithApp(<ProfileForm initial={initial} onSaved={vi.fn()} />, client)

    fireEvent.click(screen.getByRole('button', { name: 'Quitar lenguaje 2' }))

    expect((screen.getByLabelText('Lenguaje 1') as HTMLInputElement).value).toBe('C')
    expect((screen.getByLabelText('Lenguaje 2') as HTMLInputElement).value).toBe('Lua')
    expect((screen.getByLabelText('Nivel del lenguaje 2') as HTMLSelectElement).value).toBe(
      'advanced',
    )
    expect(screen.queryByLabelText('Lenguaje 3')).toBeNull()
  })

  test('si el core falla muestra el error y no llama a onSaved', async () => {
    const client = new FakeClient()
    client.failWith('saveProfile', new AppError('db', 'disco lleno'))
    const onSaved = vi.fn()
    const { setProfile } = await renderWithApp(<ProfileForm onSaved={onSaved} />, client)

    change('Lenguaje 1', 'Python')
    save()

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('Error en la base de datos local')
    expect(alert.textContent).toContain('disco lleno')
    expect(onSaved).not.toHaveBeenCalled()
    expect(setProfile).not.toHaveBeenCalled()
    expect(screen.getByRole('button', { name: 'Guardar perfil' })).toHaveProperty('disabled', false)
  })

  test('deshabilita Guardar mientras guarda', async () => {
    const client = new FakeClient()
    await renderWithApp(<ProfileForm onSaved={vi.fn()} />, client)

    change('Lenguaje 1', 'Python')
    save()

    const button = screen.getByRole('button', { name: 'Guardar perfil' })
    expect(button).toHaveProperty('disabled', true)
    await waitFor(() => expect(button).toHaveProperty('disabled', false))
  })
})
