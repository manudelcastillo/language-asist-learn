import { describe, expect, test } from 'vitest'
import { AppError } from './client'
import { FakeClient, makeOperation, makeProfileInput, makeSettings } from './fakeClient'
import type { AppEvent, ProviderKind, StartLearning } from './types'

async function rejection(promise: Promise<unknown>): Promise<AppError> {
  const error = await promise.then(
    () => {
      throw new Error('se esperaba un rechazo')
    },
    (e: unknown) => e,
  )
  expect(error).toBeInstanceOf(AppError)
  return error as AppError
}

describe('FakeClient', () => {
  test('saveProfile y getProfile hacen el roundtrip', async () => {
    const client = new FakeClient()
    expect(await client.getProfile()).toBeNull()

    const input = makeProfileInput({
      knownLanguages: [{ name: '  Rust ', level: 'advanced' }],
      yearsExperience: 7,
    })
    const saved = await client.saveProfile(input)
    const loaded = await client.getProfile()

    expect(loaded).toEqual(saved)
    expect(loaded?.knownLanguages).toEqual([{ name: 'Rust', level: 'advanced' }])
    expect(loaded?.yearsExperience).toBe(7)
    expect(loaded?.id).toMatch(/^[0-9a-f-]{36}$/)
  })

  test('saveProfile conserva el id del perfil existente', async () => {
    const client = new FakeClient()
    const first = await client.saveProfile(makeProfileInput())
    const second = await client.saveProfile(makeProfileInput({ notes: 'otra' }))
    expect(second.id).toBe(first.id)
  })

  test('saveProfile valida como el core', async () => {
    const client = new FakeClient()
    const empty = await rejection(client.saveProfile(makeProfileInput({ knownLanguages: [] })))
    expect(empty.kind).toBe('invalidInput')
    const blank = await rejection(
      client.saveProfile(makeProfileInput({ knownLanguages: [{ name: '  ', level: 'beginner' }] })),
    )
    expect(blank.kind).toBe('invalidInput')
    expect(await client.getProfile()).toBeNull()
  })

  test('saveSettings y getSettings hacen el roundtrip sin compartir referencias', async () => {
    const client = new FakeClient()
    const settings = await client.getSettings()
    settings.uiLanguage = 'en'
    expect((await client.getSettings()).uiLanguage).toBe('es')

    await client.saveSettings(settings)
    settings.ai.model = 'mutado'
    const loaded = await client.getSettings()
    expect(loaded.uiLanguage).toBe('en')
    expect(loaded.ai.model).toBeNull()
  })

  test('failWith hace que el método rechace con ese error', async () => {
    const client = new FakeClient()
    client.failWith('getSettings', new AppError('db', 'disco roto'))
    const error = await rejection(client.getSettings())
    expect(error.kind).toBe('db')
    expect(error.message).toBe('disco roto')

    client.clearFailure('getSettings')
    await expect(client.getSettings()).resolves.toBeDefined()
  })

  test('API keys: guardar, consultar y borrar; Ollama no usa key', async () => {
    const client = new FakeClient()
    expect(await client.hasApiKey('anthropic')).toBe(false)
    await client.setApiKey('anthropic', ' sk-test ')
    expect(await client.hasApiKey('anthropic')).toBe(true)
    await client.deleteApiKey('anthropic')
    expect(await client.hasApiKey('anthropic')).toBe(false)

    expect((await rejection(client.setApiKey('openai', '   '))).kind).toBe('invalidInput')
    expect((await rejection(client.setApiKey('ollama', 'x'))).kind).toBe('invalidInput')
    expect(await client.hasApiKey('ollama')).toBe(false)
  })

  test('listModels exige key salvo en Ollama y usa los modelos configurados', async () => {
    const client = new FakeClient({ models: { ollama: [{ id: 'llama3', displayName: null }] } })
    const ai = (provider: ProviderKind) => ({ ...makeSettings().ai, provider })
    expect((await rejection(client.listModels(ai('anthropic')))).kind).toBe('missingApiKey')
    expect((await rejection(client.listModels(ai('anthropic'), '  '))).kind).toBe('missingApiKey')
    expect(await client.listModels(ai('ollama'))).toEqual([{ id: 'llama3', displayName: null }])

    // Una key pasada se usa sin guardarla.
    expect((await client.listModels(ai('anthropic'), 'sk')).map((m) => m.id)).toEqual([
      'claude-opus-5-5',
    ])
    expect(await client.hasApiKey('anthropic')).toBe(false)

    await client.setApiKey('anthropic', 'sk')
    expect((await client.listModels(ai('anthropic'))).map((m) => m.id)).toEqual(['claude-opus-5-5'])
  })

  test('testConnection comprueba el modelo efectivo de los ajustes recibidos', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk' } })
    const ai = makeSettings().ai
    expect(await client.testConnection(ai)).toEqual({ modelFound: true, modelsCount: 1 })
    expect(await client.testConnection({ ...ai, model: 'otro' })).toEqual({
      modelFound: false,
      modelsCount: 1,
    })
    // No usa ni modifica los ajustes guardados.
    expect(await client.getSettings()).toEqual(makeSettings())
  })
})

