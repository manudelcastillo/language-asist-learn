import { act, screen, within } from '@testing-library/react'
import { MemoryRouter, Route, Routes, useNavigate, useParams } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, type TechnologySeed } from '../api/fakeClient'
import type { Repo } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import RepoPage from './RepoPage'

const GRANTED = '2026-11-20T10:30:00Z'

interface Setup {
  repo?: Partial<Repo>
  technologies?: TechnologySeed[]
  client?: FakeClient
}

function setup({ repo, technologies = [], client = new FakeClient() }: Setup = {}) {
  const seeded = client.seedRepo({ name: 'mi-repo', permissionGrantedAt: GRANTED, ...repo })
  const techs = client.seedTechnologies(seeded.id, technologies)
  return { client, repo: seeded, techs }
}

async function renderPage(client: FakeClient, repoId: string) {
  await renderWithApp(
    <MemoryRouter initialEntries={[`/repos/${repoId}`]}>
      <Routes>
        <Route path="/" element={<p>página de inicio</p>} />
        <Route path="/repos/:repoId" element={<RepoPage />} />
        <Route path="/learnings/:learningId" element={<LearningProbe />} />
      </Routes>
    </MemoryRouter>,
    client,
  )
  // Espera a que termine la carga inicial.
  await screen.findByRole('heading', { level: 1, name: /mi-repo|Repo no encontrado/ })
}

function LearningProbe() {
  const { learningId } = useParams()
  return <p>página del plan {learningId}</p>
}

const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement

