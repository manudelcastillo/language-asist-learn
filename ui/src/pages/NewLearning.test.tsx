import { screen } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, type FakeClientOptions } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import { userShim } from '../test/userShim'
import NewLearning from './NewLearning'


async function renderNew(options: FakeClientOptions = {}, client = new FakeClient(options)) {
  const user = userShim
  await renderWithApp(
    <MemoryRouter initialEntries={['/new']}>
      <Routes>
        <Route path="/new" element={<NewLearning />} />
        <Route path="/learnings/:id" element={<p>página del plan</p>} />
        <Route path="/repos/:id" element={<p>página del repo</p>} />
      </Routes>
    </MemoryRouter>,
    client,
  )
  return { client, user }
}

describe('NewLearning', () => {
  test('una palabra vacía muestra un error y no llama a startLearning', async () => {
    const { client, user } = await renderNew()
    const spy = vi.spyOn(client, 'startLearning')
    await user.click(screen.getByRole('button', { name: 'Crear plan' }))
    expect((await screen.findByRole('alert')).textContent).toContain('palabra')
    expect(spy).not.toHaveBeenCalled()
  })

  test('con "docker" crea el plan y navega a él', async () => {
    const { client, user } = await renderNew()
    const spy = vi.spyOn(client, 'startLearning')
    await user.type(screen.getByLabelText('Tecnología o palabra clave'), 'docker')
    await user.click(screen.getByRole('button', { name: 'Crear plan' }))
    expect(await screen.findByText('página del plan')).toBeTruthy()
    expect(spy).toHaveBeenCalledWith({ keyword: 'docker' })
  })

  test('mientras espera deshabilita el formulario y avisa; al fallar vuelve a habilitarlo', async () => {
    const client = new FakeClient()
    let reject: (e: unknown) => void = () => {}
    vi.spyOn(client, 'startLearning').mockReturnValue(
      new Promise((_resolve, rej) => {
        reject = rej
      }),
    )
    const { user } = await renderNew({}, client)
    await user.type(screen.getByLabelText('Tecnología o palabra clave'), 'docker')
    await user.click(screen.getByRole('button', { name: 'Crear plan' }))
    expect((await screen.findByRole('status')).textContent).toContain('generando el plan')
    expect((screen.getByRole('button', { name: 'Crear plan' }) as HTMLButtonElement).disabled).toBe(true)
    expect((screen.getByLabelText('Tecnología o palabra clave') as HTMLInputElement).disabled).toBe(true)
    reject(new AppError('ai.network', 'sin red'))
    expect((await screen.findByRole('alert')).textContent).toContain('No se puede conectar')
    expect((screen.getByRole('button', { name: 'Crear plan' }) as HTMLButtonElement).disabled).toBe(false)
    expect(screen.queryByRole('status')).toBeNull()
  })

  test('si pickFolder devuelve null no hace nada', async () => {
    const { client, user } = await renderNew({ pickedFolder: null })
    const spy = vi.spyOn(client, 'addRepo')
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta…' }))
    expect(spy).not.toHaveBeenCalled()
    expect(screen.queryByText('Permitir y explorar')).toBeNull()
  })

  test('con una ruta añade el repo y muestra el panel de permiso', async () => {
    const { client, user } = await renderNew({ pickedFolder: '/home/u/mi-repo' })
    const spy = vi.spyOn(client, 'addRepo')
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta…' }))
    expect(await screen.findByRole('button', { name: 'Permitir y explorar' })).toBeTruthy()
    expect(spy).toHaveBeenCalledWith('/home/u/mi-repo')
    expect(screen.getByText('/home/u/mi-repo')).toBeTruthy()
  })

  test('permitir en el panel lleva a la página del repo', async () => {
    const { user } = await renderNew({ pickedFolder: '/home/u/mi-repo' })
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta…' }))
    await user.click(await screen.findByRole('button', { name: 'Permitir y explorar' }))
    expect(await screen.findByText('página del repo')).toBeTruthy()
  })

  test('cancelar el panel lo oculta y quita el repo recién añadido', async () => {
    const { client, user } = await renderNew({ pickedFolder: '/home/u/mi-repo' })
    const remove = vi.spyOn(client, 'removeRepo')
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta…' }))
    await user.click(await screen.findByRole('button', { name: 'Cancelar' }))
    expect(screen.queryByRole('button', { name: 'Permitir y explorar' })).toBeNull()
    await vi.waitFor(() => expect(remove).toHaveBeenCalledTimes(1))
    expect(await client.listRepos()).toEqual([])
  })

  test('cancelar el panel de un repo que ya existía lo deja como estaba', async () => {
    const client = new FakeClient({ pickedFolder: '/home/u/mi-repo' })
    const existing = client.seedRepo({ path: '/home/u/mi-repo', name: 'mi-repo' })
    const remove = vi.spyOn(client, 'removeRepo')
    const { user } = await renderNew({}, client)
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta…' }))
    await user.click(await screen.findByRole('button', { name: 'Cancelar' }))
    expect(screen.queryByRole('button', { name: 'Permitir y explorar' })).toBeNull()
    expect(remove).not.toHaveBeenCalled()
    const repos = await client.listRepos()
    expect(repos.map((r) => r.id)).toEqual([existing.id])
    expect(repos[0].permissionGrantedAt).toBeNull()
  })

  test('un repo con permiso previo navega directo', async () => {
    const client = new FakeClient({ pickedFolder: '/home/u/mi-repo' })
    client.seedRepo({
      path: '/home/u/mi-repo',
      name: 'mi-repo',
      permissionGrantedAt: new Date().toISOString(),
    })
    const { user } = await renderNew({}, client)
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta…' }))
    expect(await screen.findByText('página del repo')).toBeTruthy()
  })

  test('si addRepo falla muestra el error', async () => {
    const client = new FakeClient({ pickedFolder: '/x' })
    client.failWith('addRepo', new AppError('invalidInput', 'no es una carpeta'))
    const { user } = await renderNew({}, client)
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta…' }))
    expect((await screen.findByRole('alert')).textContent).toContain('no es una carpeta')
  })

  test('si la exploración no arranca tras el permiso, navega al repo y avisa con un toast', async () => {
    const client = new FakeClient({ pickedFolder: '/home/u/mi-repo' })
    client.failWith('startDetection', new AppError('missingApiKey', ''))
    const { user } = await renderNew({}, client)
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta…' }))
    await user.click(await screen.findByRole('button', { name: 'Permitir y explorar' }))
    expect(await screen.findByText('página del repo')).toBeTruthy()
    expect(await screen.findByText('No se pudo iniciar la exploración')).toBeTruthy()
    expect(await screen.findByText(/Falta la API key/)).toBeTruthy()
  })
})