/** Un cliente que registra los eventos que emite. */
function recording(options?: ConstructorParameters<typeof FakeClient>[0]) {
  const client = new FakeClient(options)
  const events: AppEvent[] = []
  const unsubscribe = client.subscribe((event) => events.push(event))
  return { client, events, unsubscribe }
}

describe('FakeClient: repos', () => {
  test('addRepo crea el repo sin permiso y es idempotente por ruta', async () => {
    const client = new FakeClient()
    const repo = await client.addRepo('/home/ana/proyectos/tienda')
    expect(repo).toMatchObject({
      path: '/home/ana/proyectos/tienda',
      name: 'tienda',
      permissionGrantedAt: null,
      exclusions: [],
    })
    expect((await client.addRepo('/home/ana/proyectos/tienda')).id).toBe(repo.id)
    expect(await client.listRepos()).toEqual([repo])
    expect((await rejection(client.addRepo('  '))).kind).toBe('invalidInput')
  })

  test('permiso: conceder pone fecha y revocar la quita', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const granted = await client.grantRepoPermission(repo.id)
    expect(granted.permissionGrantedAt).toMatch(/^\d{4}-\d{2}-\d{2}T/)
    expect((await client.revokeRepoPermission(repo.id)).permissionGrantedAt).toBeNull()
    expect((await client.getRepo(repo.id)).permissionGrantedAt).toBeNull()
  })

  test('getRepo de un id desconocido es notFound', async () => {
    const client = new FakeClient()
    expect((await rejection(client.getRepo(crypto.randomUUID()))).kind).toBe('notFound')
  })

  test('removeRepo borra el repo y sus tecnologías; sus planes se quedan sin repo', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ name: 'tienda' })
    client.seedTechnologies(repo.id, [{ name: 'React' }])
    const learning = client.seedLearning({ technology: 'React', repoId: repo.id })
    expect(learning.repoName).toBe('tienda')

    await client.removeRepo(repo.id)

    expect(await client.listRepos()).toEqual([])
    expect(await client.listTechnologies(repo.id)).toEqual([])
    const [kept] = await client.listLearnings()
    expect(kept).toMatchObject({ id: learning.id, repoId: null, repoName: null })
  })

  test('exclusiones, lecturas y exclusiones por defecto', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    expect((await client.setRepoExclusions(repo.id, ['dist/'])).exclusions).toEqual(['dist/'])
    client.seedReads(repo.id, [{ path: 'src/a.ts', operation: 'read_file', readAt: 'x' }])
    expect(await client.repoReads(repo.id)).toEqual([
      { path: 'src/a.ts', operation: 'read_file', readAt: 'x' },
    ])
    expect(await client.defaultExclusions()).toContain('.env')
  })

  test('pickFolder devuelve la carpeta configurada o null', async () => {
    expect(await new FakeClient().pickFolder()).toBeNull()
    expect(await new FakeClient({ pickedFolder: '/tmp/repo' }).pickFolder()).toBe('/tmp/repo')
  })
})

describe('FakeClient: tecnologías', () => {
  test('addKeyword crea una tecnología del usuario confirmada; repetida la confirma', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const keyword = await client.addKeyword(repo.id, '  tokio ')
    expect(keyword).toMatchObject({
      name: 'tokio',
      origin: 'user',
      status: 'confirmed',
      kind: 'concept',
    })
    const [proposed] = client.seedTechnologies(repo.id, [{ name: 'Axum', status: 'discarded' }])
    expect((await client.addKeyword(repo.id, 'axum')).id).toBe(proposed.id)
    expect((await client.listTechnologies(repo.id)).map((t) => [t.name, t.status])).toEqual([
      ['tokio', 'confirmed'],
      ['Axum', 'confirmed'],
    ])
    expect((await rejection(client.addKeyword(repo.id, ' '))).kind).toBe('invalidInput')
  })

  test('setTechnologyStatus cambia el estado', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const [tech] = client.seedTechnologies(repo.id, [{ name: 'React' }])
    expect(tech.status).toBe('proposed')
    expect((await client.setTechnologyStatus(tech.id, 'discarded')).status).toBe('discarded')
  })
})