describe('RepoPage', () => {
  test('muestra el nombre y la ruta del repo', async () => {
    const { client, repo } = setup()
    await renderPage(client, repo.id)
    expect(screen.getByRole('heading', { level: 1, name: 'mi-repo' })).toBeTruthy()
    expect(screen.getByText(repo.path)).toBeTruthy()
  })

  test('un repo que no existe muestra el aviso y un enlace a Inicio', async () => {
    const client = new FakeClient()
    await renderPage(client, '00000000-0000-4000-8000-000000000000')
    expect(screen.getByRole('heading', { level: 1, name: 'Repo no encontrado' })).toBeTruthy()
    user.click(screen.getByRole('link', { name: 'Volver a Inicio' }))
    expect(await screen.findByText('página de inicio')).toBeTruthy()
  })

  test('si la carga falla muestra el error', async () => {
    const { client, repo } = setup()
    client.failWith('listTechnologies', new AppError('db', 'base de datos bloqueada'))
    await renderWithApp(
      <MemoryRouter initialEntries={[`/repos/${repo.id}`]}>
        <Routes>
          <Route path="/repos/:repoId" element={<RepoPage />} />
        </Routes>
      </MemoryRouter>,
      client,
    )
    expect((await screen.findByRole('alert')).textContent).toContain('base de datos bloqueada')
  })

  test('sin permiso ni tecnologías muestra solo el panel de permiso y el formulario de palabras clave', async () => {
    const { client, repo } = setup({ repo: { permissionGrantedAt: null } })
    await renderPage(client, repo.id)
    expect(await screen.findByRole('button', { name: 'Permitir y explorar' })).toBeTruthy()
    expect(screen.getByLabelText('Palabra clave')).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Volver a detectar' })).toBeNull()
    expect(screen.queryByText(/Aún no hay tecnologías/)).toBeNull()
    expect(screen.queryByRole('region', { name: 'Tecnologías' })).toBeNull()
    expect(screen.queryByRole('note')).toBeNull()
    expect(screen.queryByRole('button', { name: 'Revocar permiso' })).toBeNull()
  })

  test('sin permiso y con tecnologías muestra el panel, la lista con "Aprender" y el aviso', async () => {
    const { client, repo } = setup({
      repo: { permissionGrantedAt: null },
      technologies: [{ name: 'React' }],
    })
    await renderPage(client, repo.id)
    expect(screen.getByRole('button', { name: 'Permitir y explorar' })).toBeTruthy()
    const group = screen.getByRole('region', { name: 'Tecnologías' })
    const learn = within(group).getByRole('button', { name: 'Aprender' }) as HTMLButtonElement
    expect(learn.disabled).toBe(false)
    expect(button('Volver a detectar').disabled).toBe(true)
    const note = screen.getByRole('note')
    expect(note.textContent).toContain('no se explora')
    expect(note.textContent).toContain('no usarán el código')
  })

  test('con permiso no muestra el aviso de exploración desactivada', async () => {
    const { client, repo } = setup({ technologies: [{ name: 'React' }] })
    await renderPage(client, repo.id)
    expect(screen.queryByRole('note')).toBeNull()
    expect(button('Volver a detectar').disabled).toBe(false)
  })

  test('dar permiso desde el panel lanza la detección y muestra su progreso', async () => {
    const { client, repo } = setup({ repo: { permissionGrantedAt: null } })
    await renderPage(client, repo.id)
    user.click(await screen.findByRole('button', { name: 'Permitir y explorar' }))
    expect(await screen.findByRole('progressbar', { name: 'Detectando tecnologías…' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Permitir y explorar' })).toBeNull()
    expect(button('Volver a detectar').disabled).toBe(true)
  })

  test('con una detección en curso muestra el progreso y al terminar recarga las tecnologías', async () => {
    const { client, repo } = setup()
    const opId = await client.startDetection(repo.id)
    await renderPage(client, repo.id)
    expect(await screen.findByRole('progressbar', { name: 'Detectando tecnologías…' })).toBeTruthy()
    expect(button('Volver a detectar').disabled).toBe(true)
    const list = vi.spyOn(client, 'listTechnologies')
    const reads = vi.spyOn(client, 'repoReads')

    client.seedReads(repo.id, [
      { path: 'package.json', operation: 'read_file', readAt: '2026-11-27T09:00:00Z' },
    ])
    act(() => client.completeOperation(opId, { technologies: [{ name: 'Vite', kind: 'tool' }] }))

    expect(await screen.findByText('Vite')).toBeTruthy()
    expect(list).toHaveBeenCalledTimes(1)
    expect(reads).toHaveBeenCalledTimes(1)
    expect(screen.getByText('Archivos leídos (1)')).toBeTruthy()
    expect(screen.queryByRole('progressbar')).toBeNull()
  })

  test('una detección que ya había terminado al entrar no vuelve a recargar', async () => {
    const { client, repo } = setup()
    const opId = await client.startDetection(repo.id)
    client.completeOperation(opId)
    const list = vi.spyOn(client, 'listTechnologies')
    await renderPage(client, repo.id)
    await screen.findByText('Volver a detectar')
    // Da tiempo a que llegue la lista de operaciones.
    await act(() => client.listOperations().then(() => {}))
    expect(list).toHaveBeenCalledTimes(1)
  })

  test('Cancelar pide cancelar la detección', async () => {
    const { client, repo } = setup()
    const opId = await client.startDetection(repo.id)
    const cancel = vi.spyOn(client, 'cancelOperation')
    await renderPage(client, repo.id)
    await screen.findByRole('progressbar')
    user.click(button('Cancelar'))
    await vi.waitFor(() => expect(cancel).toHaveBeenCalledWith(opId))
    expect(await screen.findByText('Cancelada')).toBeTruthy()
  })

  test('si cancelar falla muestra el error', async () => {
    const { client, repo } = setup()
    await client.startDetection(repo.id)
    client.failWith('cancelOperation', new AppError('internal', 'no se pudo cancelar'))
    await renderPage(client, repo.id)
    await screen.findByRole('progressbar')
    user.click(button('Cancelar'))
    expect((await screen.findByRole('alert')).textContent).toContain('no se pudo cancelar')
  })

  test('una detección fallida con ai.toolsUnsupported avisa y deja añadir palabras clave', async () => {
    const { client, repo } = setup()
    const opId = await client.startDetection(repo.id)
    await renderPage(client, repo.id)
    await screen.findByRole('progressbar')
    act(() => client.failOperation(opId, { kind: 'ai.toolsUnsupported', message: 'sin tools' }))
    const note = await screen.findByRole('note')
    expect(note.textContent).toMatch(/puedes añadir palabras clave a mano/i)
    expect(note.textContent).toContain('no admite herramientas')
    // Solo el aviso: el error genérico diría lo mismo.
    expect(screen.queryByRole('alert')).toBeNull()

    user.type(screen.getByLabelText('Palabra clave'), 'tokio')
    user.click(button('Añadir palabra clave'))
    expect(await screen.findByText('tokio')).toBeTruthy()
  })

  test('"Volver a detectar" lanza la detección', async () => {
    const { client, repo } = setup()
    const spy = vi.spyOn(client, 'startDetection')
    await renderPage(client, repo.id)
    user.click(button('Volver a detectar'))
    expect(await screen.findByRole('progressbar', { name: 'Detectando tecnologías…' })).toBeTruthy()
    expect(spy).toHaveBeenCalledWith(repo.id)
  })

  test('una palabra clave vacía no llama a addKeyword; con texto la añade y limpia el campo', async () => {
    const { client, repo } = setup()
    const spy = vi.spyOn(client, 'addKeyword')
    await renderPage(client, repo.id)
    const input = screen.getByLabelText('Palabra clave') as HTMLInputElement
    user.type(input, '   ')
    user.click(button('Añadir palabra clave'))
    expect(spy).not.toHaveBeenCalled()

    user.type(input, '  tokio  ')
    user.click(button('Añadir palabra clave'))
    const group = await screen.findByRole('region', { name: 'Tecnologías' })
    expect(within(group).getByText('tokio')).toBeTruthy()
    expect(spy).toHaveBeenCalledWith(repo.id, 'tokio')
    expect(input.value).toBe('')
  })

  test('"Aprender" con un plan directo navega al plan', async () => {
    const { client, repo } = setup({
      repo: { permissionGrantedAt: null },
      technologies: [{ name: 'React' }],
    })
    await renderPage(client, repo.id)
    user.click(within(screen.getByRole('listitem', { name: 'React' })).getByRole('button', { name: 'Aprender' }))
    expect(await screen.findByText(/página del plan/)).toBeTruthy()
    const [plan] = await client.listLearnings()
    expect(plan.technology).toBe('React')
  })

  test('"Aprender" mientras espera el plan avisa y deshabilita la fila', async () => {
    const { client, repo } = setup({
      repo: { permissionGrantedAt: null },
      technologies: [{ name: 'React' }],
    })
    vi.spyOn(client, 'startLearning').mockReturnValue(new Promise(() => {}))
    await renderPage(client, repo.id)
    const row = within(screen.getByRole('listitem', { name: 'React' }))
    user.click(row.getByRole('button', { name: 'Aprender' }))
    expect((await row.findByRole('status')).textContent).toContain('Generando el plan')
    expect((row.getByRole('button', { name: 'Aprender' }) as HTMLButtonElement).disabled).toBe(true)
    expect((row.getByRole('button', { name: 'Descartar' }) as HTMLButtonElement).disabled).toBe(true)
  })

  test('"Aprender" con exploración muestra su progreso y al terminar navega al plan', async () => {
    const { client, repo, techs } = setup({ technologies: [{ name: 'React' }] })
    await renderPage(client, repo.id)
    const row = within(screen.getByRole('listitem', { name: 'React' }))
    user.click(row.getByRole('button', { name: 'Aprender' }))
    expect(await row.findByRole('progressbar', { name: 'Explorando el repositorio…' })).toBeTruthy()
    expect((row.getByRole('button', { name: 'Aprender' }) as HTMLButtonElement).disabled).toBe(true)

    const op = (await client.listOperations()).find((o) => o.technologyId === techs[0].id)!
    act(() => client.completeOperation(op.id))
    const [plan] = await client.listLearnings()
    expect(await screen.findByText(`página del plan ${plan.id}`)).toBeTruthy()
  })

  test('una exploración que ya había terminado al entrar no navega', async () => {
    const { client, repo, techs } = setup({ technologies: [{ name: 'React' }] })
    const started = await client.startLearning({ technologyId: techs[0].id })
    client.completeOperation(started.operationId!)
    await renderPage(client, repo.id)
    await act(() => client.listOperations().then(() => {}))
    const row = within(screen.getByRole('listitem', { name: 'React' }))
    expect(await row.findByRole('link', { name: 'Ver plan' })).toBeTruthy()
    expect(screen.queryByText(/página del plan/)).toBeNull()
  })

  test('la lista de archivos leídos muestra el número y las rutas', async () => {
    const { client, repo } = setup()
    client.seedReads(repo.id, [
      { path: 'src/main.rs', operation: 'read_file', readAt: '2026-11-27T09:00:00Z' },
      { path: 'Cargo.toml', operation: 'search', readAt: '2026-11-27T08:00:00Z' },
    ])
    await renderPage(client, repo.id)
    const reads = screen.getByRole('region', { name: 'Archivos leídos (2)' })
    expect(within(reads).getByText('src/main.rs')).toBeTruthy()
    expect(within(reads).getByText('Cargo.toml')).toBeTruthy()
    expect(within(reads).getByText('search')).toBeTruthy()
  })

  test('muestra la fecha del permiso y guarda las exclusiones editadas', async () => {
    const { client, repo } = setup({ repo: { exclusions: ['dist/**'] } })
    const spy = vi.spyOn(client, 'setRepoExclusions')
    await renderPage(client, repo.id)
    expect(screen.getByText(/20 de noviembre de 2026/)).toBeTruthy()
    const save = button('Guardar exclusiones')
    expect(save.disabled).toBe(true)

    user.click(button('Quitar exclusión dist/**'))
    user.type(screen.getByLabelText('Añadir exclusión'), 'docs/**')
    user.click(button('Añadir'))
    user.click(save)
    expect(await screen.findByText('Exclusiones guardadas')).toBeTruthy()
    expect(spy).toHaveBeenCalledWith(repo.id, ['docs/**'])
    expect(save.disabled).toBe(true)
  })

  test('si guardar las exclusiones falla muestra el error', async () => {
    const { client, repo } = setup()
    client.failWith('setRepoExclusions', new AppError('invalidInput', 'patrón no válido: [**'))
    await renderPage(client, repo.id)
    user.type(screen.getByLabelText('Añadir exclusión'), '[**')
    user.click(button('Añadir'))
    user.click(button('Guardar exclusiones'))
    expect((await screen.findByRole('alert')).textContent).toContain('patrón no válido')
  })

  test('"Revocar permiso" pide confirmación, revoca y deja de ofrecer "Volver a detectar"', async () => {
    const { client, repo } = setup({ technologies: [{ name: 'React' }] })
    const spy = vi.spyOn(client, 'revokeRepoPermission')
    await renderPage(client, repo.id)
    user.click(button('Revocar permiso'))
    expect(spy).not.toHaveBeenCalled()
    const confirm = screen.getByRole('group', { name: 'Revocar permiso' })
    user.click(within(confirm).getByRole('button', { name: 'Confirmar' }))
    expect(await screen.findByRole('button', { name: 'Permitir y explorar' })).toBeTruthy()
    expect(spy).toHaveBeenCalledWith(repo.id)
    expect(button('Volver a detectar').disabled).toBe(true)
    expect(screen.queryByRole('button', { name: 'Revocar permiso' })).toBeNull()
  })

  test('cancelar la confirmación no revoca', async () => {
    const { client, repo } = setup()
    const spy = vi.spyOn(client, 'revokeRepoPermission')
    await renderPage(client, repo.id)
    user.click(button('Revocar permiso'))
    const confirm = screen.getByRole('group', { name: 'Revocar permiso' })
    user.click(within(confirm).getByRole('button', { name: 'Cancelar' }))
    expect(screen.queryByRole('group', { name: 'Revocar permiso' })).toBeNull()
    expect(spy).not.toHaveBeenCalled()
  })

  test('"Quitar repo" pide confirmación, avisa de que los planes se conservan y vuelve a Inicio', async () => {
    const { client, repo } = setup()
    const spy = vi.spyOn(client, 'removeRepo')
    await renderPage(client, repo.id)
    user.click(button('Quitar repo'))
    const confirm = screen.getByRole('group', { name: 'Quitar repo' })
    expect(confirm.textContent).toContain('planes se conservan')
    expect(spy).not.toHaveBeenCalled()
    user.click(within(confirm).getByRole('button', { name: 'Confirmar' }))
    expect(await screen.findByText('página de inicio')).toBeTruthy()
    expect(spy).toHaveBeenCalledWith(repo.id)
  })

  test('la recarga tras detectar en un repo no pisa otro repo abierto después', async () => {
    const client = new FakeClient()
    const a = client.seedRepo({ name: 'repo-a', permissionGrantedAt: GRANTED })
    const b = client.seedRepo({ name: 'repo-b', permissionGrantedAt: GRANTED })
    client.seedTechnologies(b.id, [{ name: 'Elixir' }])
    const opId = await client.startDetection(a.id)
    await renderWithApp(
      <MemoryRouter initialEntries={[`/repos/${a.id}`]}>
        <GoTo path={`/repos/${b.id}`} />
        <Routes>
          <Route path="/repos/:repoId" element={<RepoPage />} />
        </Routes>
      </MemoryRouter>,
      client,
    )
    await screen.findByRole('progressbar')
    // La recarga de A queda pendiente hasta que el test la suelta.
    let release: () => void = () => {}
    const gate = new Promise<void>((resolve) => {
      release = resolve
    })
    const original = client.listTechnologies.bind(client)
    vi.spyOn(client, 'listTechnologies').mockImplementation(async (repoId) => {
      if (repoId === a.id) await gate
      return original(repoId)
    })
    act(() => client.completeOperation(opId, { technologies: [{ name: 'Go' }] }))

    user.click(button('Ir a B'))
    expect(await screen.findByRole('heading', { level: 1, name: 'repo-b' })).toBeTruthy()
    await act(async () => {
      release()
      await gate
    })
    await act(() => client.listOperations().then(() => {}))
    expect(screen.getByRole('heading', { level: 1, name: 'repo-b' })).toBeTruthy()
    expect(screen.getByText('Elixir')).toBeTruthy()
    expect(screen.queryByText('Go')).toBeNull()
  })
})

function GoTo({ path }: { path: string }) {
  const navigate = useNavigate()
  return (
    <button type="button" onClick={() => navigate(path)}>
      Ir a B
    </button>
  )
}
