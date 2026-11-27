import { act, screen, within } from '@testing-library/react'
import type { ReactElement } from 'react'
import { MemoryRouter, Route, Routes, useLocation } from 'react-router'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { FakeClient } from '../api/fakeClient'
import type { DockerReport } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import { userShim } from '../test/userShim'
import DockerGate from './DockerGate'
import { DockerStatusProvider, useDockerReady } from './dockerStatus'

const READY: DockerReport = { state: 'ready', version: '29.1', commands: [] }
const JOIN_GROUP = 'sudo usermod -aG docker $USER'
const ENABLE = 'sudo systemctl enable --now docker'

function Settings() {
  const location = useLocation()
  return <p>Ajustes{location.hash}</p>
}

async function renderGate(client: FakeClient, ui: ReactElement) {
  const result = await renderWithApp(
    <MemoryRouter>
      <Routes>
        <Route path="/" element={ui} />
        <Route path="/settings" element={<Settings />} />
      </Routes>
    </MemoryRouter>,
    client,
  )
  // La comprobación inicial.
  await act(async () => {})
  return result
}

function mockClipboard() {
  const writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue(undefined)
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
  return writeText
}

describe('DockerGate', () => {
  afterEach(() => {
    Reflect.deleteProperty(navigator, 'clipboard')
    vi.restoreAllMocks()
  })

  test('mientras comprueba muestra el estado y, si Docker está listo, el contenido', async () => {
    const client = new FakeClient()
    let resolve: (report: DockerReport) => void = () => {}
    vi.spyOn(client, 'dockerStatus').mockReturnValue(
      new Promise((r) => {
        resolve = r
      }),
    )
    await renderGate(client, <DockerGate>contenido</DockerGate>)
    expect(screen.getByRole('status').textContent).toContain('Comprobando Docker')
    expect(screen.queryByText('contenido')).toBeNull()

    await act(async () => resolve(READY))
    expect(screen.getByText('contenido')).toBeTruthy()
    expect(client.dockerStatus).toHaveBeenCalledTimes(1)
  })

  test('notInstalled: explica el caso y cada comando se copia al portapapeles', async () => {
    const writeText = mockClipboard()
    const client = new FakeClient()
    const install = 'sudo apt install -y docker.io'
    client.setDocker({ state: 'notInstalled', commands: [install, ENABLE, JOIN_GROUP] })
    await renderGate(client, <DockerGate>contenido</DockerGate>)

    expect(screen.getByRole('heading', { name: 'Docker no está instalado' })).toBeTruthy()
    expect(screen.queryByText('contenido')).toBeNull()
    expect(screen.getByText(install)).toBeTruthy()
    expect(screen.getByText(ENABLE)).toBeTruthy()
    const copy = screen.getAllByRole('button', { name: 'Copiar' })
    expect(copy).toHaveLength(3)

    await act(async () => userShim.click(copy[0]))
    expect(writeText).toHaveBeenCalledWith(install)
    expect(await screen.findByText('Comando copiado')).toBeTruthy()
  })

  test('notInstalled sin comandos remite a la guía oficial', async () => {
    const client = new FakeClient()
    client.setDocker({ state: 'notInstalled', commands: [] })
    await renderGate(client, <DockerGate>contenido</DockerGate>)
    expect(screen.getByText('https://docs.docker.com/engine/install/')).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Copiar' })).toBeNull()
  })

  test('notRunning explica que el servicio está parado', async () => {
    const client = new FakeClient()
    client.setDocker({ state: 'notRunning', commands: [ENABLE] })
    await renderGate(client, <DockerGate>contenido</DockerGate>)
    expect(screen.getByRole('heading', { name: 'Docker no está en marcha' })).toBeTruthy()
    expect(screen.getByText(ENABLE)).toBeTruthy()
    expect(screen.queryByText(/cierra la sesión/)).toBeNull()
  })

  test('permissionDenied avisa de cerrar sesión', async () => {
    const client = new FakeClient()
    client.setDocker({ state: 'permissionDenied', commands: [JOIN_GROUP] })
    await renderGate(client, <DockerGate>contenido</DockerGate>)
    expect(screen.getByRole('heading', { name: 'Sin permiso para usar Docker' })).toBeTruthy()
    expect(screen.getByText(JOIN_GROUP)).toBeTruthy()
    expect(screen.getByText(/cierra la sesión/)).toBeTruthy()
  })

  test('sin API del portapapeles, Copiar no falla ni avisa', async () => {
    Object.defineProperty(navigator, 'clipboard', { value: undefined, configurable: true })
    const client = new FakeClient()
    client.setDocker({ state: 'permissionDenied', commands: [JOIN_GROUP] })
    await renderGate(client, <DockerGate>contenido</DockerGate>)
    await act(async () => userShim.click(screen.getByRole('button', { name: 'Copiar' })))
    expect(screen.queryByText('Comando copiado')).toBeNull()
  })

  test('"Volver a comprobar" vuelve a llamar y, si ya está listo, muestra el contenido', async () => {
    const client = new FakeClient()
    client.setDocker({ state: 'notRunning', commands: [ENABLE] })
    const onReady = vi.fn()
    vi.spyOn(client, 'dockerStatus')
    await renderGate(client, <DockerGate onReady={onReady}>contenido</DockerGate>)
    expect(onReady).not.toHaveBeenCalled()

    client.setDocker(READY)
    await act(async () => userShim.click(screen.getByRole('button', { name: 'Volver a comprobar' })))
    expect(client.dockerStatus).toHaveBeenCalledTimes(2)
    expect(screen.getByText('contenido')).toBeTruthy()
    expect(onReady).toHaveBeenCalledTimes(1)
  })

  test('si la comprobación falla, muestra el error y deja volver a comprobar', async () => {
    const client = new FakeClient()
    vi.spyOn(client, 'dockerStatus').mockRejectedValueOnce(new Error('sin core'))
    await renderGate(client, <DockerGate>contenido</DockerGate>)
    expect(screen.getByRole('alert').textContent).toContain('sin core')
    await act(async () => userShim.click(screen.getByRole('button', { name: 'Volver a comprobar' })))
    expect(screen.getByText('contenido')).toBeTruthy()
  })

  test('las puertas bajo un mismo DockerStatusProvider comprueban una sola vez', async () => {
    const client = new FakeClient()
    vi.spyOn(client, 'dockerStatus')
    await renderGate(
      client,
      <DockerStatusProvider>
        <DockerGate>
          <p>uno</p>
        </DockerGate>
        <DockerGate inline>{() => <p>dos</p>}</DockerGate>
      </DockerStatusProvider>,
    )
    expect(screen.getByText('uno')).toBeTruthy()
    expect(screen.getByText('dos')).toBeTruthy()
    expect(client.dockerStatus).toHaveBeenCalledTimes(1)
  })

  describe('en línea', () => {
    function Prepare() {
      return (
        <DockerGate inline>
          {({ ready }) => (
            <button type="button" disabled={!ready}>
              Preparar
            </button>
          )}
        </DockerGate>
      )
    }

    test('sin Docker deshabilita el botón, explica por qué y enlaza a Ajustes', async () => {
      const client = new FakeClient()
      client.setDocker({ state: 'notRunning', commands: [ENABLE] })
      await renderGate(client, <Prepare />)
      const button = screen.getByRole('button', { name: 'Preparar' }) as HTMLButtonElement
      expect(button.disabled).toBe(true)
      const note = screen.getByText(/Docker no está en marcha/)
      // No tapa la página: ni panel ni comandos.
      expect(screen.queryByText(ENABLE)).toBeNull()
      await act(async () =>
        userShim.click(within(note).getByRole('link', { name: 'Ver cómo arreglarlo' })),
      )
      expect(screen.getByText('Ajustes#settings-exercises')).toBeTruthy()
    })

    test('con Docker listo el botón se puede usar y no hay aviso', async () => {
      const client = new FakeClient()
      await renderGate(client, <Prepare />)
      const button = screen.getByRole('button', { name: 'Preparar' }) as HTMLButtonElement
      expect(button.disabled).toBe(false)
      expect(screen.queryByRole('link', { name: 'Ver cómo arreglarlo' })).toBeNull()
    })

    test('useDockerReady da el mismo estado a los componentes de dentro', async () => {
      const client = new FakeClient()
      client.setDocker({ state: 'permissionDenied', commands: [JOIN_GROUP] })
      function Inner() {
        const docker = useDockerReady()
        return <p>{`${docker.ready}:${docker.state}`}</p>
      }
      await renderGate(
        client,
        <DockerGate inline>
          <Inner />
        </DockerGate>,
      )
      expect(screen.getByText('false:permissionDenied')).toBeTruthy()
    })
  })
})