describe('FakeClient: operaciones', () => {
  test('grantRepoPermission → startDetection queda running; emit la termina', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo()
    await client.grantRepoPermission(repo.id)

    const id = await client.startDetection(repo.id)

    const [running] = await client.listOperations()
    expect(running).toMatchObject({ id, kind: 'detect', repoId: repo.id, status: 'running' })
    expect(events).toEqual([{ type: 'operation', ...running }])

    client.emit({ type: 'operation', ...running, status: 'done' })
    expect((await client.listOperations())[0].status).toBe('done')
  })

  test('startDetection sin permiso es invalidInput y no crea operación', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    expect((await rejection(client.startDetection(repo.id))).kind).toBe('invalidInput')
    expect(await client.listOperations()).toEqual([])
  })

  test('no hay dos operaciones en curso del mismo tipo y objetivo', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    await client.startDetection(repo.id)
    expect((await rejection(client.startDetection(repo.id))).kind).toBe('invalidInput')
  })

  test('completeOperation de una detección emite done y fusiona las tecnologías', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    client.seedTechnologies(repo.id, [
      { name: 'Vue', origin: 'ai', status: 'proposed' },
      { name: 'Rust', origin: 'user', status: 'confirmed' },
    ])
    const id = await client.startDetection(repo.id)

    client.completeOperation(id, { technologies: [{ name: 'react' }, { name: 'Rust' }] })

    expect(events.at(-1)).toMatchObject({ type: 'operation', id, status: 'done' })
    const techs = await client.listTechnologies(repo.id)
    expect(techs.map((t) => [t.name, t.origin, t.status])).toEqual([
      ['Rust', 'user', 'confirmed'],
      ['react', 'ai', 'proposed'],
    ])
  })

  test('failOperation termina la operación con el error', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const id = await client.startDetection(repo.id)
    client.failOperation(id, new AppError('ai.toolsUnsupported', 'sin herramientas'))
    expect(events.at(-1)).toMatchObject({
      id,
      status: 'failed',
      error: { kind: 'ai.toolsUnsupported', message: 'sin herramientas' },
    })
  })

  test('cancelOperation la termina cancelada; un id desconocido es notFound', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const id = await client.startDetection(repo.id)
    await client.cancelOperation(id)
    expect(events.at(-1)).toMatchObject({ id, status: 'cancelled', error: null })
    expect((await rejection(client.cancelOperation(crypto.randomUUID()))).kind).toBe('notFound')
  })

  test('un evento de una operación terminada ya no la cambia', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const id = await client.startDetection(repo.id)
    client.completeOperation(id)
    const [done] = await client.listOperations()
    client.emit({ type: 'operation', ...done, status: 'running' })
    expect((await client.listOperations())[0].status).toBe('done')
  })

  test('revocar el permiso o quitar el repo cancela sus operaciones', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const id = await client.startDetection(repo.id)
    await client.revokeRepoPermission(repo.id)
    expect((await client.listOperations()).find((op) => op.id === id)?.status).toBe('cancelled')
  })

  test('la función de subscribe deja de recibir eventos', async () => {
    const { client, events, unsubscribe } = recording()
    unsubscribe()
    client.emit({ type: 'operation', ...makeOperation() })
    expect(events).toEqual([])
  })
})

