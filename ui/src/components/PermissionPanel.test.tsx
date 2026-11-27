import { screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, makeSettings } from '../api/fakeClient'
import type { Repo } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import { userShim } from '../test/userShim'
import PermissionPanel from './PermissionPanel'


async function renderPanel(options: { client?: FakeClient; onCancel?: boolean } = {}) {
  const client = options.client ?? new FakeClient({ apiKeys: { anthropic: 'sk' } })
  const repo = client.seedRepo({ name: 'mi-repo', exclusions: ['dist/**'] })
  const onGranted = vi.fn<(repo: Repo) => void>()
  const onCancel = vi.fn<() => void>()
  const calls: string[] = []
  for (const method of ['setRepoExclusions', 'grantRepoPermission', 'startDetection'] as const) {
    const original = client[method].bind(client) as (...args: unknown[]) => Promise<unknown>
    vi.spyOn(client, method).mockImplementation((async (...args: unknown[]) => {
      calls.push(method)
      return original(...args)
    }) as never)
  }
  const user = userShim
  await renderWithApp(
    <MemoryRouter>
      <PermissionPanel
        repo={repo}
        onGranted={onGranted}
        onCancel={options.onCancel === false ? undefined : onCancel}
      />
    </MemoryRouter>,
    client,
  )
  return { client, repo, onGranted, onCancel, calls, user }
}

describe('PermissionPanel', () => {
  test('muestra la ruta, las exclusiones por defecto y las del usuario', async () => {
    const { repo } = await renderPanel()
    expect(screen.getByText(repo.path)).toBeTruthy()
    expect(await screen.findByText('.env')).toBeTruthy()
    expect(screen.getByText('secrets.*')).toBeTruthy()
    expect(screen.getByText('dist/**')).toBeTruthy()
  })

  test('añadir una exclusión y permitir guarda, da permiso y explora, en ese orden', async () => {
    const { user, calls, onGranted, client, repo } = await renderPanel()
    await screen.findByText('.env')
    await user.type(screen.getByLabelText('Añadir exclusión'), 'docs/**')
    await user.click(screen.getByRole('button', { name: 'Añadir' }))
    expect(screen.getByText('docs/**')).toBeTruthy()
    await user.click(screen.getByRole('button', { name: 'Permitir y explorar' }))
    await vi.waitFor(() => expect(onGranted).toHaveBeenCalledTimes(1))
    expect(calls).toEqual(['setRepoExclusions', 'grantRepoPermission', 'startDetection'])
    const saved = await client.getRepo(repo.id)
    expect(saved.exclusions).toEqual(['dist/**', 'docs/**'])
    expect(onGranted.mock.calls[0][0].permissionGrantedAt).not.toBeNull()
  })

  test('ignora vacías y duplicadas, y se puede quitar una exclusión', async () => {
    const { user } = await renderPanel()
    await screen.findByText('.env')
    const input = screen.getByLabelText('Añadir exclusión')
    await user.type(input, '   ')
    await user.click(screen.getByRole('button', { name: 'Añadir' }))
    await user.type(input, ' dist/** ')
    await user.click(screen.getByRole('button', { name: 'Añadir' }))
    expect(screen.getAllByText('dist/**')).toHaveLength(1)
    await user.click(screen.getByRole('button', { name: 'Quitar exclusión dist/**' }))
    expect(screen.queryByText('dist/**')).toBeNull()
  })

  test('sin cambios no llama a setRepoExclusions', async () => {
    const { user, calls, onGranted } = await renderPanel()
    await screen.findByText('.env')
    await user.click(screen.getByRole('button', { name: 'Permitir y explorar' }))
    await vi.waitFor(() => expect(onGranted).toHaveBeenCalled())
    expect(calls).toEqual(['grantRepoPermission', 'startDetection'])
  })

  test('Cancelar no llama a nada y avisa', async () => {
    const { user, calls, onCancel } = await renderPanel()
    await user.click(screen.getByRole('button', { name: 'Cancelar' }))
    expect(onCancel).toHaveBeenCalledTimes(1)
    expect(calls).toEqual([])
  })

  test('sin onCancel no hay botón Cancelar', async () => {
    await renderPanel({ onCancel: false })
    expect(screen.queryByRole('button', { name: 'Cancelar' })).toBeNull()
  })

  test('indica proveedor y modelo, y "modelo local" con Ollama', async () => {
    await renderPanel({
      client: new FakeClient({
        settings: { ai: { ...makeSettings().ai, model: 'claude-x' } },
      }),
    })
    expect(screen.getByText(/Anthropic/).textContent).toContain('claude-x')
    expect(screen.queryByText(/modelo local/)).toBeNull()
  })

  test('sin modelo guardado muestra el modelo por defecto del proveedor', async () => {
    await renderPanel()
    expect(screen.getByText(/Anthropic/).textContent).toContain('claude-opus-5-5')
    expect((screen.getByRole('button', { name: 'Permitir y explorar' }) as HTMLButtonElement).disabled).toBe(false)
  })

  test('sin modelo y sin modelo por defecto avisa, deshabilita permitir y enlaza a Ajustes', async () => {
    const { calls } = await renderPanel({
      client: new FakeClient({
        settings: { ai: { ...makeSettings().ai, provider: 'openai', model: null } },
      }),
    })
    expect(screen.getByText(/No hay ningún modelo configurado/)).toBeTruthy()
    expect(screen.getByRole('link', { name: 'Ir a Ajustes' }).getAttribute('href')).toBe('/settings')
    const allow = screen.getByRole('button', { name: 'Permitir y explorar' }) as HTMLButtonElement
    expect(allow.disabled).toBe(true)
    expect(calls).toEqual([])
  })

  test('con Ollama aparece el texto de modelo local', async () => {
    await renderPanel({
      client: new FakeClient({
        settings: { ai: { ...makeSettings().ai, provider: 'ollama', model: 'llama3' } },
      }),
    })
    expect(screen.getByText(/modelo local/)).toBeTruthy()
  })

  test('si setRepoExclusions falla no se da el permiso', async () => {
    const client = new FakeClient()
    client.failWith('setRepoExclusions', new AppError('invalidInput', 'patrón no válido'))
    const { user, calls, onGranted } = await renderPanel({ client })
    await screen.findByText('.env')
    await user.type(screen.getByLabelText('Añadir exclusión'), '[')
    await user.click(screen.getByRole('button', { name: 'Añadir' }))
    await user.click(screen.getByRole('button', { name: 'Permitir y explorar' }))
    expect((await screen.findByRole('alert')).textContent).toContain('patrón no válido')
    expect(calls).toEqual(['setRepoExclusions'])
    expect(onGranted).not.toHaveBeenCalled()
  })

  test('si startDetection falla se muestra el error, el permiso se mantiene y se avisa', async () => {
    const client = new FakeClient()
    client.failWith('startDetection', new AppError('missingApiKey', ''))
    const { user, onGranted, repo } = await renderPanel({ client })
    await screen.findByText('.env')
    await user.click(screen.getByRole('button', { name: 'Permitir y explorar' }))
    expect(await screen.findByText('No se pudo iniciar la exploración')).toBeTruthy()
    expect(await screen.findByText(/Falta la API key/)).toBeTruthy()
    expect(screen.queryByRole('alert')).toBeNull()
    expect((await client.getRepo(repo.id)).permissionGrantedAt).not.toBeNull()
    await vi.waitFor(() => expect(onGranted).toHaveBeenCalledTimes(1))
  })
})
