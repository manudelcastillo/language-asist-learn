import { act, renderHook } from '@testing-library/react'
import type { ReactNode } from 'react'
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import { ApiProvider } from '../api/ApiContext'
import { AppError } from '../api/client'
import { FakeClient, type FileMap } from '../api/fakeClient'
import type { FileContent } from '../api/types'
import { AUTOSAVE_DELAY_MS, CLOSE_SAVE_WAIT_MS, useExerciseFiles, type ExerciseFiles } from './useExerciseFiles'

/** Deja correr las promesas pendientes (las del cliente falso) sin avanzar el reloj. */
async function settle() {
  await act(async () => {
    for (let i = 0; i < 10; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

async function wait(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
  await settle()
}

async function setup(files: FileMap = { 'src/main.py': 'print(1)\n', 'notas.txt': 'notas' }) {
  const client = new FakeClient()
  const exercise = client.seedExercise({ files })
  const write = vi.spyOn(client, 'writeExerciseFile')
  const wrapper = ({ children }: { children: ReactNode }) => (
    <ApiProvider client={client}>{children}</ApiProvider>
  )
  const hook = renderHook(() => useExerciseFiles(exercise.id), { wrapper })
  await settle()
  const current = (): ExerciseFiles => hook.result.current
  const file = (path: string) => current().files.find((f) => f.path === path)
  const disk = async (path: string) => (await client.readExerciseFile(exercise.id, path)).text
  return { client, exercise, write, hook, current, file, disk }
}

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

describe('useExerciseFiles', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  test('carga el árbol y abre el primer archivo de partida que no es el README', async () => {
    const { current, file } = await setup({ 'zeta.py': 'z', 'src/main.py': 'print(1)\n' })
    expect(current().tree?.map((n) => n.path)).toEqual(['src', 'src/main.py', 'README.md', 'zeta.py'])
    expect(current().activePath).toBe('src/main.py')
    expect(file('src/main.py')).toMatchObject({ status: 'ready', text: 'print(1)\n', dirty: false })
  })

  test('al cerrar la ventana guarda lo pendiente antes de dejarla cerrar', async () => {
    const { client, current, write, disk } = await setup()
    act(() => current().edit('src/main.py', 'print(9)\n'))
    let closed = false
    await act(async () => {
      void client.requestWindowClose().then(() => (closed = true))
    })
    await settle()
    expect(write).toHaveBeenCalledTimes(1)
    expect(await disk('src/main.py')).toBe('print(9)\n')
    expect(closed).toBe(true)
  })

  test('al cerrar la ventana no espera más de lo acotado a un guardado colgado', async () => {
    const { client, current, write } = await setup()
    const hung = deferred<FileContent>()
    write.mockReturnValue(hung.promise)
    act(() => current().edit('src/main.py', 'print(9)\n'))
    let closed = false
    await act(async () => {
      void client.requestWindowClose().then(() => (closed = true))
    })
    await settle()
    expect(closed).toBe(false)
    await wait(CLOSE_SAVE_WAIT_MS)
    expect(closed).toBe(true)
  })

  test('al desmontar deja de escuchar el cierre de la ventana', async () => {
    const { client, hook } = await setup()
    expect(client.windowCloseHandlers()).toBe(1)
    hook.unmount()
    expect(client.windowCloseHandlers()).toBe(0)
  })

  test('sin archivos de partida no abre nada', async () => {
    const { current } = await setup({})
    expect(current().files).toEqual([])
    expect(current().activePath).toBeNull()
  })

  test('guarda 800 ms después del último cambio, una sola vez', async () => {
    const { current, write, file, disk } = await setup()
    act(() => current().edit('src/main.py', 'print(2)\n'))
    expect(file('src/main.py')?.dirty).toBe(true)
    await wait(AUTOSAVE_DELAY_MS - 100)
    act(() => current().edit('src/main.py', 'print(3)\n'))
    await wait(AUTOSAVE_DELAY_MS - 1)
    expect(write).not.toHaveBeenCalled()
    await wait(1)
    expect(write).toHaveBeenCalledTimes(1)
    expect(await disk('src/main.py')).toBe('print(3)\n')
    expect(file('src/main.py')?.dirty).toBe(false)
  })

  test('save guarda ya', async () => {
    const { current, write, disk } = await setup()
    act(() => current().edit('src/main.py', 'x'))
    await act(async () => {
      await current().save('src/main.py')
    })
    expect(write).toHaveBeenCalledTimes(1)
    expect(await disk('src/main.py')).toBe('x')
  })

  test('nunca hay dos escrituras del mismo archivo a la vez; un cambio durante el guardado guarda otra vez después', async () => {
    const { client, current, write, file, disk } = await setup()
    const first = deferred<FileContent>()
    const real = FakeClient.prototype.writeExerciseFile.bind(client)
    let inFlight = 0
    let maxInFlight = 0
    write.mockImplementation(async (id, path, text) => {
      inFlight++
      maxInFlight = Math.max(maxInFlight, inFlight)
      try {
        if (write.mock.calls.length === 1) await first.promise
        return await real(id, path, text)
      } finally {
        inFlight--
      }
    })
    act(() => current().edit('src/main.py', 'uno'))
    await wait(AUTOSAVE_DELAY_MS)
    expect(write).toHaveBeenCalledTimes(1)
    act(() => current().edit('src/main.py', 'dos'))
    act(() => {
      void current().save('src/main.py')
    })
    await wait(AUTOSAVE_DELAY_MS)
    expect(write).toHaveBeenCalledTimes(1)
    first.resolve({ path: 'src/main.py', text: 'uno', modifiedAt: '' })
    await settle()
    expect(write).toHaveBeenCalledTimes(2)
    expect(maxInFlight).toBe(1)
    expect(await disk('src/main.py')).toBe('dos')
    expect(file('src/main.py')?.dirty).toBe(false)
  })

  test('un guardado que falla deja el archivo sin guardar con el error y se reintenta al seguir escribiendo', async () => {
    const { client, current, file, disk } = await setup()
    client.failWith('writeExerciseFile', new AppError('io', 'disco lleno'))
    act(() => current().edit('src/main.py', 'mío'))
    await wait(AUTOSAVE_DELAY_MS)
    expect(file('src/main.py')).toMatchObject({ dirty: true, text: 'mío' })
    expect(file('src/main.py')?.saveError).toBeInstanceOf(AppError)
    client.clearFailure('writeExerciseFile')
    act(() => current().edit('src/main.py', 'mío2'))
    await wait(AUTOSAVE_DELAY_MS)
    expect(file('src/main.py')).toMatchObject({ dirty: false, saveError: null })
    expect(await disk('src/main.py')).toBe('mío2')
  })

  test('cambiar de pestaña guarda lo pendiente de la anterior', async () => {
    const { current, write, disk } = await setup()
    act(() => current().edit('src/main.py', 'cambiado'))
    act(() => current().open('notas.txt'))
    await settle()
    expect(current().activePath).toBe('notas.txt')
    expect(write).toHaveBeenCalledTimes(1)
    expect(await disk('src/main.py')).toBe('cambiado')
  })

  test('flush guarda todo lo pendiente y dice si ha quedado guardado', async () => {
    const { current, disk } = await setup()
    act(() => current().open('notas.txt'))
    await settle()
    act(() => current().edit('notas.txt', 'n2'))
    act(() => current().edit('src/main.py', 'm2'))
    let saved = false
    await act(async () => {
      saved = await current().flush()
    })
    expect(saved).toBe(true)
    expect(await disk('notas.txt')).toBe('n2')
    expect(await disk('src/main.py')).toBe('m2')
  })

  test('unsaved nombra lo que no se ha podido guardar', async () => {
    const { client, current } = await setup()
    client.failWith('writeExerciseFile', new AppError('io', 'disco lleno'))
    act(() => current().edit('src/main.py', 'm2'))
    let saved = true
    await act(async () => {
      saved = await current().flush()
    })
    expect(saved).toBe(false)
    expect(current().unsaved()).toEqual(['src/main.py'])
  })

  test('restart cierra las pestañas y vuelve a abrir el primer archivo como está en disco', async () => {
    const { client, exercise, current, file } = await setup()
    act(() => current().open('notas.txt'))
    await settle()
    client.touchFile(exercise.id, 'src/main.py', 'de partida\n')
    await act(async () => {
      await current().restart()
    })
    await settle()
    expect(current().files.map((f) => f.path)).toEqual(['src/main.py'])
    expect(current().activePath).toBe('src/main.py')
    expect(file('src/main.py')).toMatchObject({ status: 'ready', text: 'de partida\n' })
  })

  test('perder el foco de la ventana guarda lo pendiente', async () => {
    const { current, disk } = await setup()
    act(() => current().edit('src/main.py', 'al salir'))
    act(() => {
      window.dispatchEvent(new Event('blur'))
    })
    await settle()
    expect(await disk('src/main.py')).toBe('al salir')
  })

  test('desmontar guarda lo pendiente', async () => {
    const { current, hook, disk } = await setup()
    act(() => current().edit('src/main.py', 'antes de salir'))
    hook.unmount()
    await settle()
    expect(await disk('src/main.py')).toBe('antes de salir')
  })

  test('cerrar una pestaña guarda antes y activa otra', async () => {
    const { current, disk } = await setup()
    act(() => current().open('notas.txt'))
    await settle()
    act(() => current().edit('notas.txt', 'cerrada'))
    await act(async () => {
      await current().close('notas.txt')
    })
    expect(await disk('notas.txt')).toBe('cerrada')
    expect(current().files.map((f) => f.path)).toEqual(['src/main.py'])
    expect(current().activePath).toBe('src/main.py')
  })

  describe('cambios en disco', () => {
    test('al recuperar el foco, un archivo sin cambios locales se recarga con otra revisión', async () => {
      const { client, exercise, file } = await setup()
      const revision = file('src/main.py')!.revision
      client.touchFile(exercise.id, 'src/main.py', 'de fuera')
      act(() => {
        window.dispatchEvent(new Event('focus'))
      })
      await settle()
      expect(file('src/main.py')).toMatchObject({ text: 'de fuera', dirty: false, conflict: null })
      expect(file('src/main.py')!.revision).not.toBe(revision)
    })

    test('el árbol se vuelve a pedir al recuperar el foco', async () => {
      const { client, exercise, current } = await setup()
      client.touchFile(exercise.id, 'nuevo.txt', '')
      act(() => {
        window.dispatchEvent(new Event('focus'))
      })
      await settle()
      expect(current().tree?.some((n) => n.path === 'nuevo.txt')).toBe(true)
    })

    test('con cambios locales pregunta; "conservar los míos" no pierde nada y el siguiente guardado sobrescribe', async () => {
      const { client, exercise, current, file, disk, write } = await setup()
      act(() => current().edit('src/main.py', 'lo mío'))
      client.touchFile(exercise.id, 'src/main.py', 'de fuera')
      await act(async () => {
        await current().refresh()
      })
      expect(file('src/main.py')).toMatchObject({ text: 'lo mío', dirty: true })
      expect(file('src/main.py')?.conflict?.text).toBe('de fuera')
      // Mientras no se decide, no se guarda solo.
      await wait(AUTOSAVE_DELAY_MS * 2)
      expect(write).not.toHaveBeenCalled()
      expect(await disk('src/main.py')).toBe('de fuera')

      act(() => current().keepMine('src/main.py'))
      expect(file('src/main.py')).toMatchObject({ text: 'lo mío', dirty: true, conflict: null })
      await wait(AUTOSAVE_DELAY_MS)
      expect(await disk('src/main.py')).toBe('lo mío')
      expect(file('src/main.py')?.dirty).toBe(false)
    })

    test('cerrar una pestaña con cambios que no se pueden guardar no la cierra y la muestra', async () => {
      const { client, exercise, current } = await setup()
      act(() => current().edit('src/main.py', 'lo mío'))
      client.touchFile(exercise.id, 'src/main.py', 'de fuera')
      await act(async () => {
        await current().refresh()
      })
      act(() => current().open('notas.txt'))
      await settle()
      await act(async () => {
        await current().close('src/main.py')
      })
      expect(current().files.map((f) => f.path)).toEqual(['src/main.py', 'notas.txt'])
      expect(current().activePath).toBe('src/main.py')
    })

    test('"cargar los del disco" sustituye el contenido con otra revisión', async () => {
      const { client, exercise, current, file } = await setup()
      act(() => current().edit('src/main.py', 'lo mío'))
      client.touchFile(exercise.id, 'src/main.py', 'de fuera')
      await act(async () => {
        await current().refresh()
      })
      const revision = file('src/main.py')!.revision
      act(() => current().loadFromDisk('src/main.py'))
      expect(file('src/main.py')).toMatchObject({ text: 'de fuera', dirty: false, conflict: null })
      expect(file('src/main.py')!.revision).not.toBe(revision)
    })

    test('un archivo abierto que ya no existe queda como borrado; "guardar de nuevo" lo escribe', async () => {
      const { client, exercise, current, file, disk } = await setup()
      act(() => current().edit('src/main.py', 'sigo aquí'))
      await client.deleteExerciseEntry(exercise.id, 'src/main.py')
      await act(async () => {
        await current().refresh()
      })
      expect(file('src/main.py')).toMatchObject({ status: 'missing', text: 'sigo aquí' })
      await wait(AUTOSAVE_DELAY_MS * 2)
      await act(async () => {
        await current().saveAgain('src/main.py')
      })
      expect(await disk('src/main.py')).toBe('sigo aquí')
      expect(file('src/main.py')).toMatchObject({ status: 'ready', dirty: false })
    })

    test('"cerrar" un archivo borrado quita la pestaña sin escribir', async () => {
      const { client, exercise, current, write } = await setup()
      await client.deleteExerciseEntry(exercise.id, 'src/main.py')
      await act(async () => {
        await current().refresh()
      })
      act(() => current().discard('src/main.py'))
      expect(current().files).toEqual([])
      expect(write).not.toHaveBeenCalled()
    })
  })

  describe('revisión 1', () => {
    test('una escritura que termina mientras se relee el disco no hace volver atrás el editor', async () => {
      const { client, exercise, current, file, disk } = await setup()
      const old = await client.readExerciseFile(exercise.id, 'src/main.py')
      const held = deferred<FileContent>()
      const read = vi.spyOn(client, 'readExerciseFile').mockImplementationOnce(() => held.promise)
      let refreshing: Promise<void> = Promise.resolve()
      act(() => {
        refreshing = current().refresh()
      })
      await settle()
      expect(read).toHaveBeenCalledTimes(1)
      act(() => current().edit('src/main.py', 'v2'))
      await act(async () => {
        await current().save('src/main.py')
      })
      held.resolve(old)
      await act(async () => {
        await refreshing
      })
      expect(file('src/main.py')).toMatchObject({ text: 'v2', savedText: 'v2', dirty: false, conflict: null })
      act(() => current().edit('src/main.py', 'v2+'))
      await wait(AUTOSAVE_DELAY_MS)
      expect(await disk('src/main.py')).toBe('v2+')
    })

    test('si lo leído se descarta, se vuelve a leer y un cambio de fuera de verdad no se pierde', async () => {
      const { client, exercise, current, file } = await setup()
      const old = await client.readExerciseFile(exercise.id, 'src/main.py')
      const held = deferred<FileContent>()
      vi.spyOn(client, 'readExerciseFile').mockImplementationOnce(() => held.promise)
      let refreshing: Promise<void> = Promise.resolve()
      act(() => {
        refreshing = current().refresh()
      })
      await settle()
      act(() => current().edit('src/main.py', 'v2'))
      await act(async () => {
        await current().save('src/main.py')
      })
      client.touchFile(exercise.id, 'src/main.py', 'de fuera')
      held.resolve(old)
      await act(async () => {
        await refreshing
      })
      expect(file('src/main.py')).toMatchObject({ text: 'de fuera', dirty: false })
    })

    test('epoch solo sube cuando se recarga desde disco el archivo activo', async () => {
      const { client, exercise, current } = await setup()
      const start = current().epoch
      act(() => current().open('notas.txt'))
      await settle()
      act(() => current().open('src/main.py'))
      expect(current().epoch).toBe(start)
      client.touchFile(exercise.id, 'notas.txt', 'otra')
      await act(async () => {
        await current().refresh()
      })
      expect(current().epoch).toBe(start)
      client.touchFile(exercise.id, 'src/main.py', 'otra')
      await act(async () => {
        await current().refresh()
      })
      expect(current().epoch).toBe(start + 1)
      act(() => current().edit('src/main.py', 'mío'))
      client.touchFile(exercise.id, 'src/main.py', 'otra más')
      await act(async () => {
        await current().refresh()
      })
      expect(current().epoch).toBe(start + 1)
      act(() => current().loadFromDisk('src/main.py'))
      expect(current().epoch).toBe(start + 2)
    })

    test('mientras se renombra no se escribe en la ruta vieja; después se guarda en la nueva', async () => {
      const { client, exercise, current, write, disk } = await setup()
      const held = deferred<void>()
      const real = FakeClient.prototype.renameExerciseEntry.bind(client)
      vi.spyOn(client, 'renameExerciseEntry').mockImplementationOnce(async (id, from, to) => {
        await held.promise
        return real(id, from, to)
      })
      let renaming: Promise<void> = Promise.resolve()
      act(() => {
        renaming = current().rename('src', 'lib')
      })
      await settle()
      act(() => current().edit('src/main.py', 'durante'))
      await wait(AUTOSAVE_DELAY_MS * 2)
      act(() => {
        window.dispatchEvent(new Event('blur'))
      })
      await settle()
      expect(write).not.toHaveBeenCalled()
      held.resolve()
      await act(async () => {
        await renaming
      })
      await wait(AUTOSAVE_DELAY_MS)
      expect(write).toHaveBeenCalledTimes(1)
      expect(write).toHaveBeenCalledWith(exercise.id, 'lib/main.py', 'durante')
      expect(await disk('lib/main.py')).toBe('durante')
      expect(current().tree?.some((n) => n.path.startsWith('src'))).toBe(false)
    })

    test('si el renombrado falla, lo escrito mientras tanto se guarda en la ruta vieja', async () => {
      const { client, current, disk } = await setup()
      client.failWith('renameExerciseEntry', new AppError('invalidInput', 'no'))
      let failed = false
      act(() => {
        void current()
          .rename('src', 'lib')
          .catch(() => {
            failed = true
          })
        current().edit('src/main.py', 'sigue')
      })
      await settle()
      expect(failed).toBe(true)
      await wait(AUTOSAVE_DELAY_MS)
      expect(await disk('src/main.py')).toBe('sigue')
    })

    test('un archivo borrado en disco sigue sin guardar aunque vuelva a su texto', async () => {
      const { client, exercise, current, file } = await setup()
      await client.deleteExerciseEntry(exercise.id, 'src/main.py')
      await act(async () => {
        await current().refresh()
      })
      act(() => current().edit('src/main.py', 'otro'))
      act(() => current().edit('src/main.py', 'print(1)\n'))
      expect(file('src/main.py')).toMatchObject({ status: 'missing', dirty: true })
      let saved = true
      await act(async () => {
        saved = await current().flush()
        await current().close('src/main.py')
      })
      expect(saved).toBe(false)
      expect(current().files.map((f) => f.path)).toContain('src/main.py')
    })
  })

  test('un archivo binario o de más de 1 MB queda como no editable', async () => {
    const { client, current, file } = await setup()
    client.failWith(
      'readExerciseFile',
      new AppError('invalidInput', 'entrada no válida: «logo.png»: el archivo no es de texto (binario o no UTF-8)'),
    )
    act(() => current().open('notas.txt'))
    await settle()
    expect(file('notas.txt')?.status).toBe('binary')
  })

  test('renombrar un archivo abierto con cambios los guarda antes en la ruta vieja y mueve la pestaña', async () => {
    const { client, exercise, current, write } = await setup()
    const rename = vi.spyOn(client, 'renameExerciseEntry')
    act(() => current().edit('src/main.py', 'sin guardar'))
    await act(async () => {
      await current().rename('src', 'lib')
    })
    expect(write).toHaveBeenCalledWith(exercise.id, 'src/main.py', 'sin guardar')
    expect(write.mock.invocationCallOrder[0]).toBeLessThan(rename.mock.invocationCallOrder[0])
    expect(current().files.map((f) => f.path)).toEqual(['lib/main.py'])
    expect(current().activePath).toBe('lib/main.py')
    expect((await client.readExerciseFile(exercise.id, 'lib/main.py')).text).toBe('sin guardar')
    expect(current().tree?.some((n) => n.path === 'lib/main.py')).toBe(true)
  })

  test('borrar una carpeta cierra las pestañas de dentro', async () => {
    const { current } = await setup()
    await act(async () => {
      await current().remove('src')
    })
    expect(current().files).toEqual([])
    expect(current().tree?.some((n) => n.path.startsWith('src'))).toBe(false)
  })

  test('crear un archivo lo crea vacío y lo abre; si ya existe no lo toca', async () => {
    const { current, disk } = await setup()
    await act(async () => {
      await current().createFile('src/util.py')
    })
    expect(await disk('src/util.py')).toBe('')
    expect(current().activePath).toBe('src/util.py')
    let error: unknown = null
    await act(async () => {
      await current().createFile('notas.txt').catch((e: unknown) => {
        error = e
      })
    })
    expect(AppError.from(error).kind).toBe('invalidInput')
    expect(await disk('notas.txt')).toBe('notas')
  })
})