describe('FakeClient: aprendizajes', () => {
  test('startLearning con palabra clave crea el plan al momento con 5 secciones', async () => {
    const client = new FakeClient({ settings: { uiLanguage: 'en' } })
    const started = await client.startLearning({ keyword: ' Rust ' })
    expect(started.operationId).toBeNull()
    const detail = await client.getLearning(started.learningId!)
    expect(detail).toMatchObject({
      technology: 'Rust',
      technologyId: null,
      repoId: null,
      language: 'en',
      hasRepoNotes: false,
      sectionsTotal: 5,
      sectionsDone: 0,
    })
    expect(detail.sections.map((s) => s.position)).toEqual([1, 2, 3, 4, 5])
    expect(detail.sections.every((s) => s.content === null && !s.done)).toBe(true)
    expect(await client.listOperations()).toEqual([])
  })

  test('startLearning valida que llegue exactamente una de las dos cosas', async () => {
    const client = new FakeClient()
    expect((await rejection(client.startLearning({ keyword: '  ' }))).kind).toBe('invalidInput')
    // El tipo ya lo impide; el core también lo rechaza.
    const both = { keyword: 'a', technologyId: crypto.randomUUID() } as unknown as StartLearning
    expect((await rejection(client.startLearning(both))).kind).toBe('invalidInput')
    expect(
      (await rejection(client.startLearning({ technologyId: crypto.randomUUID() }))).kind,
    ).toBe('notFound')
  })

  test('startLearning de una tecnología de un repo con permiso explora', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo({ name: 'tienda', permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const [tech] = client.seedTechnologies(repo.id, [{ name: 'React' }])

    const started = await client.startLearning({ technologyId: tech.id })

    expect(started.learningId).toBeNull()
    const [op] = await client.listOperations()
    expect(op).toMatchObject({
      id: started.operationId,
      kind: 'explore',
      status: 'running',
      repoId: repo.id,
      technologyId: tech.id,
      learningId: null,
    })
    expect((await client.listTechnologies(repo.id))[0].status).toBe('confirmed')
    // Pedirla otra vez devuelve la misma exploración.
    expect(await client.startLearning({ technologyId: tech.id })).toEqual(started)

    client.completeOperation(op.id)

    const done = events.at(-1)
    expect(done).toMatchObject({ type: 'operation', id: op.id, status: 'done' })
    const learningId = done?.type === 'operation' ? done.learningId : null
    expect(learningId).toEqual(expect.any(String))
    const detail = await client.getLearning(learningId!)
    expect(detail).toMatchObject({
      technology: 'React',
      technologyId: tech.id,
      repoId: repo.id,
      repoName: 'tienda',
      hasRepoNotes: true,
      sectionsTotal: 5,
    })
    // Con el plan ya creado, devuelve el plan.
    expect(await client.startLearning({ technologyId: tech.id })).toEqual({
      learningId,
      operationId: null,
    })
  })

  test('startLearning de una tecnología de un repo sin permiso crea un plan directo', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const [tech] = client.seedTechnologies(repo.id, [{ name: 'React' }])
    const started = await client.startLearning({ technologyId: tech.id })
    expect(started.operationId).toBeNull()
    expect(await client.getLearning(started.learningId!)).toMatchObject({
      technologyId: tech.id,
      repoId: repo.id,
      hasRepoNotes: false,
    })
  })

  test('startSection crea una operación; completarla guarda el contenido', async () => {
    const { client, events } = recording()
    const learning = client.seedLearning({ technology: 'Rust' })
    const section = learning.sections[0]

    const id = await client.startSection(section.id)
    expect((await client.listOperations())[0]).toMatchObject({
      id,
      kind: 'section',
      status: 'running',
      learningId: learning.id,
      sectionId: section.id,
      progress: null,
    })
    expect((await rejection(client.startSection(section.id))).kind).toBe('invalidInput')

    client.completeOperation(id, { content: '# Hola' })

    expect(events.at(-1)).toMatchObject({ id, status: 'done' })
    expect((await client.getLearning(learning.id)).sections[0].content).toBe('# Hola')
  })

  test('secciones: marcar hecha, mover y quitar (no la última)', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning({ sections: [{ title: 'A' }, { title: 'B' }] })
    const [a, b] = learning.sections

    const done = await client.setSectionDone(a.id, true)
    expect(done.sectionsDone).toBe(1)

    const moved = await client.moveSection(b.id, 'up')
    expect(moved.sections.map((s) => [s.title, s.position])).toEqual([
      ['B', 1],
      ['A', 2],
    ])
    // Mover más allá del borde no cambia nada.
    expect((await client.moveSection(b.id, 'up')).sections[0].title).toBe('B')

    const removed = await client.removeSection(b.id)
    expect(removed.sections.map((s) => [s.title, s.position])).toEqual([['A', 1]])
    expect(removed.sectionsTotal).toBe(1)
    expect((await rejection(client.removeSection(a.id))).kind).toBe('invalidInput')
  })

  test('deleteLearning borra el plan y cancela sus operaciones', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning()
    const id = await client.startSection(learning.sections[0].id)
    await client.deleteLearning(learning.id)
    expect(await client.listLearnings()).toEqual([])
    expect((await rejection(client.getLearning(learning.id))).kind).toBe('notFound')
    expect((await client.listOperations())[0]).toMatchObject({ id, status: 'cancelled' })
  })

  test('regeneratePlan sustituye las secciones', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning({ sections: [{ title: 'Vieja' }] })
    const detail = await client.regeneratePlan(learning.id)
    expect(detail.sections).toHaveLength(5)
    expect(detail.sections.some((s) => s.title === 'Vieja')).toBe(false)
  })

  test('reexploreLearning exige permiso y lanza una exploración del plan', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const learning = client.seedLearning({ repoId: repo.id })
    expect((await rejection(client.reexploreLearning(learning.id))).kind).toBe('invalidInput')

    await client.grantRepoPermission(repo.id)
    const id = await client.reexploreLearning(learning.id)
    expect((await client.listOperations())[0]).toMatchObject({
      id,
      kind: 'explore',
      repoId: repo.id,
      learningId: learning.id,
    })
    client.completeOperation(id)
    expect(await client.getLearning(learning.id)).toMatchObject({ hasRepoNotes: true })
  })

  test('listLearnings ordena del más reciente al más antiguo', async () => {
    const client = new FakeClient()
    client.seedLearning({ technology: 'A', updatedAt: '2026-01-01T00:00:00Z' })
    client.seedLearning({ technology: 'B', updatedAt: '2026-02-01T00:00:00Z' })
    expect((await client.listLearnings()).map((l) => l.technology)).toEqual(['B', 'A'])
  })
})
